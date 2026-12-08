"""SETTLE.md as executable Python: the mode-5 handler FUN_004ce8a0 for the
settle state 0x23 (arm 0x4ce96a), with the pieces a frame that starts in
0x23 can chain into in the same frame.

What it models, all read from kspsOLD.exe (SETTLE.md section 2):
- the mode-5 prologue (0x4ce8a0..0x4ce94a): 0x1950, the mode-entry resets,
  0x1924/0x1920 := -1, mode_copy := 5, FUN_004cdc80 (zone gate -> 0x57);
- the 0x23 arm (0x4ce96a..0x4ced9b);
- the 0x2f arm (0x4ced9e), the J re-pick, which 0x23 enters with J and a
  stick and which enters 0x23 when the stick is released;
- the J-held branch of the 0x1d (0x4ceee2) and 0x3e (0x4cf148) arms, the
  tail of 0x23 -> 0x2f -> 0x1d/0x3e (lane B's states: JTURN.md governs);
- the mode-6 arms 0x25 (0x4d528e) and 0x12 (FUN_004d48d0 case 0x12) only
  to the record: their field writes and "the frame ends there". The clip
  tests that could move them on in the same frame (FUN_004cd070,
  FUN_004cd150) are taken as "not yet" (the clip was set this frame).

The board update after the state machine is limits_model.board_general
(RIDER_STEP.md section 3, general path), fed as every other checker feeds
it: record N+1's query outputs (ORACLE-FED, the wave query black box).
The 0x23 handler itself reads nothing from record N+1 except the step's
own inputs (J, stick_x, stick_y, h).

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

# Inputs::buttons bits (tap_real.BUTTON_CONTROLS)
BTN_F, BTN_J, BTN_G, BTN_C = 1, 2, 4, 8

# Constants of the image (SETTLE.md section 5)
HALF = 0.5             # 0x669f34
AIR_HEIGHT = 0.05      # 0x62e5ac, added to the push factor
NOSE_UP = 0.174        # 0x633634 (f32 0.17399999)
UP_HELD = -0.95        # 0x6338e0 (double)
TIMER_FLOOR = -0.5     # 0x6322bc
KICK = 2.0             # 0x669fa8, the 0xf exit's impulse -2 (0,0,1) mass
RATE_K = 4.5           # 0x40900000 pushed to FUN_004aefb0
E_ZONES_A = (5, 0xc, 0xb, 3, 0)   # first 0x12 test (nose up)
E_ZONES_B = (0, 5, 0xc)           # second 0x12 test (along the jump axis)
GATE_ZONES = (7, 0x10, 8, 2, 0xf)  # FUN_004cdc80


class Settle(lm.State):
    """lm.State plus the words the mode-5 arms read and write."""

    def __init__(s, rec, k):
        super().__init__(rec, k)
        P = rec.P[k]
        s.f1930 = s.f(0x1930); s.f1950 = s.f(0x1950)
        s.b15b0 = int(P[0x15b0])
        s.cls = s.i(0x15b8); s.cls_prev = s.i(0x15bc); s.chg = s.i(0x15c0)
        s.lstep = s.i(0x15c4); s.z15d0 = s.i(0x15d0); s.z15d4 = s.i(0x15d4)
        s.b1913 = 0                       # cleared by the driver every frame
        s.bytes_ = {o: int(P[o]) for o in (0x460, 0x45f, 0x461, 0x1827, 0x15d8)}
        s.i1924 = s.i(0x1924); s.i1920 = s.i(0x1920)
        s.e = s.f(0xe0c, 3)
        s.M[4] = s.f(0x36c + 4)
        for o in (0xc4, 0xc8):
            s.M[o] = s.f(0x36c + o)
        s.break_45_N = s.break_45         # record N's 0x474/0x478 (handler time)
        s.i1960 = s.i(0x1960); s.f1964 = s.f(0x1964)
        s.done = False


def bucket(x):
    """FUN_004cd180."""
    if x > 0:
        return 1 if x < 0.25 else (2 if x < 0.75 else 3)
    if x == 0:
        return 0
    return -1 if x > -0.25 else (-2 if x > -0.75 else -3)


def lean_step(s):
    """FUN_004cd220: 9 lean / (lean_max deg), +-1, truncated, clamped to 9."""
    v = 9.0 * s.lean / (s.lmax * lm.DEG)
    v = v + 1.0 if v > 0 else v - 1.0
    return max(-9, min(9, int(v)))


def classify(s, btn, prev, sx):
    """FUN_004cd8c0 (RIDER_STEP.md section 2, helpers)."""
    s.z15d0 = s.z15d4; s.z15d4 = s.zone; s.cls_prev = s.cls
    held = lambda b: bool(btn & b)
    edge = lambda b: bool((btn ^ prev) & b)
    stick = sx != 0.0
    if held(BTN_G) and (edge(BTN_F) or (stick and held(BTN_F))):
        c = 5
    elif held(BTN_G):
        c = 2
    elif edge(BTN_J) or (stick and held(BTN_J)):
        c = 0xe
    elif s.b1913:
        c = 7
    elif edge(BTN_C) or (stick and held(BTN_C)):
        c = 0xf
    elif edge(BTN_F) or (stick and held(BTN_F)):
        c = 4
    elif stick:
        c = 1
    else:
        c = s.cls
    s.cls = c; s.b1913 = 0
    left = s.z15d0 == 0xe and s.z15d4 != 0xe and not (7 <= s.man <= 0xd) and c not in (4, 5)
    if c == s.cls_prev and not left:
        s.chg = 0
    else:
        s.man = 0; s.lmax = s.M[0x34]; s.e0 = s.M[0x38]; s.chg = 1


def row2(s):
    """(0,0,1) through the board node's world matrix (FUN_0059a1c0 on
    *(P+0xd24)+0x4c): row 2 of record N's node2 region (RIDER_STEP.md 4)."""
    return s.node_rows[2]


