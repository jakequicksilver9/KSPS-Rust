"""The LIMITS.md account as executable Python, shared by the check_*.py scripts.

What it is: one game frame N -> N+1 for the states of LIMITS.md:
- the bogged state 0x53, the zone-exit recovery 0x24 and the duck dive 0x47
  (mode-2 handlers);
- the crash (crash test and the prologue's upside-down test), the launch,
  the wipe-out flight with its landing, the wiped ride;
- the respawn.

It follows RIDER_STEP.md for the board update's general path. It is a
checker, not the port: the port is crates/ksps-formats/src/engine/ride.rs.

Inputs, all from a snapshot (captures/compare/snap/*.snap, SNAPSHOT.md):
- record N's state (or the state carried from the previous prediction);
- record N+1's stick, h and wave globals (markers, grid box, WAVEDATA);
- record N+1's oracle-fed query outputs: solved point (0xcfc), normal
  (0xd60), water velocity (0xd54), zone (0xdb4), surface point (0xdf4),
  s2 (0xd08), tube_refused (0x470), break_active/break_mode (0x474/0x478);
- during the flight: the flight query's record (query_x 0x6a4, query_t
  0x6a8, the y/z sections 0x6c0/0x7c0), which gives the solved point;
- record N's normal (0xd60) and node2 rows, for the prologue's
  upside-down test;
- the animation controller (the timers region, TAKEOFF.md) for the clip-timed
  exits when the file has it; otherwise those exits are fed from the
  recorded state and reported as such;
- shipped data: the crash table in kspsOLD.exe, the beach row in
  BEACHDATA.DAT (SYSTEM.ST2).

What is not modelled (see LIMITS.md section 7): the flight's orientation
settle (FUN_004d5bc0), the zone-7 keel, the bounce (its normal is a stack
local, not recorded), the tube's mode-7 board, the momentum after the
respawn (mode 4, TAKEOFF.md), the 0x47 break-segment ratio (0x90cd2c, not in
the snapshot).

Load a file with load(path[, cache_dir]); step(rec, k, s) predicts k+1.
"""
import math
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))                  # tools/compare
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))  # tools
import snapshot  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, os.path.dirname(HERE))
import dataroot  # noqa: E402
GAME = dataroot.game()
SNAPS = dataroot.snap_dir()

PLAYER_SIZE = 0x1a54
SKIP_FLAGS = snapshot.NO_RIDER | snapshot.PAUSED | snapshot.WRITTEN
DEG = math.pi * np.float32(0.0055555557)
UP = np.array([0.0, 1.0, 0.0])
Z = np.array([0.0, 0.0, 1.0])
f32 = np.float32


# ---------------------------------------------------------------------------
# Loading

def _wave2_subset(w2):
    """grid box request (0x50), grid box (0x10), markers (0x740), WAVEDATA
    record (0x248), rw word: the slices of wave2 the model reads."""
    return (w2[0x6b28:0x6b28 + 0x50] + w2[0x190:0x1a0] + w2[0x4d74:0x4d74 + 0x740]
            + w2[0x68dc:0x68dc + 0x248] + w2[0:4])


W2_SIZE = 0x50 + 0x10 + 0x740 + 0x248 + 4


class Rec:
    """A snapshot as arrays, one row per record."""

    def __init__(self, d, beach):
        self.H = d["hdr"]; self.P = d["P"]; self.B = d["B"]; self.N2 = d["N2"]
        self.W2 = d["W2"]; self.T = d["T"] if d.get("has_timers", False) else None
        self.beach = beach
        self.st = self.u(0x2c); self.md = self.u(0x34)

    def u(self, o): return self.P[:, o:o + 4].copy().view(np.uint32)[:, 0]
    def i(self, o): return self.P[:, o:o + 4].copy().view(np.int32)[:, 0]
    def b(self, o): return self.P[:, o]
    def h16(self, o): return self.P[:, o:o + 2].copy().view(np.int16)[:, 0]

    def f(self, o, n=1):
        a = self.P[:, o:o + 4 * n].copy().view(np.float32)
        return a[:, 0] if n == 1 else a

    def bf(self, o, n=1):
        a = self.B[:, o:o + 4 * n].copy().view(np.float32)
        return a[:, 0] if n == 1 else a

    def marker(self, i, k):
        o = 0x60 + 8 + 32 * i
        return np.frombuffer(self.W2[k, o:o + 12].tobytes(), np.float32).astype(np.float64)

    def wd(self, off, k):
        o = 0x7a0 + off
        return float(np.frombuffer(self.W2[k, o:o + 4].tobytes(), np.float32)[0])

    def box(self, k):
        return np.frombuffer(self.W2[k, 0x50:0x60].tobytes(), np.float32).astype(np.float64)

    def frame_ok(self, k):
        """k -> k+1 is a scorable pair: consecutive frames, both records live."""
        fl = self.H[:, 3].astype(int)
        return (k + 1 < len(self.H) and not (fl[k] & SKIP_FLAGS) and not (fl[k + 1] & SKIP_FLAGS)
                and self.H[k + 1, 0] == self.H[k, 0] + 1)

    def track(self, k):
        """Channel 0 of the rider node's animation controller at record k
        (timers region: node_ptr, track_ptr, then the track)."""
        if self.T is None:
            return None
        t = self.T[k]
        if not np.frombuffer(t[4:8].tobytes(), np.uint32)[0]:
            return None
        g = lambda o, ty=np.float32: np.frombuffer(t[8 + o:8 + o + 4].tobytes(), ty)[0]
        return dict(time=f32(g(0x48)), end=f32(g(0x50)), blend=f32(g(0x58)), elapsed=f32(g(0x5c)),
                    flags=int(g(0x60, np.uint32)),
                    loops=int(np.frombuffer(t[8 + 0x64:8 + 0x66].tobytes(), np.int16)[0]))


