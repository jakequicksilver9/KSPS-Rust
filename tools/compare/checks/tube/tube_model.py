"""TUBE.md as executable Python: one frame N -> N+1 of the tube (mode 7).

It is a checker, not the port (the port is crates/ksps-formats/src/engine/tube.rs).
Everything here is read in kspsOLD.exe (captures/re/, the addresses in TUBE.md);
constants are read from the executable at run time, never typed in, except the
immediates the code itself carries (0.1, 0.25, 0.7, 0.5, 10.0, 12.0, 30.0, 20.0).

Inputs per pair, all from the snapshot (SNAPSHOT.md):
- record N: player fields (state, mode, the balance object P+0x10..0x24,
  tube words P+0x1974..0x19c4, zone, normal y, stance, clip), body momentum,
  orientation, node2;
- the step's own inputs, recorded in N+1's header: h, stick_x, stick_y, buttons;
- record N+1's wave globals (markers, WAVEDATA record) when the file has wave2;
- ORACLE-FED, named where used: the tube depth d (recovered from N+1's sound
  filter P+0x19c0, section 4 of TUBE.md), the first frame's random sign of
  the balance, the trick-input ring for FUN_004f1370, N+1's tube trick id
  0x1990 when the trick matcher (not the tube handler) started it.
"""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))                  # tools/compare/checks
import limits_model as lm  # noqa: E402

f32 = np.float32
BTN_F, BTN_J, BTN_G, BTN_N, BTN_M = 1, 2, 4, 0x10, 0x20
LEVEL_INDOOR = 0xc
ABLATE = None    # check_tube.py --ablate: entry_le, soft, no_double, no_push2


def cf(va):
    return struct.unpack("<f", lm.exe_bytes(va, 4))[0]


def cu(va):
    return struct.unpack("<I", lm.exe_bytes(va, 4))[0]


class K:
    """Constants read from the executable."""

    def __init__(self):
        self.exit_delay = cf(0x62e3b4)       # 0.5 s outside the tube before the exit
        self.trick_hold = cf(0x669ff8)       # 0x4f timer exit
        self.span = cf(0x66a020)
        self.period_base = cf(0x66a024)      # FUN_004db5d0 p3
        self.period_k = cf(0x66a070)         # period = k * p3 * stat3 + p3
        self.pose_k = cf(0x66a050)           # pose index = trunc(k * balance)
        self.ny_col40 = cf(0x66a044); self.ny_neither = cf(0x66a048); self.ny_col41 = cf(0x66a04c)
        self.hyst = cf(0x66a058)             # 0x4e -> 0x4c below T2 - hyst
        self.turn_k = cf(0x66a05c)
        self.k_def = cf(0x66a060); self.m_def = cf(0x66a064)
        self.k_indoor = cf(0x66a068); self.m_indoor = cf(0x66a06c)
        self.bal_gain = cf(0x66a074)
        self.blend = cf(0x66a03c)
        self.trick_flags = lambda t: cu(0x66c8ec + t * 0x58)
        self.vz_4e = cf(0x66833c)
        self.mode7_turn = cf(0x6682cc)


_K = None


def consts():
    global _K
    if _K is None:
        _K = K()
    return _K


# ---------------------------------------------------------------------------
# Shipped tables

_ROWS = {}


def beach_row(name):
    """BEACHDATA columns 7 (break direction), 40, 41, 87 and the level index."""
    if name in _ROWS:
        return _ROWS[name]
    import st2
    with st2.Stash(os.path.join(lm.GAME, "Data", "SYSTEM.ST2")) as st:
        text = st.read(st.find("BEACHDATA.DAT")).decode("ascii")
    for i, line in enumerate(text.splitlines()):
        c = [x.strip() for x in line.split(",")]
        if c and c[0] == name:
            _ROWS[name] = dict(level=i, breaks=int(c[7]) != 0, col40=int(c[40]) != 0, col41=int(c[41]) != 0,
                               col87=float(c[87]))
            return _ROWS[name]
    raise KeyError(name)


_WD = {}


def wavedata_t(name):
    """WAVEDATA slots 121, 122, 123 (T1, T2, T3) of the line named like the beach."""
    if name in _WD:
        return _WD[name]
    import st2
    with st2.Stash(os.path.join(lm.GAME, "Data", "SYSTEM.ST2")) as st:
        text = st.read(st.find("WAVEDATA.DAT")).decode("ascii")
    for line in text.splitlines():
        c = [x.strip() for x in line.split(",")]
        if c and c[0] == name:
            _WD[name] = tuple(float(c[1 + s]) for s in (121, 122, 123))
            return _WD[name]
    raise KeyError(name)


def thresholds(rec, k):
    """(T1, T2, T3): from the recorded WAVEDATA record (wave2) when present."""
    if rec.W2[k].any():
        t = tuple(rec.wd(0x1e4 + 4 * j, k) for j in range(3))
        if any(t):
            return t, "wave2"
    return wavedata_t(rec.beach), "file"


# ---------------------------------------------------------------------------
# Record access

def pf(rec, k, o):
    return float(np.frombuffer(rec.P[k, o:o + 4].tobytes(), np.float32)[0])


def pi(rec, k, o):
    return int(np.frombuffer(rec.P[k, o:o + 4].tobytes(), np.int32)[0])


