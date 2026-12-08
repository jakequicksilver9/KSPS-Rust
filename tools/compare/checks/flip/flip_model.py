"""FLIP.md as executable Python: the mode-6 arms 0x58, 0x59 and 0xb/0xc of
FUN_004d48d0, the mode-2 prologue's entry into 0x58, and the airborne
branch of the board update FUN_004b2480 those states take.

What it models (read from kspsOLD.exe; FLIP.md gives the addresses):
- entry: the mode-2 prologue's upside-down test (0x4cfd4e..0x4cfdcc) when
  it chooses 0x58, then the 0x58 arm's first pass (0x4d4a00) with the
  launch FUN_004af8d0 (0x58 branch);
- 0x58 (0x4d4976): the second pass, -> 0x59;
- 0x59 (0x4d4a1e): the settle clock 0x1960 and the slerp of the body rows
  towards the fixed target (FUN_0059b0d0, FUN_0049ef10, FUN_0049ee20), the
  exit to 0x11 when airborne is clear;
- 0xb/0xc (FUN_004d6380): clip choice, exit to 0x11, the air steering
  FUN_004cdb30 (lm.turn), the trick exit to 1;
- the chained first pass of 0x11 only for its next state (AIR.md governs
  0x11; this is the minimum to score the exit's next state);
- the airborne board update: free flight (pos += h mom/m in the body
  step, then mom.y -= h g m, 0xd6c += h), with the contact test
  (height < 0.05) fed from record N+1's solved point (ORACLE-FED).

Not modelled: FUN_004d5bc0 (the flight orientation, AIR.md), which 0xb/0xc
call after the arm; the 0x11 arm beyond its next state; the landing
branch's grounded general path (limits_model.board_general covers it).

It is a checker, not the port.
"""
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))                    # tools/compare/checks
import limits_model as lm  # noqa: E402

f32 = np.float32

# Image constants (FLIP.md section 7)
G_AIR = 20.0           # 0x66829c, times 0.72 (immediate) in the board update and FUN_004b5e80
AIR_K = 0.72
PULL = True          # FUN_004b5d40's pull; check_flip --no-pull turns it off (ablation)
CONTACT = 0.05         # 0x62e5ac
ACOS_STEP = 1.0 / 8192  # 0x633004; the acos table 0x6d21c8 has 0x4001 entries (FUN_004a35a0)
SLERP_SAME = float(np.float32(0.999999))  # 0x632f84 (f32), compared with the unrounded dot
SLERP_EPS = 1e-7       # 0x632f80
LAUNCH = 3.5           # 0x4af9f9..: momentum (x 0.5, 3.5, -3.5) for state 0x58
UP = np.array([0.0, 1.0, 0.0])     # 0x6e7030
ZAX = np.array([0.0, 0.0, 1.0])    # 0x6e91e0
XAX = np.array([1.0, 0.0, 0.0])    # 0x6e6814
CRASH_ZONES = (1, 0xf, 9, 0x10)    # 0x4cfd80
NOT58 = (0xe, 0x57, 2, 0x35, 0x14)  # 0x4cfd94 and the flag at 0x4cf7a0
GATE_ZONES = (7, 0x10, 8, 2, 0xf)  # FUN_004cdc80 (RIDER_STEP.md 2)


class Flip(lm.State):
    """lm.State plus the words the flip arms read and write."""

    def __init__(s, rec, k):
        super().__init__(rec, k)
        P = rec.P[k]
        s.b = {o: int(P[o]) for o in (0x454, 0x45c, 0x45d, 0x45e, 0x45f, 0x460, 0x461, 0x462,
                                       0x1827, 0x1878, 0x15d8, 0x15b0, 0x19c8)}
        s.f1960 = s.f(0x1960); s.f1964 = s.f(0x1964)
        s.d6c = s.f(0xd6c); s.d70 = s.f(0xd70)
        s.i1858 = s.i(0x1858); s.i184c = s.i(0x184c); s.i181c = s.i(0x181c)
        s.lmax6, s.e06 = s.f(0x430), s.f(0x434)
        # FUN_004c8d20(2): P+0x19fc, plus (1 - 0.39) * 0.1 (0x669f5c, 0x669f60)
        # when FUN_004f6e00(P+0x1568) (byte P+0x1574) is set.
        s.stat2 = float(f32(s.f(0x19fc) + ((1.0 - f32(0.39)) * f32(0.1) if P[0x1574] else 0.0)))
        s.spin = s.f(0xdbc)
        s.done = False
        s.chain = []