def clip_finished(tr):
    """FUN_004cd070 on one track (0x4cd070..0x4cd0d7)."""
    if tr is None:
        return True
    fl = tr["flags"]
    if fl & 4 and (tr["loops"] == -1 or tr["loops"] > 0):
        return False
    if fl & 2:
        return tr["time"] <= 0
    if tr["time"] < tr["end"]:
        return False
    if fl & 0x800 and tr["elapsed"] < tr["blend"]:
        return False
    return True


def load(path, cache_dir=None):
    """Read a .snap (or its cached .npz) into a Rec."""
    stem = os.path.splitext(os.path.basename(path))[0]
    cache = os.path.join(cache_dir, stem + ".npz") if cache_dir else None
    if cache and os.path.exists(cache):
        d = dict(np.load(cache, allow_pickle=False))
        return Rec(d, str(d["beach"]))
    header, recs = snapshot.read(path)
    names = [r["name"] for r in header["regions"]]
    has_t = "timers" in names
    H, P, B, N2, W2, T = [], [], [], [], [], []
    for r in recs:
        H.append((r.frame, r.clock, r.dt, r.flags, r.stick_x, r.stick_y, r.buttons))
        g = r.regions
        if not g:
            P.append(bytes(PLAYER_SIZE)); B.append(bytes(0x100)); N2.append(bytes(0x40))
            W2.append(bytes(W2_SIZE)); T.append(bytes(400)); continue
        P.append(g["player"][:PLAYER_SIZE]); B.append(g["body"]); N2.append(g["node2"])
        w2 = g.get("wave2", b"")
        W2.append(_wave2_subset(w2) if w2 else bytes(W2_SIZE))
        T.append(g.get("timers", bytes(400)))
    arr = lambda L, n: np.frombuffer(b"".join(L), np.uint8).reshape(len(L), n)
    d = dict(hdr=np.array(H, dtype=np.float64), P=arr(P, PLAYER_SIZE), B=arr(B, 0x100),
             N2=arr(N2, 0x40), W2=arr(W2, W2_SIZE), T=arr(T, 400), has_timers=np.array(has_t),
             beach=np.array(header.get("beach", "")))
    if cache:
        os.makedirs(cache_dir, exist_ok=True)
        np.savez(cache, **d)
    return Rec(d, header.get("beach", ""))


# ---------------------------------------------------------------------------
# Shipped data

_EXE = None


def exe_bytes(va, n):
    """Bytes of kspsOLD.exe at virtual address va (file-backed sections)."""
    global _EXE
    if _EXE is None:
        _EXE = open(os.path.join(GAME, "kspsOLD.exe"), "rb").read()
    d = _EXE
    pe = struct.unpack_from("<I", d, 0x3c)[0]
    nsec = struct.unpack_from("<H", d, pe + 6)[0]
    opt = struct.unpack_from("<H", d, pe + 20)[0]
    base = struct.unpack_from("<I", d, pe + 24 + 28)[0]
    off = pe + 24 + opt
    for _ in range(nsec):
        vsz, va0, rsz, raw = struct.unpack_from("<IIII", d, off + 8)
        if base + va0 <= va < base + va0 + rsz:
            o = va - base - va0
            return d[raw + o:raw + o + n]
        off += 40
    raise ValueError("%#x is not file-backed" % va)