def pb(rec, k, o):
    return int(rec.P[k, o])


def node(rec, k):
    n2 = np.frombuffer(rec.N2[k].tobytes(), np.float32).reshape(4, 4).astype(np.float64)
    return n2[:3, :3], n2[3, :3]


def balance_obj(rec, k):
    """The balance object at P+0x10: value, rate, clock, period."""
    return [pf(rec, k, 0x10 + 4 * j) for j in range(4)]


def depth(rec, k, T3):
    """ORACLE-FED: the tube depth d of frame k -> k+1, from the sound filter
    FUN_004df590 on P+0x19b8: S2' = x - S0, x = d / T3. On the entry pass
    FUN_004da400 has just reset the filter (S0 = 0): use T3 * S2(N+1) there."""
    return (pf(rec, k + 1, 0x19c0) + pf(rec, k, 0x19b8)) * T3


# ---------------------------------------------------------------------------
# The pieces

def entry_test(rec, k, mk_k):
    """The 0x47 arm's tube test (0x4d0d83..0x4d0e4d) on record k: zone 9, the
    board node's z beyond marker 0x28's z, facing the break."""
    rows, t = node(rec, k)
    if pi(rec, k, 0xdb4) != 9:
        return False, "zone"
    m28 = rec.marker(0x28, mk_k)
    beyond = t[2] <= m28[2] if ABLATE == "entry_le" else t[2] > m28[2]
    if not beyond:
        return False, "z"
    x = rows[2][0]
    br = beach_row(rec.beach)["breaks"]
    facing = (x < 0 and br) or (x > 0 and not br) or x == 0
    return facing, "facing" if not facing else "in"


def stay_test(rec, k, mk_k):
    """Zone 9 and FUN_004da5c0 (marker 0x28's z <= the node's z)."""
    _, t = node(rec, k)
    return pi(rec, k, 0xdb4) == 9 and rec.marker(0x28, mk_k)[2] <= t[2]


def balance_dir(sc, sy, btn, b19a0):
    """The balance push: 0, +1 or -1 (0x4da8f0..0x4da96e)."""
    if sc == 0.0 and sy == 0.0:
        b19a0 = 0
    if (btn & BTN_F and b19a0) or -0.1 <= sc <= 0.1:
        return 0, b19a0
    return (1 if sc > 0.1 else -1), b19a0


def balance_step(B, d, h, beach, rnd_sign=None, session_a0=1):
    """FUN_004db640(d, h) on the balance object B = [value, rate, clock, period],
    in float32 as the x87 code stores it. rnd_sign: the LCG draw's sign when
    the value is 0 (ORACLE-FED; None = +). session_a0: the word
    [[0x71bff4]+0xa0]; the softer pair is used only when it is 0 on level 0xc
    (it reads 1 in free surf, REAL_TAP.md; the recordings agree, TUBE.md 3)."""
    c = consts()
    v, r, t, T = (f32(x) for x in B)
    t = f32(t + f32(h))
    ratio = f32(t / T)
    if ABLATE == "soft":
        session_a0 = 0
    soft = session_a0 == 0 and beach["level"] == LEVEL_INDOOR
    k, m = (c.k_indoor, c.m_indoor) if soft else (c.k_def, c.m_def)
    k = f32(k); m = f32(m); h = f32(h)
    if v == 0:
        v = f32(ratio * f32(0.7) * k * h)
        if rnd_sign is not None and rnd_sign < 0:
            v = -v
    r = f32(ratio * f32(0.7) * h * f32(0.5) * f32(d) * k + r)
    a = f32(abs(v) * f32(10.0) * m * h)
    r = f32(r - a) if r <= 0 else f32(a + r)
    v = f32(f32(beach["col87"]) * r * f32(c.bal_gain) * h + v)
    return [float(v), float(r), float(t), float(T)]


def crash_after(bal, state, ny, beach, stance):
    """The crash tests after the balance (0x4da97c..0x4daacd): returns a crash
    code, 'b1830' for the normal test (FUN_004b1830(0) gives the code), or None."""
    c = consts()
    if bal > 1.0:
        return 0x12 - (1 if stance else 0)
    if bal < -1.0:
        return 0x11 + (1 if stance else 0)
    c40, c41 = beach["col40"], beach["col41"]
    if state != 0x4e or not c40:
        if (c40 and ny < c.ny_col40) or (c41 and ny < c.ny_col41) or (not c40 and not c41 and ny < c.ny_neither):
            return "b1830"
    return None


def thrust_choice(sy, btn, b19a0, t1974, t1990, d, T):
    """The push block (0x4daad2..0x4dac17): (thrust factor or None, momentum.x
    zeroed, pose dir iVar6, local_25 set when the level's column 40 is 0)."""
    T1, T2, T3 = T
    if (((btn & BTN_J) or sy < -0.25) and not (btn & BTN_F and b19a0)) or t1974 == 0x4d or t1990 == 0x4d:
        return 0.09, False, 1, True
    if d > T3:
        return 0.18, True, -1, False
    if d > T2:
        return None, True, 0, False
    if sy > 0.25 and not (btn & BTN_F and b19a0):
        return -0.09, False, -1, False
    return None, True, 0, False
