"""LEFTOVER.md as executable Python: the mode-2 states 0x57 (over the back,
FUN_004cf580 case 0x57, 0x4d0b8b..0x4d0d0b) and 0xf (the kick out of the
tube, case 0xf, 0x4d0993..0x4d0b86), one game frame N -> N+1, and the
board update's two branches they take (FUN_004b2480: 0xf at 0x4b3268 ->
0x4b3c35; 0x57 or zone 7 at 0x4b34b2/0x4b34c1 -> 0x4b363e).

It is a checker, not the port. It reuses limits_model (the general board
update, the crash), settle_model / air_model (the settle FUN_004d5bc0, the
launch FUN_004af8d0, the rotation driver FUN_004c7e90, board_air for the
0x12 frame) and adds:

- the mode-2 prologue as these two states meet it (LEFTOVER.md 2.1);
- the arms 0x57 and 0xf;
- FUN_004c8070(o, 5, a, T, k) (0x4c83ec..0x4c86d3), the level-out
  rotation both arms set up;
- the forces of 0xf and of 0x57 / zone 7 (other than state 0x11).

Inputs. From record N: every field the arms and the board update read
(state, base, mode, mode_copy, zone, normal, airborne, the rotation object
0x184c.., the settle clock 0x1960/0x1964, the body, node2, stats). From
record N+1: stick, buttons and h (the step's own inputs). The clip test of
0xf (FUN_004cd070) reads record N's animation controller (`timers`).
ORACLE-FED, from record N+1, only inside limits_model.board_general: the
wave query's outputs (solved point, normal, water velocity, zone, surface
point, s2, tube_refused, break flags). They feed the position, momentum,
rows and the board-update crash test (0x57 -> 0x54). The exit test of 0x57
reads record N's normal and zone (the previous frame's query), not N+1's.
"""
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, CHECKS)
sys.path.insert(0, os.path.join(CHECKS, "air"))
sys.path.insert(0, os.path.join(CHECKS, "settle"))
import limits_model as lm  # noqa: E402
import air_model as am  # noqa: E402
import settle_model as sm  # noqa: E402

f32 = np.float32
X = np.array([1.0, 0.0, 0.0])         # 0x6e6814 (static initializer 0x4a9e10)
UP = np.array([0.0, 1.0, 0.0])        # 0x6e7030 (0x4a9e40)
Z = np.array([0.0, 0.0, 1.0])         # 0x6e91e0
EXIT_TILT = f32(0.65)                 # 0x633020: 0x57's exit, -(Z . normal) > 0.65
EXIT_ZONES = (2, 0xf, 0x10)           # 0x4d0c8f..0x4d0c9c
FACE_BACK = -0.5                      # 0x6322bc: 0xf's set-up only when Z . nose > -0.5
LEVEL_K = 0.11936620622873306         # 0x633878 (f32 0x3df47645): type 5's duration per radian, x the last arg
WATER_K = 0.6                         # 0x62e478: 0x57 / zone 7 keel and drag on 0.6 w
BTN_F, BTN_J = 1, 2
GATE = sm.GATE_ZONES                  # FUN_004cdc80
HANDOVER = {2: (0x4a, 0x1c, 0x3d, 0x32, 0x24, 0x53, 0x47, 0x57, 0xe, 0x5, 0x6),
            3: (0x54,), 6: (0x58, 0x12)}


class Lo(am.Air):
    """am.Air plus the words the mode-2 prologue writes on these states."""

    def __init__(s, rec, k):
        super().__init__(rec, k)
        P = rec.P[k]
        s.f1848 = s.f(0x1848)
        s.clip2 = int(np.frombuffer(P[0x216:0x218].tobytes(), np.int16)[0])
        for o in (0x15b0, 0x45f, 0x460, 0x461):
            s.bytes_[o] = int(P[o])
        s.b15b0 = int(P[0x15b0])
        s.done = False
        s.chain = None


# ---------------------------------------------------------------------------
# FUN_004c8070(o, 5, a, T, k): the level-out rotation (0x4c83ec..0x4c86d3)

def acos_entry(i):
    """Entry i of the acos table 0x6d21c8, built by FUN_004a35a0: x = (i -
    0x2000) * 2^-13 (0x633004), the CRT acos FUN_006087f0 -> FUN_0060880d.
    FUN_0060d9d5 keeps the caller's precision bits (0x300) of the control
    word, so with the FPU at 24 bits (1+x)(1-x) and FSQRT round to f32;
    FPATAN then gives atan2(sqrt, x), stored as f32 (0x4a35cd). 1237 of the
    16385 entries are 1 ulp off f32(acos(x))."""
    x = (i - 8192) / 8192.0
    p = f32(f32(1.0 + x) * f32(1.0 - x))
    return f32(math.atan2(float(f32(math.sqrt(float(p)))), x))