def crash_row(code):
    """The crash table row 0x66fa38 + code * 0x4c (LIMITS.md section 3.1)."""
    b = exe_bytes(0x66fa38 + code * 0x4c, 0x4c)
    u = struct.unpack("<19I", b); f = struct.unpack("<19f", b)
    s32 = lambda x: x - (1 << 32) if x >= 1 << 31 else x
    return dict(clips=[s32(x) for x in u[:9]], flags1=u[9], impulse=np.array(f[10:13]), k1=f[13],
                flags2=u[14], launch=np.array(f[15:18]), k2=f[18])


_BEACH = {}


def beach_constants(name):
    """Columns 7 and 10..15 of the beach's BEACHDATA.DAT row (SYSTEM.ST2)."""
    if name in _BEACH:
        return _BEACH[name]
    import st2
    with st2.Stash(os.path.join(GAME, "Data", "SYSTEM.ST2")) as st:
        text = st.read(st.find("BEACHDATA.DAT")).decode("ascii")
    for line in text.splitlines():
        c = [x.strip() for x in line.split(",")]
        if c and c[0] == name:
            v = [float(x) for x in c[10:16]]
            _BEACH[name] = dict(drag=v[0], keel=v[1], pump=v[2], grav=v[3], scale=v[4], snap=v[5],
                                breaks=int(c[7]) != 0)
            return _BEACH[name]
    raise KeyError(name)


# ---------------------------------------------------------------------------
# The state one frame reads and writes

def nz(v):
    return v / np.linalg.norm(v)


class State:
    """The fields one frame reads and writes, loaded from record k."""

    def __init__(s, rec, k):
        P = rec.P[k]; B = rec.B[k]
        f = lambda o, n=1: (np.frombuffer(P[o:o + 4 * n].tobytes(), np.float32).astype(np.float64) if n > 1
                            else float(np.frombuffer(P[o:o + 4].tobytes(), np.float32)[0]))
        i = lambda o: int(np.frombuffer(P[o:o + 4].tobytes(), np.int32)[0])
        bf = lambda o, n=1: np.frombuffer(B[o:o + 4 * n].tobytes(), np.float32).astype(np.float64)
        s.f, s.i = f, i
        s.state = i(0x2c); s.base = i(0x30); s.mode = i(0x34); s.mode_copy = i(0x38)
        s.zone = i(0xdb4); s.sm = i(0xd14); s.amount = f(0xd18); s.lrate = f(0xd1c)
        s.lean = f(0xd20); s.rate = f(0xdd8); s.turned = f(0xdc4); s.turned_abs = f(0xdc0)
        s.lmax = f(0x448); s.e0 = f(0x44c); s.man = i(0xdd4); s.a70 = f(0xddc)
        s.sc = f(0x15c8); s.sa = f(0x15cc); s.tbk = f(0xda4); s.rclk = f(0xdb0)
        s.wt = f(0xda8); s.wlim = f(0xdac); s.wiped = int(P[0xd74]); s.air = int(P[0x454])
        s.code = i(0xda0); s.clips = [i(0x18e8 + 4 * j) for j in range(9)]
        s.stat = f(0x19f8); s.A = f(0xe00, 3); s.normal = f(0xd60, 3)
        s.break_45 = P[0x474] != 0 and i(0x478) in (4, 5); s.push = 0.0; s.sy = 0.0
        s.M = {o: f(0x36c + o) for o in (0x34, 0x38, 0x3c, 0x40, 0xb4, 0xb8, 0xd4, 0xd8)}
        s.pos = bf(0x20, 3).copy(); s.mom = bf(0x6c, 3).copy(); s.mass = float(bf(0, 1)[0])
        s.Rm = np.stack([bf(0x2c + 16 * r, 3) for r in range(3)])
        n2 = np.frombuffer(rec.N2[k].tobytes(), np.float32).reshape(4, 4).astype(np.float64)
        s.node_rows = n2[:3, :3].copy(); s.node_t = n2[3, :3].copy()
        s.b15d8 = int(P[0x15d8]); s.b1a04 = int(P[0x1a04]); s.b470 = int(P[0x470])
        s.airp = int(P[0x455]); s.ctr = i(0x458); s.stance = int(P[0x1dc])
        s.clip = int(np.frombuffer(P[0x210:0x212].tobytes(), np.int16)[0])

    def solved_flight(s):
        """The flight query's solved point from its record: (query_x, Y(t),
        Z(t)), the y and z sections (16 cubic segments on integer knots)
        evaluated at query_t."""
        t = f32(s.f(0x6a8))

        def sec(base):
            lo, hi = 0, 16
            while hi > lo + 1:
                mid = (lo + hi) // 2
                if t > mid:
                    lo = mid
                else:
                    hi = mid
            u = f32(t - f32(lo))
            c = [f32(s.f(base + (j * 16 + lo) * 4)) for j in range(4)]
            return float(((c[0] * u + c[1]) * u + c[2]) * u + c[3])
        return np.array([s.f(0x6a4), sec(0x6c0), sec(0x7c0)])


