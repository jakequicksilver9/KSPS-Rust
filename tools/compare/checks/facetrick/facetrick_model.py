"""FACETRICK.md as executable Python: what mode 2 (FUN_004cf580) does with a
trick request. The request check FUN_004cf440 in the mode-2 prologue
(0x4cfb05), the pick state 0x2e (0x4d1c50), the face-trick arms 0x14,
0x17..0x1b and their mirror 0x35, 0x38..0x3c, the ride-away arms
0x42..0x46, and the three-key trick arm 0x5f. It is a checker, not the port.

The trick matcher itself is TRICK.md's (trick_model.py); this module takes
its request words (0x181c, 0x1827, 0x15d8) and plays the mode-2 side.

What is modelled: the state each arm leaves (stay, chain, exit target), the
words the arms write (base 0x30, maneuver 0xdd4 with its lean pair, clip
ids 0x210/0x216, 0x50, 0x3c, 0x15c8, 0x1828, 0x1913 and the request words
0x1814, 0x1818, 0x1824, 0x1827, 0x15d8). Not modelled: the forces and turns
the arms apply (thrust 0x384, extra force 0x388, momentum writes, the turn
FUN_004aefb0), the sounds and the RNG draws they take, the foot effect of
0x14/0x35, FUN_005aeaa0. Those are listed in FACETRICK.md section 5.
"""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(CHECKS, "trick"))
import trick_model as tm  # noqa: E402

lm = tm.lm
snapshot = tm.snapshot
f32 = np.float32

# ---------------------------------------------------------------------------
# The binary's tables (kspsOLD.exe)

# FUN_004cf440 (0x4cf440..0x4cf576): the zones of the 0x2e test
LIP_ZONES = (3, 5, 0xc, 0xb, 6, 9, 0xe, 0xa, 0xd)
FACE_REQ = (3, 4, 6, 7, 8)              # -> 0x2e when the test holds
FACE5F_REQ = tuple(range(9, 0x11))      # -> 0x5f always
# 0x2e (0x4d1d19 / 0x4d1dbd): the zones in which request 3 may pick the snap
SNAP_ZONES = (5, 0xc, 0xb, 2, 0)
SNAP_COS = f32(0.342)                    # 0x6338ec
# 0x2e: request -> (state with stick_x < 0 [turn dir 5], state with stick_x > 0 [dir 4])
PICK = {4: (0x17, 0x38), 6: (0x19, 0x3a), 7: (0x1a, 0x3b), 8: (0x1b, 0x3c)}
PICK3 = ((0x14, 0x18), (0x35, 0x39))     # request 3 (and any other): (snap, else) per side

# Face arms: state -> (turn dir, maneuver, clip sign, clip, clip2, blend,
# FUN_004c8ec0 id, sets 0x1828, exit)
FACE = {
    0x14: (5, 7, +1, 0xe1, 0x3b, 0.2, 3, False, "4a"),
    0x35: (4, 7, -1, 0xe2, 0x3c, 0.2, 3, False, "4a"),
    0x17: (5, 0xd, +1, 0xe7, 0x41, 0.1, 4, True, "42|4a"),
    0x38: (4, 0xd, -1, 0xe8, 0x42, 0.1, 4, True, "42|4a"),
    0x18: (5, 0xa, +1, 0xe3, 0x3d, 0.1, 5, True, 0x43),
    0x39: (4, 0xa, -1, 0xe4, 0x3e, 0.1, 5, True, 0x43),
    0x19: (5, 9, +1, 0xeb, 0x45, 0.1, 6, True, 0x44),
    0x3a: (4, 9, -1, 0xec, 0x46, 0.1, 6, True, 0x44),
    0x1a: (5, 0xc, +1, 0xef, 0x49, 0.1, 7, True, "second"),
    0x3b: (4, 0xc, -1, 0xf0, 0x4a, 0.1, 7, True, "second"),
    0x1b: (5, 0xb, +1, 0xf3, 0x4d, 0.1, 8, True, 0x46),
    0x3c: (4, 0xb, -1, 0xf4, 0x4e, 0.1, 8, True, 0x46),
}
SECOND = {0x1a: (+1, 0xf1, 0x4b), 0x3b: (-1, 0xf2, 0x4c)}   # second clip, blend 0.1
# Ride-away arms (0x4d412b..0x4d45a5, shared tail 0x4d4488): state -> (the
# face state whose side uses "+alt", clip, clip2 for it, clip, clip2 otherwise)
RECOV = {
    0x42: (0x17, 0xe9, 0x43, 0xea, 0x44),
    0x43: (0x18, 0xe5, 0x3f, 0xe6, 0x40),
    0x44: (0x19, 0xed, 0x47, 0xee, 0x48),
    0x45: (0x1a, 0xf1, 0x4b, 0xf2, 0x4c),
    0x46: (0x1b, 0xf5, 0x4f, 0xf6, 0x50),
}
FAMILY = set(FACE) | set(RECOV) | {0x2e, 0x5f}
# States with no store of them anywhere in the exe (dead arms): 0x15, 0x16,
# 0x36, 0x37 (clip-ratio arms) and 0x45 (no exit leads there).
DEAD = (0x15, 0x16, 0x36, 0x37, 0x45)