def level_setup(s, T, k):
    """Type 5 on the rotation object P+0x184c: yaw the nose (node2 row 2 made
    horizontal) round to the horizontal direction T. theta = acos(T . f_h)
    from the table 0x6d21c8; sign +1 when (f_h x T) . u <= 0 (u = node2 row
    1), else -1; axis := sign u; o[10] (0x1874) := |theta| * K * k, K the
    f32 0x3df47645 at 0x633878 (0.119366206, not f32(0.11936621));
    rate := theta / o[10] * 180/pi (0 when theta == 0); type 5, count 0,
    clock 0, button clock 0, active 1. The argument a (0x4d0c0c: 1.0,
    0x4d0b49: 0.8) is not read by type 5."""
    # The FPU runs at 24-bit precision: every step rounds to f32.
    f = [f32(x) for x in s.node_rows[2]]
    d = f32(f32(f32(f[2] * f32(0.0)) + f32(f[1] * f32(1.0))) + f32(f[0] * f32(0.0)))
    f = [f[0], f32(f[1] - d), f[2]]
    q = f32(f32(f32(f[0] * f[0]) + f32(f[1] * f[1])) + f32(f[2] * f[2]))
    if q > f32(f32(1e-5) * f32(1e-5)):
        r = f32(f32(1.0) / f32(math.sqrt(q)))
        f = [f32(x * r) for x in f]
    T = [f32(x) for x in T]
    c = f32(f32(f32(T[2] * f[2]) + f32(T[1] * f[1])) + f32(T[0] * f[0]))
    c = max(f32(-1.0), min(f32(1.0), c))
    i = int(f32(c + f32(1.0)) * f32(8192.0))
    th = acos_entry(i)                                    # table[trunc((c + 1) 8192)]
    u = [f32(x) for x in s.node_rows[1]]
    cr = [f32(f32(T[2] * f[1]) - f32(T[1] * f[2])), f32(f32(f[2] * T[0]) - f32(T[2] * f[0])),
          f32(f32(T[1] * f[0]) - f32(f[1] * T[0]))]
    dot = f32(f32(f32(cr[2] * u[2]) + f32(cr[1] * u[1])) + f32(cr[0] * u[0]))
    s.rsign = 1.0 if dot <= 0.0 else -1.0
    s.raxis = s.rsign * np.array(u, float)
    dur = f32(f32(abs(th) * f32(LEVEL_K)) * f32(k))
    s.rtab[5] = float(dur)
    deg = f32(f32(180.0) / f32(math.pi))
    s.rrate = 0.0 if th == 0.0 else float(f32(f32(th / dur) * deg))
    s.rtype = 5; s.rc = 0; s.rt = 0.0; s.r2 = 0.0; s.bytes_[0x1878] = 1
    th = float(th)
    return th


def flight_time2(s):
    """2 FUN_004b5e80() (0x4b5e80..0x4b5ec4) with the FPU at 24-bit precision:
    every x87 result rounds to an f32 mantissa."""
    a = f32(f32(1.0) / f32(s.mass))
    k = f32(f32(f32(20.0) * a) * f32(-0.72))
    if k == 0.0:
        return 0.0
    t = f32(f32(a * f32(s.mom[1])) * f32(f32(-1.0) / k))
    return float(f32(t + t))


def c8f00(s):
    """FUN_004c8f00: 0x1814, 0x1818 := -1."""
    s.i1814 = s.i1818 = -1


def set_clip(s, clip, clip2):
    s.clip = clip; s.clip2 = clip2; s.clip_set = True


BTN_SPIN = 0x30                       # controls 0xbc / 0xbf (air.rs BTN_SPIN_LEFT/RIGHT)


