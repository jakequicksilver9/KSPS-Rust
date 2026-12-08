"""The JTURN.md account as executable Python: the mode-5 handler FUN_004ce8a0
for the J-turn states 0x1d / 0x3e and their re-pick 0x2f.

It is a checker, not the port. It predicts one game frame N -> N+1:
- the state machine (mode 5) from record N's player words plus the step's
  own inputs (record N+1's stick, buttons and h; record N's buttons are the
  previous poll, RIDER_STEP.md "classify");
- the body step and the board update through limits_model.board_general
  (RIDER_STEP.md section 3), whose query outputs are ORACLE-FED from record
  N+1 (solved point 0xcfc, normal 0xd60, water velocity 0xd54, zone 0xdb4,
  surface point 0xdf4, s2 0xd08, break flags 0x474/0x478).

Inputs from record N: state 0x2c, mode 0x34, mode_copy 0x38, zone 0xdb4,
airborne 0x454, break flags 0x474/0x478, steer_mode 0xd14, lean 0xd20,
lean_max 0x448, turn_scale 0x44c, maneuver 0xdd4, steer_cached 0x15c8,
lean_step 0x15c4, input_class 0x15b8, class_zone 0x15d4, jump_axis 0xe0c,
the body (orientation, momentum, position), node2 (board node world matrix,
RIDER_STEP.md section 4 "Board node matrix"), M+0x3c/M+0x40/M+0x34/M+0x38
(P+0x3a8/0x3ac/0x3a0/0x3a4), M+4 (P+0x370), jturn_clock 0x1950, the bytes the
prologue clears, the position node (region `node`, zone 9 only) and markers
0x28/0x35/0x36 (borrowed, zone 9 only).

Pairs are extracted by streaming the .snap files once (a few GB) into a
small cache of the records around the J-turn states
(.superpowers/lane/jturn_cache2, never under captures/).
"""
import copy
import math
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, CHECKS)
import limits_model as lm  # noqa: E402
import snapshot  # noqa: E402  (limits_model put tools/compare on the path)

f32 = np.float32
REPO = os.path.dirname(os.path.dirname(os.path.dirname(CHECKS)))
LANE = os.path.join(REPO, ".superpowers", "lane")

# Inputs::buttons bits (ride.rs BTN_*): F, J, G, C.
BTN_F, BTN_J, BTN_G, BTN_C = 1, 2, 4, 8

STUDY = (0x1d, 0x3e, 0x2f)
# Ablations (check_jturn --ablate): each replaces one rule of the account by
# the obvious alternative, to show that the rule is needed.
ABLATE = set()
ABLATIONS = {
    "symmetric": "0x3e's class change goes to 0x2f like 0x1d's (not 0x32, mode 2)",
    "no_tip": "J release always -> 0x25 / 0x32 (no 0x12 test)",
    "stick_now": "the side test reads this frame's stick, not the cached 0x15c8",
    "no_lean_step": "no lean-step test in 0x1d / 0x3e",
}
CONTROL = (0x1c, 0x3d)       # ported mode-2 turns: calibrates the board model
CONTROL_CAP = 4000           # control pairs kept per file

# The files the scoreboard scores (captures/compare/scoreboard.md "Files").
DEFAULT_FILES = [
    "coverage_sebastian_1", "coverage_sebastian_2", "coverage_sebastian_3",
    "coverage_trestles_1", "coverage_wavehouse_1", "death", "fm_coast", "fm_ride",
    "keys", "nullrider", "query_sebastian_1", "query_sebastian_long_1",
    "query_trestles_1", "query_wavehouse_1", "query_wavehouse_2", "selftest",
    "takeoff_sebastian_1", "takeoff_sebastian_2", "takeoff_trestles_1",
    "takeoff_wavehouse_1",
]


# ---------------------------------------------------------------------------
# Extraction: pairs (N, N+1) around the studied states