def clip_of(sign, base, alt):
    return base + alt if sign > 0 else base - alt


# ---------------------------------------------------------------------------
# Loading: record N's words the mode-2 side reads, beyond trick_model's set

XKEEP = [(0x370, 0x374), (0x450, 0x480), (0xdd4, 0xdd8), (0xdb4, 0xdb8), (0xde0, 0xdec),
         (0xe00, 0xe18), (0x15c8, 0x15cc), (0x190c, 0x1914), (0x1968, 0x1974), (0x30, 0x40),
         (0x50, 0x54), (0x448, 0x450), (0xd14, 0xd18)]
_XCOL = {}
_n = 0
for _a, _b in XKEEP:
    for _o in range(_a, _b):
        _XCOL.setdefault(_o, _n); _n += 1
XN = _n
XIDX = np.array([o for a, b in XKEEP for o in range(a, b)])
W2_MARK = 0x4d74 + 8                     # wave2: marker i at + 32 i (limits_model.Rec.marker)


class XRec:
    """Extra arrays: P (XKEEP bytes), B (body 0..0x80), N2 (node2 0x40),
    MK (markers 0x28 and 0x2b, 2 x 3 f32, from wave2; NaN without wave2)."""

    def __init__(s, d):
        s.P = d["P"]; s.B = d["B"]; s.N2 = d["N2"]; s.MK = d["MK"]

    def col(s, o, n):
        c = _XCOL[o]
        return s.P[:, c:c + n]

    def i(s, o): return s.col(o, 4).copy().view(np.int32)[:, 0]
    def u(s, o): return s.col(o, 4).copy().view(np.uint32)[:, 0]
    def b(s, o): return s.col(o, 1)[:, 0]
    def f(s, o): return s.col(o, 4).copy().view(np.float32)[:, 0]

    def v(s, o, k):
        return np.frombuffer(s.P[k, _XCOL[o]:_XCOL[o] + 12].tobytes(), np.float32)

    def bv(s, o, k):
        return np.frombuffer(s.B[k, o:o + 12].tobytes(), np.float32)

    def bf(s, o, k):
        return np.frombuffer(s.B[k, o:o + 4].tobytes(), np.float32)[0]

    def row(s, i, k):
        """node2's row i (FUN_0059a1c0 on the node matrix: X -> row 0, Z -> row 2)."""
        return np.frombuffer(s.N2[k, 16 * i:16 * i + 12].tobytes(), np.float32)

    def node_t(s, k):
        return np.frombuffer(s.N2[k, 48:60].tobytes(), np.float32)

    def marker(s, i, k):
        j = {0x28: 0, 0x2b: 1}[i]
        return s.MK[k, 3 * j:3 * j + 3]


