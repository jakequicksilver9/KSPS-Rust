#!/usr/bin/env python3
"""Telemetry tap for the real ksps.exe running under Wine.

Reads the live rider state out of the game's memory through /proc/<pid>/mem
(read-only; run as root inside WSL) and writes the CSV defined in
tools/compare/SCHEMA.md, one row per simulation frame.

    python3 /mnt/c/Projs/KSPS/tools/compare/tap_real.py -o real.csv
    python3 /mnt/c/Projs/KSPS/tools/compare/tap_real.py -o real.csv --duration 120 \\
        --check-replay "/mnt/c/Projs/KSPS/Kelly Slater's Pro Surfer/Game/Data/DEMOS"

Every address below is in the fixed-base image whose PE timestamp is
0x3f40da1b (SHA-256 0e454e45...f5c6d, the analysed kspsOLD.exe). The tap checks
that timestamp and four code signatures before it reads anything, and refuses a
different build. Where each address comes from is in REAL_TAP.md.

Python 3 standard library only.
"""

import argparse
import math
import os
import struct
import sys
import time

# --- the build this is valid for -------------------------------------------
IMAGE_BASE = 0x400000
PE_TIMESTAMP = 0x3F40DA1B
CODE_SIGNATURES = {
    0x4EB1A0: "a1d0e56e0081ec90000000538b9c2498",  # replay sample recorder
    0x4EB840: "53568b74240c8bd18b0dd0e56e008b02",  # replay frame-record packer
    0x577840: "f60588c0710001740cc70578c0710089",  # game clock step
    0x5F7A10: "8b0d88cfb700a0b4cfb70081ec840000",  # frame begin (counter ++)
}

# --- globals ----------------------------------------------------------------
G_GAME = 0x6EE5D0          # *G_GAME + 0x140 + 4*i -> player i
G_SESSION = 0x71BFF4       # *G_SESSION + 0xe8 = active player, + 0x268 = beach row
G_CLOCK = 0x71C074         # game time, seconds (float)
G_DT = 0x71C078            # this step's dt (float), 1/60 when fixed
G_FRAME = 0xB7CF88         # engine frame counter, ++ once per frame
REPLAY = 0x6E3078          # the replay object (static)

# --- player offsets ----------------------------------------------------------
P_NODE = 0x08              # rigged node whose matrix translation is the position
NODE_TRANSLATION = 0x3C    # node + 0xc (4x4 matrix) + 0x30 (translation row)
P_STATE = 0x2C             # rider state id (u32)
P_BODY = 0x374             # rigid body: +0x00 mass, +0x6c momentum xyz
BODY_MASS = 0x00
BODY_MOMENTUM = 0x6C
P_AIRBORNE = 0x454         # byte, 1 clear of the water
P_ZONE = 0xDB4             # wave zone under the rider, live play only (REAL_TAP.md)

# --- replay object offsets ---------------------------------------------------
R_MODE = 0x14              # 1 recording, 2 playing, 3 stopped
R_CURSOR = 0x2C
R_FRAMES = 0x4C
R_SUB = 0x34               # engine frames into this record
R_SUBS = 0x44              # engine frames this record spans

# BEACHDATA.DAT row order (SYSTEM.ST2); *G_SESSION + 0x268 indexes this.
BEACH_ROWS = [
    "ANTARCTICA", "BELLS", "CORTESBANK", "GLAND", "JAWS", "JEFFERSONBAY",
    "MAVERICKS", "MUNDAKA", "PIPELINE", "SEBASTIAN", "TEAHUPOO", "TRESTLES",
    "INDOOR", "COSMOS", "CURRENSPOINT", "BELLSNIGHT", "GLAND2", "JAWSBIG",
    "KIRRA", "KIRRA2", "MAVBIG", "MUNDAKA2", "TEANIGHT", "TEAEVE", "OPENSEA",
]
# The shipped demos by frame count, so a playing demo can be named.
DEMOS = {3512: "REPLAY0", 2851: "REPLAY4", 4183: "REPLAY8"}

HEADER = "t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons"

# --- optional trailing columns (SCHEMA.md "Optional trailing columns") -------
NODE_MATRIX = 0x0C         # node + 0xc: row-major 4x4, rows 0..2 the local axes
# The board's nose is the node's local -X (row 0 negated): REAL_TAP.md "yaw".
NOSE_SIGN = -1.0