def extract(path, cache_dir):
    """Stream one .snap; keep (N, N+1) for every pair whose N state is in
    STUDY or CONTROL (capped), or whose N+1 state is in STUDY (entries).
    Returns a dict of arrays (one row per kept pair end) or None."""
    stem = os.path.splitext(os.path.basename(path))[0]
    cache = os.path.join(cache_dir, stem + ".npz")
    if os.path.exists(cache) and os.path.getmtime(cache) >= os.path.getmtime(path):
        d = dict(np.load(cache, allow_pickle=False))
        return d
    header, recs = snapshot.read(path)
    names = [r["name"] for r in header["regions"]]
    has_t = "timers" in names
    rows = {k: [] for k in ("H0", "H1", "P0", "P1", "B0", "B1", "N0", "N1", "Q0", "Q1", "W0", "W1",
                            "T0", "T1")}
    prev = None
    ncontrol = 0
    for r in recs:
        cur = r
        if prev is not None and prev.regions and cur.regions:
            s0 = struct.unpack_from("<I", prev.regions["player"], 0x2c)[0]
            s1 = struct.unpack_from("<I", cur.regions["player"], 0x2c)[0]
            keep = s0 in STUDY or s1 in STUDY
            if not keep and s0 in CONTROL and s1 in CONTROL and ncontrol < CONTROL_CAP:
                keep = True; ncontrol += 1
            if keep:
                for tag, rr in (("0", prev), ("1", cur)):
                    g = rr.regions
                    rows["H" + tag].append((rr.frame, rr.clock, rr.dt, rr.flags, rr.stick_x,
                                            rr.stick_y, rr.buttons))
                    rows["P" + tag].append(g["player"][:lm.PLAYER_SIZE])
                    rows["B" + tag].append(g["body"])
                    rows["N" + tag].append(g["node2"])
                    rows["Q" + tag].append(g.get("node", bytes(0x40)))
                    w2 = g.get("wave2", b"")
                    rows["W" + tag].append(lm._wave2_subset(w2) if w2 else bytes(lm.W2_SIZE))
                    rows["T" + tag].append(g.get("timers", bytes(400)))
        prev = cur
    n = len(rows["H0"])
    sizes = dict(P=lm.PLAYER_SIZE, B=0x100, N=0x40, Q=0x40, W=lm.W2_SIZE, T=400)
    d = {}
    for k, L in rows.items():
        if k[0] == "H":
            d[k] = np.array(L, dtype=np.float64).reshape(n, 7)
        else:
            d[k] = np.frombuffer(b"".join(L), np.uint8).reshape(n, sizes[k[0]])
    d["has_timers"] = np.array(has_t)
    d["beach"] = np.array(header.get("beach", ""))
    os.makedirs(cache_dir, exist_ok=True)
    np.savez(cache, **d)
    return d


class PairRec(lm.Rec):
    """A two-row Rec (record N at 0, record N+1 at 1) for limits_model."""

    def __init__(self, d, i, w2=None):
        g = lambda a, b: np.stack([d[a][i], d[b][i]])
        W2 = g("W0", "W1")
        self.borrowed = False
        if w2 is not None and not W2[0, :0x60].any():
            W2 = np.stack([w2, w2]); self.borrowed = True
        dd = dict(hdr=g("H0", "H1"), P=g("P0", "P1"), B=g("B0", "B1"), N2=g("N0", "N1"),
                  W2=W2, T=g("T0", "T1"), has_timers=d["has_timers"])
        super().__init__(dd, str(d["beach"]))
        self.Q = g("Q0", "Q1")   # the position node (snapshot region `node`)


# The recordings with J-turns (coverage_*) have no wave2 region, so no
# markers and no grid box. The board model borrows them from the first live
# record of a query_* recording of the same beach: their x and z are the same
# in every extracted record of those files (check_jturn.py --wave2-report);
# y moves with the wave height by about 0.2 and enters the forces only through
# marker 0x1b/0x1d along A. The Rust engine rebuilds them from the game data
# (WaveSetup) instead.
BEACH_WAVE2 = {"SEBASTIAN": "query_sebastian_1", "TRESTLES": "query_trestles_1",
               "INDOOR": "query_wavehouse_1"}
_W2 = {}


def beach_wave2(beach):
    if beach not in _W2:
        _W2[beach] = None
        src = BEACH_WAVE2.get(beach)
        if src:
            got = pairs([src])
            if got:
                d = got[0][1]
                for i in range(len(d["W0"])):
                    if d["W0"][i, :0x60].any():
                        _W2[beach] = d["W0"][i].copy(); break
    return _W2[beach]


