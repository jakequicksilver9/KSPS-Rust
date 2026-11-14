#!/usr/bin/env python3
"""Record snapshots of the real ksps.exe: hold it at every frame, dump the rider.

    python3 /mnt/c/Projs/KSP/tools/compare/snap_real.py -o run.snap --seconds 60 \\
        [--keys keys.txt] [--csv run.csv]
    python3 /mnt/c/Projs/KSP/tools/compare/snap_real.py --selftest

Attaches with gamectl (fixed step on), and at every frame boundary reads the
regions listed in SNAPSHOT.md, writes one snapshot record (snapshot.py), then
steps. Root inside WSL; the game must be running. See SNAPSHOT.md.
"""

import argparse
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gamectl      # noqa: E402
import snapshot     # noqa: E402
import tap_real     # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SNAP_DIR = os.path.join(REPO, "captures", "compare", "snap")


# The regions, in file order (names are the contract with later readers).
P_NODE2 = 0xE18
NODE_MATRIX = tap_real.NODE_MATRIX          # node + 0xc: the 4x4 matrix
WAVE_GLOBALS = [0x949840, 0x949698, 0x948EC0, 0x938758, 0x938754, 0x948CC8, 0x948CC0,
                0x952A38, 0x952A2C, 0x90E3D4, 0x90E0B8, 0x684310, 0x952A20]
VIEW = 0x953FF0                              # projection, then view matrix
REGIONS = [("player", 0x2000), ("node", 0x40), ("node2", 0x40), ("body", 0x100),
           ("wave", 4 * len(WAVE_GLOBALS)), ("view", 0x80)]

# The idle timer (gamectl.P_IDLE): the game opens its pause menu at 180 s. It
# is reset only once past IDLE_RESET, and the record after it is WRITTEN.
IDLE_RESET = 170.0
# The session update takes its paused branch (0x5174ee, G_DT = 0) when bit
# 0x10 of *(G_SESSION)+0xf6 is set and bit 0x04 is clear (0x51743a..0x517446);
# the pause routine FUN_00510800 sets 0x10.
S_PAUSE_BYTE = 0xF6

NOTES = ("Held at every frame by gamectl (breakpoint on FUN_005f7a10, fixed step on): a "
         "record is the state after the previous frame's simulation, before this frame's "
         "render. frame = G_FRAME (0xb7cf88) before this frame's increment; clock = G_CLOCK "
         "(0x71c074); dt = G_DT (0x71c078). stick_x/stick_y/buttons: tap_real.InputModel "
         "on the player's device state at the stop (0 with no rider; not what a playing "
         "demo uses). A null *(player+0xe18) or *(player+0x374) gives an all-zero node2 or "
         "body region. The player object is 0x1a54 bytes (allocation size at both "
         "construction sites): player bytes 0x1a54..0x1fff lie past it and must be masked "
         "before comparing. The first record is WRITTEN (the fixed-step bit was set before it). "
         "Regions: SNAPSHOT.md.")


def load_keys(path):
    """{record offset: [(down?, keysym name), ...]} from '<offset> <down|up> <key>' lines."""
    out = {}
    with open(path) as f:
        for n, line in enumerate(f, 1):
            line = line.split("#", 1)[0].split()
            if not line:
                continue
            if len(line) != 3 or line[1] not in ("down", "up") or not line[0].isdigit():
                sys.exit("%s:%d: want '<frame-offset> <down|up> <key>'" % (path, n))
            out.setdefault(int(line[0]), []).append((line[1] == "down", line[2]))
    return out


class Stop:
    """Everything read at one stop."""

    def __init__(self, g, p):
        self.frame = g.frame()
        self.clock, self.dt = struct.unpack("<2f", g.read(tap_real.G_CLOCK, 8))
        self.flags = 0
        if struct.unpack("<I", g.read(tap_real.REPLAY + tap_real.R_MODE, 4))[0] == 2:
            self.flags |= snapshot.DEMO
        sess = struct.unpack("<I", g.read(tap_real.G_SESSION, 4))[0]
        if sess and g.read(sess + S_PAUSE_BYTE, 1)[0] & 0x14 == 0x10:
            self.flags |= snapshot.PAUSED
        self.pl = tap_real.player_ptr(p, 0)
        self.regions = None
        node = p.u32(self.pl + tap_real.P_NODE) if self.pl else 0
        if not node:
            self.flags |= snapshot.NO_RIDER
            return

        def deref(ptr, size):
            return g.read(ptr, size) if ptr else bytes(size)

        player = g.read(self.pl, 0x2000)
        node2, body = struct.unpack_from("<I", player, P_NODE2)[0], \
            struct.unpack_from("<I", player, tap_real.P_BODY)[0]
        self.regions = [
            player,
            g.read(node + NODE_MATRIX, 0x40),
            deref(node2 and node2 + NODE_MATRIX, 0x40),
            deref(body, 0x100),
            b"".join(g.read(a, 4) for a in WAVE_GLOBALS),
            g.read(VIEW, 0x80),
        ]


