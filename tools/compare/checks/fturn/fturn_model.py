"""FTURN.md as executable Python: the F-turn states 0x29, 0x2a and their pick
state 0x30 (and the chain that reaches them), one game frame N -> N+1.

It is a checker, not the port. It reuses limits_model (the LIMITS.md /
RIDER_STEP.md board update, the turn FUN_004aefb0, the crash) and adds:

- the prologue tests that can end an F-turn (FTURN.md section 2.1): the
  F-release jump test (TAKEOFF.md 5.3), zone_exit_pending, the
  FUN_004cdc80 zone test, the upside-down test;
- the classifier FUN_004cd8c0 (RIDER_STEP.md section 2, Helpers);
- the handlers of 0x4a, 0x32, the pick states, 0x30, 0x29, 0x2a, 0x53;
- the crash test's 0x53 -> 0x30 branch (0x4b0fb3..0x4b1018).

Inputs. From record N: every handler field, the body, node2, record N's
zone, normal and surface point, the markers. From record N+1: stick, buttons
and h (the step's own inputs, SNAPSHOT.md "What a record means"). Record N's
buttons are the previous poll (button changes). ORACLE-FED, from record
N+1, only inside limits_model.board_general: the wave query's outputs
(solved point, normal, water velocity, zone, surface point, s2,
tube_refused, break flags). They feed the position, the momentum and the
board-update crash test; the handlers read none of them, but the crash test
can change the state (its zone and water velocity decide 0x53 -> 0x30).
Without wave2 (coverage files) the board update is not run: its exits are
assumed absent, not predicted.
"""
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))  # tools/compare/checks
import limits_model as lm  # noqa: E402

f32 = np.float32
BTN_F, BTN_J, BTN_G, BTN_C = 1, 2, 4, 8
FSTATES = (0x29, 0x2a)
PICKS = {0x2d: 1, 0x33: 0, 0x26: 2, 0x27: 0xf, 0x30: 4, 0x31: 5}
# The binary forms these products on the x87 (extended) and compares with the
# f32 turned_abs; rounding to f32 here differs only within one ulp.
SPIN_LIMIT = f32(f32(3.1415927) * f32(4.6))     # [0x6330e4] * [0x6338f4], 0x4d1314
SPIN_SCORE = f32(f32(3.1415927) * f32(0.33333))  # [0x6330e4] * [0x6338f0], 0x4d13a5


class In:
    """The step's inputs: record N+1's stick, buttons and h; record N's
    buttons (the previous poll)."""

    def __init__(s, rec, k):
        s.sx = float(rec.H[k + 1, 4]); s.sy = float(rec.H[k + 1, 5]); s.h = float(rec.H[k + 1, 2])
        s.b = int(rec.H[k + 1, 6]); s.pb = int(rec.H[k, 6])

    def held(s, bit): return s.b & bit != 0
    def changed(s, bit): return (s.b ^ s.pb) & bit != 0


def load_extra(s, rec, k):
    """Fields limits_model.State does not load."""
    P = rec.P[k]
    s.cls = s.i(0x15b8); s.cls_prev = s.i(0x15bc); s.cls_changed = s.i(0x15c0)
    s.czone_prev = s.i(0x15d0); s.czone = s.i(0x15d4); s.b1913 = int(P[0x1913])
    s.b1a05 = int(P[0x1a05]); s.lstep = s.i(0x15c4)
    s.b1824 = int(P[0x1824]); s.ev = s.i(0x1818); s.ev_cur = s.i(0x1814)
    s.alt = s.i(0x190c); s.clip2 = int(np.frombuffer(P[0x216:0x218].tobytes(), np.int16)[0])
    s.clip_set = False; s.clip_unknown = False; s._track = rec.track(k)
    for o in (0x44, 0x48, 0x54, 0x58, 0x5c, 0x60, 0xac, 0xb0):
        s.M[o] = s.f(0x36c + o)
    s.e = s.f(0xe0c, 3); s.surf = s.f(0xdf4, 3)
    s.m14 = rec.marker(0x14, k); s.m17 = rec.marker(0x17, k); s.m1c = rec.marker(0x1c, k)
    s.m28 = rec.marker(0x28, k)
    s.events = []
    return s


def bucket(x):
    """FUN_004cd180."""
    if x == 0:
        return 0
    a = abs(x); b = 1 if a < 0.25 else (2 if a < 0.75 else 3)
    return b if x > 0 else -b


def clamp1(x):
    return max(-1.0, min(1.0, x))


def is_trick(s):
    return 7 <= s.man <= 0xd