def pairs(argv):
    """[(file stem, d)] for the files on the command line, default DEFAULT_FILES."""
    cache = os.path.join(LANE, "jturn_cache2")
    names = [a for a in argv if not a.startswith("--")] or DEFAULT_FILES
    out = []
    for n in names:
        p = n if os.path.exists(n) else os.path.join(lm.SNAPS, n + ".snap")
        if not os.path.exists(p):
            lm.dataroot.skip("%s not found" % p)
            continue
        out.append((os.path.splitext(os.path.basename(p))[0], extract(p, cache)))
    return out


# ---------------------------------------------------------------------------
# Helpers (RIDER_STEP.md section 2 "Helpers")

def bucket(x):
    """FUN_004cd180."""
    if x > 0:
        return 1 if x < 0.25 else (2 if x < 0.75 else 3)
    if not x < 0:
        return 0
    return -1 if x > -0.25 else (-2 if x > -0.75 else -3)


def lean_step(lean, lean_max):
    """FUN_004cd220, float32 as ride.rs::lean_step."""
    deg = f32(math.pi) * f32(0.0055555557)
    with np.errstate(all="ignore"):
        v = f32(lean) / (deg * f32(lean_max)) * f32(9.0)
        v = v + f32(1.0) if v > 0 else v - f32(1.0)
    if not np.isfinite(v):
        return -9
    return max(-9, min(9, int(math.trunc(float(v)))))


def clamp1(x):
    return max(-1.0, min(1.0, x))


class Mode5:
    """The player words FUN_004ce8a0 reads and writes, from record N."""

    def __init__(s, rec, k=0):
        P = rec.P[k]
        f = lambda o: float(np.frombuffer(P[o:o + 4].tobytes(), np.float32)[0])
        i = lambda o: int(np.frombuffer(P[o:o + 4].tobytes(), np.int32)[0])
        s.f, s.i = f, i
        s.state = i(0x2c); s.base = i(0x30); s.mode = i(0x34); s.mode_copy = i(0x38)
        s.zone = i(0xdb4); s.air = int(P[0x454]); s.sm = i(0xd14)
        s.break_45 = P[0x474] != 0 and i(0x478) in (4, 5)
        s.lean = f(0xd20); s.lmax = f(0x448); s.e0 = f(0x44c); s.man = i(0xdd4)
        s.sc = f(0x15c8); s.sa = f(0x15cc); s.lstep = i(0x15c4)
        s.cls = i(0x15b8); s.cls_prev = i(0x15bc); s.cls_changed = i(0x15c0)
        s.czone = i(0x15d4); s.czone_prev = i(0x15d0)
        s.jaxis = np.array([f(0xe0c), f(0xe10), f(0xe14)])
        s.m3c, s.m40, s.m34, s.m38 = f(0x3a8), f(0x3ac), f(0x3a0), f(0x3a4)
        s.m4 = f(0x370)
        s.t1950 = f(0x1950)
        s.bytes = {o: int(P[o]) for o in (0x45f, 0x460, 0x461, 0x1827, 0x15d8, 0x19a2, 0x19a3)}
        s.w1920 = i(0x1920); s.w1924 = i(0x1924)
        s.pass_timer = f(0x1848)    # sm_pass_timer: mode 2's prologue only (not mode 5)
        s.push = 0.0           # M+0x18 (P+0x384)
        s.done = False
        n2 = np.frombuffer(rec.N2[k].tobytes(), np.float32).reshape(4, 4).astype(np.float64)
        s.node_r2 = n2[2, :3].copy()  # (0,0,1) through the board node (FUN_0059a1c0)
        s.node2_t = n2[3, :3].copy()  # the board node's translation (FUN_004da5c0)
        q = np.frombuffer(rec.Q[k].tobytes(), np.float32).reshape(4, 4).astype(np.float64)
        s.posnode_t = q[3, :3].copy()  # the position node's translation (FUN_004d9790)
        s.mk = {i: rec.marker(i, k) for i in (0x28, 0x35, 0x36)}
        s.trail = []           # the states the chain passed through
        s.turned = None        # (dir, amount) of the handler's turn call
        s.exit_mode6 = False   # chained into mode 6 (0x25 / 0x12): not modelled here
        s.chain_out = None     # a chain into another handler this model does not run
        s.cause = ""           # why the J-turn handler left (or kept) the state