class CsvOut:
    """The telemetry CSV (SCHEMA.md, as tap_real.py writes it) from the same stops."""

    def __init__(self, path, beach):
        self.f = open(path, "w", buffering=1)
        self.f.write("# source: real, beach: %s, rate: 60 Hz (fixed step, held by gamectl; "
                     "snap_real.py)\n" % beach)
        self.f.write("# frame is G_FRAME at the stop, before this frame's increment; rows "
                     "only for records with a rider. t accumulates the game clock as "
                     "tap_real.py does.\n")
        self.f.write(tap_real.BUTTONS_HEADER + "\n")
        self.f.write(tap_real.HEADER + ",yaw,dt," + ",".join(tap_real.WAVE_NAMES) + "\n")
        self.t = 0.0
        self.last = None

    def row(self, s, inp):
        if s.regions is None:
            return
        if self.last is not None:
            self.t += s.clock - self.last if s.clock >= self.last else s.dt
        self.last = s.clock
        player, node, _, body, wave, _ = s.regions
        m = struct.unpack("<16f", node)
        mass = struct.unpack_from("<f", body, tap_real.BODY_MASS)[0]
        mom = struct.unpack_from("<3f", body, tap_real.BODY_MOMENTUM)
        vel = ["%.5f" % (c / mass) for c in mom] if mass > 0 else ["", "", ""]
        demo = s.flags & snapshot.DEMO
        state = struct.unpack_from("<I", player, tap_real.P_STATE)[0]
        zone = struct.unpack_from("<I", player, tap_real.P_ZONE)[0]
        wv = dict(zip(WAVE_GLOBALS, struct.unpack("<13I", wave)))
        cols = []
        for _, addr, kind, _ in tap_real.WAVE_FIELDS:
            v = wv[addr]
            cols.append("%.9g" % struct.unpack("<f", struct.pack("<I", v))[0] if kind == "f"
                        else str(v))
        self.f.write(",".join(
            ["%.5f" % self.t, str(s.frame)] + ["%.5f" % v for v in m[12:15]] + vel +
            ["%x" % state, "" if demo else "%x" % zone, "1" if player[tap_real.P_AIRBORNE] else "0"] +
            (["", "", ""] if demo else ["%g" % inp[0], "%g" % inp[1], "%x" % inp[2]]) +
            ["%.6f" % math.atan2(-m[2], -m[0]), "%.9g" % s.dt] + cols) + "\n")

    def close(self):
        self.f.close()


def step(g, waits=12):
    """g.step(), waiting through loading screens: gamectl gives up on a frame
    after 5 s (GameStalled) and leaves the game held, so ask again."""
    for i in range(waits):
        try:
            return g.step()
        except gamectl.GameStalled:
            if i == waits - 1:
                raise
            print("snap_real: no frame in 5 s, still waiting", file=sys.stderr)