# The wave module (REAL_TAP.md, "The wave's clock"). All plain globals.
# (name, address, kind, what) -- kind 'f' float, 'u' u32.
WAVE_FIELDS = [
    ("rw_clock", 0x949840, "f", "wave clock: 0 at each wave start (FUN_005bafc0 via FUN_005bdd10), += dt per wave tick (FUN_005bb5d0)"),
    ("rw_life", 0x952A38, "f", "this wave's length, end of its life on rw_clock (start 0x952a34 is set to 0)"),
    ("rw_wave", 0x952A2C, "u", "index of the current wave in the beach's wave table (0x90e420 + 20*i)"),
    ("rw_wphase", 0x949698, "u", "wave life phase: 0 building, 1 standing, 2 closing (FUN_005bdf00 / FUN_005bdfb0)"),
    ("rw_wphase_k", 0x948EC0, "f", "progress through rw_wphase, (clock-start[ph])/dur[ph] (FUN_005bece0)"),
    ("rw_stage", 0x90E3D4, "u", "break stage machine stage 0..5 (FUN_005bece0 / FUN_005beec0)"),
    ("rw_stage_k", 0x90E0B8, "f", "progress through rw_stage"),
    ("rw_mode", 0x684310, "u", "index of the installed break mode (0x684508 table)"),
    ("rw_phase", 0x938758, "f", "wave phase accumulator, += dt*0x948cc8 (FUN_005beac0); the rebuild's wave_phase; what .RPL's wave track holds"),
    ("rw_phase_z", 0x938754, "f", "second accumulator, += dt*0x948cac (FUN_005beac0)"),
    ("rw_vel", 0x948CC0, "f", "wave velocity (FUN_005beac0: from the life phase and 0x951bc0; negated when 0x952a20 is set)"),
    ("rw_rate", 0x948CC8, "f", "rw_vel / 0x92bcbc: the rate rw_phase advances at, per second of dt"),
]
WAVE_NAMES = [n for n, _, _, _ in WAVE_FIELDS]

# --- input: reproduces the engine's on-demand read (REAL_TAP.md, "Input") ----
G_INPUT = 0x8CC84C         # input manager; + 0x2c + 4*k = device object for key k
P_DEVICE_KEY = 0x19F0      # the player's device key (1 = first keyboard/pad)
G_INPUT_OFF = 0x6E2200     # byte: nonzero -> every control reads 0
G_KB_FLAGS_A = 0x6A8AD4    # object whose +0x3c flags pick which device owns
G_KB_FLAGS_B = 0x6A8AD0    #   the hard-wired keys (arrows, Enter, Esc)
G_LAST_OWNER = 0x6E21FC
G_KB_IGNORE = 0x6E21F0     # byte: nonzero -> keyboard ignored, joystick only
G_KB_HARDWIRED = 0x6E21E8  # byte: nonzero -> arrows/Enter/Esc also count
DEV_PAD_INDEX = 0x0C
DEV_KEYTABLE = 0x10        # -> 32 dwords: 14 DIK codes (registry k0_N/k1_N),
                           #    then joystick sources at +0x48..+0x7c
DEV_STATE = 0x134          # DIJOYSTATE2 (0x110 bytes) + 256-byte DIK keyboard
DEV_LOST = 0x574
KB = 0x110                 # keyboard array inside the state
# Keys the non-owner device may not use (FUN_004a1430): Esc, Enter, arrows.
RESERVED_DIK = {0x01, 0x1C, 0xC8, 0xCB, 0xCD, 0xD0}
# The rider's logical inputs (registered at 0x4c8b80) -> device control.
# stick_x = 0xcb (control 2), stick_y = 0xcc (control 3). The buttons column
# carries one bit per distinct button control the rider reads:
BUTTON_CONTROLS = [
    # (bit, control, logical ids, keyboard slot/name; see REAL_TAP.md)
    (0, 0x0E, (0xCE, 0xCF), "F"),          # slot 5; the prompt "PRESS @T TO STAND" shows F
    (1, 0x0A, (0xCD,), "J"),               # slot 4 (+Enter on the owner device)
    (2, 0x0B, (0xC8, 0xC9, 0xCA, 0xD0), "G"),  # slot 6 (+Esc on the owner device)
    (3, 0x0D, (0xD1,), "C"),               # slot 7
    (4, 0x10, (0xD3,), "N"),               # slot 12
    (5, 0x11, (0xD4,), "M"),               # slot 13
    (6, 0x12, (0xD6,), "KP7"),             # slot 8
    (7, 0x13, (0xD5,), "KP9"),             # slot 9
]
BUTTONS_HEADER = ("# buttons: bit0=triangle bit1=J bit2=G bit3=C bit4=N bit5=M bit6=KP7 "
                  "bit7=KP9 -- the engine's button controls 0x0e,0x0a,0x0b,0x0d,0x10,0x11,"
                  "0x12,0x13 (logical ids 0xce/0xcf, 0xcd, 0xc8-0xca/0xd0, 0xd1, 0xd3, 0xd4, "
                  "0xd6, 0xd5) named by their default PC key; bit0 is the key the game "
                  "prompts as @T ('PRESS @T TO STAND' is drawn with F)")