def classify(s, sx, buttons, prev):
    """FUN_004cd8c0 (ride.rs::classify). 0x1913 is 0: cleared every frame."""
    s.czone_prev = s.czone
    s.czone = s.zone
    s.cls_prev = s.cls
    stick = sx != 0.0
    held = lambda b: buttons & b != 0
    edge = lambda b: (buttons ^ prev) & b != 0
    if held(BTN_G) and (edge(BTN_F) or (stick and held(BTN_F))):
        c = 5
    elif held(BTN_G):
        c = 2
    elif edge(BTN_J) or (stick and held(BTN_J)):
        c = 0xe
    elif edge(BTN_C) or (stick and held(BTN_C)):
        c = 0xf
    elif edge(BTN_F) or (stick and held(BTN_F)):
        c = 4
    elif stick:
        c = 1
    else:
        c = s.cls
    s.cls = c
    left = (s.czone_prev == 0xe and s.czone != 0xe and not (7 <= s.man <= 0xd) and c not in (4, 5))
    if c == s.cls_prev and not left:
        s.cls_changed = 0
    else:
        s.man = 0; s.lmax = s.m34; s.e0 = s.m38; s.cls_changed = 1


T174 = f32(0.174)


def tips_to_0x12(s):
    """The J-release test of 0x1d/0x3e (0x4cef35..0x4cf07c, 0x4cf19b..0x4cf315):
    True -> 0x12, False -> 0x25 / 0x32. r2 = (0,0,1) through the board node."""
    if s.zone not in (5, 0xc, 0xb, 3, 0):
        return False
    x, y, z = s.node_r2
    tiny2 = f32(1e-5) * f32(1e-5)
    l2 = x * x + y * y
    if l2 > tiny2:
        y = y / math.sqrt(l2)
    if f32(y) > T174:                   # 0x633634: the f32 0.174 (0.17399999)
        return True
    if s.zone not in (0, 5, 0xc):
        return False
    l2 = x * x + z * z
    if l2 > tiny2:
        q = 1.0 / math.sqrt(l2)
        x, z = x * q, z * q
    return f32(x * s.jaxis[0] + z * s.jaxis[2]) > T174


def jturn(s, side, sx, sy, buttons, prev):
    """State 0x1d (side 5, 0x4ceee2) / 0x3e (side 4, 0x4cf148)."""
    s.base = s.state
    s.done = True
    s.push = 0.5 * s.m4                 # 0x669f34 * M+4
    J = buttons & BTN_J != 0
    if not J:
        if "no_tip" not in ABLATE and tips_to_0x12(s):
            nxt = 0x12; s.cause = "J released, board tipped"
        elif sy <= -0.95:               # 0x6338e0 (double) = -0.95
            nxt = None; s.cause = "J released, stick_y <= -0.95"
            s.state = 0x32; s.mode = 2  # frame ends in 0x32
        else:
            nxt = 0x25; s.cause = "J released"
        if nxt is not None:
            s.state = nxt; s.mode = 6
            s.push = 0.0                # M+4 * 0.0
            s.done = False              # mode 6 runs next in this frame
            s.exit_mode6 = True
    else:
        b = bucket(clamp1(sx) if "stick_now" in ABLATE else s.sc)
        wrong_side = b >= 0 if side == 5 else b <= 0
        step_changed = lean_step(s.lean, s.lmax) != s.lstep and "no_lean_step" not in ABLATE
        if wrong_side or step_changed:
            s.state = 0x2f
            s.cause = "cached stick side" if wrong_side else "lean step changed"
        else:
            classify(s, sx, buttons, prev)
            s.cause = "stays"
            if s.cls_changed:
                s.cause = "class changed (%#x -> %#x)" % (s.cls_prev, s.cls)
                if side == 5 or "symmetric" in ABLATE:
                    s.state = 0x2f      # 0x4cf112
                else:
                    s.state = 0x32; s.mode = 2   # 0x4cf3ab / 0x4cf3b7
    # FUN_004cd8a0 then FUN_004aefb0(side, 0x15cc, h, 4.5): every outcome.
    s.sc = clamp1(sx); s.sa = abs(s.sc)
    s.turned = (side, s.sa)