def driver(s, h, buttons):
    """FUN_004c7e90(P+0x184c, h) (0x4c7e90..0x4c8064), as am.autorot_step but
    with the spin keys read from the recorded buttons (bits 4, 5)."""
    if not s.bytes_[0x1878]:
        return None
    held = bool(buttons & BTN_SPIN)
    typ = s.rtype
    h_ = h

    def off():
        s.bytes_[0x1878] = 0; s.rc = 0
    if typ < 4 and not held and f32(0.2) < f32(s.r2):
        off(); return "rotation %d ended (released)" % typ
    s.r2 = float(f32(f32(h) + f32(s.r2))) if held else 0.0
    dur = s.rtab[typ] if 0 <= typ <= 5 else 0.0
    rate = s.rrate
    if typ < 4:
        st = am.stat(s, 2)
        if st > 0.0:
            dur = float(f32(dur / st)); rate = float(f32(st * rate))
    if f32(dur) < f32(s.rt):
        c = s.rc - 1; s.rc = c
        if c == 0:
            if typ > 3 or not held:
                off(); return "rotation %d ended" % typ
            s.rc = 1
        elif typ > 3:
            off(); return "rotation %d ended" % typ
        s.rt = 0.0
    v = float(f32(f32(h) + f32(s.rt))); s.rt = v
    if dur < v and typ < 4 and s.rc > 1:
        h_ = float(f32(dur - f32(v - h)))
    deg = float(f32(f32(rate) * f32(s.rsign) * f32(h_)))
    rad = float(f32(f32(deg) * f32(0.017453294)))
    if typ < 5:
        am.spin_add(s, rad)
    if not s.wiped:
        am.turn_rows(s, (0.0, 1.0, 0.0), float(f32(f32(math.pi) * f32(1 / 180.0) * f32(deg))))
    return "rotation %d %.3f deg" % (typ, deg)


# ---------------------------------------------------------------------------
# The mode-2 prologue on 0x57 / 0xf (0x4cf580..0x4cfe81)

def prologue2(s, inp, h, path):
    """Returns None to go on to the switch, or a hand-over string when the
    frame leaves these states in the prologue."""
    btn, prev, sx, sy = inp
    if s.mode_copy != 2:
        path.append("prologue: mode changed (resets not modelled)")
        return "unmodelled"
    s.b15b0 = 1
    for o in (0x45f, 0x460, 0x461):
        s.bytes_[o] = 0
    if s.state == 0xf and (prev & BTN_F) and not (btn & BTN_F):
        # The jump test (TAKEOFF.md 5.3) runs only on an F release; its
        # exclusions are 2 and 0x57, so 0xf can jump. Not modelled here.
        path.append("prologue: F released in 0xf (jump test not modelled)")
        return "unmodelled"
    # FUN_004cdc80 (0x4cfd39): grounded in zones 7, 0x10, 8, 2, 0xf.
    if not s.air and s.zone in GATE and not (s.break_45_N and s.state == 0xe):
        if s.state != 0x57:
            path.append("prologue: gate -> 0x57")
        s.state = 0x57; s.bytes_[0x15d8] = 0; s.b15d8 = 0; s.bytes_[0x1827] = 0
        c8f00(s); s.mode = 2
    # The upside-down test (0x4cfd4e): node2 up and the normal both down.
    if s.node_rows[1][1] < 0 and s.normal[1] < 0:
        if s.zone in (1, 0xf, 9, 0x10):
            code = lm.b1830_code(s, lm.beach_constants(s._beach))
            lm.crash(s, code, s.normal)
            path.append("prologue: upside down, crash %#x" % code)
            return "chain"
        if s.state not in (0xe, 0x57, 2):
            s.bytes_[0x15d8] = 0; s.b15d8 = 0; s.bytes_[0x1827] = 0
            s.state = 0x58; s.mode = 6; c8f00(s)
            path.append("prologue: upside down -> 0x58")
            return "chain"
    if s.b1a04:
        s.bytes_[0x15d8] = 0; s.b15d8 = 0; s.bytes_[0x1827] = 0
        s.state = 0x24; s.mode = 2
        path.append("prologue: 0x1a04 -> 0x24")
        return "chain"
    # FUN_005c25b0 (the wave's life, 2.5 s): the wave region is not loaded.
    s.f1848 = 0.0 if sy < -0.85 else float(f32(f32(s.f1848) + f32(h)))
    return None


# ---------------------------------------------------------------------------
# The arms