def nrm(v):
    """FUN_00402630: normalise unless the squared length is <= 1e-10."""
    q = float(v @ v)
    return v / math.sqrt(q) if q > 9.9999994e-11 else v


def kick(s):
    """The 0xf exit (0x4cec53 / 0x4ced15): state 0xf, mode 2, momentum
    += -2 (0,0,1) mass, steer_mode 0, done."""
    s.state = 0xf; s.mode = 2
    s.mom = s.mom.copy(); s.mom[2] += -KICK * s.mass
    s.sm = 0; s.done = True


def past_marker_d(s, mk):
    """FUN_004cd410: (body - marker 0xd) . (marker 0xe - marker 0xd) > 0."""
    d, e = mk[0xd], mk[0xe]
    return float((s.pos - d) @ (e - d)) > 0.0


def prologue5(s, h):
    """0x4ce8a0..0x4ce94a. Returns True when FUN_004cdc80 took the frame
    elsewhere (state 0x57, mode 2, no done)."""
    if s.f1950 >= 0.0:
        s.f1950 = float(f32(f32(s.f1950) + f32(h)))
    if s.mode_copy != 5:
        s.f1950 = 0.0 if s.sm in (1, 2) else -1.0
        for o in (0x460, 0x45f, 0x461, 0x1827, 0x15d8):
            s.bytes_[o] = 0
    s.i1924 = -1; s.i1920 = -1
    s.mode_copy = 5
    if not s.air and s.zone in GATE_ZONES and not (s.break_45_N and s.state == 0xe):
        s.state = 0x57; s.mode = 2; s.bytes_[0x15d8] = 0; s.bytes_[0x1827] = 0
        return True
    return False


