"""Row 9 pier spawn log (plan 11 B6): read-only, no ptrace, no breakpoint.

python3 pierspawn.py --out DIR [--tag T] [--play-seconds 75] [--poll 0.02] [--wait 300]

Polls /proc/PID/mem (tap_real.Proc) from before the load: start it, then load row 9.
Each poll re-walks the level-object list (mgr = *(0x6e8d60), head mgr+0x29c, link
entry+4, obj entry+0x1c, name *(obj+0x7c)) and, per `sebastian_pier*` piece, reads

  entry: vtable (+0), +0xc, +0x10 (spawn count: FUN_004b8900 / FUN_004b7b60 add 1 after
         the vtbl+0xac(1) call; FUN_004b6d60 sets 0), +0x14 (spawned byte: spawn 1,
         FUN_004b8b00 0), +0x15, +0x16, +0x18, +0x19, +0x20 (spawn limit, -1 = none)
  obj:   +0x70 (bit 9) and +0x18c (bit 18)

A CSV row is written whenever any piece's tuple, the level word, mgr or the list head
changes, plus a heartbeat every second. Columns: t (s since start), frame (u32
0xb7cf88), clock (f32 0x71c07c), level ([*0x71bff4+0x268]), mgr, head, n_pieces, then
per piece "e10/e14/e15/e16/e18/e19/e20/w70/w18c" (hex words), then mgr+0x2a0 (current
break), mgr+0x2a4, mgr+0x2a8 (hex) and the rider state P+0x2c (hex; ffffffff = no rider). A header line per new
piece set gives entry, obj, name, entry vtable and its slots holding 0x4b8900/0x4b7b60.

Also reads the debug "All Entities" table (FUN_00575b00): count [*0x71c00c+8]-2,
pointers 0x71b708.., bytes 0x71beb0..: written as "# t71b708" lines when they change,
with each pier object's index in it (or none).

Ends --play-seconds after pier pieces are first seen with level 9 in a list whose head
differs from the head at start, or after the clock 0x71c07c falls (a reload of the same
beach keeps the list and resets the clock); or --wait without either.
"""
import argparse
import os
import struct
import time

import common  # noqa: F401 (puts tools/compare on the path)
import lease
import tap_real