# ---------------------------------------------------------------------------
# Quaternions, as FUN_0059b0d0 / FUN_0049ef10 / FUN_0049ee20 use them

def quat(R):
    """Unit quaternion (w, x, y, z) of the rotation whose rows are R."""
    m = np.asarray(R, float)
    m = m / np.linalg.norm(m, axis=1)[:, None]
    t = m[0, 0] + m[1, 1] + m[2, 2]
    if t > 0:
        r = math.sqrt(1 + t); w = 0.5 * r; r = 0.5 / r
        return np.array([w, (m[1, 2] - m[2, 1]) * r, (m[2, 0] - m[0, 2]) * r, (m[0, 1] - m[1, 0]) * r])
    i = int(np.argmax([m[0, 0], m[1, 1], m[2, 2]])); j = (i + 1) % 3; k = (j + 1) % 3
    r = math.sqrt(1 + m[i, i] - m[j, j] - m[k, k])
    q = np.zeros(4); q[1 + i] = 0.5 * r; r = 0.5 / r
    q[0] = (m[j, k] - m[k, j]) * r
    q[1 + j] = (m[i, j] + m[j, i]) * r
    q[1 + k] = (m[i, k] + m[k, i]) * r
    return q


def rows(q):
    """The rows of the rotation of unit quaternion q (inverse of quat)."""
    w, x, y, z = q
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y + w * z), 2 * (x * z - w * y)],
                     [2 * (x * y - w * z), 1 - 2 * (x * x + z * z), 2 * (y * z + w * x)],
                     [2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y)]])


def game_quat(R):
    """FUN_0059b0d0 + FUN_0049ece0 with every operation rounded to float32
    (the x87 at 24-bit precision, *inference*: it matches the stall frame
    of the slerp on 2 of the 3 runs that end near the threshold, the
    extended-precision variant on 1): every row scaled by row 0's inverse
    length, then the trace / largest-diagonal construction. Its
    (w, x, y, z) is the conjugate of quat()'s; game_rows inverts it."""
    m = np.asarray(R, f32)
    ln = f32(f32(f32(m[0, 0] * m[0, 0]) + f32(m[0, 1] * m[0, 1])) + f32(m[0, 2] * m[0, 2]))
    m = (m * f32(f32(1.0) / f32(np.sqrt(ln)))).astype(f32)
    tr = f32(f32(m[1, 1] + m[0, 0]) + m[2, 2])
    if tr > 0:
        r = f32(np.sqrt(f32(tr + f32(1.0))))
        w = f32(r * f32(0.5)); r = f32(f32(0.5) / r)
        return np.array([w, f32((m[2, 1] - m[1, 2]) * r), f32((m[0, 2] - m[2, 0]) * r),
                         f32((m[1, 0] - m[0, 1]) * r)], dtype=f32)
    i, j, k = 0, 1, 2
    if m[0, 0] < m[1, 1]:
        i, j, k = 1, 2, 0
    if m[i, i] < m[2, 2]:
        i, j, k = 2, 0, 1
    r = f32(np.sqrt(f32(f32(f32(m[i, i] - m[j, j]) - m[k, k]) + f32(1.0))))
    c = np.zeros(3, f32); c[i] = f32(r * f32(0.5))
    if r != 0:
        r = f32(f32(0.5) / r)
    c[j] = f32(f32(m[j, i] + m[i, j]) * r)
    c[k] = f32(f32(m[k, i] + m[i, k]) * r)
    return np.array([f32(f32(m[k, j] - m[j, k]) * r), c[0], c[1], c[2]], dtype=f32)


def qdot(a, b):
    """0x49efb2..0x49efcc: a0 b0 + a3 b3 + a2 b2 + a1 b1, float32 steps."""
    a = np.asarray(a, f32); b = np.asarray(b, f32)
    s = f32(a[0] * b[0]); s = f32(s + f32(b[3] * a[3])); s = f32(s + f32(b[2] * a[2]))
    return float(f32(s + f32(b[1] * a[1])))


def game_rows(q):
    """FUN_0049ee20, the inverse of game_quat."""
    w, x, y, z = q
    return rows(np.array([w, -x, -y, -z]))