def load_x(path, cache_dir):
    stem = os.path.splitext(os.path.basename(path))[0]
    cache = os.path.join(cache_dir, "%s.face%d.npz" % (stem, XN))
    if os.path.exists(cache) and os.path.getmtime(cache) >= os.path.getmtime(path):
        return XRec(dict(np.load(cache, allow_pickle=False)))
    header, recs = snapshot.read(path)
    P, B, N2, MK = [], [], [], []
    zx = bytes(XN)
    for r in recs:
        g = r.regions
        if not g:
            P.append(zx); B.append(bytes(0x80)); N2.append(bytes(0x40))
            MK.append([np.nan] * 6); continue
        pl = np.frombuffer(g["player"], np.uint8)
        P.append(pl[XIDX].tobytes())
        B.append(g["body"][:0x80]); N2.append(g.get("node2", bytes(0x40))[:0x40])
        w2 = g.get("wave2", b"")
        if w2:
            m = []
            for i in (0x28, 0x2b):
                o = W2_MARK + 32 * i
                m += list(struct.unpack_from("<3f", w2, o))
            MK.append(m)
        else:
            MK.append([np.nan] * 6)
    arr = lambda L, n: np.frombuffer(b"".join(L), np.uint8).reshape(len(L), n)
    d = dict(P=arr(P, XN), B=arr(B, 0x80), N2=arr(N2, 0x40), MK=np.array(MK, dtype=np.float32))
    os.makedirs(cache_dir, exist_ok=True)
    np.savez(cache, **d)
    return XRec(d)


# ---------------------------------------------------------------------------
# The context: trick_model's Ctx plus the words this side writes

EXTRA = (("f1913", 0x1913, "b"), ("man", 0xdd4, "i"), ("w50", 0x50, "i"), ("w3c", 0x3c, "i"),
         ("s15c8", 0x15c8, "f"), ("alt", 0x190c, "i"), ("air", 0x454, "b"),
         ("brk", 0x474, "b"), ("brk_mode", 0x478, "i"))


def ctx(r, x, k):
    """trick_model.Ctx of record k, plus EXTRA from the XRec."""
    c = tm.Ctx.from_rec(r, k)
    for name, o, ty in EXTRA:
        v = {"i": x.i, "b": x.b, "f": x.f}[ty](o)[k]
        setattr(c, name, f32(v) if ty == "f" else int(v))
    c.clip_new = False
    return c


class Frame:
    """The reads of one frame N -> N+1 other than the context: record N's
    physics (zone, body, node2, the axis e = P+0xe0c, the track) and the
    step's own inputs and wave (N+1's stick, buttons, h, markers)."""

    def __init__(s, r, x, k, beach):
        H = r.H[k + 1]
        s.sx, s.sy, s.buttons, s.h = f32(H[4]), f32(H[5]), int(H[6]), f32(r.hb[k + 1])
        s.zone = int(x.i(0xdb4)[k])
        s.pz = f32(x.bf(0x28, k))
        s.m2b = f32(x.marker(0x2b, k + 1)[2])           # the wave ticks first (PRIMER)
        s.m28 = x.marker(0x28, k + 1)
        s.row0 = x.row(0, k); s.row2 = x.row(2, k); s.node_t = x.node_t(k)
        s.e = x.v(0xe0c, k)
        mass = f32(x.bf(0, k))
        s.vel = x.bv(0x6c, k) / mass if mass else np.zeros(3, np.float32)
        s.track = r.track(k)
        s.breaks = beach.get("breaks", False) if beach else False


# ---------------------------------------------------------------------------
# The binary's helpers

def c8ec0(c, i):
    """FUN_004c8ec0(id): the score's trick event when id != 0x1814."""
    if i != c.cur:
        c.f1824 = 1; c.evl = i


def c8ef0(c):
    c.cur = c.req


def c8f00(c):
    c.cur = -1; c.evl = -1


def maneuver(c, k):
    """FUN_004d4840(k): 0xdd4 := k (and the lean pair from M+0x34+8k)."""
    c.man = k