G_FRAME = 0xB7CF88
SPAWNS = (0x4B8900, 0x4B7B60)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--tag", default="spawn")
    ap.add_argument("--play-seconds", type=float, default=75.0)
    ap.add_argument("--wait", type=float, default=300.0)
    ap.add_argument("--poll", type=float, default=0.02)
    a = ap.parse_args()
    lease.guard("pierspawn")
    os.makedirs(a.out, exist_ok=True)
    path = os.path.join(a.out, a.tag + ".csv")
    if os.path.exists(path):
        raise SystemExit("refusing to overwrite %s" % path)
    pid = tap_real.find_pid()
    p = tap_real.Proc(pid[0])
    err = tap_real.check_build(p)
    if err:
        raise SystemExit(err)
    u = p.u32
    out = open(path, "w")
    out.write("# pierspawn pid %d\n" % pid[0])
    # static code facts read from the process
    out.write("# obj vtable 0x62e6c8: +0xa8 %#x +0xac %#x\n" % (u(0x62E6C8 + 0xA8), u(0x62E6C8 + 0xAC)))
    for vt in (0x633688, 0x633700, 0x633770):
        slots = [(k * 4, u(vt + 4 * k)) for k in range(48)]
        out.write("# entry vtable %#x spawn slots %s\n" % (
            vt, " ".join("+%#x=%#x" % (o, f) for o, f in slots if f in SPAWNS) or "none"))
    out.write("t,frame,clock,level,mgr,head,n,pieces,brk2a0,brk2a4,mgr2a8,state\n")
    t0 = time.time()
    last_key, last_beat, last_set, last_tab = None, -1.0, None, None
    seen_at = None
    head0, last_clock, reset = None, None, False
    last_err = None
    rows = 0
    while True:
        t = time.time() - t0
        try:
            frame = u(G_FRAME)
            clock = struct.unpack("<f", p.read(0x71C07C, 4))[0]
            sess = u(0x71BFF4)
            level = u(sess + 0x268) if sess else -1
            mgr = u(0x6E8D60)
            head = u(mgr + 0x29C) if mgr else 0
            brk = struct.unpack("<ii", p.read(mgr + 0x2A0, 8)) if mgr else (0, 0)
            brk8 = u(mgr + 0x2A8) if mgr else 0
            pl = tap_real.player_ptr(p, None)
            state = u(pl + 0x2C) if pl else -1
            pieces = []
            e, n = head, 0
            while e and n < 500:
                obj = u(e + 0x1C)
                if obj:
                    name = p.read(u(obj + 0x7C), 40).split(b"\0")[0].decode("latin1")
                    if "sebastian_pier" in name:
                        pieces.append((e, obj, name))
                e, n = u(e + 4), n + 1
            vals = []
            for e, obj, _ in pieces:
                eb = p.read(e, 0x24)
                vals.append("%x/%x/%x/%x/%x/%x/%x/%x/%x" % (
                    struct.unpack_from("<I", eb, 0x10)[0], eb[0x14], eb[0x15], eb[0x16], eb[0x18],
                    eb[0x19], struct.unpack_from("<I", eb, 0x20)[0], u(obj + 0x70), u(obj + 0x18C)))
            pset = tuple((e, obj) for e, obj, _ in pieces)
            if pset != last_set:
                last_set = pset
                out.write("# t %.3f frame %d piece set: %d\n" % (t, frame, len(pieces)))
                for i, (e, obj, nm) in enumerate(pieces):
                    out.write("#  piece %d entry %#x obj %#x %s entry-vtable %#x +0xc %d\n" % (
                        i, e, obj, nm, u(e), struct.unpack("<i", p.read(e + 0xC, 4))[0]))
            c00c = u(0x71C00C)
            cnt = (u(c00c + 8) - 2) if c00c else -1
            tab = []
            if 0 < cnt <= 228:
                ptrs = struct.unpack("<%dI" % cnt, p.read(0x71B708, 4 * cnt))
                flags = p.read(0x71BEB0, cnt)
                objs = {obj: i for i, (_, obj, _) in enumerate(pieces)}
                tab = [(k, objs[v], flags[k]) for k, v in enumerate(ptrs) if v in objs]
            tkey = (c00c, cnt, tuple(tab))
            if tkey != last_tab:
                last_tab = tkey
                out.write("# t71b708 t %.3f frame %d 0x71c00c %#x count %d pier entries %s\n" % (
                    t, frame, c00c, cnt, " ".join("idx%d=piece%d flag%d" % x for x in tab) or "none"))
            key = (level, mgr, head, brk, brk8, state, tuple(vals))
            if key != last_key or t - last_beat >= 1.0:
                last_key, last_beat = key, t
                out.write("%.3f,%d,%.3f,%d,%x,%x,%d,%s,%d,%d,%x,%x\n" % (
                    t, frame, clock, level, mgr, head, len(pieces), " ".join(vals),
                    brk[0], brk[1], brk8, state & 0xFFFFFFFF))
                rows += 1
            if head0 is None:
                head0 = head
            if last_clock is not None and clock < last_clock - 1.0:
                reset = True
                out.write("# clock reset at t %.3f frame %d (%.3f -> %.3f)\n" % (t, frame, last_clock, clock))
            last_clock = clock
            if pieces and level == 9 and seen_at is None and (head != head0 or reset):
                seen_at = t
                out.write("# pieces first seen at t %.3f frame %d\n" % (t, frame))
                print("pieces seen at t %.1f" % t, flush=True)
        except (OSError, struct.error, UnicodeDecodeError) as ex:
            if str(ex) != last_err:
                last_err = str(ex)
                out.write("# t %.3f read error %s\n" % (t, ex))
        out.flush()
        if seen_at is not None and t - seen_at >= a.play_seconds:
            break
        if seen_at is None and t >= a.wait:
            out.write("# no pieces within --wait\n")
            break
        time.sleep(a.poll)
    out.close()
    print("rows", rows, "->", path, flush=True)


if __name__ == "__main__":
    main()