class InputModel:
    """The keyboard path of the engine's control read, FUN_004a1530, evaluated
    on the device's own DirectInput state. Read-only; pure function of memory.

    Only the keyboard path is reproduced. If the device's joystick sources
    (key table +0x48..+0x7c) are configured, `supported` is False and the tap
    leaves the input columns empty rather than guess.
    """

    def __init__(self, p, key):
        self.p = p
        mgr = p.u32(G_INPUT)
        self.dev = p.u32(mgr + 0x2C + 4 * key) if 1 <= key <= 11 else 0
        self.table = []
        self.supported = False
        if self.dev:
            tb = p.u32(self.dev + DEV_KEYTABLE)
            self.table = list(struct.unpack("<32I", p.read(tb, 128)))
            self.supported = not any(self.table[0x48 // 4:])

    def read(self):
        """(stick_x, stick_y, buttons) or None."""
        if not self.supported:
            return None
        p = self.p
        if p.u8(G_INPUT_OFF) or p.u32(self.dev + DEV_LOST):
            return 0.0, 0.0, 0
        state = p.read(self.dev + DEV_STATE, 0x210)
        kb = state[KB:KB + 256]
        o = p.u32(G_KB_FLAGS_A) or p.u32(G_KB_FLAGS_B)
        owner = 0
        if o:
            f = p.u32(o + 0x3C)
            owner = 0 if (f & 2 and f & 1) else (~f & 1)
        sess = p.u32(G_SESSION)
        if sess and p.u32(sess + 0x9C) == 2 and p.u32(G_LAST_OWNER) != owner and (
                kb[0x1C] or kb[0x01] or kb[0x9C]):
            return 0.0, 0.0, 0
        ignore = p.u8(G_KB_IGNORE)
        hard = p.u8(G_KB_HARDWIRED)
        mine = p.u32(self.dev + DEV_PAD_INDEX) == owner
        t = self.table

        def key(slot, screened=True):
            # A bound key. For the axes and controls 0x0a/0x0b, the non-owner
            # device skips Esc/Enter/arrows while hard-wired keys are on.
            if t[slot] == 0xFFFFFFFF:
                return False
            dik = t[slot] & 0xFF
            if screened and hard and not mine and dik in RESERVED_DIK:
                return False
            return bool(kb[dik])

        def axis(neg_dik, pos_dik, neg_slot, pos_slot):
            if ignore:
                return 0.0
            if hard and mine:
                if kb[neg_dik]:
                    return -1.0
                if kb[pos_dik]:
                    return 1.0
            if key(neg_slot):
                return -1.0
            if key(pos_slot):
                return 1.0
            return 0.0

        def button(slot, extra=None):
            if ignore:
                return False
            if extra is None:          # controls 0x0d..0x13: the bound key only
                return key(slot, screened=False)
            if hard and mine and any(kb[d] for d in extra):
                return True
            return key(slot)

        # control 2 / 3 = the larger of the keyboard axis and the joystick
        # axis (controls 4 / 5), which is 0 with no joystick source.
        sx = axis(0xCB, 0xCD, 2, 3)    # left / right arrows, slots 2 / 3
        sy = axis(0xC8, 0xD0, 0, 1)    # up / down arrows, slots 0 / 1
        pressed = {
            0x0E: button(5), 0x0A: button(4, (0x1C, 0x9C)), 0x0B: button(6, (0x01,)),
            0x0D: button(7), 0x10: button(12), 0x11: button(13),
            0x12: button(8), 0x13: button(9),
        }
        bits = 0
        for bit, ctl, _, _ in BUTTON_CONTROLS:
            if pressed[ctl]:
                bits |= 1 << bit
        return sx, sy, bits


class Proc:
    def __init__(self, pid):
        self.pid = pid
        self.f = open("/proc/%d/mem" % pid, "rb", 0)

    def read(self, addr, n):
        self.f.seek(addr)
        b = self.f.read(n)
        if len(b) != n:
            raise OSError("short read at %#x" % addr)
        return b

    def u32(self, a):
        return struct.unpack("<I", self.read(a, 4))[0]

    def f32(self, a):
        return struct.unpack("<f", self.read(a, 4))[0]

    def vec3(self, a):
        return struct.unpack("<3f", self.read(a, 12))

    def u8(self, a):
        return self.read(a, 1)[0]


def find_pid():
    found = []
    for d in os.listdir("/proc"):
        if not d.isdigit():
            continue
        try:
            with open("/proc/%s/comm" % d) as f:
                if f.read().strip().lower() == "ksps.exe":
                    found.append(int(d))
        except OSError:
            pass
    return found


def check_build(p):
    pe = p.u32(IMAGE_BASE + 0x3C)
    ts = p.u32(IMAGE_BASE + pe + 8)
    if ts != PE_TIMESTAMP:
        return "PE timestamp %#x, expected %#x" % (ts, PE_TIMESTAMP)
    for addr, want in CODE_SIGNATURES.items():
        got = p.read(addr, len(want) // 2).hex()
        if got != want:
            return "code at %#x is %s, expected %s" % (addr, got, want)
    return None


def player_ptr(p, index):
    game = p.u32(G_GAME)
    if not game:
        return 0
    if index is None:
        sess = p.u32(G_SESSION)
        index = p.u32(sess + 0xE8) if sess else 0
        if index > 3:
            index = 0
    return p.u32(game + 0x140 + 4 * index)


def beach_name(p):
    sess = p.u32(G_SESSION)
    if not sess:
        return None
    row = p.u32(sess + 0x268)
    if row < len(BEACH_ROWS):
        return BEACH_ROWS[row]
    return "row%d" % row


def fmt(v):
    return "%.5f" % v


def load_replay(path):
    """The .RPL layout from crates/ksps-formats/src/replay.rs."""
    b = open(path, "rb").read()
    frames, samples = struct.unpack_from("<2I", b, 0x74)
    track = [struct.unpack_from("<f", b, 0x84 + 12 * i)[0] for i in range(frames)]
    o = 0x84 + 12 * frames
    words = [struct.unpack_from("<3I", b, o + 12 * i) for i in range(frames)]
    o += 12 * frames
    smp = [struct.unpack_from("<20f", b, o + 80 * i) for i in range(samples)]
    return words, smp, track


class ReplayCheck:
    """Compares rows taken while a demo plays against the .RPL on disk."""

    def __init__(self, folder):
        self.reps = {}
        for frames, name in DEMOS.items():
            path = os.path.join(folder, name + ".RPL")
            if os.path.exists(path):
                self.reps[frames] = (name,) + load_replay(path)
        self.stats = {}
        self.phase = {}
        self.yaw = {}

    def add(self, frames, cursor, sub, pos, state, air, mom, phase=None, yaw=None):
        if frames not in self.reps or cursor >= frames - 1:
            return
        name, words, smp, track = self.reps[frames]
        if phase is not None:
            # Playback lerps the wave track into 0x938758 (0x4ee03c): the value
            # must lie between this frame's and the next frame's entries.
            ph = self.phase.setdefault(name, [0, 0, 0.0])
            lo, hi = sorted((track[cursor], track[cursor + 1]))
            err = max(0.0, lo - phase, phase - hi)
            ph[0] += 1
            ph[1] += err <= 1e-3
            ph[2] = max(ph[2], err)
        if yaw is not None:
            # The recorded quaternion (floats 6..9, w x y z) rotates local -X to
            # the nose this column claims, if the reading is right.
            i, f = cursor >> 2, ((cursor & 3) + sub) / 4.0
            qa, qb = smp[i][6:10], smp[min(i + 1, len(smp) - 1)][6:10]
            if sum(u * v for u, v in zip(qa, qb)) < 0:
                qb = [-v for v in qb]
            q = [u + (v - u) * f for u, v in zip(qa, qb)]     # nlerp, ~ playback's slerp
            nq = math.sqrt(sum(v * v for v in q)) or 1.0
            w, x, y, z = (v / nq for v in q)
            # Local X's image under (w, x, y, z), in the two possible matrix
            # conventions (row vectors / column vectors); the report says which.
            yy = self.yaw.setdefault(name, [0, 0, 0.0, 0, 0.0])
            yy[0] += 1
            for k, sgn in ((1, 1), (3, -1)):
                r0 = (1 - 2 * (y * y + z * z), 2 * (x * y + sgn * w * z),
                      2 * (x * z - sgn * w * y))
                qy = math.atan2(-r0[2], -r0[0])
                d = abs((qy - yaw + math.pi) % (2 * math.pi) - math.pi)
                yy[k] += d < math.radians(10)
                yy[k + 1] = max(yy[k + 1], d)
        s = self.stats.setdefault(name, [0, 0, 0, 0.0, 0.0])
        s[0] += 1
        w0, w1 = words[cursor][0], words[cursor][1]
        s[1] += (w0 & 0x7F) == state
        s[2] += ((w1 >> 26) & 1) == air
        # Playback's own interpolation (FUN_004ed3e0): ((cursor & 3) + sub) * 0.25.
        i, f = cursor >> 2, ((cursor & 3) + sub) / 4.0
        a, b = smp[i], smp[min(i + 1, len(smp) - 1)]
        exp = [a[j] + (b[j] - a[j]) * f for j in range(3)]
        d = max(abs(exp[j] - pos[j]) for j in range(3))
        s[3] = max(s[3], d)
        if d > 1e-3:
            # Which recorded frame the read does match, if any nearby.
            best = None
            for k in range(-8, 9):
                c = cursor + k
                if 0 <= c < frames - 1:
                    i2, f2 = c >> 2, ((c & 3) + sub) / 4.0
                    a2, b2 = smp[i2], smp[min(i2 + 1, len(smp) - 1)]
                    e2 = max(abs(a2[j] + (b2[j] - a2[j]) * f2 - pos[j]) for j in range(3))
                    if e2 < 1e-3:
                        best = k
                        break
            s.append((cursor, round(d, 3), best))
        if mom is not None:
            em = [a[17 + j] + (b[17 + j] - a[17 + j]) * f for j in range(3)]
            s[4] = max(s[4], max(abs(em[j] - mom[j]) for j in range(3)))

    def report(self):
        if not self.stats:
            return "replay check: no demo frames observed"
        out = []
        for name, s in sorted(self.stats.items()):
            n, st, air, dpos, dmom = s[:5]
            off = s[5:]
            out.append(
                "replay check %s: %d frames, state %d/%d, airborne %d/%d, "
                "position off the recording by >0.001 on %d frames (max %.4f), "
                "max |momentum-recorded| %.4f"
                % (name, n, st, n, air, n, len(off), dpos, dmom))
            if off:
                out.append("  first off-frames (cursor, error): %s" % off[:8])
            if name in self.phase:
                n2, ok, mx = self.phase[name]
                out.append("  rw_phase within the wave track's frame interval (+-0.001): "
                           "%d/%d, max excess %.5f" % (ok, n2, mx))
            if name in self.yaw:
                n2, ok, mx, ok2, mx2 = self.yaw[name]
                out.append("  yaw within 10 deg of the recorded quaternion's -X (nlerp of "
                           "the two samples): q*(w,x,y,z) row form %d/%d (max %.1f deg), column form "
                           "%d/%d (max %.1f deg)" % (ok, n2, math.degrees(mx), ok2, n2,
                                                     math.degrees(mx2)))
        return "\n".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("-o", "--out", help="CSV path (default stdout)")
    ap.add_argument("--duration", type=float, default=0,
                    help="stop after this many wall-clock seconds (0 = until Ctrl-C)")
    ap.add_argument("--frames", type=int, default=0,
                    help="stop after this many rows (0 = no limit)")
    ap.add_argument("--player", type=int, default=None,
                    help="player slot 0..3 (default: the session's active player)")
    ap.add_argument("--pid", type=int, default=None)
    ap.add_argument("--no-zone", action="store_true", help="leave `zone` empty")
    ap.add_argument("--zone-raw", action="store_true",
                    help="no effect; kept for old command lines (zone is on by default)")
    ap.add_argument("--no-input", action="store_true",
                    help="leave stick_x, stick_y, buttons empty")
    ap.add_argument("--no-extra", action="store_true",
                    help="write only the schema's fourteen columns (no yaw, dt, rw_*)")
    ap.add_argument("--check-replay", metavar="DEMOS_DIR",
                    help="while a shipped demo plays, compare every row with "
                         "the .RPL and print a summary to stderr at exit")
    args = ap.parse_args()
    import lease
    lease.guard("tap_real")

    pids = [args.pid] if args.pid else find_pid()
    if not pids:
        sys.exit("ksps.exe is not running")
    if len(pids) > 1:
        sys.exit("several ksps.exe processes: %s; pass --pid" % pids)
    p = Proc(pids[0])
    bad = check_build(p)
    if bad:
        sys.exit("not the analysed build (%s); addresses would not transfer" % bad)

    check = ReplayCheck(args.check_replay) if args.check_replay else None
    out = open(args.out, "w", buffering=1) if args.out else sys.stdout

    # Wait for a rider so the first comment line can name the beach.
    while True:
        try:
            if player_ptr(p, args.player) and p.f32(G_DT) > 0:
                break
        except OSError:
            pass
        time.sleep(0.1)
    dt = p.f32(G_DT)
    if abs(dt - 1.0 / 60) < 1e-4:
        rate = "60 Hz (game step dt %.6f s)" % dt
    else:
        # During a demo the step is the recording's own, which drops frames.
        rate = "variable (first game step dt %.6f s)" % dt
    out.write("# source: real, beach: %s, rate: %s\n" % (beach_name(p), rate))
    out.write("# pid %d, build PE timestamp %#x. t is the game clock (0x%x), not wall "
              "time: under Wine the game runs slower than real time, and during a demo "
              "the clock is the recording's own.\n" % (p.pid, PE_TIMESTAMP, G_CLOCK))
    out.write("# frame is the engine frame counter (0x%x), one per rendered frame; "
              "gaps mean the tap missed frames.\n" % G_FRAME)
    out.write("# position: player node translation; velocity: rigid-body momentum / mass.\n")
    pl0 = player_ptr(p, args.player)
    key = p.u32(pl0 + P_DEVICE_KEY)
    inputs = None if args.no_input else InputModel(p, key)
    if inputs is not None and inputs.supported:
        out.write("# stick_x, stick_y: the engine's controls 2 and 3 (logical ids 0xcb, 0xcc), "
                  "recomputed each row from the player's DirectInput device state (device "
                  "key %d). Keyboard only, so -1/0/1; stick_y is -1 for up (paddle). Empty "
                  "during demo playback, which does not read input.\n" % key)
        out.write(BUTTONS_HEADER + "\n")
    else:
        why = ("--no-input" if inputs is None else
               "the device has joystick sources configured, which the tap does not reproduce")
        out.write("# stick_x, stick_y, buttons: not captured (%s)\n" % why)
        inputs = None
    out.write("# zone: %s\n" % (
        "not captured" if args.no_zone else
        "player+0xdb4, the surface query's zone id: the authored per-vertex zone of the "
        ".WAVE while on the board; 0xf/0x10 seen only while wiped out (state 0x54). "
        "Empty during demo playback, which does not run the query"))
    extra = not args.no_extra
    if extra:
        out.write("# yaw: atan2(nose_z, nose_x) with nose = -(row 0) of the position node's "
                  "matrix (*(player+8)+0xc), i.e. the board's local -X; see REAL_TAP.md\n")
        out.write("# dt: the game step global 0x%x as read with the row (the step that "
                  "produced it)\n" % G_DT)
        for name, addr, kind, what in WAVE_FIELDS:
            out.write("# %s: 0x%x %s, %s\n" % (name, addr, "float" if kind == "f" else "u32", what))
    out.write(HEADER + ("" if not extra else ",yaw,dt," +
                        ",".join(n for n, _, _, _ in WAVE_FIELDS)) + "\n")

    def snapshot():
        pl = player_ptr(p, args.player)
        if not pl:
            return None
        body = p.u32(pl + P_BODY)
        mat = struct.unpack("<16f", p.read(p.u32(pl + P_NODE) + NODE_MATRIX, 64))
        wave = None
        if extra:
            wave = tuple(p.f32(a) if k == "f" else p.u32(a) for _, a, k, _ in WAVE_FIELDS)
        return (
            p.u32(G_FRAME), p.f32(G_CLOCK),
            mat[12:15],
            p.vec3(body + BODY_MOMENTUM) if body else None,
            p.f32(body + BODY_MASS) if body else 0.0,
            p.u32(pl + P_STATE), p.u8(pl + P_AIRBORNE),
            p.u32(pl + P_ZONE) if not args.no_zone else None,
            p.u32(REPLAY + R_MODE), p.u32(REPLAY + R_CURSOR), p.u32(REPLAY + R_FRAMES),
            p.u32(REPLAY + R_SUB), p.u32(REPLAY + R_SUBS),
            inputs.read() if inputs is not None else None,
            (mat[0], mat[2]), p.f32(G_DT), wave,
        )

    t = 0.0
    last_clock = None
    last_frame = None
    last_beach = None
    last_demo = None
    rows = 0
    unsettled = 0
    wall0 = time.time()
    try:
        while True:
            if args.duration and time.time() - wall0 > args.duration:
                break
            if args.frames and rows >= args.frames:
                break
            try:
                frame = p.u32(G_FRAME)
                clock = p.f32(G_CLOCK)
            except OSError:
                if not find_pid():
                    out.write("# event: game exited\n")
                    break
                time.sleep(0.05)
                continue
            # The frame counter ticks at the start of a render, which sits
            # between two simulation updates; reading straight after it lands
            # in the window where nothing is writing the rider. A row is taken
            # only if the game clock has moved since the last one, so a paused
            # game gives no rows.
            if frame == last_frame or clock == last_clock:
                time.sleep(0.0005)
                continue
            # Two identical reads 0.5 ms apart, or try again: the node matrix
            # is rewritten during an update and can be caught mid-way.
            try:
                snap = snapshot()
                for _ in range(20):
                    time.sleep(0.0005)
                    again = snapshot()
                    if again == snap:
                        break
                    snap = again
                else:
                    unsettled += 1
                    last_frame = frame
                    continue
            except OSError:
                time.sleep(0.01)
                continue
            if snap is None:
                last_clock, last_frame = clock, frame
                time.sleep(0.01)
                continue
            (frame, clock, pos, mom, mass, state, air, zone, mode, cursor, nfr, sub, subs,
             inp, axis0, dt, wave) = snap

            if last_clock is None:
                t = 0.0
            elif clock >= last_clock:
                t += clock - last_clock
            else:
                # The clock was reset (a new ride or demo); carry on by one step.
                t += p.f32(G_DT)
            last_clock, last_frame = clock, frame

            beach = beach_name(p)
            if beach != last_beach:
                if last_beach is not None:
                    out.write("# beach: %s\n" % beach)
                last_beach = beach
            demo = DEMOS.get(nfr, "replay of %d frames" % nfr) if mode == 2 else None
            if demo != last_demo or last_demo is None and rows == 0:
                out.write("# event: %s\n" % ("demo playback %s" % demo if demo
                                             else "not a demo (replay mode %d)" % mode))
                last_demo = demo

            if mom is not None and mass > 0:
                vel = [fmt(c / mass) for c in mom]
            else:
                vel = ["", "", ""]
            out.write(",".join([
                fmt(t), str(frame), fmt(pos[0]), fmt(pos[1]), fmt(pos[2]),
                vel[0], vel[1], vel[2], "%x" % state,
                "%x" % zone if zone is not None and mode != 2 else "",
                "1" if air else "0",
            ] + (["%g" % inp[0], "%g" % inp[1], "%x" % inp[2]]
                 if inp is not None and mode != 2 else ["", "", ""])
                + ([] if not extra else
                   ["%.6f" % math.atan2(NOSE_SIGN * axis0[1], NOSE_SIGN * axis0[0]),
                    "%.9g" % dt]
                   + [("%.9g" % v) if k == "f" else str(v)
                      for v, (_, _, k, _) in zip(wave, WAVE_FIELDS)])) + "\n")
            rows += 1
            if check and mode == 2:
                check.add(nfr, cursor, sub / float(subs) if subs else 0.0,
                          pos, state, 1 if air else 0, mom,
                          phase=wave[WAVE_NAMES.index("rw_phase")] if wave else None,
                          yaw=(math.atan2(NOSE_SIGN * axis0[1], NOSE_SIGN * axis0[0])
                               if extra else None))
    except KeyboardInterrupt:
        pass
    finally:
        if out is not sys.stdout:
            out.close()
        if check:
            sys.stderr.write(check.report() + "\n")
        sys.stderr.write("%d rows, %d frames skipped as unsettled\n" % (rows, unsettled))


if __name__ == "__main__":
    main()