def cf440(c, fr, notes):
    """FUN_004cf440. True when it set a state (0x2e or 0x5f)."""
    ok = not (fr.pz <= fr.m2b) and fr.zone in LIP_ZONES
    st = c.state
    if st in (0x56, 2):
        ok = False
    if not c.pend:
        return False
    rq = c.req
    if rq in FACE_REQ and st != 2:
        c.pend = 0
        if ok:
            c.f1913 = 1; c.state = 0x2e
            notes.append("cf440: request %d -> 0x2e" % rq)
            return True
        c.f20 = 0
        notes.append("cf440: request %d dropped (zone %d, z %.3f vs marker %.3f)" % (rq, fr.zone, fr.pz, fr.m2b))
        return False
    if rq in FACE5F_REQ:
        c.pend = 0; c.state = 0x5f
        notes.append("cf440: request %d -> 0x5f" % rq)
        return True
    return False


def cdc80_fires(c, fr):
    """FUN_004cdc80's test as ride.rs ports it: grounded in zones 7, 0x10, 8,
    2, 0xf, unless the break is active in mode 4/5 with state 0xe."""
    if c.air or fr.zone not in (7, 0x10, 8, 2, 0xf):
        return False
    return not (c.brk and c.brk_mode in (4, 5) and c.state == 0xe)


def pick(c, fr, notes):
    """State 0x2e (0x4d1c50..0x4d20e8)."""
    c.base = 0x2e
    sx = max(f32(-1), min(f32(1), fr.sx))
    c.s15c8 = sx
    # 0x4d1e82: X (0x6e6814) through the node, dot e (P+0xe0c), summed in the
    # binary's order x, z, y (0x4d1e9a..0x4d1ec0); float64 here
    x0, e = fr.row0.astype(np.float64), fr.e.astype(np.float64)
    xe = x0[0] * e[0] + x0[2] * e[2] + x0[1] * e[1]
    if sx > 0:
        side = 1
    elif sx < 0:
        side = 0
    else:
        side = 1 if xe <= 0.0 else 0
    rq = c.req
    if rq in PICK:
        c.state = PICK[rq][side]
    else:
        snap = False
        if fr.zone in SNAP_ZONES:
            # 0x4d1dfb..0x4d1e58: node row 2 less its part along up
            # (0x6e7030 = (0,1,0)), normalised, dot e > 0.342
            v = fr.row2.astype(np.float32).copy()
            v[1] = f32(0)
            n2 = f32(v[0] * v[0] + v[2] * v[2])
            if n2 > f32(9.9999994e-11):
                v = v * f32(1.0 / np.sqrt(n2))
            d = f32(np.dot(v.astype(np.float64), fr.e.astype(np.float64)))
            snap = d > SNAP_COS
            notes.append("snap test %.3f" % d)
        c.state = PICK3[side][0 if snap else 1]
    notes.append("0x2e: sx %.3f X.e %.4f side %s -> 0x%x" % (sx, xe, "dir4" if side else "dir5", c.state))


def ended(c, fr, clip_end):
    """FUN_004cd070 on channel 0. clip_end(c, fr) gives the model's answer
    for the current clip (record N's track, or the free run's own timer)."""
    if c.clip_new:
        return False
    return clip_end(c, fr)


def set_clip(c, cid, cid2):
    c.clip = int(cid); c.clip2 = int(cid2); c.clip_new = True


def face_arm(c, fr, clip_end, notes):
    """One face arm pass. Returns True when the frame ends here (done)."""
    s = c.state
    side, man, sign, cl, cl2, blend, ev, in1, ex = FACE[s]
    if in1:
        c.in1 = 1
    if c.base != s:
        maneuver(c, man)
        if s in (0x1a, 0x3b):
            c.w3c = c.base                     # 0x4d357b / 0x4d28bf
        set_clip(c, clip_of(sign, cl, c.alt), clip_of(sign, cl2, c.alt))
        c.w50 = fr.zone
        c8ec0(c, ev); c8ef0(c)
        notes.append("0x%x first pass: clip %d/%d event %d" % (s, c.clip, c.clip2, ev))
    c.base = s
    if not ended(c, fr, clip_end):
        return True                            # forces, turn, done (not modelled)
    if ex == "second":
        sg, a, b = SECOND[s]
        if c.clip == clip_of(sign, cl, c.alt):
            set_clip(c, clip_of(sg, a, c.alt), clip_of(sg, b, c.alt))
            notes.append("0x%x: second clip %d" % (s, c.clip))
            return True
        c8f00(c); c.f20 = 0; c.state = 0x4a
        return False
    c.f20 = 0; c8f00(c)
    if ex == "4a":
        c.state = 0x4a; maneuver(c, 1)
    elif ex == "42|4a":
        d = float(np.dot(fr.vel.astype(np.float64), fr.row2.astype(np.float64)))
        c.state = 0x42 if d < 0.0 else 0x4a
    else:
        c.state = ex
    notes.append("0x%x clip end -> 0x%x" % (s, c.state))
    return False