def repick(s, sx):
    """State 0x2f (0x4ced9e): the J pick. Chains."""
    s.base = 0x2f
    if sx == 0.0:
        s.state = 0x23                  # lane C's state; same handler
        return
    s.man = 1; s.lmax = s.m3c; s.e0 = s.m40
    s.sc = clamp1(sx)
    s.lstep = lean_step(s.lean, s.lmax)
    s.state = 0x1d if bucket(s.sc) < 0 else 0x3e


def zone9(s):
    """FUN_004d9790 (0x4d9790): outside zone 9, or when FUN_004da5c0 is
    false (marker 0x28's z above the board node's z), clear 0x19a2/0x19a3.
    In zone 9: f = (position node - marker 0x35) . unit(marker 0x36 - 0x35);
    first 0x19a3 := 1 when f > 0.35 L (0x66a01c) with 0x19a2 already set and
    0x19a3 clear (sound 0x21), then 0x19a2 := 1 when f > 0.15 L (0x66a018)
    and it is clear (score, sound 0x20). L = |marker 0x36 - 0x35|. No motion."""
    if s.zone != 9 or not s.mk[0x28][2] <= s.node2_t[2]:
        s.bytes[0x19a2] = 0; s.bytes[0x19a3] = 0
        return
    a, b = s.mk[0x35], s.mk[0x36]
    d = b - a; L = float(np.linalg.norm(d))
    u = d / L if L > 0 else d
    f = float((s.posnode_t - a) @ u)
    if f32(0.35) * L < f and not s.bytes[0x19a3] and s.bytes[0x19a2]:
        s.bytes[0x19a3] = 1
    if f > f32(0.15) * L and not s.bytes[0x19a2]:
        s.bytes[0x19a2] = 1


def prologue(s, h):
    """FUN_004ce8a0's entry (0x4ce8a0..0x4ce946). True: the chain left mode 5."""
    if not s.t1950 < 0.0:               # 0x4ce8a8: 0x1950 >= 0 -> += h
        s.t1950 = float(f32(f32(s.t1950) + f32(h)))
    if s.mode_copy != 5:                # entering mode 5 (0x4ce8cd)
        s.t1950 = 0.0 if s.sm in (1, 2) else -1.0
        for o in (0x460, 0x45f, 0x461, 0x1827, 0x15d8):
            s.bytes[o] = 0
    s.w1924 = -1; s.w1920 = -1
    zone9(s)
    s.mode_copy = s.mode
    # FUN_004cdc80
    if not s.air and s.zone in (7, 0x10, 8, 2, 0xf) and not (s.break_45 and s.state == 0xe):
        s.state = 0x57; s.mode = 2
        s.chain_out = 0x57
        return True
    return False


def state_machine(s, sx, sy, buttons, prev, h):
    """The passes of FUN_004d6f30 while the mode is 5 (at most 4 here)."""
    for _ in range(4):
        if s.mode != 5:
            if not s.done and s.chain_out is None:
                s.chain_out = s.state
            return
        if prologue(s, h):
            return
        s.trail.append(s.state)
        if s.state in (0x1d, 0x3e):
            jturn(s, 5 if s.state == 0x1d else 4, sx, sy, buttons, prev)
        elif s.state == 0x2f:
            repick(s, sx)
        else:
            s.chain_out = s.state       # 0x23 (lane C) or another mode-5 state
            return
        if s.done:
            return


# ---------------------------------------------------------------------------
# One frame

def board(rec, s, o, h, beach):
    """The body step and FUN_004d78b0's general path (limits_model), query
    outputs ORACLE-FED from record 1. False when the model does not apply."""
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    if s.sm == 8 or s.wiped:
        return False
    mk = lm.markers(rec, 0); box = rec.box(0)
    bx = rec.box(1)
    ctx = dict(ratio=0.8, wd=(rec.wd(0x1d0, 1), rec.wd(0x1dc, 1)), xr=(bx[0], bx[1]))
    lm.board_general(s, o, h, beach, mk, box, [], ctx)
    return "crash" not in ctx