def record(g, path, frames, keys=None, csv=None, on_stop=None):
    """Record `frames` records (0 = until Ctrl-C) from the attached Game g.
    Returns (records written, frame of the last record). A key event at offset
    k is sent at the stop of record k, after the record is written and before
    the step, so record k+1 is the first that can show it."""
    p = tap_real.Proc(g.pid)
    bad = gamectl.check_build(p)
    if bad:
        raise RuntimeError("not the analysed build (%s)" % bad)
    inj = None
    if keys:
        import drive_real
        inj = drive_real.Injector(drive_real.Display())
    held = set()
    header = {"pe_timestamp": tap_real.PE_TIMESTAMP, "beach": "", "fixed_step": True,
              "regions": [{"name": n, "size": s} for n, s in REGIONS], "notes": NOTES}
    # The file (and its header's beach) is opened at the first record with a
    # rider: before a session starts the beach row reads 0 (ANTARCTICA). The
    # NO_RIDER records before it (28 bytes each) wait in memory.
    w = out = None
    pending = []

    def open_files(rider=True):
        nonlocal w, out
        if rider:                        # else no session: the beach stays ""
            header["beach"] = tap_real.beach_name(p) or ""
        w = snapshot.Writer(path, header)
        for rec in pending:
            w.write(*rec)
        out = CsvOut(csv, header["beach"]) if csv else None
    n, last, written = 0, None, True
    model, model_pl = None, None
    g.set_fixed_step(True)
    try:
        step(g)
        while not frames or n < frames:
            s = Stop(g, p)
            if written:
                s.flags |= snapshot.WRITTEN
                written = False
            inp = (0.0, 0.0, 0)
            if s.regions is not None:
                if s.pl != model_pl:
                    key = struct.unpack_from("<I", s.regions[0], tap_real.P_DEVICE_KEY)[0]
                    model, model_pl = tap_real.InputModel(p, key), s.pl
                inp = model.read() or inp
            rec = (s.frame, s.clock, s.dt, s.flags, inp[0], inp[1], inp[2], s.regions)
            if w is None and s.regions is None:
                pending.append(rec)
            else:
                if w is None:
                    open_files()
                w.write(*rec)
                w.flush()
            if out:
                out.row(s, inp)
            if on_stop:
                on_stop(g, s.frame)
            last = s.frame
            n += 1
            if frames and n >= frames:
                break
            if s.regions is not None:
                idle = struct.unpack_from("<f", s.regions[0], gamectl.P_IDLE)[0]
                if idle > IDLE_RESET:
                    g.write(s.pl + gamectl.P_IDLE, b"\0\0\0\0")
                    written = True
            for down, name in (keys or {}).get(n - 1, ()):
                (inj.down if down else inj.up)(name)
                (held.add if down else held.discard)(name)
            step(g)
    except (gamectl.GameGone, gamectl.GameStalled, OSError) as e:
        print("snap_real: stopped (%s: %s); last record frame %s, %d records in %s"
              % (type(e).__name__, e, last, n, path), file=sys.stderr)
        raise
    finally:
        for name in held:
            inj.up(name)
        if w is None:
            open_files(rider=False)
        w.close()
        if out:
            out.close()
    return n, last


SKIP = snapshot.NO_RIDER | snapshot.DEMO | snapshot.PAUSED | snapshot.WRITTEN


def position(rec):
    return struct.unpack_from("<3f", rec.regions["node"], 0x30)


def motion_residuals(recs):
    """For each pair of consecutive records with a rider and none of the SKIP
    flags: |(pos[N+1] - pos[N]) - v * dt[N+1]|, with v = momentum / mass from
    the body region of record N ("before") and of record N+1 ("after").
    Returns (before, after, ratio), ratio = |displacement| / |v_before * dt|
    where that speed is above 0.5 units/s."""
    before, after, ratio = [], [], []
    for a, b in zip(recs, recs[1:]):
        if b.frame != a.frame + 1 or (a.flags | b.flags) & SKIP or b.dt <= 0:
            continue
        pa, pb = position(a), position(b)
        d = [pb[i] - pa[i] for i in range(3)]
        out = []
        for r in (a, b):
            mass = struct.unpack_from("<f", r.regions["body"], tap_real.BODY_MASS)[0]
            if not mass > 0:
                out = None
                break
            mom = struct.unpack_from("<3f", r.regions["body"], tap_real.BODY_MOMENTUM)
            out.append([m / mass * b.dt for m in mom])
        if out is None:
            continue
        before.append(math.sqrt(sum((d[i] - out[0][i]) ** 2 for i in range(3))))
        after.append(math.sqrt(sum((d[i] - out[1][i]) ** 2 for i in range(3))))
        step = math.sqrt(sum(v * v for v in out[0]))
        if step > 0.5 * b.dt:
            ratio.append(math.sqrt(sum(v * v for v in d)) / step)
    return before, after, ratio


def check(header, recs, tap, written=None, frames=None):
    """The self-test's assertions on a recording, as (what, ok, of) rows.
    tap[frame] = (position, state) read at that stop through tap_real's own
    chain from the globals (G_GAME -> active player -> node), not from the
    record. A record taken at the wrong stop, a stale region or another
    player slot makes the position/state rows fail."""
    sizes = {r["name"]: r["size"] for r in header["regions"]}
    rider = [r for r in recs if not r.flags & snapshot.NO_RIDER]
    consec = sum(b.frame == a.frame + 1 for a, b in zip(recs, recs[1:]))
    whole = sum(list(r.regions) == list(sizes) and
                all(len(r.regions[k]) == s for k, s in sizes.items()) for r in rider)
    pos = sum(r.frame in tap and position(r) == tuple(tap[r.frame][0]) for r in rider)
    state = sum(r.frame in tap and
                struct.unpack_from("<I", r.regions["player"], 0x2C)[0] == tap[r.frame][1]
                for r in rider)
    res = [
        ("frames strictly consecutive", consec, max(len(recs) - 1, 0)),
        ("rider records carry all six regions at their sizes", whole, len(rider)),
        ("node+0x30 position == tap_real's at the same stop", pos, len(rider)),
        ("player[0x2c] == tap_real's state at the same stop", state, len(rider)),
    ]
    if written is not None:
        res.append(("records read back == records written (%d)" % written, len(recs), written))
    if frames is not None:
        res.append(("records written == frames asked", written, frames))
    return res