# ---------------------------------------------------------------------------
# Mode-2 pieces (RIDER_STEP.md section 2)

def turn(s, d, amount, h, beach, rate_k=4.5):
    """FUN_004aefb0, mode 2, no trick. Returns at once while wiped."""
    if s.wiped:
        return
    s.amount = 0.0 if s.air else amount; s.lrate = rate_k
    old = s.sm
    if old != d:
        s.turned = 0.0; s.turned_abs = 0.0
    if amount == 0.0:
        s.sm = 0; s.rate = 0.0; return
    speed = np.linalg.norm(s.mom / s.mass)
    k = 1.0 if 0.3 * speed <= 1.5 else 1.5
    if s.man in (4, 5):
        k = 1.35
    tabs = abs(s.turned); rate = s.rate
    if abs(rate) < 50.0:
        amt = amount
        if d == 4:
            if old == 5:
                rate = 0.0
            amt = -amt
        elif old == 4:
            rate = 0.0
        rate = 300.0 * amt * h + rate if (tabs <= 8.2 or rate == 0.0) else math.copysign(100.0, rate)
        hi = 21.0 * k * s.e0; rate = min(rate, hi); rate = max(rate, -hi)
        if tabs < 8.2 and s.zone in (5, 0xb, 0xc):
            rate *= 1.3
        s.rate = rate; ang = h * rate * DEG
    else:
        rate = 2000.0 * s.e0 * beach["snap"] * k * amount * 0.016666668
        if tabs > 8.2 and s.man not in (4, 5):
            rate = 100.0
        if d == 4:
            rate = -rate
        s.rate = rate; a = h * rate
        if s.zone in (5, 0xb, 0xc):
            a *= 1.3
        ang = DEG * a
    c, sn = math.cos(ang), math.sin(ang); r = s.Rm
    s.Rm = np.stack([r[0] * c + r[2] * sn, r[1], r[2] * c - r[0] * sn])
    s.sm = d; s.turned_abs += abs(ang); s.turned += ang


def handler(s, sx, sy, h, beach, notes):
    """One mode-2 pass for the states of LIMITS.md section 2."""
    st = s.state
    if st == 0x53:
        s.base = st          # the clip-6 exit (code 9) never wins against the timer
        return
    if st == 0x24:
        s.b1a04 = 0; s.base = st
        s.sc = max(-1.0, min(1.0, sx)); s.sa = abs(s.sc)
        s.lmax, s.e0 = s.M[0xd4], s.M[0xd8]
        turn(s, 4 if s.sc > 0 else 5, s.sa, h, beach)
        return               # the clip-0x166 exit to 0x4a: see step()
    if st == 0x47:
        s.lmax, s.e0 = s.M[0xb4], s.M[0xb8]; s.base = st
        if not sy > 0.85:
            s.state = 0x4a; return
        if sx != 0.0:
            s.sc = max(-1.0, min(1.0, sx)); s.sa = abs(s.sc)
            s.lmax, s.e0 = s.M[0x34], s.M[0x38]
            turn(s, 4 if s.sc > 0 else 5, s.sa, h, beach)
        return
    notes.append("no handler %#x" % st)


# ---------------------------------------------------------------------------
# The crash (LIMITS.md section 3.1)

def b1830_code(s, beach):
    """FUN_004b1830: the crash code from the board's flat heading."""
    fz = s.node_rows[2].copy(); fz[1] = 0.0
    if np.linalg.norm(fz) > 1e-5:
        fz = nz(fz)
    a = fz @ s.A; b = -fz[2]
    flag = beach["breaks"]
    if a >= 0.707:
        return (0xe if s.stance else 0xd) if flag else (0xd if s.stance else 0xe)
    if a <= -0.707:
        return (0xd if s.stance else 0xe) if flag else (0xe if s.stance else 0xd)
    return 0xf if b >= 0.707 else 0x10