# The handler's words compared with record N+1 (offset, name, Mode5 / State attr).
WORDS = [
    (0x2c, "state", "m.state"), (0x30, "base_state", "m.base"), (0x34, "mode", "m.mode"),
    (0x38, "mode_copy", "m.mode_copy"), (0x384, "thrust", "m.push"),
    (0xdd4, "maneuver", "m.man"), (0x448, "lean_max_deg", "m.lmax"), (0x44c, "turn_scale", "m.e0"),
    (0x15c8, "steer_cached", "m.sc"), (0x15cc, "steer_abs", "m.sa"), (0x15c4, "lean_step", "m.lstep"),
    (0x15b8, "input_class", "m.cls"), (0x15bc, "input_class_prev", "m.cls_prev"),
    (0x15c0, "class_changed", "m.cls_changed"), (0x15d4, "class_zone", "m.czone"),
    (0x15d0, "class_zone_prev", "m.czone_prev"),
    (0xd14, "steer_mode", "t.sm"), (0xd18, "turn_amount", "t.amount"), (0xd1c, "lean_rate", "t.lrate"),
    (0xdd8, "turn_rate", "t.rate"), (0xdc4, "turned", "t.turned"), (0xdc0, "turned_abs", "t.turned_abs"),
    (0x1950, "j_timer", "m.t1950"), (0x1920, "word_1920", "m.w1920"), (0x1924, "word_1924", "m.w1924"),
    (0x45f, "byte_045f", "m.bytes[0x45f]"), (0x460, "byte_0460", "m.bytes[0x460]"),
    (0x461, "byte_0461", "m.bytes[0x461]"), (0x1827, "trick_req", "m.bytes[0x1827]"),
    (0x15d8, "byte_15d8", "m.bytes[0x15d8]"), (0x19a2, "byte_19a2", "m.bytes[0x19a2]"),
    (0x19a3, "byte_19a3", "m.bytes[0x19a3]"), (0x1848, "sm_pass_timer", "m.pass_timer"),
]
BYTE_WORDS = {0x45f, 0x460, 0x461, 0x1827, 0x15d8, 0x19a2, 0x19a3}
INT_WORDS = {0x2c, 0x30, 0x34, 0x38, 0xdd4, 0x15c4, 0x15b8, 0x15bc, 0x15c0, 0x15d4, 0x15d0, 0xd14,
             0x1920, 0x1924}


def step(rec, beach):
    """Predict record 1 from record 0 of a PairRec. Returns (m, t, s, o):
    the mode-5 words after the state machine (from record 0 and the step's
    inputs only), the turn's words (a limits_model State after the handler's
    turn, before the board update; record 0 only), the State after the board
    update (None when the chain left the family or the model does not
    apply), and record 1 as a State."""
    H1 = rec.H[1]
    h = float(H1[2]); sx = float(H1[4]); sy = float(H1[5]); buttons = int(H1[6])
    prev = int(rec.H[0, 6])
    m = Mode5(rec, 0)
    state_machine(m, sx, sy, buttons, prev, h)
    t = lm.State(rec, 0)
    o = lm.State(rec, 1)
    t.state, t.mode, t.man, t.lmax, t.e0 = m.state, m.mode, m.man, m.lmax, m.e0
    t.sc, t.sa = m.sc, m.sa
    t.push = m.push; t.sy = sy; t.break_45 = o.break_45
    if m.turned is not None:
        lm.turn(t, m.turned[0], m.turned[1], h, beach)
    if m.chain_out is not None or m.exit_mode6:
        return m, t, None, o
    s = copy.deepcopy(t)
    if not board(rec, s, o, h, beach):
        s = None
    return m, t, s, o


def control_step(rec, beach):
    """A 0x1c/0x3d -> same-state pair (ported, mode 2) through the same
    board model: calibrates the board model, not the handler. The thrust is
    ORACLE-FED (record 1's P+0x384); the turn is turn(5/4, |clamp(stick_x)|)."""
    H1 = rec.H[1]
    h = float(H1[2]); sx = float(H1[4]); sy = float(H1[5])
    s = lm.State(rec, 0); o = lm.State(rec, 1)
    if s.state != o.state:
        return None, o
    s.push = o.f(0x384); s.sy = sy; s.break_45 = o.break_45
    sc = clamp1(sx)
    lm.turn(s, 5 if s.state == 0x1c else 4, abs(sc), h, beach)
    if not board(rec, s, o, h, beach):
        return None, o
    return s, o