def arm57(s, h, mk, path):
    """case 0x57 (0x4d0b8b..0x4d0d0b)."""
    if s.base != 0x57:
        # First pass: FUN_004f4300 (an event on P+0x1008), the clip 0x10f
        # (blend 0.3, flag 1), FUN_004ccdf0(0x69, 0.3, 1), FUN_004aefb0(4, 0,
        # h, 4.5), steer_mode := 0, the level-out toward -Z over 1.5 x,
        # settle clock 0, settle time 1.
        set_clip(s, 0x10f, 0x69)
        lm.turn(s, 4, 0.0, h, lm.beach_constants(s._beach))
        s.sm = 0
        th = level_setup(s, -Z, 1.5)
        s.f1960 = 0.0; s.f1964 = 1.0
        path.append("0x57 first pass (theta %.3f)" % th)
    s.base = 0x57
    # 0x4d0c42: -(Z . normal) > 0.65, or zone 2, 0xf, 0x10 (record N's).
    tilt = -(Z[0] * s.normal[0] + Z[1] * s.normal[1] + Z[2] * s.normal[2])
    if tilt > EXIT_TILT or s.zone in EXIT_ZONES:
        s.state = 0x12; s.mode = 6; s.bytes_[0x461] = 1
        am.launch(s, mk, path)
        s.air_T = flight_time2(s)
        path.append("0x57 -> 0x12 (tilt %.3f, zone %d)" % (tilt, s.zone))
    s.done = True
    # FUN_004d5bc0(1, h, 1 | 4): body rows toward level, then copied to the
    # board node P+0xe18 (FUN_0048f4b0).
    am.settle(s, 1, h)
    s.node_rows = s.Rm.copy()


def arm0f(s, h, ctx, path):
    """case 0xf (0x4d0993..0x4d0b86)."""
    if s.base != 0xf:
        set_clip(s, 0x15, 0)
        ctx["clip"] = None                 # a new clip: not ended this frame
        f = s.node_rows[2]
        if Z[0] * f[0] + Z[2] * f[2] + Z[1] * f[1] > FACE_BACK:
            x = X if float(f[0] * X[0] + X[1] * f[1] + X[2] * f[2]) > 0.0 else -X
            t = x - Z
            q = float(t @ t)
            if q > 1e-10:
                t = t / math.sqrt(q)
            th = level_setup(s, t, 1.0)
            path.append("0xf first pass, level-out theta %.3f" % th)
        else:
            path.append("0xf first pass, nose back: no level-out")
    s.base = 0xf
    if s.clip_set:
        s.done = True                      # the clip set this frame has not ended
        return
    clip = ctx.get("clip")
    if clip is None:
        ctx["clip_unknown"] = True         # no timers region in the file
        return
    if lm.clip_finished(clip):
        c8f00(s); s.state = 0x4a
        s.chain = "0x4a"
        path.append("0xf clip ended -> 0x4a (chain)")
        return
    s.done = True


# ---------------------------------------------------------------------------
# The forces (FUN_004b2480, 0x4b30e4..0x4b3cb0) for 0xf and 0x57 / zone 7

_lm_forces = lm.forces


def forces(s, F0, local, c, r, lip, w, zone, h, beach, mk, box, notes):
    if s.state == 0xf:
        # 0x4b3268 -> 0x4b3c35: f0 + the boundary push + M+0x1c (0 here),
        # the lip clamp, the scale. No keel, drag, pump or forward assist.
        f = F0 + lm.boundary(s, local, mk, box)
        if lip and f[2] > 0:
            f = f.copy(); f[2] = 0.0
        return f * am.stat(s, 1) * beach["scale"]   # FUN_004c8d20(1), with the 0x1574 bonus
    if s.state == 7 or s.mode == 4 or not (s.state == 0x57 or zone == 7):
        return _lm_forces(s, F0, local, c, r, lip, w, zone, h, beach, mk, box, notes)
    if s.state == 0x11:
        notes.append("zone-7 keel of state 0x11 (0x4b366b) not modelled")
        return _lm_forces(s, F0, local, c, r, lip, w, zone, h, beach, mk, box, notes)
    f = F0 + lm.boundary(s, local, mk, box)
    sg = 0.0
    if not s.wiped and not (c[1] > 0) and s.mode != 4:
        sg = -1.0 if s.sy < 0 else (1.0 if s.sy > 0 else 0.0)
    # 0x4b363e / 0x4b386e: vr and the keel from 0.6 w.
    wa = WATER_K * np.asarray(w, float)
    keel = (wa - c * float(wa @ c)) * -beach["keel"]
    vr = wa
    # 0x4b3900..0x4b39c3: gravity off the board's up u; when it points +z,
    # the force loses twice that part.
    g = beach["grav"]
    Gy = -g * s.mass
    u = s.node_rows[1]
    q = u[1] * Gy
    gp = np.array([-u[0] * q, Gy - u[1] * q, -u[2] * q])
    if gp[2] > 0.0:
        f = f - 2.0 * gp
    # 0x4b39c7: the body's mom.z := min(mom.z, 0).
    if s.mom[2] > 0.0:
        s.mom = s.mom.copy(); s.mom[2] = 0.0
    l60 = min(1.0, 0.95 / (beach["drag"] * h)); l74 = min(1.0, 0.95 / (beach["keel"] * h))
    f = f + keel * l74 + vr * l60 * -beach["drag"] + c * -(sg * beach["pump"])
    if zone in (4, 0xe) and s.mode in (2, 5):
        f = f + np.array([0, 0, 5.0])
    elif r[1][1] > 0.966 and s.mode != 4:
        f = f + Z
    if lip and f[2] > 0:
        f = f.copy(); f[2] = 0.0
    return f * am.stat(s, 1) * beach["scale"]   # FUN_004c8d20(1), with the 0x1574 bonus