def slerp(a, b, t, exact=False):
    """FUN_0049ef10(out, a, b, t): the angle from the 8192-step acos table."""
    d = qdot(a, b)
    if d > SLERP_SAME:
        return a.copy()
    if d < 0:
        d = min(-d, 1.0); b = -b
    if exact:
        th = math.acos(d)
    else:
        n = int(f32(f32(d + 1.0) * f32(8192.0)))          # __ftol truncates
        th = float(f32(math.acos((n - 8192) * ACOS_STEP)))
    if abs(th) < SLERP_EPS:
        return a.copy()
    inv = float(f32(1.0 / f32(math.sin(th))))
    s0 = float(f32(math.sin((1 - t) * th))) * inv
    s1 = float(f32(math.sin(t * th))) * inv
    return b * s1 + a * s0


def target_rows(breaks, b461):
    """0x4d4a9c..0x4d4cba, in float32 as the image: v = -Z, plus X (break
    flag clear) or minus X (flag set) unless 0x461 is set, scaled by
    1/|v| (FUN_004025b0) when |v|^2 > 1e-10; row2 = v, row1 = (0,1,0),
    row0 = row1 x v (0x4d4bbf..0x4d4c12)."""
    v = np.array([-0.0, -0.0, -1.0], f32)
    if not b461:
        v = v - XAX.astype(f32) if breaks else v + XAX.astype(f32)
    n2 = float(v[0]) ** 2 + float(v[1]) ** 2 + float(v[2]) ** 2
    if n2 > 1e-10:
        v = (v * f32(1.0 / math.sqrt(n2))).astype(f32)
    F = UP.astype(f32)
    r0 = np.array([F[1] * v[2] - F[2] * v[1], F[2] * v[0] - F[0] * v[2], F[0] * v[1] - F[1] * v[0]], f32)
    return np.stack([r0, F, v]).astype(np.float64)


# ---------------------------------------------------------------------------
# The arms

def launch58(s):
    """FUN_004af8d0, the state-0x58 branch (0x4af9e2..) and its tail 0x4b00e5."""
    for o in (0x462, 0x45e, 0x45f, 0x45c, 0x45d):
        s.b[o] = 0
    if not s.b[0x461]:
        s.mom = np.array([s.mom[0] * 0.5, 1.0 * LAUNCH, 1.0 * -LAUNCH])
    else:
        s.chain.append("unmodelled:0x58 launch with 0x461 set")
    s.d6c = 0.0; s.spin = 0.0
    # FUN_004b5e80 (0x4b5e80..0x4b5ec4), every x87 step rounded to float32:
    # inv = 1/mass; g' = 20 inv * -0.72; t = (inv mom.y) * (-1/g'); 0xd70 = t + t
    inv = f32(f32(1.0) / f32(s.mass))
    gq = f32(f32(f32(G_AIR) * inv) * f32(-AIR_K))
    t = f32(f32(inv * f32(s.mom[1])) * f32(f32(-1.0) / gq))
    s.d70 = float(f32(t + t))
    s.sm = 0


def arm58(s):
    if s.state == s.base:                 # 0x4d4976: second pass
        s.clip = 0x105 if not s.b[0x461] else 0x10e
        s.state = 0x59; s.f1960 = 0.0; s.f1964 = 1.0; s.base = 0x59
    else:                                 # 0x4d4a00: first pass
        launch58(s)
        s.base = s.state
    s.done = True


def arm59(s, h, beach):
    c = float(f32(f32(h) + f32(s.f1960)))
    s.f1960 = s.f1964 if c > s.f1964 else c
    s.base = s.state; s.done = True
    t = float(f32(f32(s.f1960) / f32(s.f1964)))
    qa = game_quat(s.Rm).astype(float)
    qb = game_quat(target_rows(beach["breaks"], s.b[0x461])).astype(float)
    q = slerp(qa, qb, t)
    q = q / np.linalg.norm(q)
    s.Rm = game_rows(q)
    if not s.air:
        s.state = 0x11; s.b[0x15d8] = 0; s.done = False


def arm_bc(s, sx, h, beach):
    """FUN_004d6380, states 0xb and 0xc (one function, no side)."""
    s.done = True; s.b[0x15b0] = 1
    if s.b[0x19c8]:
        s.b[0x462] = 1; s.f1960 = 0.0
    vy = s.mom[1] / s.mass
    if s.base == s.state:
        if s.clip == 0x10e and vy < 0:
            s.clip = 0x10f
    elif vy >= 0:
        if s.clip != 0x10e:
            s.clip = 0x10e
    else:
        s.clip = 0x10f
    s.base = s.state
    if not s.air:
        s.state = 0x11; s.b[0x15d8] = 0; s.done = False
        return
    if sx != 0.0 and s.i1858 == 4:
        s.b[0x1878] = 0; s.i184c = 0
    # 0xbf / 0xbc: not bound on the PC (REAL_TAP.md, the live map); read as 0.
    if not s.b[0x1878]:
        steer(s, sx, h, beach)
    if s.b[0x1827] and not s.b[0x461]:
        s.state = 1; s.done = False