def crash(s, code, n):
    """FUN_004b0520 -> FUN_004d8db0 -> FUN_004b07c0, as far as the board goes."""
    # Leaves out FUN_004b0520's FUN_004c8f10 call at 0x4b05f9 and FUN_004d8db0's P+0x1964 := 0.3.
    row = crash_row(code)
    s.code = code; s.wiped = 1; s.wlim = 50.0
    s.state = 0x54; s.mode_copy = s.mode; s.mode = 3; s.clips = row["clips"]
    if s.mode_copy == 6:
        s.mom = s.mom * 0.4    # FUN_004d8db0, mode_copy 6 and P+0x45c == 0 (not checked)
    if row["flags1"] & 0x20 or row["clips"][7] == -1:
        return False           # no launch: steer_mode and airborne stay
    m = s.mass; V = row["launch"].copy(); f2 = row["flags2"]
    if f2 & 2:
        V = V + s.node_rows[2] * row["k2"]
    elif f2 & 4:
        V = V + s.node_rows[0] * row["k2"]
    elif f2 & 8:
        V = V + nz(s.mom) * row["k2"]
    s.mom = s.mom + V * m if f2 & 0x10 else V * m
    if s.mom[1] < 0:
        s.mom[1] = V[1] * m
    d = n @ s.mom
    if d <= 0.3 * m:
        s.mom = s.mom - d * n + 0.3 * m * n
    s.air = 1; s.sm = 8
    return True


def crash_test(s, h, c, w, zone, mk, beach):
    """FUN_004b0dd0 (RIDER_STEP.md section 3.2 item 5). Returns a code or None."""
    mode, st = s.mode, s.state
    if mode == 1 or s.air:
        return None
    case = {0: 0, 1: 1, 2: 2, 4: 4, 0xe: 4, 0xf: 5, 0x10: 5}.get(zone, 3 if (zone == 3 or 5 <= zone <= 0xd) else 6)
    if case == 0 and st != 0x57: return 0xc
    if case == 1: return b1830_code(s, beach)
    if case == 2 and st != 0x57: return 0
    if case == 5 and st != 0x57: return 8
    if case == 6: return 0
    if case == 3:
        if st == 0x55 and s.rclk < 0.0:
            s.base = 0x55; s.state = 0x4a; s.mode = 2
        s.rclk = s.rclk - h
    back = mode in (2, 5) and (s.mom @ c) < -0.96 and s.b15d8 == 0
    if back and (w @ c) > 0.0:
        t = float(f32(f32(h) + f32(s.tbk))); s.tbk = t
        if not t <= f32(1.3): return 9
        if not t <= f32(0.65):
            s.base = s.state; s.state = 0x53; s.mode = 2
    else:
        t = float(f32(f32(s.tbk) - f32(h)))
        if t < 0:
            s.tbk = 0.0
        else:
            s.tbk = t
            if s.state == 0x53 and t < f32(0.65):
                s.base = 0x53; s.state = 0x4a; s.mode = 2
    if mode in (2, 5) and (s.pos - mk[0x2f]) @ s.A < 0.0:
        return 0xc
    return None


# ---------------------------------------------------------------------------
# The board update (RIDER_STEP.md section 3, LIMITS.md section 3)

def lip_routine(s, n, sp, zone):
    if s.air or s.mode in (4, 3, 1) or s.state in (0xe, 7, 0x57, 2): return False
    if zone not in (5, 0xc, 0): return False
    dz = nz(Z - n * n[2]); node = s.node_t
    dproj = (node - sp) @ dz
    if not (dproj > -0.2 or zone == 0): return False
    q = sp - node
    if not q[2] <= 4.0: return False
    if dproj > 0 and zone == 0:
        q = q * 0.6; s.node_t = node + q; s.pos = node + q
    s.mom = s.mom.copy(); s.mom[2] = abs(q[2]) * -10.0
    return True


def boundary(s, at, mk, box):
    out = np.zeros(3)
    if s.mode == 4: return out
    a, c = mk[0x38], mk[0x39]
    xmin, xmax = (c[0], a[0]) if c[0] <= a[0] else (a[0], c[0])
    zmin, zmax = (c[2], a[2]) if c[2] <= a[2] else (a[2], c[2])
    xlo, xhi, zlo, zhi = box
    bx0, bx1, bz0, bz1 = xlo + 1, xhi - 1, zlo + 1, zhi - 1
    d = abs(xmin - bx0)
    if abs(at[0] - bx0) < d: out[0] += 25 - d
    else:
        d = abs(xmax - bx1)
        if abs(at[0] - bx1) < d: out[0] -= 25 - d
    d = abs(zmin - bz0)
    if abs(at[2] - bz0) < d: out[2] += 25 - d
    else:
        d = abs(zmax - bz1)
        if abs(at[2] - bz1) < d: out[2] -= 25 - d
    return out