# ---------------------------------------------------------------------------
# One frame

def markers(rec, k):
    return am.markers(rec, k)


def step(rec, k, beach=None, s=None, carry=False):
    """Predict record k+1 from record k (state 0x57 or 0xf, mode 2), or from
    the carried state s (free run). Returns (s, o, path, status): 'full'
    (no ORACLE-FED read), 'board-oracle' (the general board update read
    record k+1's query outputs), 'chain' (the frame goes on in another
    family's arm), 'no-clip', 'unmodelled'."""
    beach = beach or lm.beach_constants(rec.beach)
    s = Lo(rec, k) if s is None else s
    s._beach = rec.beach
    o = Lo(rec, k + 1)
    H1 = rec.H[k + 1]
    h = float(H1[2]); sx = float(H1[4]); sy = float(H1[5])
    inp = (int(H1[6]), int(rec.H[k, 6]), sx, sy)
    s.sy = sy; s.push = 0.0; s.clip_set = False
    mk = markers(rec, k)
    path = []
    ctx = {"clip": rec.track(k) if rec.T is not None else None}
    entry = (s.mode == 2 and s.state not in (0x57, 0xf) and not s.air and s.zone in GATE
             and s.state != 0xe)
    if s.mode != 2 or (s.state not in (0x57, 0xf) and not entry):
        return s, o, ["not 0x57/0xf"], "unmodelled"
    if entry:
        # A mode-2 record whose prologue gate (FUN_004cdc80) puts it in 0x57:
        # the prologue's tests before the gate (the jump test, the 0x1958
        # clock) are not modelled for the old state.
        path.append("entry from %#x by the gate" % s.state)
    r = prologue2(s, inp, h, path)
    if r is not None:
        return s, o, path, r
    if s.state == 0x57:
        arm57(s, h, mk, path)
    else:
        arm0f(s, h, ctx, path)
        if ctx.get("clip_unknown"):
            return s, o, path, "no-clip"
        if s.chain:
            return s, o, path, "chain"
    note = driver(s, h, inp[0])
    if note:
        path.append(note)
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    s.break_45 = o.break_45
    if s.state == 0x12:
        am.board_air(s, h, beach, path)
        return s, o, path, "full"
    bx = rec.box(k + 1)
    bctx = dict(ratio=0.8, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
    lm.forces = forces
    rows = s.Rm.copy()
    lean0, sm0, amt0, lmax0, lrate0 = s.lean, s.sm, s.amount, s.lmax, s.lrate
    try:
        lm.board_general(s, o, h, beach, mk, rec.box(k), path, bctx)
    finally:
        lm.forces = _lm_forces
    # The lean step (0x4b4b52..) in f32 steps (limits_model works in f64).
    tgt = {5: -(f32(amt0) * f32(lmax0)) * f32(lm.DEG), 4: f32(amt0) * f32(lmax0) * f32(lm.DEG)}.get(sm0, f32(0.0))
    s.lean = float(f32(f32(f32(f32(f32(tgt) - f32(lean0)) * f32(lrate0)) * f32(h)) + f32(lean0)))
    if not s.air and (s.state in (0x57, 7) or s.zone == 7):
        # 0x4b4a31..0x4b4a48: in 0x57, state 7 or zone 7 the orientation
        # rebuild does not write the body rows (FUN_004b0750 skipped).
        s.Rm = rows
        lm.node_from_body(s)
    if "crash" in bctx:
        path.append("crash:board %#x" % bctx["crash"])
        if s.state == 0x54 and s.mode == 3:
            am.c8f10(s)
            s.f1960 = 0.0; s.f1964 = 0.3
    return s, o, path, "board-oracle"