def steer(s, sx, h, beach):
    """FUN_004cdb30: maneuver 0x12, lean set P+0x430/0x434, then
    FUN_004aefb0(dir, amount, h, 4.5), whose maneuver-0x12 branch is
    air_turn."""
    s.man = 0x12; s.lmax = s.lmax6; s.e0 = s.e06
    if sx == 0.0:
        air_turn(s, 4, 0.0, h)
        return
    s.sc = max(-1.0, min(1.0, sx)); s.sa = abs(s.sc)
    air_turn(s, 4 if s.sc > 0 else 5, s.sa, h)


def air_turn(s, d, amount, h, rate_k=4.5):
    """FUN_004aefb0 with maneuver 0x12 (0x4af270..0x4af3c8): the rate ramps
    by stat2 * amount * h * 875 (negated for dir 4) up to +-stat2 * e0 * 30;
    the rows turn by h * rate degrees about (0,1,0); the spin angle 0xdbc
    accumulates (FUN_004aeed0). turned/0xdc0 are only reset."""
    if s.wiped:
        return
    s.amount = 0.0 if s.air else amount; s.lrate = rate_k
    if s.sm != d:
        s.turned = 0.0; s.turned_abs = 0.0
    if amount == 0.0:
        s.sm = 0; s.rate = 0.0
        return
    a = -amount if d == 4 else amount
    st = s.stat2
    # 0x4af299..0x4af2d9, every x87 step rounded to float32 (24-bit precision)
    lim = float(f32(f32(f32(st) * f32(s.e0)) * f32(30.0)))
    r = float(f32(f32(f32(f32(f32(st) * f32(a)) * f32(h)) * f32(875.0)) + f32(s.rate)))
    r = min(r, lim); r = max(r, -lim)
    s.rate = r
    ang = float(f32(f32(h) * f32(r)))
    rad = float(f32(f32(f32(math.pi) * f32(DEG)) * f32(ang)))   # 0x4af3a1..0x4af3b3
    c, sn = math.cos(rad), math.sin(rad); R = s.Rm
    s.Rm = np.stack([R[0] * c + R[2] * sn, R[1], R[2] * c - R[0] * sn]) if TURN_LEFT else         R @ np.array([[c, 0, -sn], [0, 1, 0], [sn, 0, c]])
    s.sm = d
    sp = float(f32(f32(rad) + f32(s.spin)))                     # FUN_004aeed0
    if sp > math.pi:
        sp -= math.pi
    elif sp < -math.pi:
        sp += math.pi
    s.spin = sp


TURN_LEFT = True
DEG = float(f32(1.0 / 180.0))   # [0x62e41c]


def arm11_next(s):
    """The chained first pass of 0x11 (AIR.md), only as far as its next
    state: the clip it sets this pass has not ended; then zones 7 and 0
    send it to 0x57, mode 2, unless the break test (0x474, 0x478 in 4/5)
    takes the other branch."""
    if s.b[0x1827]:
        s.chain.append("unmodelled:0x11 trick landing (0x1827)")
    if s.break_45:
        s.chain.append("unmodelled:0x11 break branch")
        return
    if s.zone in (7, 0):
        s.state = 0x57; s.mode = 2


def upside58(s, sy):
    """The mode-2 prologue's upside-down test, choosing 0x58 (0x4cfd4e).
    Returns True when record N's words make it fire."""
    if s.mode != 2:
        return False
    st = s.state
    if not s.air and s.zone in GATE_ZONES:
        return False                       # FUN_004cdc80 -> 0x57 first
    if not (s.node_rows[1][1] < 0 and s.normal[1] < 0):
        return False
    if s.zone in CRASH_ZONES or st in NOT58:
        return False
    s.b[0x15d8] = 0; s.b[0x1827] = 0
    s.state = 0x58; s.mode = 6
    return True


# ---------------------------------------------------------------------------
# One frame