def classify(s, i):
    """FUN_004cd8c0 (0x4cd8c0..0x4cdb26)."""
    s.czone_prev = s.czone; s.czone = s.zone; s.cls_prev = s.cls
    st = i.sx != 0.0
    F, G, J, C = (i.held(x) for x in (BTN_F, BTN_G, BTN_J, BTN_C))
    Fe, Je, Ce = (i.changed(x) for x in (BTN_F, BTN_J, BTN_C))
    if G and (Fe or (st and F)): c = 5
    elif G: c = 2
    elif Je or (st and J): c = 0xe
    elif s.b1913: c = 7
    elif Ce or (st and C): c = 0xf
    elif Fe or (st and F): c = 4
    elif st: c = 1
    else: c = s.cls
    s.cls = c; s.b1913 = 0
    left = s.czone_prev == 0xe and s.czone != 0xe and not is_trick(s) and c not in (4, 5)
    if c == s.cls_prev and not left:
        s.cls_changed = 0
    else:
        s.man = 0; s.lmax = s.M[0x34]; s.e0 = s.M[0x38]; s.cls_changed = 1


def jump_test(s, i):
    """0x4cf6bd..0x4cfab6 (TAKEOFF.md 5.3). True when the state becomes 0xe."""
    F, G, J = i.held(BTN_F), i.held(BTN_G), i.held(BTN_J)
    Fc = i.changed(BTN_F)
    if s.has_w2:
        at = s.m17 + 1.0 * (s.m1c - s.m17)
        cl = (s.node_t - at) @ s.A < 0 and (s.node_t - s.m14) @ s.A > 0
    else:
        cl = None                       # no markers in the file: decided below from record N+1
    bl = (s.mom / s.mass) @ s.e > -1.1
    b1b = False
    if Fc and not F:
        u = s.node_rows[1]; n = lm.nz(s.e - (u @ s.e) * u)
        b1b = (s.node_t - s.surf) @ n > -2.5 and s.zone in (0, 3, 5, 0xb, 0xc)
    if s.state == 0xe and cl is not None and not cl:
        s.state = 0xf; s.events.append("prologue:0xe->0xf"); return True
    rest = bl and b1b and not F and not G and not J and s.b15d8 == 0 and Fc and s.state not in (2, 0x57)
    if rest and cl is None:
        # ORACLE-FED: without wave2 the markers 0x14/0x17/0x1c are unknown; cl is
        # taken from record N+1 (state 0xe or not). Counted by the checker.
        s.events.append("oracle:cl")
        cl = s._next_state == 0xe
    if bl and b1b and cl and not F and not G and not J and s.b15d8 == 0 and Fc and s.state not in (2, 0x57):
        s.state = 0xe; s.sm = 2; s.events.append("prologue:jump"); return True
    return False


def prologue(s, i, beach):
    """The prologue tests of FUN_004cf580 that can take the state out of the
    F-turn family. Returns True when the frame leaves this model's states."""
    if s.mode != 2:
        return True
    if jump_test(s, i):
        return True
    if not s.air and s.zone in (7, 0x10, 8, 2, 0xf):          # FUN_004cdc80
        s.state = 0x57; s.events.append("prologue:0x57"); return True
    if s.node_rows[1][1] < 0 and s.normal[1] < 0:              # upside down
        if s.zone in (1, 0xf, 9, 0x10):
            lm.crash(s, lm.b1830_code(s, beach), s.normal); s.events.append("prologue:crash"); return True
        if s.state not in (0xe, 0x57, 2):
            s.state = 0x58; s.mode = 6; s.events.append("prologue:0x58"); return True
    if s.b1a04:
        s.state = 0x24; s.events.append("prologue:0x24"); return True
    return False