def arm23(s, inp, h, beach, mk, path):
    """The 0x23 arm, 0x4ce96a..0x4ced9b."""
    btn, prev, sx, sy = inp
    if s.zone == 0xa:
        p = HALF; path.append("br:push zone 0xa")
    else:
        p = float(f32(f32(row2(s)[2]) * f32(HALF) + f32(AIR_HEIGHT)))
    s.push = float(f32(f32(p) * f32(s.M[4])))
    s.b15b0 = 1; s.man = 1; s.lmax = s.M[0x3c]; s.e0 = s.M[0x40]
    if s.base != s.state:
        path.append("clip 7")           # FUN_004ccdf0(0,.2,0,0); FUN_004ccc70(7,.2,1,0,0)
    s.base = s.state
    J = bool(btn & BTN_J)
    prone = s.sm in (1, 2)
    if J:
        if not prone and sx != 0.0:
            s.state = 0x2f; path.append("br:J+stick -> 0x2f"); return   # chains (no done)
        if not prone:
            lm.turn(s, 5, 0.0, h, beach, RATE_K)
            s.done = True; path.append("br:J -> stay"); return           # stays 0x23
        if s.f1930 < TIMER_FLOOR:
            kick(s); path.append("br:0xf 0x1930 < -0.5"); return
        if not s.break_45_N:
            s.f1930 = float(f32(f32(s.f1930) - f32(h)))
        if past_marker_d(s, mk):
            kick(s); path.append("br:0xf past marker 0xd"); return
        s.done = True; path.append("br:J prone -> stay"); return
    target = 0x25
    if not prone and s.zone in E_ZONES_A:
        v = row2(s)
        a = nrm(np.array([v[0], v[1], 0.0]))
        if a[1] > NOSE_UP:
            target = 0x12; path.append("br:0x12 nose up")
        elif s.zone in E_ZONES_B:
            b = nrm(np.array([v[0], 0.0, v[2]]))
            if float(b @ s.e) > NOSE_UP:
                target = 0x12; path.append("br:0x12 along the jump axis")
    if target == 0x25 and sy <= UP_HELD:
        s.state = 0x4a; s.mode = 2; s.done = True; path.append("br:Up -> 0x4a"); return
    if target == 0x25:
        path.append("br:-> 0x25")
    s.push = 0.0                                  # M+0x18 := M+4 * 0
    if prone:
        s.bytes_[0x460] = 1; s.bytes_[0x45f] = 1
    s.state = target; s.mode = 6                  # chains (done := 0)


def arm2f(s, inp, h, beach, path):
    """The 0x2f arm, 0x4ced9e: the J re-pick."""
    btn, prev, sx, sy = inp
    s.base = 0x2f
    if sx == 0.0:
        s.state = 0x23; return                    # chains
    s.man = 1; s.lmax = s.M[0x3c]; s.e0 = s.M[0x40]
    s.sc = max(-1.0, min(1.0, sx))
    b = bucket(s.sc)
    s.lstep = lean_step(s)
    s.state = 0x1d if b < 0 else 0x3e             # chains


def arm1d3e_j(s, inp, h, beach, path):
    """The J-held branch of 0x1d (0x4ceee2) and 0x3e (0x4cf148)."""
    btn, prev, sx, sy = inp
    st = s.state
    s.base = st; s.done = True
    s.push = float(f32(f32(HALF) * f32(s.M[4])))
    if not (btn & BTN_J):
        path.append("unmodelled: %#x with J released (JTURN.md)" % st)
        return False
    b = bucket(s.sc)
    if st == 0x1d:
        if b > -1 or lean_step(s) != s.lstep:
            s.state = 0x2f
        else:
            classify(s, btn, prev, sx)
            if s.chg:
                s.state = 0x2f
    else:
        if b < 1 or lean_step(s) != s.lstep:
            s.state = 0x2f
        else:
            classify(s, btn, prev, sx)
            if s.chg:
                s.state = 0x32; s.mode = 2
    s.sc = max(-1.0, min(1.0, sx)); s.sa = abs(s.sc)
    lm.turn(s, 5 if st == 0x1d else 4, s.sa, h, beach, RATE_K)
    return True


def arm6(s, path):
    """Mode 6 to the record: prologue (0x38 := 6, 0x15b0 := 1) and the
    0x25 / 0x12 arm's own writes; the clip test is taken as 'not yet'."""
    s.mode_copy = 6; s.b15b0 = 1
    st = s.state
    s.i1960 = 0; s.f1964 = 0.5 if st == 0x25 else 1.0
    s.man = 0x12; s.lmax = s.M[0xc4]; s.e0 = s.M[0xc8]
    s.base = st; s.done = True
    path.append("mode 6 %#x (clip test assumed false)" % st)