def report(res):
    bad = 0
    for what, ok, of in res:
        print("%s %d/%d  %s" % ("PASS" if ok == of and of else "FAIL", ok, of, what))
        bad += not (ok == of and of)
    return 1 if bad else 0


def quantiles(xs):
    xs = sorted(xs)
    if not xs:
        return "none"
    q = lambda f: xs[min(len(xs) - 1, int(f * len(xs)))]
    return "n %d, median %.3g, p90 %.3g, p99 %.3g, max %.3g" % (
        len(xs), q(0.5), q(0.9), q(0.99), xs[-1])


def motion_report(paths):
    """Offline: the cross-frame residuals of recorded files."""
    for path in paths:
        header, recs = snapshot.read(path)
        recs = list(recs)
        before, after, ratio = motion_residuals(recs)
        steps = sorted(set(round(r.dt, 6) for r in recs if not r.flags & SKIP))
        print("%s (fixed_step %s, dt values %s):" % (path, header["fixed_step"], steps[:4]))
        print("  |dpos - v_N dt|    %s" % quantiles(before))
        print("  |dpos - v_N+1 dt|  %s" % quantiles(after))
        print("  |dpos| / |v_N dt|  %s" % quantiles(ratio))


def selftest(frames=600):
    """Record `frames` frames of the live session and check the file."""
    os.makedirs(SNAP_DIR, exist_ok=True)
    path = os.path.join(SNAP_DIR, "selftest.snap")
    tap = {}

    def on_stop(g, frame):
        # What tap_real reads at the same stop, through its own handle and its
        # own chain from the globals (the session's active player).
        p = tap_real.Proc(g.pid) if "p" not in tap else tap["p"]
        tap["p"] = p
        pl = tap_real.player_ptr(p, None)
        if pl and p.u32(pl + tap_real.P_NODE):
            node = p.u32(pl + tap_real.P_NODE)
            tap[frame] = (p.vec3(node + tap_real.NODE_TRANSLATION),
                          p.u32(pl + tap_real.P_STATE))

    g = gamectl.Game().attach()
    try:
        n, _ = record(g, path, frames, on_stop=on_stop)
    finally:
        safe_detach(g)
    header, recs = snapshot.read(path)
    recs = list(recs)
    print("%s: %d records, %d with a rider, %d WRITTEN, beach %s" % (
        path, len(recs), sum(not r.flags & snapshot.NO_RIDER for r in recs),
        sum(bool(r.flags & snapshot.WRITTEN) for r in recs), header["beach"]))
    rc = report(check(header, recs, tap, n, frames))
    motion_report([path])
    return rc


def safe_detach(g):
    """g.detach() after the game may have died: never let it mask the cause."""
    try:
        g.detach()
    except (gamectl.GameGone, OSError, IndexError) as e:
        print("snap_real: detach after the game went: %s" % e, file=sys.stderr)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("-o", "--out", help="snapshot path (.snap)")
    ap.add_argument("--frames", type=int, default=0, help="records to write")
    ap.add_argument("--seconds", type=float, default=0,
                    help="game seconds to record (60 records per second)")
    ap.add_argument("--keys", help="key script: lines '<frame-offset> <down|up> <key>'")
    ap.add_argument("--csv", help="also write the telemetry CSV (SCHEMA.md) from the same stops")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--motion", nargs="+", metavar="SNAP",
                    help="offline: print the cross-frame residuals of recorded files")
    a = ap.parse_args()
    if a.motion:
        return motion_report(a.motion)
    if a.selftest:
        sys.exit(selftest(a.frames or 600))
    if not a.out:
        ap.error("-o is required")
    frames = a.frames or int(round(a.seconds * 60))
    keys = load_keys(a.keys) if a.keys else None
    g = gamectl.Game().attach()
    try:
        n, last = record(g, a.out, frames, keys, a.csv)
    except (gamectl.GameGone, gamectl.GameStalled, OSError):
        sys.exit(1)
    finally:
        safe_detach(g)
    print("%d records, last frame %s: %s" % (n, last, a.out))


if __name__ == "__main__":
    main()