def fturn(s, i, h, beach):
    """States 0x2a (0x4d12a2, side +1: stick right, turn dir 4) and 0x29
    (0x4d1427, side -1: stick left, turn dir 5). One handler with a side
    argument. Returns 'done' or 'chain' (the crash)."""
    me = s.state
    side = 1 if me == 0x2a else -1
    if s.base != me:                                   # entry (0x4d12a7 / 0x4d142c)
        s.b1a05 = 0; s.turned = 0.0; s.turned_abs = 0.0
        s.events.append("entry")
    A = f32(s.turned_abs)
    s.base = me
    if i.held(BTN_J):                                  # 0x4d1304 / 0x4d1489
        s.state = 0x3e if side > 0 else 0x1d; s.mode = 5
    elif A > SPIN_LIMIT:                               # 0x4d132b / 0x4d14b0
        code = (0x13 if side > 0 else 0x14) if not s.stance else (0x14 if side > 0 else 0x13)
        lm.crash(s, code, s.normal); s.events.append("spin crash %#x" % code)
        return "chain"                                 # done := 0 (0x4d14e4)
    else:
        b = bucket(s.sc)                               # record N's cached stick
        if b * side <= 0:
            s.state = 0x32; s.events.append("exit:stick")
        else:
            classify(s, i)
            if s.cls_changed:
                s.state = 0x32; s.events.append("exit:class %#x" % s.cls)
    # 0x4d1368 / 0x4d1518: when the start clip has ended, the looped clip
    # (FUN_004ccc70(id, 0.3, looped 1)). FUN_004cd070 reads the animation
    # controller (TAKEOFF.md 3.4): record N's track, unless 0x30 set the clip
    # in this frame (t = 0, not ended).
    start, loop = (0x10b - s.alt, 0x10d - s.alt) if side > 0 else (0x10a + s.alt, 0x10c + s.alt)
    if s.clip == start:
        if s.clip_set:
            pass
        elif s._track is None:
            s.clip_unknown = True                      # no timers region in the file
        elif lm.clip_finished(s._track):
            s.clip = loop; s.clip_set = True; s.events.append("clip loop")
    if A > SPIN_SCORE:                                 # 0x4d13a5
        if not s.b1a05:                                # 0x4d13bc: event 0x53, once per entry
            s.b1a05 = 1
            if s.ev_cur != 0x53:                       # FUN_004c8ec0(0x53)
                s.b1824 = 1; s.ev = 0x53
        else:
            # FUN_004f46a0(P+0x1008, 10, ftol(A / pi), 0): the score object's
            # half-turn count (P+0x1008 is not in the fields compared).
            s.half_turns = int(A / f32(3.1415927))
    s.sc = clamp1(i.sx); s.sa = abs(s.sc)              # FUN_004cd8a0
    lm.turn(s, 4 if side > 0 else 5, s.sa, h, beach)
    return "done"


def pick(s, i):
    """The pick states (0x30 at 0x4d11a7; the others as RIDER_STEP.md).
    Animation clip calls are left out."""
    me = s.state; s.base = me
    if i.sx == 0.0:
        s.state = 0x4a; return
    man, (lo, to) = PICKS[me], {0x2d: (0x3c, 0x40), 0x33: (0x34, 0x38), 0x26: (0x44, 0x48),
                                0x27: (0xac, 0xb0), 0x30: (0x54, 0x58), 0x31: (0x5c, 0x60)}[me]
    s.man = man; s.lmax = s.M[lo]; s.e0 = s.M[to]
    s.sc = clamp1(i.sx)
    left, right = {0x30: (0x29, 0x2a), 0x31: (0x2b, 0x2c)}.get(me, (0x1c, 0x3d))
    s.state = left if bucket(s.sc) < 0 else right
    if me == 0x30:                                     # 0x4d1214..0x4d1291
        if s.state == 0x29:
            s.clip, s.clip2 = 0x10a + s.alt, 0x66 + s.alt   # FUN_004ccc70(id, 0.175), FUN_004ccdf0(id2, 0.175)
        else:
            s.clip, s.clip2 = 0x10b - s.alt, 0x67 - s.alt
        s.clip_set = True


def repick(s, i):
    """0x32 (0x4d0f8b)."""
    classify(s, i); s.base = 0x32
    nxt = {2: 0x26, 5: 0x31, 4: 0x30, 0xe: 0x2f, 0: 0x33, 1: 0x2d, 0xf: 0x27}.get(s.cls, 0x2e)
    if nxt == 0x2f:
        s.mode = 5
    s.state = nxt


def stand(s, i, h, beach):
    """0x4a (0x4d00c7). Returns 'done', 'chain' or 'out'."""
    s.man = 1; s.lmax = s.M[0x3c]; s.e0 = s.M[0x40]; s.base = 0x4a
    x_neg = s.node_rows[2][0] < 0
    facing = x_neg if beach["breaks"] else not x_neg
    can = s.zone not in (0xa, 4) and (s.zone != 9 or s.m28[2] <= s.node_t[2])
    if facing and can and i.sy > 0.85:
        s.state = 0x47; return "out"
    if i.held(BTN_J):
        s.state = 0x23; s.mode = 5; return "out"
    if s.b1913 == 0 and i.sx == 0.0:
        lm.turn(s, 4, 0.0, h, beach); return "done"
    s.state = 0x32; return "chain"


