#!/usr/bin/env python3
"""Record snapshots of the real ksps.exe: hold it at every frame, dump the rider.

    python3 /mnt/c/Projs/KSPS/tools/compare/snap_real.py -o run.snap --seconds 60 \\
        [--keys keys.txt] [--csv run.csv]
    python3 /mnt/c/Projs/KSPS/tools/compare/snap_real.py --selftest
    python3 /mnt/c/Projs/KSPS/tools/compare/snap_real.py --wave2-check 600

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
import dataroot    # noqa: E402
SNAP_DIR = dataroot.snap_dir()


# The regions, in file order (names are the contract with later readers).
P_NODE2 = 0xE18
NODE_MATRIX = tap_real.NODE_MATRIX          # node + 0xc: the 4x4 matrix
WAVE_GLOBALS = [0x949840, 0x949698, 0x948EC0, 0x938758, 0x938754, 0x948CC8, 0x948CC0,
                0x952A38, 0x952A2C, 0x90E3D4, 0x90E0B8, 0x684310, 0x952A20]
VIEW = 0x953FF0                              # projection, then view matrix

# The wave2 region: what the surface query reads beyond the 13 `wave` words,
# in the order of WAVE_QUERY.md "Missing from the snapshot" (SNAPSHOT.md has
# each entry's evidence). (name, where, size); `where` is an address, or
# ("ptr", a): the object the pointer at `a` points to (zeros when null), or
# ("wavedata",): the WAVEDATA.DAT record of the current wave,
# 0x92c6e8 + 0x248 * u32[0x90e42c + 20 * rw_wave] (zeros when out of range).
WAVEDATA = 0x92C6E8
WAVEDATA_SIZE = 0x248
WAVE_INDEX = 0x90E428                         # 5 dwords per wave: +0 slot i, +4 record b
RW_WAVE = 0x952A2C
MODE_PTRS = 0x684508                          # six pointers, one per break mode
WAVE2 = [
    ("c", 0x948CAC, 4),                       # across-wave water speed
    ("iter_cap", 0x68455C, 4),                # Newton cap, 25 then 37
    ("render_cols", 0x951088, 0xC8),          # render column table [50]
    ("render_cols_n", 0x6840C4, 4),
    ("render_rows", 0x950E38, 0x78),          # render row table [30]
    ("render_rows_n", 0x6840C8, 4),
    ("wave_index", WAVE_INDEX, 0x3C),         # 3 waves x 20 bytes
    ("ripple_enable", 0x684200, 4),           # what *(0x948a88) points at
    ("grid_box", 0x6840B4, 0x10),             # xlo, xhi, zlo, zhi
    ("slot_ptr", 0x6840F4, 4),
    ("slot", ("ptr", 0x6840F4), 0x2808),      # the wave slot it points at
    ("x_knots", 0x949848, 0x40),
    ("row_knots", 0x951B78, 0x40),
    ("row_cubics", 0x94EE00, 0x2000),         # [0x684520]: per-row cubics, z rows
    ("rest_spline", 0x9496A0, 0x100),
    ("index_spline", 0x9385C8, 0x100),
    ("ride_knots", 0x949078, 0x40),           # marker-1 ride line
    ("ride_count", 0x92C654, 4),
    ("ride_coeffs", 0x951178, 0x100),
    ("t_star", 0x90E6A4, 4),
    ("markers", 0x952268, 0x740),             # 58 marker records x 32
    ("ripple", 0x948A58, 0x254),
    ("mode_obj", 0x92C368, 4),                # installed break-mode object
    ("mode_ptrs", MODE_PTRS, 0x18),
] + [("mode_%d" % m, ("ptr", MODE_PTRS + 4 * m), 0x2F0) for m in range(6)] + [
    ("mode_enables", (0x684204, 0x6841E0, 0x684208, 0x6841E4, 0x68420C, 0x6841E8), 0x18),
    ("wavedata", ("wavedata",), WAVEDATA_SIZE),
    ("veto_flag", 0x6E9998, 4),               # 0x6e9998 + 532 * player, player 0
    ("request", ("tap",), 0x50),              # QueryTap's copy of the request (below)
]
WAVE2_SIZE = sum(n for _, _, n in WAVE2)
WAVEDATA_MAX = 64          # a record index above this is not a WAVEDATA record


def wave2_layout():
    """{name: (offset in wave2, size)}."""
    out, o = {}, 0
    for name, _, n in WAVE2:
        out[name] = (o, n)
        o += n
    return out


# The query tap. The request point P (block +0..+8) is built from the body
# position between the body step and a later write to body+0x20 in the same
# board update (WAVE_QUERY.md, "The request"), so no recorded region holds
# it. The tap redirects the main query call (0x4b2b08, `call 0x5c25d0`) to a
# stub in the zero padding after .text that copies the request block
# (0x44 bytes), the warm and on_water arguments and a call count into the
# zero padding after .data1, then jumps on to 0x5c25d0. Layout of the copy
# (the `request` entry of wave2): +0x00 block (P at +0, d1 +0x1c, d2 +0x20,
# R*(0,0,0.2) +0x24, ...), +0x44 warm (low byte), +0x48 on_water (low byte),
# +0x4c calls so far. Written only while the game is held. On detach only the
# call site is put back (one 5-byte write, held); the stub stays, unreached and
# inert, and is accepted by the next QueryTap.
TAP_SITE = 0x4B2B08
TAP_SITE_ORIG = "e8c3fa1000"                 # call 0x5c25d0
TAP_FN = 0x5C25D0
TAP_CAVE = 0x62DC00                          # .text ends at 0x62d322 (virtual size 0x22c322)
TAP_OUT = 0xCDDF00                           # .data1 ends at 0xcdd8e0 (virtual size 0x8e0)
TAP_BLOCK = 0x44
TAP_OUT_SIZE = 0x50


def tap_cave():
    """The stub's bytes. Entered by the call: [esp] return, [esp+4] block,
    [esp+8] warm, [esp+0xc] on_water."""
    out = bytearray(b"\x50\x51\x8b\x44\x24\x0c")        # push eax; push ecx; mov eax,[esp+0xc]
    for i in range(0, TAP_BLOCK, 4):
        out += bytes([0x8B, 0x48, i])                     # mov ecx,[eax+i]
        out += b"\x89\x0d" + struct.pack("<I", TAP_OUT + i)   # mov [TAP_OUT+i],ecx
    for src, dst in ((0x10, TAP_BLOCK), (0x14, TAP_BLOCK + 4)):
        out += bytes([0x8B, 0x4C, 0x24, src])             # mov ecx,[esp+src]
        out += b"\x89\x0d" + struct.pack("<I", TAP_OUT + dst)
    out += b"\xff\x05" + struct.pack("<I", TAP_OUT + TAP_BLOCK + 8)   # inc dword [count]
    out += b"\x59\x58"                                     # pop ecx; pop eax
    end = TAP_CAVE + len(out) + 5
    out += b"\xe9" + struct.pack("<i", TAP_FN - end)        # jmp 0x5c25d0
    return bytes(out)


def tap_call():
    return b"\xe8" + struct.pack("<i", TAP_CAVE - (TAP_SITE + 5))


class QueryTap:
    """The query tap: on while entered; off() puts the call back. Registered as
    a gamectl detach hook, so a signal or atexit restores it while held."""

    def __init__(self, g):
        self.g = g
        self.on = False
        self.leftover = False

    def __enter__(self):
        g = self.g
        if not g.held:
            raise RuntimeError("the query tap is only written while the game is held")
        site = g.read(TAP_SITE, 5)
        cave = tap_cave()
        if site.hex() not in (TAP_SITE_ORIG, tap_call().hex()):
            raise RuntimeError("code at %#x is %s, expected %s" % (TAP_SITE, site.hex(),
                                                                  TAP_SITE_ORIG))
        have = g.read(TAP_CAVE, len(cave))
        if have not in (bytes(len(cave)), cave):
            raise RuntimeError("the padding at %#x is not empty" % TAP_CAVE)
        if site == tap_call():
            self.leftover = True
            print("snap_real: the query tap was left on by an earlier run; restored",
                  file=sys.stderr)
            untap_query(g)
        elif have != cave and g.read(TAP_OUT, TAP_OUT_SIZE) != bytes(TAP_OUT_SIZE):
            # an earlier run's stub leaves its copy behind; empty padding must be empty
            raise RuntimeError("the padding at %#x is not empty" % TAP_OUT)
        g.on_detach.append(self.off)
        self.on = True
        g.write(TAP_OUT, bytes(TAP_OUT_SIZE))
        if have != cave:
            g.write(TAP_CAVE, cave)
        g.write(TAP_SITE, tap_call())
        return self

    def __exit__(self, *exc):
        self.off()

    def off(self):
        if not self.on:
            return
        self.on = False
        if self.off in self.g.on_detach:
            self.g.on_detach.remove(self.off)
        if self.g.mem is None:
            raise RuntimeError("the query tap cannot be removed: detached without the hook")
        if not self.g.held:
            print("snap_real: game not held; the query tap is left in "
                  "(gamectl.py --recover removes it)", file=sys.stderr)
            return
        untap_query(self.g)


def untap_query(g):
    """Put the call back if the tap is in. Returns 1 if it was, else 0. The
    stub and its copy stay: nothing reaches them once the call is back, and
    clearing code a thread might be in is what this avoids."""
    if g.read(TAP_SITE, 5) == tap_call():
        g.write(TAP_SITE, bytes.fromhex(TAP_SITE_ORIG))
        return 1
    return 0


def read_wave2(g):
    """The wave2 region's bytes at this stop."""
    u32 = lambda a: struct.unpack("<I", g.read(a, 4))[0]
    out = []
    for name, where, n in WAVE2:
        if isinstance(where, int):
            out.append(g.read(where, n))
        elif where[0] == "ptr":
            a = u32(where[1])
            out.append(g.read(a, n) if a else bytes(n))
        elif where[0] == "wavedata":
            w = u32(RW_WAVE)
            b = u32(WAVE_INDEX + 4 + 20 * w) if w < 3 else WAVEDATA_MAX + 1
            out.append(g.read(WAVEDATA + WAVEDATA_SIZE * b, n) if b <= WAVEDATA_MAX
                       else bytes(n))
        elif where[0] == "tap":
            out.append(g.read(TAP_OUT, n))
        else:
            out.append(b"".join(g.read(a, 4) for a in where))
    b = b"".join(out)
    assert len(b) == WAVE2_SIZE
    return b