def step(rec, k, beach=None, s=None):
    """Predict record k+1 from record k for a frame that runs a flip arm.
    Returns (s, o, info): s the prediction, o record k+1 as Flip, info a
    dict with 'free' (the free-flight position, from record N only),
    'contact' (the oracle-fed contact test result) and 'chain'."""
    beach = beach or lm.beach_constants(rec.beach)
    s = Flip(rec, k) if s is None else s
    o = Flip(rec, k + 1)
    h = float(rec.H[k + 1, 2]); sx = float(rec.H[k + 1, 4]); sy = float(rec.H[k + 1, 5])
    if s.mode == 2:
        if not upside58(s, sy):
            s.chain.append("no entry")
            return s, o, dict(free=None, contact=None, chain=s.chain)
    # mode-6 prologue (AIR.md): mode_copy, 0x15b0, 0x19c8.
    s.mode_copy = 6; s.b[0x15b0] = 1; s.b[0x19c8] = 0
    if s.b[0x1827] and s.i181c == 0x27:
        if s.d6c < 0.4 and not s.b[0x461] and s.b[0x45d] and not s.b[0x460]:
            s.b[0x19c8] = 1
        s.b[0x1827] = 0
    for _ in range(4):
        st = s.state
        if st == 0x58:
            arm58(s)
        elif st == 0x59:
            arm59(s, h, beach)
        elif st in (0xb, 0xc):
            arm_bc(s, sx, h, beach)
        elif st == 0x11:
            arm11_next(s); s.chain.append("0x11 (AIR.md)"); break
        elif st == 1:
            s.chain.append("unmodelled:state 1"); break
        else:
            s.chain.append("unmodelled:%#x" % st); break
        if s.done:
            break
    # The body step: pos += h mom / mass (float32).
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    free = s.pos.copy()
    info = dict(free=free, contact=None, chain=s.chain)
    if s.mode != 6 or s.state not in (0x58, 0x59, 1, 0x12, 0x25, 0xb, 0xc):
        return s, o, info
    # The board update, airborne branch (FUN_004b2480).
    g = G_AIR * AIR_K if s.air else beach["grav"]
    F = np.array([0.0, -g * s.mass, 0.0])
    if s.b[0x462] and s.air:
        k15 = 1.0
        if s.d70 > 0:
            k15 = s.d6c / (s.d70 * s.d70)
            if k15 > 1.0:
                k15 = 0.0
        k15 *= 15.0
        F = np.array([k15 * ZAX[0], F[1] * 0.8 + k15 * ZAX[1], k15 * ZAX[2]])
    if s.state in (0x58, 0x12, 0x25):
        contact = False
    else:
        if PULL and s.air and s.b[0x45c] and s.b[0x45e] and not s.b[0x462]:
            # FUN_004b5d40 (0x4b2c05): x, z eased at 4/s towards record
            # N+1's surface point 0xdf4 (ORACLE-FED), z - 0.5 unless the
            # break test (0x474, 0x478 in 4/5) holds.
            sp = o.f(0xdf4, 3)
            dz = 0.0 if o.break_45 else -0.5
            p = s.pos.copy()
            p[0] = float(f32(p[0] - (p[0] - (0.0 + sp[0])) * h * 4.0))
            p[2] = float(f32(p[2] - (p[2] - (dz + sp[2])) * h * 4.0))
            s.pos = p
            info["pull"] = True
        off = np.array([0, 0, 0.2]) @ s.Rm
        solved = o.f(0xcfc, 3)                                  # ORACLE-FED
        contact = (off[1] + s.pos[1]) - solved[1] < CONTACT
        info["placed"] = solved - off
    info["contact"] = contact
    if contact:
        s.pos = info["placed"]                                  # 0x4b301d (ORACLE-FED)
        if s.mom[1] / s.mass < 0:
            # 0x4b2eab..: the body descends: in 0xb, 0xc, 0x59, 1 the landing
            # (turn_rate 0xdd8 := 0, the landing test FUN_004b19e0, which returns 0 in 0x59,
            # then momentum.y *= 0.25 unless it crashed); airborne cleared; then the grounded path
            # (limits_model.board_general), not modelled here.
            if s.air:
                s.a70 = 1.0
            if s.state in (0xb, 0xc, 0x59, 1):
                s.rate = 0.0
                info["landing"] = True
            s.air = 0
    else:
        s.air = 1                                               # 0x4b3005
    if s.air:
        s.mom = s.mom + h * F                                   # airborne at 0x4b30d6
        if not s.wiped:
            s.d6c = float(f32(f32(s.d6c) + f32(h)))             # 0x4b4d06
    return s, o, info