def state_machine(s, i, beach):
    """FUN_004d6f30's loop over this model's states. Returns the list of states
    the passes ran; s.events gets 'out:<state>' when the chain leaves the
    states modelled here (another family's handler would run next)."""
    h = i.h
    passes = []
    for _ in range(8):
        if s.mode != 2:
            s.events.append("out:mode %d" % s.mode); break
        if prologue(s, i, beach):
            s.events.append("out:%#x" % s.state); break
        st = s.state; passes.append(st)
        if st in FSTATES:
            r = fturn(s, i, h, beach)
            if r == "chain":
                s.events.append("out:%#x" % s.state); break
            break
        elif st in PICKS:
            pick(s, i)
            if s.state not in FSTATES + (0x4a,):
                s.events.append("out:%#x" % s.state); break
            continue
        elif st == 0x32:
            repick(s, i)
            if s.mode != 2:
                s.events.append("out:%#x" % s.state); break
            continue
        elif st == 0x4a:
            r = stand(s, i, h, beach)
            if r == "done":
                break
            if r == "out":
                s.events.append("out:%#x" % s.state); break
            continue
        elif st == 0x53:
            s.base = 0x53; break
        else:
            s.events.append("out:%#x" % st); break
    return passes


_crash_test = lm.crash_test


def crash_test(s, h, c, w, zone, mk, beach):
    """limits_model.crash_test plus the branch it leaves out: on the frame the
    backward timer sets 0x53, F and stick_x both nonzero send the state to
    0x30 (base 0x53) and zero the timer (0x4b0fb3..0x4b1018)."""
    # The binary's gate is [0x66a26c] * [0x633020] (X * 0.65, X a writable
    # variable read as 1.0, LIMITS.md 2.1); limits_model has already set 0x53
    # by the same test, so the f32(0.65) below is redundant with it.
    t0 = s.tbk
    code = _crash_test(s, h, c, w, zone, mk, beach)
    i = s._inputs
    if (code is None and s.state == 0x53 and s.tbk > t0 and s.tbk > f32(0.65)
            and i.held(BTN_F) and i.sx != 0.0):
        s.state = 0x30; s.base = 0x53; s.mode = 2; s.tbk = 0.0
        s.events.append("crash test:0x30")
    return code


# Importing this module replaces limits_model.crash_test (board_general calls it by name).
lm.crash_test = crash_test


CARRIED = ("state", "base", "mode", "man", "lmax", "e0", "sc", "sa", "cls", "cls_prev", "cls_changed",
           "czone_prev", "czone", "sm", "amount", "lrate", "rate", "turned", "turned_abs", "b1a05", "lean", "ev", "clip", "clip2")


def lean_update(s, h):
    """The lean step of the board update (RIDER_STEP.md 3.5), as
    limits_model.board_general ends."""
    tgt = {5: -(s.amount * s.lmax) * lm.DEG, 4: s.amount * s.lmax * lm.DEG}.get(s.sm, 0.0)
    s.lean = (tgt - s.lean) * s.lrate * h + s.lean


def step(rec, k, beach=None, carry=None):
    """Predict record k+1 from record k. Returns (s, o, i): the prediction, record
    k+1 as a State, the inputs. carry: a previous prediction whose handler
    fields (CARRIED) replace record k's; the body, node, zone and wave stay
    record k's."""
    beach = beach or lm.beach_constants(rec.beach)
    s = load_extra(lm.State(rec, k), rec, k)
    if carry is not None:
        for a in CARRIED:
            setattr(s, a, getattr(carry, a))
    s.b1824 = 0                         # FUN_004d6f30 clears 0x1824 at the frame's start
    o = load_extra(lm.State(rec, k + 1), rec, k + 1)
    i = In(rec, k); s._inputs = i
    s.has_w2 = bool(rec.W2[k].any()); s._next_state = o.state
    s.sy = i.sy; s.push = 0.0; s.break_45 = o.break_45
    s.passes = state_machine(s, i, beach)
    s.p_rk4 = (f32(s.pos) + f32(f32(i.h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    if any(e.startswith("out:") for e in s.events) and s.state not in (0x54,):
        return s, o, i          # another family's handler and board update
    s.pos = s.p_rk4.copy()
    if not s.has_w2:
        # No wave2 (markers, WAVEDATA, grid box): the board update is not run;
        # position is the RK4 step only and the board-update exits are unknown.
        s.events.append("no wave2")
        lean_update(s, i.h)
        return s, o, i
    if s.sm == 8:
        lm.wipe_flight(s, o, i.h, lm.markers(rec, k), [])
    else:
        bx = rec.box(k + 1)
        ctx = dict(ratio=0.8, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
        lm.board_general(s, o, i.h, beach, lm.markers(rec, k), rec.box(k), [], ctx)
        if "crash" in ctx:
            s.events.append("crash:board %#x" % ctx["crash"])
    return s, o, i