# The timers region: the animation tracks that time the stand-up (state 2),
# the respawn (the 0x54 clip chain), the 4 -> 5 lie and the other clip-gated
# exits (TAKEOFF.md, "The hidden timer"). FUN_004cd070 asks track 0 of the
# rider node *(player+0x08): FUN_00422af0(node, 0) returns *(node+0xdc) when
# bit 4 of its byte +4 is set. The track's time is +0x48, its last step +0x4c,
# duration +0x50, speed +0x54, blend +0x58, elapsed +0x5c, flags +0x60, loop
# count +0x64 (s16); the world update (0x5283d0) advances it after the
# player update. FUN_004cd0e0 asks the same of track 0 of *(player+0xe1c).
# Each pointer is read at the stop; a null pointer gives zeros.
P_BOARD_ANIM = 0xE1C
NODE_TRACK0 = 0xDC
TRACK_SIZE = 0xC0
TIMERS = [("node_ptr", 4), ("track_ptr", 4), ("track", TRACK_SIZE),
          ("board_ptr", 4), ("board_track_ptr", 4), ("board_track", TRACK_SIZE)]
TIMERS_SIZE = sum(n for _, n in TIMERS)


def timers_layout():
    """{name: (offset in timers, size)}."""
    out, o = {}, 0
    for name, n in TIMERS:
        out[name] = (o, n)
        o += n
    return out