def forces(s, F0, local, c, r, lip, w, zone, h, beach, mk, box, notes):
    f = F0 + boundary(s, local, mk, box)
    v = s.mom / s.mass; vr = v - w
    sg = 0.0
    if not s.wiped and not (c[1] > 0) and s.mode != 4:
        sg = -1.0 if s.sy < 0 else (1.0 if s.sy > 0 else 0.0)
    vr = vr.copy(); vr[0] += w[0] * 0.5
    keel = (vr - c * (vr @ c)) * -beach["keel"]
    if zone == 7:
        notes.append("unported:zone-7 keel")
    l74 = l60 = 1.0
    lip28 = mk[0x28][2] <= s.node_t[2]
    bl = zone == 0xa or (zone == 9 and not lip28)
    if bl: l74 = l60 = 0.22
    elif s.man in (4, 5): l74 = 0.22
    elif s.break_45: pass
    else:
        m1 = mk[0x1b]; delta = mk[0x1d] - m1
        ra = (s.pos - m1) @ s.A
        if ra > 0: l60 = ra / (delta @ s.A) * 15.0 + 1.0
    l60 = min(l60, 0.95 / (beach["drag"] * h)); l74 = min(l74, 0.95 / (beach["keel"] * h))
    f = f + keel * l74 + vr * l60 * -beach["drag"] + c * -(sg * beach["pump"])
    if zone in (4, 0xe) and s.mode in (2, 5): f = f + np.array([0, 0, 5.0])
    elif r[1][1] > 0.966 and s.mode != 4: f = f + Z
    if lip and f[2] > 0: f = f.copy(); f[2] = 0.0
    return f * s.stat * beach["scale"]


def duck_momentum(s, h, local, mk, ctx, beach):
    """0x4b3cdc..0x4b3f93: the 0x47/0x48/0x4e momentum, replacing the force
    integration. ctx: 'wd' = (WAVEDATA +0x1d0, +0x1dc), 'xr' = (xlo, xhi) of
    the wave extent, 'ratio' = clamp(FUN_004d9ad0(), 0, 0.8)."""
    v = s.mom / s.mass
    vx = v[0]; zx = s.node_rows[2][0]
    if zx > 0.25: vx -= 12.0 * h
    elif zx < -0.25: vx += 12.0 * h
    lim = 10.0 if s.state == 0x47 else 30.0
    vx = min(max(vx, -lim), lim)
    xlo, xhi = ctx["xr"]; a, b = ctx["wd"]
    fr = (local[0] - xlo) / (xhi - xlo)
    dz = min((1 - fr) * a + fr * b - local[2], 1.9)
    x, m11 = s.node_t[0], mk[0x11][0]; flag = beach["breaks"]
    if (x < m11 and flag) or (x > m11 and not flag):
        vz = 3.0 * dz * (1.0 - ctx["ratio"]); ctx["side"] = "3(1-r)"
    else:
        vz = 6.0 * dz; ctx["side"] = "6"
    if s.state == 0x4e: vz *= 0.2
    return np.array([vx, v[1], vz]) * s.mass


def node_from_body(s):
    r = s.Rm; l = s.lean; sn, cs = math.sin(l), math.cos(l)
    s.node_rows = np.stack([r[0] * cs - r[1] * sn, r[0] * sn + r[1] * cs, r[2]])
    s.node_t = s.pos + r[1] * 0.1 + r[2] * 0.2