def facing(fr):
    x_neg = fr.row2[0] < 0
    return x_neg if fr.breaks else not x_neg


def can_duck(fr):
    """FUN_004cd270 (ride.rs can_duck)."""
    if fr.zone in (0xa, 4):
        return False
    if fr.zone == 9:
        return fr.m28[2] <= fr.node_t[2]
    return True


def recov_arm(c, fr, clip_end, notes):
    s = c.state
    owner, a, b, a2, b2 = RECOV[s]
    if c.base != s:
        if c.base == owner:
            set_clip(c, a + c.alt, b + c.alt)
        else:
            set_clip(c, a2 - c.alt, b2 - c.alt)
    c.base = s
    if facing(fr) and can_duck(fr) and fr.sy > f32(0.85):
        c.state = 0x47
        return False
    if fr.sx != 0:
        c.state = 0x32
        return False
    if not ended(c, fr, clip_end):
        return True
    c.state = 0x4a
    return False


def arm5f(c, fr, clip_end, notes, table):
    if c.base != 0x5f:
        row = table[c.req]
        set_clip(c, row.clip, 0 if row.clip2 == -1 else row.clip2)
        c.w50 = fr.zone
        c8ec0(c, c.req); c8ef0(c)
        c.base = 0x5f
    c.in1 = 1
    if ended(c, fr, clip_end):
        c.state = 0x4a; c.f20 = 0; c8f00(c)
        return False
    return True


def mode2_frame(c, fr, clip_end, notes, table=None):
    """The mode-2 handler's passes for one frame after the matcher and the
    driver's clears, as far as this family decides them. Returns
    (outcome, state): outcome "done" (the frame ends in a family state),
    "chain" (the chain leaves the family into `state`, another family's
    arm runs next), or "other" (the first pass is another family's)."""
    table = table or tm.table()
    for _ in range(16):
        # the prologue's parts this family owns
        cf440(c, fr, notes)
        # 0x4cfb0a..0x4cfb3d: the duck dive 0x47 takes request 0x15
        if not c.f20 and c.pend and c.req == 0x15 and c.state == 0x47:
            c8ec0(c, 0x15); c.pend = 0; c.state = 0x48
            notes.append("0x47 takes request 0x15 -> 0x48")
        if cdc80_fires(c, fr):
            c.state = 0x57; c.pend = 0; c.f20 = 0; c8f00(c)
            notes.append("FUN_004cdc80 -> 0x57")
            return "chain", 0x57
        s = c.state
        if s == 0x2e:
            pick(c, fr, notes)
            continue
        if s in FACE:
            if face_arm(c, fr, clip_end, notes):
                return "done", c.state
            continue
        if s in RECOV:
            if recov_arm(c, fr, clip_end, notes):
                return "done", c.state
            continue
        if s == 0x5f:
            if arm5f(c, fr, clip_end, notes, table):
                return "done", c.state
            continue
        return ("chain" if _ > 0 else "other"), s
    return "done", c.state


def key_names():
    """The two-button rows 3..8 and the three-key rows 9..0x10 as their key
    names (install data: printed at run time, never stored)."""
    inv = {v: k for k, v in tm.KEYS.items()}
    out = []
    for r in tm.table()[3:0x11]:
        ks = [inv.get(x, "?") for x in (r.k1, r.k2, r.k3)]
        out.append((r.id, ks, r.window, r.type, r.flags))
    return out