def read_timers(g, player):
    """The timers region's bytes at this stop, from the player object's bytes."""
    u32 = lambda a: struct.unpack("<I", g.read(a, 4))[0]
    out = []
    for owner in (tap_real.P_NODE, P_BOARD_ANIM):
        obj = struct.unpack_from("<I", player, owner)[0]
        track = u32(obj + NODE_TRACK0) if obj else 0
        out.append(struct.pack("<2I", obj, track))
        out.append(g.read(track, TRACK_SIZE) if track else bytes(TRACK_SIZE))
    b = b"".join(out)
    assert len(b) == TIMERS_SIZE
    return b


REGIONS = [("player", 0x2000), ("node", 0x40), ("node2", 0x40), ("body", 0x100),
           ("wave", 4 * len(WAVE_GLOBALS)), ("view", 0x80), ("wave2", WAVE2_SIZE),
           ("timers", TIMERS_SIZE)]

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
         "The query tap (QueryTap: the call at 0x4b2b08 redirected through a stub that "
         "copies the request) is on for the whole recording; wave2's request entry is that "
         "copy. The timers region holds the rider node's and the board object's "
         "animation track 0 (the clip timers). Regions: SNAPSHOT.md.")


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
            read_wave2(g),
            read_timers(g, player),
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
        player, node, _, body, wave = s.regions[:5]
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
    tap = None
    try:
        step(g)
        tap = QueryTap(g).__enter__()       # code is patched only while held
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
        try:
            if tap:
                tap.off()
        except Exception as e:
            print("snap_real: query tap: %s" % e, file=sys.stderr)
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
        ("rider records carry every region at its size", whole, len(rider)),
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


def selftest_path(now=None):
    """A new file each run: recordings are read-only once written (attrib +R), so
    the selftest never overwrites an older one."""
    import datetime
    now = now or datetime.datetime.now()
    return os.path.join(SNAP_DIR, "selftest-%s.snap" % now.strftime("%Y%m%d-%H%M%S"))


def selftest(frames=600):
    """Record `frames` frames of the live session and check the file."""
    os.makedirs(SNAP_DIR, exist_ok=True)
    path = selftest_path()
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