def board_general(s, o, h, beach, mk, box, notes, ctx=None):
    """FUN_004b2480's general path, fed from record o (N+1). A crash-test crash
    is stored in ctx['crash']; the update stops there only when it launched."""
    ctx = ctx or {}
    r = s.Rm
    off = np.array([0, 0, 0.2]) @ r
    pos = s.pos
    m = s.mass; g = beach["grav"]
    if s.air: g = 20.0 * 0.72
    elif s.state == 7: g = 0.0
    elif s.mode == 4: g = 5.0
    F = np.array([0.0, -g * m, 0.0])
    z0 = s.zone
    lip28 = mk[0x28][2] <= s.node_t[2]
    bl = z0 == 0xa or (z0 == 9 and not lip28)
    c = Z @ r
    kp = (4.5 if s.man == 0xf else 3.0) if (s.mode != 4 and bl) else 1.0
    F += kp * s.push * c
    solved = o.f(0xcfc, 3); n = o.f(0xd60, 3); w = o.f(0xd54, 3); zone = o.zone; sp = o.f(0xdf4, 3)
    height = (off[1] + pos[1]) - solved[1]
    s.zone = zone; s.normal = n
    if s.b470 and not o.b470:
        s.b1a04 = 1
    s.b470 = o.b470
    lip = False
    if not s.wiped and s.state != 7:
        lip = lip_routine(s, n, sp, zone)
        if not lip:
            code = crash_test(s, h, c, w, zone, mk, beach)
            if code is not None:
                ctx["crash"] = code
                if crash(s, code, n):      # 0x4b2d56: returns only when launched (steer_mode 8)
                    return code
    u = s.node_rows[1]
    if height < 0.05:
        if n[1] > 0: F += abs(u[1] * (-g * m)) * u
        if (s.mom / m)[1] < 0: s.air = 0
    else:
        s.air = 1
        if s.state not in (0x58, 0x59, 1, 0x12, 0x25, 0xb, 0xc): s.air = 0
    local = solved - off
    if not s.air:
        F = forces(s, F, local, c, r, lip, w, zone, h, beach, mk, box, notes)
    if s.state in (0x47, 0x48, 0x4e) and not s.air:
        s.mom = duck_momentum(s, h, local, mk, ctx, beach)
        notes.append("0x47 ratio assumed %.2f (break-segment table not in the snapshot)" % ctx["ratio"])
    else:
        s.mom = s.mom + h * F
    if not s.air:
        v = s.mom / m; sp_ = np.linalg.norm(v); s.mom = nz(v - (v @ n) * n) * sp_ * m
        xlo, xhi, zlo, zhi = box
        local = local.copy()
        local[0] = min(max(local[0], xlo + 5), xhi - 5); local[2] = min(max(local[2], zlo + 5), zhi - 5)
        a = s.amount * s.lmax * DEG
        kk = 0.4 / h; li = (kk * s.a70 + a) / kk; s.a70 = li
        t = max(abs(s.lean) / li if li else li, 0.5)
        U = n * t + UP * (1 - t)
        s2 = o.f(0xd08, 3)
        fw = nz(s2 - local)
        if s.airp: s.ctr = 0
        fb = r[2] / np.linalg.norm(r[2])
        if s.ctr >= 0 and fw @ r[2] < 0.866 and r[2][1] < 0 and fw[2] > 0 and zone != 7: fw = fb
        if abs(fw @ n) > 0.99: fw = fb
        if s.ctr >= 0: s.ctr = -1 if s.ctr + 1 > 15 else s.ctr + 1
        X = nz(np.cross(U, fw)); Y = np.cross(fw, X)
        s.Rm = np.stack([X, Y, fw])
    s.pos = local
    tgt = {5: -(s.amount * s.lmax) * DEG, 4: s.amount * s.lmax * DEG}.get(s.sm, 0.0)
    s.lean = (tgt - s.lean) * s.lrate * h + s.lean
    s.airp = s.air
    node_from_body(s)
    return None


def wipe_flight(s, o, h, mk, notes):
    """FUN_004b58f0 (steer_mode 8). The query's solved point comes from the
    flight query's record in o (N+1); its normal is a stack local and is not
    recorded, so the landing assumes the normal tests pass and the bounce is
    reported, not modelled."""
    solved = o.solved_flight()
    s.zone = o.zone
    s.mom = s.mom.copy(); s.mom[1] -= h * 15.0 * s.mass
    H = s.pos[1] - solved[1]
    if s.zone in (1, 8):
        H = 2.0
    D = s.pos[1] - mk[0x30][1]
    landed = False
    if s.mom[1] <= 0 and ((H < 0 and s.zone != 1) or D < 0):
        if D > 0 and s.zone == 7 and s.mom @ s.mom > 0.5:
            notes.append("unported:bounce (normal not recorded)")
        else:
            s.sm = 0; s.air = 0; landed = True
            s.pos = solved.copy()
            if H > 0:
                s.pos[1] = mk[0x30][1]
    s.lean = s.lean * (1.0 - s.lrate * h)
    node_from_body(s)               # node2 rows: the body rows turned by the lean
    s.node_t = s.pos.copy()         # node2 translation: the body position
    s.airp = s.air
    return landed


# ---------------------------------------------------------------------------
# The respawn (LIMITS.md section 4)

def respawn_point(rec, k, beach):
    """FUN_005157f0 plus the x shift and the placement clamp, from record k's
    wave (marker 0x33, WAVEDATA +0x10/+0x14, grid box)."""
    m = rec.marker(0x33, k); f10 = rec.wd(0x10, k); f14 = rec.wd(0x14, k)
    flag = beach["breaks"]
    p = m + np.array([-3.5 * (f10 if flag else -f10), 0.0, 3.5 * f14])
    p[0] += -5.0 if flag else 5.0
    xlo, xhi, zlo, zhi = rec.box(k)
    p[0] = min(max(p[0], xlo + 5), xhi - 5); p[2] = min(max(p[2], zlo + 5), zhi - 5)
    return p