def handler(s, inp, h, beach, mk, path):
    """The driver loop from a mode-5 record. Returns False when the frame
    reaches a handler this model does not follow."""
    for _ in range(8):
        s.push = 0.0                              # the driver, every pass
        if s.mode == 5:
            if prologue5(s, h):
                path.append("br:0x57 gate (mode-2 handler not modelled)")
                return False
            if s.state == 0x23:
                arm23(s, inp, h, beach, mk, path)
            elif s.state == 0x2f:
                arm2f(s, inp, h, beach, path)
            elif s.state in (0x1d, 0x3e):
                if not arm1d3e_j(s, inp, h, beach, path):
                    return False
            else:
                path.append("mode 5 state %#x" % s.state); return False
        elif s.mode == 6 and s.state in (0x25, 0x12):
            arm6(s, path)
        else:
            path.append("mode %d state %#x not modelled" % (s.mode, s.state)); return False
        path.append("%#x/%d" % (s.state, s.mode))
        if s.done:
            return True
    path.append("loop cap"); return False


# Recordings with a wave2 region, one per level: the coverage recordings have
# none, so their markers and grid box are borrowed from these (SETTLE.md 6).
BORROW = {"SEBASTIAN": "query_sebastian_1", "TRESTLES": "query_trestles_1",
          "INDOOR": "query_wavehouse_1"}


def borrow_wave(rec, cache=None):
    """Fill a recording's empty wave2 subset (markers, grid box, WAVEDATA)
    from the first record of the same level's query recording. Markers are
    built at level load (RIDER_STEP.md 4); in each borrowed recording their
    x and z and the grid box are constant over every record (only the y of
    markers 0x35..0x39 moves, by < 0.11). Returns the borrowed file's stem,
    or None when the recording has its own wave2."""
    if rec.W2[:, 0x60:0x60 + 0x740].any():
        return None
    stem = BORROW[rec.beach]
    src = lm.load(os.path.join(lm.SNAPS, stem + ".snap"), cache)
    rec.W2 = np.repeat(src.W2[:1], len(rec.W2), axis=0)
    return stem


def markers(rec, k):
    mk = lm.markers(rec, k)
    for i in (0xd, 0xe):
        mk[i] = rec.marker(i, k)
    return mk


def step(rec, k, beach=None, s=None):
    """Predict record k+1 from record k (state 0x23 or 0x2f, mode 5; or a
    mode-2 0x4a record whose next frame has J held, the entry).
    Returns (s, o, path, modelled)."""
    beach = beach or lm.beach_constants(rec.beach)
    s = Settle(rec, k) if s is None else s
    o = Settle(rec, k + 1)
    H1 = rec.H[k + 1]
    h = float(H1[2]); sx = float(H1[4]); sy = float(H1[5])
    inp = (int(H1[6]), int(rec.H[k, 6]), sx, sy)
    s.sy = sy
    mk = markers(rec, k)
    path = []
    if s.mode == 2 and s.state == 0x4a:
        # the 0x4a arm's J test (RIDER_STEP.md 2, 0x4d02fb); the caller
        # selects pairs where the 0x47 test cannot fire (stick_y <= 0.85).
        s.mode_copy = 2
        if inp[0] & BTN_J:
            s.state = 0x23; s.mode = 5; path.append("0x4a J -> 0x23/5")
        else:
            return s, o, ["not an entry"], False
    ok = handler(s, inp, h, beach, mk, path)
    if not ok:
        return s, o, path, False
    # The body's RK4 step, then the board update (general path).
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    s.break_45 = o.break_45
    if s.sm in (2, 6, 8) or s.state in (0x58, 0x12, 0x25):
        path.append("board: not the general path")
        return s, o, path, "state-only"
    bx = rec.box(k + 1)
    ctx = dict(ratio=0.8, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
    lm.board_general(s, o, h, beach, mk, rec.box(k), path, ctx)
    if "crash" in ctx:
        path.append("crash:board %#x" % ctx["crash"])
    return s, o, path, True