MODE_OBJECTS = (0x92BCD8, 0x90D5F0, 0x92C370, 0x951FD0, 0x951BF8, 0x90E0D0)   # WAVE_QUERY.md
MODE_ENABLE = 0x30          # mode object + 0x30: pointer to its enable dword


def wave2_diff(a, b):
    """{entry name: [word offsets within the entry that differ]} between two
    wave2 regions."""
    out = {}
    for name, (o, n) in wave2_layout().items():
        if a[o:o + n] != b[o:o + n]:
            out[name] = [i for i in range(0, n, 4) if a[o + i:o + i + 4] != b[o + i:o + i + 4]]
    return out


def wave2_check(steps=600, seed=1, log=print):
    """Step 3 of the wave2 task, live: wave2 read twice at one held stop (and
    again after a wall-clock pause) must be equal; then over `steps` held
    steps of a random-arrow ride, which entries change from one stop to the
    next, and on how many steps. Also checks that the mode pointers and their
    enable pointers are the static addresses WAVE_QUERY.md names."""
    import random
    import time
    import coverage_real
    rng = random.Random(seed)
    rig = coverage_real.Rig()
    try:
        rig.unpause()
        for i in range(600):
            s = rig.stop()
            rig.unidle(s)
            if s.regions and coverage_real.state_of(s.regions) in (0x4A, 0x1C, 0x3D, 0x32):
                break
            rig.keys(["f"] if (i // 20) % 2 == 0 else [])
            rig.step()
        rig.keys([])
        a = read_wave2(rig.g)
        b = read_wave2(rig.g)
        time.sleep(1.0)
        c = read_wave2(rig.g)
        log("held stop: read twice equal %s, after 1 s equal %s" % (a == b, a == c))
        lay = wave2_layout()
        ptrs = struct.unpack_from("<6I", a, lay["mode_ptrs"][0])
        log("mode pointers %s the WAVE_QUERY.md objects" % (
            "==" if ptrs == MODE_OBJECTS else "!= (%s)" % [hex(x) for x in ptrs]))
        en = [struct.unpack_from("<I", a, lay["mode_%d" % m][0] + MODE_ENABLE)[0]
              for m in range(6)]
        log("mode +0x30 enable pointers: %s" % [hex(x) for x in en])
        changed, steps_seen, first = {}, 0, {}
        prev, prev_w = a, struct.unpack("<13I", rig.stop().regions[4])
        keys, left = [], 0
        for i in range(steps):
            if left <= 0:
                keys = rng.choice([[], ["Left"], ["Right"], ["Up"], ["Down"]])
                left = rng.randint(8, 60)
            left -= 1
            rig.keys(keys)
            rig.step()
            s = rig.stop()
            rig.unidle(s)
            if s.regions is None:
                continue
            cur = s.regions[[n for n, _ in REGIONS].index("wave2")]
            w = struct.unpack("<13I", s.regions[4])
            ctx = "phase %d wave %d stage %d state %x" % (
                w[1], w[8], w[9], coverage_real.state_of(s.regions))
            if (w[8], w[1]) != (prev_w[8], prev_w[1]):
                log("step %d: wave %d phase %d -> wave %d phase %d" % (
                    i, prev_w[8], prev_w[1], w[8], w[1]))
            for name, words in wave2_diff(prev, cur).items():
                changed.setdefault(name, [0, set()])
                changed[name][0] += 1
                changed[name][1].update(words)
                first.setdefault(name, (i, ctx))
            prev, prev_w = cur, w
            steps_seen += 1
        rig.keys([])
        log("%d steps:" % steps_seen)
        for name, (n, words) in changed.items():
            log("  %-14s changed on %5d steps, %4d words, first at step %d (%s)" % (
                name, n, len(words), first[name][0], first[name][1]))
            if len(words) <= 40:
                log("      words at +%s" % " +".join("%#x" % o for o in sorted(words)))
        log("  never changed: %s" % ", ".join(n for n in lay if n not in changed))
    finally:
        rig.close()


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
    ap.add_argument("--wave2-check", type=int, metavar="STEPS",
                    help="live: is wave2 stable at a held stop, and what changes per step")
    ap.add_argument("--motion", nargs="+", metavar="SNAP",
                    help="offline: print the cross-frame residuals of recorded files")
    a = ap.parse_args()
    if a.motion:
        return motion_report(a.motion)
    if a.wave2_check:
        return wave2_check(a.wave2_check)
    if a.selftest:
        sys.exit(selftest(a.frames or 600))
    if not a.out:
        ap.error("-o is required")
    frames = a.frames or int(round(a.seconds * 60))
    keys = load_keys(a.keys) if a.keys else None
    import lease
    lease.guard("snap_real")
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