def respawn(s, rec, k1, beach):
    """FUN_004b0110 + FUN_004cbf10; the position from record k1's wave. The y
    is the solved surface (oracle: record k1's position y)."""
    p = respawn_point(rec, k1, beach)
    s.pos = np.array([p[0], float(rec.bf(0x20, 3)[k1][1]), p[2]])
    s.mom = np.zeros(3); s.zone = 4
    s.base = 0; s.mode = 4; s.mode_copy = 0; s.state = 4 if s.wiped else 5
    s.tbk = s.wt = s.rclk = 0.0; s.a70 = 1.0; s.b1a04 = 0; s.air = 0; s.airp = 0
    s.ctr = -1; s.sm = 0; s.lean = 0.0; s.lrate = 0.0; s.wiped = 0


# ---------------------------------------------------------------------------
# One frame

def markers(rec, k):
    return {i: rec.marker(i, k) for i in (0x11, 0x1b, 0x1d, 0x28, 0x2f, 0x30, 0x33, 0x38, 0x39)}


def step(rec, k, s=None, notes=None, beach=None):
    """Predict record k+1 from record k (or from the carried state s).
    Returns (s, o, events): o is record k+1 as a State; events lists what
    happened and which exits were oracle-fed."""
    notes = [] if notes is None else notes
    beach = beach or beach_constants(rec.beach)
    s = State(rec, k) if s is None else s
    o = State(rec, k + 1)
    ev = []
    h = float(rec.H[k + 1, 2]); sx = float(rec.H[k + 1, 4]); sy = float(rec.H[k + 1, 5])
    s.sy = sy; s.push = 0.0; s.break_45 = o.break_45
    mk = markers(rec, k); box = rec.box(k)

    # The state machine.
    if s.mode == 3:
        # FUN_004d6ae0: the last clip's end calls FUN_004b04f0 (wipe_limit 0,
        # steer_mode 0). The clip chain itself is the animation's.
        tr = rec.track(k)
        if tr is not None:
            if rec.h16(0x210)[k] == s.clips[5] and clip_finished(tr):
                s.wlim = 0.0; s.sm = 0; ev.append("exit:timers")
        elif o.state == 4:
            s.wlim = 0.0; s.sm = 0; ev.append("exit:oracle (no timers region)")
    elif s.mode == 2:
        up_y = s.node_rows[1][1]
        if up_y < 0 and s.normal[1] < 0 and s.zone in (1, 0xf, 9, 0x10):
            code = b1830_code(s, beach)
            crash(s, code, s.normal)
            ev.append("crash:prologue %#x" % code)
        else:
            if s.b1a04:
                s.state = 0x24
            if s.state == 0x24:
                tr = rec.track(k)
                if tr is not None and rec.h16(0x210)[k] == 0x166 and clip_finished(tr):
                    ev.append("0x24 exit:timers")
            handler(s, sx, sy, h, beach, notes)
            if s.state == 0x24 and o.state == 0x4a and rec.T is None:
                s.state = 0x4a; s.base = 0x4a; ev.append("0x24 exit:oracle (no timers region)")
            elif s.state == 0x24 and "0x24 exit:timers" in ev:
                s.state = 0x4a; s.base = 0x4a
    elif s.mode == 7:
        notes.append("unported:mode 7 (tube)")

    # The body's RK4 step (float32 sums).
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)

    # The board update.
    if s.wiped:
        s.wt = float(f32(f32(s.wt) + f32(h)))
        if s.wt > s.wlim and s.mode == 3:
            respawn(s, rec, k + 1, beach)
            ev.append("respawn")
            return s, o, ev   # the rest of this frame is the paddle's (TAKEOFF.md)
    if s.sm == 8:
        if wipe_flight(s, o, h, mk, notes):
            ev.append("landing")
    else:
        bx = rec.box(k + 1)
        ctx = dict(ratio=0.8, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
        board_general(s, o, h, beach, mk, box, notes, ctx)
        if "crash" in ctx:
            ev.append("crash:board %#x" % ctx["crash"])
    return s, o, ev


# ---------------------------------------------------------------------------
# Command line

DEFAULT_FILES = ["query_sebastian_1", "query_wavehouse_1", "takeoff_sebastian_1", "takeoff_wavehouse_1"]


def recordings(argv):
    """[(name, Rec)] for the files named on the command line (stems in
    captures/compare/snap or paths), default DEFAULT_FILES. --cache DIR keeps
    an .npz per file there for the next run."""
    cache = None
    names = []
    it = iter(argv)
    for a in it:
        if a == "--cache":
            cache = next(it)
        else:
            names.append(a)
    out = []
    for n in names or DEFAULT_FILES:
        p = n if os.path.exists(n) else os.path.join(SNAPS, n + ".snap")
        if not os.path.exists(p):
            dataroot.skip("%s not found" % p)
            continue
        out.append((os.path.splitext(os.path.basename(p))[0], load(p, cache)))
    return out


def vmax(a, b):
    return float(np.max(np.abs(np.asarray(a, float) - np.asarray(b, float))))
