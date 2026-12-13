"""TRICK.md as executable Python: the trick-input matcher FUN_004f1c30 (with
FUN_004f1210, FUN_004f15c0, FUN_004f1b40, FUN_004c8e40), its flush
FUN_004f10a0, the trick exit of the 0xb/0xc arm FUN_004d6380 and the
state-1 arm FUN_004d6620. It is a checker, not the port.

The matcher object is P+0xe2c (`M` below is that object, not the motion
block). Its fields, by offset into M (P offset = M offset + 0xe2c):
  +0x000  32 input events x 8: key u8, down u8, (2 pad), time f32
  +0x100  10 queue slots x 16: row pointer, key u8 (+4), time f32 (+8),
          queued-at f32 (+0xc)
  +0x1a0  key state bytes, one per key 1..0x10 (+0x1a0 + key)
  +0x1b4  clock f32           +0x1b8  queue count     +0x1bc queue head
  +0x1c0  event write index   +0x1c4  hold time f32   +0x1c8 hold key u8
  +0x1cc  last queued id      +0x1d0  window scale f32 (1/60)
  +0x1d4  matched this frame  +0x1d5  any key down    +0x1d8 player pointer

The trick table (0x66c8e0, stride 0x58, 95 rows): the exe holds id, clip,
clip2, flags, +0x10, +0x14 and type (+0x18); the three keys (+0x1c..0x1e),
the window (+0x50) and the score (+0x54) are filled at start-up from
TRICKDATA.DAT (SYSTEM.ST2) by FUN_00502a50/FUN_00502680. The install file
is read here at run time and never written to a tracked path.
"""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, CHECKS)
sys.path.insert(0, os.path.dirname(CHECKS))                   # tools/compare
sys.path.insert(0, os.path.dirname(os.path.dirname(CHECKS)))  # tools
import limits_model as lm  # noqa: E402
import snapshot  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(CHECKS)))
f32 = np.float32
MO = 0xe2c                     # the matcher object inside the player

# ---------------------------------------------------------------------------
# Shipped data

ROW0, STRIDE, NROWS = 0x66c8e0, 0x58, 95
LISTS, LIST_STRIDE, LIST_LEN = 0x66a34c, 163 * 4, 70   # surfer table +0x14, 70 ids
DIRS = 0x66c7a0                                          # 16 dwords: stick bits -> PAD_* 1..8
KEYS = {"PAD_U": 1, "PAD_D": 2, "PAD_L": 3, "PAD_R": 4, "PAD_UL": 5, "PAD_UR": 6,
        "PAD_DL": 7, "PAD_DR": 8, "PAD_CIRCLE": 9, "PAD_CROSS": 10, "PAD_TRIANGLE": 11,
        "PAD_SQUARE": 12, "PAD_L1": 13, "PAD_L2": 14, "PAD_R1": 15, "PAD_R2": 16,
        "PAD_NONE": 0xff, "PAD_RELEASE": 0x11, "PAD_LAUNCH": 0x12}   # FUN_00502680
# FUN_004f1210: key <- action (control, PC key, buttons bit of the recordings)
BUTTON_KEYS = [(9, 0xb9, 2), (0xc, 0xbb, 3), (0xb, 0xba, 0), (10, 0xb8, 1)]
# key 9 CIRCLE <- 0xb9 = control 0x0b (G, bit2); 0xc SQUARE <- 0xbb = 0x0d (C, bit3);
# 0xb TRIANGLE <- 0xba = 0x0e (F, bit0); 10 CROSS <- 0xb8 = 0x0a (J, bit1)
# (registrations FUN_00513730 0x51382b..0x51385b; bits: tap_real BUTTONS_HEADER)


class Row:
    __slots__ = ("id", "clip", "clip2", "flags", "w10", "w14", "type", "k1", "k2", "k3",
                 "window", "points")

    def __repr__(s):
        return "Row(%d clip %d/%d flags %#x type %d keys %d,%d,%d win %d)" % (
            s.id, s.clip, s.clip2, s.flags, s.type, s.k1, s.k2, s.k3, s.window)


_TABLE = None


def trickdata_lines():
    """TRICKDATA.DAT from SYSTEM.ST2 (install data: run time only)."""
    import st2
    with st2.Stash(os.path.join(lm.GAME, "Data", "SYSTEM.ST2")) as st:
        text = st.read(st.find("TRICKDATA.DAT")).decode("latin1")
    return text.split("\n")


def table():
    """The 95 rows as the game has them after FUN_00502a50."""
    global _TABLE
    if _TABLE is not None:
        return _TABLE
    lines = trickdata_lines()
    rows = []
    for r in range(NROWS):
        v = struct.unpack("<7i", lm.exe_bytes(ROW0 + r * STRIDE, 0x1c))
        row = Row()
        row.id, row.clip, row.clip2, row.flags, row.w10, row.w14, row.type = v
        # sscanf("%[^,], %[^,], %[^,], %d, %d, ") into +0x1f, +0x2f, +0x3f, +0x50, +0x54
        f = [x.strip() for x in lines[r].split(",")]
        # a name FUN_00502680 does not know leaves the key byte as the exe has it (0)
        row.k1, row.k2, row.k3 = (KEYS.get(f[i], 0) for i in range(3))
        row.window, row.points = int(f[3]), int(f[4])
        rows.append(row)
    _TABLE = rows
    return rows


def surfer_list(s):
    """The surfer's 70 trick ids (static .data; the matcher's order)."""
    return list(struct.unpack("<70i", lm.exe_bytes(LISTS + LIST_STRIDE * s, 4 * LIST_LEN)))


_DIRS = None


def stick_dir(sx, sy):
    """FUN_004f1100: 0xc2 is control 3 (stick_y, Up = -1), 0xc3 control 2 (stick_x)."""
    global _DIRS
    if _DIRS is None:
        _DIRS = struct.unpack("<16I", lm.exe_bytes(DIRS, 64))
    u = 0
    y = f32(sy); x = f32(sx)
    if y < f32(-0.4):
        u = 1
    elif y > f32(0.4):
        u = 2
    if x < f32(-0.4):
        u |= 4
    elif x > f32(0.4):
        u |= 8
    return _DIRS[u]


# ---------------------------------------------------------------------------
# Loading: only the player bytes these checks read (the .snap's player
# region is 0x2000 bytes per record), plus h, the header and track 0.

KEEP = [(0x0, 0x60), (0x160, 0x220), (0x450, 0x480), (0xd14, 0xd18), (0xd2c, 0xd30), (0xd60, 0xd7c),
        (0xdb0, 0xdb8), (0xe2c, 0x1010), (0x1560, 0x15e0), (0x1810, 0x1830),
        (0x1840, 0x1880), (0x1920, 0x1930), (0x1960, 0x1968), (0x19b0, 0x19d0),
        (0x1a00, 0x1a08)]
_COL = {}
_n = 0
for _a, _b in KEEP:
    for _o in range(_a, _b):
        _COL[_o] = _n; _n += 1
KEEP_N = _n
KEEP_IDX = np.array([o for a, b in KEEP for o in range(a, b)])


class Rec:
    """A recording as arrays: H (frame, clock, dt, flags, sx, sy, buttons),
    P (kept player bytes), hb (body step h, f32), T (timers bytes 0..0x70)."""

    def __init__(s, d, beach):
        s.H = d["H"]; s.P = d["P"]; s.hb = d["hb"]; s.T = d["T"]; s.beach = beach
        s._cache = {}
        s.st = s.i(0x2c); s.md = s.i(0x34)

    def col(s, o, n):
        c = _COL[o]
        assert _COL[o + n - 1] == c + n - 1, hex(o)
        return s.P[:, c:c + n]

    def _c(s, key, o, n, ty):
        v = s._cache.get((key, o))
        if v is None:
            v = s.col(o, n).copy().view(ty)[:, 0]
            s._cache[(key, o)] = v
        return v

    def u(s, o): return s._c("u", o, 4, np.uint32)
    def i(s, o): return s._c("i", o, 4, np.int32)
    def b(s, o): return s.col(o, 1)[:, 0]
    def f(s, o): return s._c("f", o, 4, np.float32)
    def h16(s, o): return s._c("h", o, 2, np.int16)

    def pbytes(s, k, o, n):
        c = _COL[o]
        return bytes(s.P[k, c:c + n])

    def live(s, k):
        return not (int(s.H[k, 3]) & (lm.SKIP_FLAGS | snapshot.DEMO))

    def pair_ok(s, k):
        return (k + 1 < len(s.H) and s.live(k) and s.live(k + 1)
                and s.H[k + 1, 0] == s.H[k, 0] + 1)

    def track(s, k):
        t = s.T[k]
        if not np.frombuffer(t[4:8].tobytes(), np.uint32)[0]:
            return None
        g = lambda o, ty=np.float32: np.frombuffer(t[8 + o:8 + o + 4].tobytes(), ty)[0]
        return dict(time=f32(g(0x48)), end=f32(g(0x50)), blend=f32(g(0x58)),
                    elapsed=f32(g(0x5c)), flags=int(g(0x60, np.uint32)),
                    loops=int(np.frombuffer(t[8 + 0x64:8 + 0x66].tobytes(), np.int16)[0]))


def load(path, cache_dir):
    stem = os.path.splitext(os.path.basename(path))[0]
    cache = os.path.join(cache_dir, "%s.trick%d.npz" % (stem, KEEP_N))
    if os.path.exists(cache) and os.path.getmtime(cache) >= os.path.getmtime(path):
        d = dict(np.load(cache, allow_pickle=False))
        return Rec(d, str(d["beach"]))
    header, recs = snapshot.read(path)
    H, P, HB, T = [], [], [], []
    zero = bytes(KEEP_N)
    for r in recs:
        H.append((r.frame, r.clock, r.dt, r.flags, r.stick_x, r.stick_y, r.buttons))
        g = r.regions
        if not g:
            P.append(zero); HB.append(0.0); T.append(bytes(0x70)); continue
        pl = np.frombuffer(g["player"], np.uint8)
        P.append(pl[KEEP_IDX].tobytes())
        HB.append(struct.unpack_from("<f", g["body"], 0x80)[0])
        T.append(g.get("timers", bytes(0x70))[:0x70])
    d = dict(H=np.array(H, dtype=np.float64),
             P=np.frombuffer(b"".join(P), np.uint8).reshape(len(P), KEEP_N),
             hb=np.array(HB, dtype=np.float32),
             T=np.frombuffer(b"".join(T), np.uint8).reshape(len(T), 0x70),
             beach=np.array(header.get("beach", "")))
    os.makedirs(cache_dir, exist_ok=True)
    np.savez(cache, **d)
    return Rec(d, header.get("beach", ""))


# ---------------------------------------------------------------------------
# The matcher object

class Matcher:
    """M = P+0xe2c as fields (see the module doc)."""
    FIELDS = ("ev_key", "ev_down", "ev_t", "q_ptr", "q_key", "q_t", "q_enq", "keys",
              "clock", "n", "hd", "wi", "hold_t", "hold_k", "last", "scale", "f1d4", "f1d5")

    @staticmethod
    def from_bytes(b):
        m = Matcher()
        m.ev_key = [b[i * 8] for i in range(32)]
        m.ev_down = [b[i * 8 + 1] for i in range(32)]
        m.ev_t = [f32(struct.unpack_from("<f", b, i * 8 + 4)[0]) for i in range(32)]
        m.q_ptr = [struct.unpack_from("<I", b, 0x100 + i * 16)[0] for i in range(10)]
        m.q_key = [b[0x104 + i * 16] for i in range(10)]
        m.q_t = [f32(struct.unpack_from("<f", b, 0x108 + i * 16)[0]) for i in range(10)]
        m.q_enq = [f32(struct.unpack_from("<f", b, 0x10c + i * 16)[0]) for i in range(10)]
        m.keys = [b[0x1a0 + k] for k in range(0x11)]
        m.clock = f32(struct.unpack_from("<f", b, 0x1b4)[0])
        m.n, m.hd, m.wi = struct.unpack_from("<3i", b, 0x1b8)
        m.hold_t = f32(struct.unpack_from("<f", b, 0x1c4)[0])
        m.hold_k = b[0x1c8]
        m.last = struct.unpack_from("<i", b, 0x1cc)[0]
        m.scale = f32(struct.unpack_from("<f", b, 0x1d0)[0])
        m.f1d4, m.f1d5 = b[0x1d4], b[0x1d5]
        return m

    def copy(s):
        m = Matcher()
        for k in Matcher.FIELDS:
            v = getattr(s, k)
            setattr(m, k, list(v) if isinstance(v, list) else v)
        return m

    def diff(s, o):
        """Field names that differ (floats bit-compared)."""
        out = []
        for k in Matcher.FIELDS:
            a, b = getattr(s, k), getattr(o, k)
            if isinstance(a, list):
                if any(not _eq(x, y) for x, y in zip(a, b)):
                    out.append(k)
            elif not _eq(a, b):
                out.append(k)
        return out

    def flush(s):
        """FUN_004f10a0: event keys, queue, hold, count, head, write index,
        0x1d4/0x1d5 := 0. Event down bytes and times, key states, clock,
        last and scale are kept."""
        s.ev_key = [0] * 32
        s.q_ptr = [0] * 10; s.q_key = [0] * 10; s.q_t = [f32(0)] * 10; s.q_enq = [f32(0)] * 10
        s.hold_k = 0; s.hold_t = f32(0); s.n = 0; s.hd = 0; s.wi = 0; s.f1d5 = 0; s.f1d4 = 0


def _eq(a, b):
    if isinstance(a, (np.floating, float)) or isinstance(b, (np.floating, float)):
        return np.float32(a).tobytes() == np.float32(b).tobytes()
    return a == b


class Ctx:
    """The player words the matcher and the arms read (record N), with the
    trick words they write."""
    WORDS = (("state", 0x2c, "i"), ("base", 0x30, "i"), ("mode", 0x34, "i"),
             ("mode_copy", 0x38, "i"), ("air", 0x454, "b"), ("f45d", 0x45d, "b"),
             ("f460", 0x460, "b"), ("f461", 0x461, "b"), ("f462", 0x462, "b"),
             ("d6c", 0xd6c, "f"), ("d78", 0xd78, "i"), ("zone", 0xdb4, "i"),
             ("stance", 0x1dc, "b"), ("t1e4", 0x1e4, "f"), ("t1e8", 0x1e8, "f"),
             ("start", 0x1f0, "b"), ("clip", 0x210, "h"), ("clip2", 0x216, "h"),
             ("bonus", 0x1574, "b"), ("surfer", 0x1598, "i"), ("f20", 0x15d8, "b"),
             ("cur", 0x1814, "i"), ("evl", 0x1818, "i"), ("req", 0x181c, "i"),
             ("req_prev", 0x1820, "i"), ("f1824", 0x1824, "b"), ("loop", 0x1825, "b"),
             ("looping", 0x1826, "b"), ("pend", 0x1827, "b"), ("in1", 0x1828, "b"),
             ("done", 0x1844, "b"), ("t184c", 0x184c, "i"), ("t1858", 0x1858, "i"),
             ("yaw", 0x1878, "b"), ("clk", 0x19b4, "f"), ("f19c8", 0x19c8, "b"),
             ("f1924", 0x1924, "i"), ("P", MO + 0x1d8, "u"))

    @staticmethod
    def from_rec(r, k):
        c = Ctx()
        for name, o, ty in Ctx.WORDS:
            v = {"i": r.i, "b": r.b, "f": r.f, "h": r.h16, "u": r.u}[ty](o)[k]
            setattr(c, name, f32(v) if ty == "f" else int(v))
        c.m = Matcher.from_bytes(r.pbytes(k, MO, 0x1dc))
        return c

    def copy(s):
        c = Ctx()
        for name, _, _ in Ctx.WORDS:
            setattr(c, name, getattr(s, name))
        c.m = s.m.copy()
        return c


# ---------------------------------------------------------------------------
# FUN_004f1c30 and its parts

def _rec_key(m, k, v):
    """FUN_004f1190."""
    if v:
        m.f1d5 = 1
    if m.keys[k] != v:
        m.keys[k] = v
        m.ev_key[m.wi] = k; m.ev_down[m.wi] = v; m.ev_t[m.wi] = m.clock
        m.wi = (m.wi + 1) % 32


def read_keys(m, sx, sy, buttons):
    """FUN_004f1210: the eight directions, then CIRCLE, SQUARE, TRIANGLE,
    CROSS, then keys 0xd..0x10 (always 0)."""
    d = stick_dir(sx, sy)
    for k in range(1, 9):
        _rec_key(m, k, 1 if d == k else 0)
    for key, _, bit in BUTTON_KEYS:
        _rec_key(m, key, 1 if (int(buttons) >> bit) & 1 else 0)
    for k in range(0xd, 0x11):
        _rec_key(m, k, 0)


def _find(m, start, skip, W, stop):
    """FUN_004f13d0 (param_5 = 0 at every call): walk back from start - skip
    to the first press, -1 when an event (key != 0) is older than W or the
    walk comes back to stop."""
    u = start - skip
    if u < 0:
        u += 32
    while True:
        if m.ev_key[u] != 0:
            if float(W) < float(m.clock) - float(m.ev_t[u]):
                return -1
            if m.ev_down[u]:
                return u
        u -= 1
        if u < 0:
            u = 31
        if u == stop:
            return -1


def _consume(m, key):
    """FUN_004f1450(key, 1): the newest press of key loses its key byte."""
    i = m.wi - 1
    if i < 0:
        i = 31
    while True:
        if m.ev_key[i] == key and m.ev_down[i] == 1:
            m.ev_key[i] = 0
            return
        i -= 1
        if i < 0:
            i = 31
        if i == m.wi:
            return


def held(m):
    """FUN_004f1370: 1 when no release of the hold key is newer than the
    hold time (0 when no hold key)."""
    if not m.hold_k:
        return False
    i = m.wi - 1
    if i < 0:
        i = 31
    while True:
        if i == m.wi:
            return True
        if (m.ev_key[i] == m.hold_k and not m.ev_down[i]
                and float(m.hold_t) < float(m.ev_t[i])):
            return False
        i -= 1
        if i < 0:
            i = 31


def _enqueue(m, c, row, key, t, notes):
    """FUN_004f14a0."""
    if m.n == 10:
        return
    if row.flags & 0x10 and row.id == m.last:
        return
    m.f1d4 = 1
    if row.flags & 2:
        c.f1924 = row.id; notes.append("flag-2 row %d: 0x1924.. (no queue)" % row.id)
        m.hold_t = t; m.hold_k = key
        return
    if row.flags & 4 and c.zone == 9 and c.state != 0x4f:
        notes.append("flag-4 row %d in zone 9: FUN_004da580 (not modelled)" % row.id)
        m.hold_t = t; m.hold_k = key
        return
    if row.flags:
        i = (m.hd + m.n) % 10
        m.q_ptr[i] = ROW0 + row.id * STRIDE; m.q_enq[i] = m.clock; m.q_t[i] = t; m.q_key[i] = key
        m.n += 1
        m.last = row.id


def match(m, c, sx, sy, notes, surfer=None):
    """FUN_004f15c0 (cheat byte *(0x71bea8)+0x5d taken as 0: the surfer's
    70-id list). Returns the row id queued, or None."""
    rows = table()
    s = c.surfer if surfer is None else surfer
    for rid in surfer_list(s):
        R = rows[rid]
        if R.flags & 0x80:                       # byte 0x66c8ec < 0
            if not c.bonus:                      # FUN_004f6e00: P+0x1574
                continue
            notes.append("row %d needs FUN_00561e60 (taken as true)" % rid)
        if R.k1 == 0xff or R.flags & 0x400:
            continue
        ty = R.type
        if ty == 6 and not (c.air and c.f462):
            continue
        if ty == 4:
            if c.mode != 7:                      # *(P+0xd2c) is P: its mode
                continue
        elif c.mode == 7:
            continue
        if ty == 1 and c.state not in (0xd, 0xe) and not c.air and c.d78 == 0:
            continue
        if ty in (8, 4, 5) and c.air:
            continue
        if ty in (0, 9) and not c.air:
            continue
        three = R.k3 != 0xff
        if three:
            A, B, C = R.k2, R.k3, R.k1
        else:
            A, B, C = R.k1, R.k2, None
        s_ = m.wi - 1
        if s_ < 0:
            s_ = 0x1f
        W = f32(f32(R.window) * m.scale)
        consume = not (R.flags & 0x10) and not (R.flags & 2)
        if not three and 1 <= A <= 8 and (B < 1 or B > 8):
            e1 = _find(m, s_, 0, W, s_)
            if e1 == -1:
                continue
            e2 = _find(m, e1, 1, W, s_)
            d = stick_dir(sx, sy)
            pair = e2 != -1
            if d == 0 and not pair:
                continue
            if pair:
                if m.ev_key[e1] == A and m.ev_key[e2] == B:
                    t = m.ev_t[e2]
                    if consume:
                        _consume(m, A); _consume(m, B)
                    _enqueue(m, c, R, B, t, notes)
                    return rid
                if m.ev_key[e2] == A and m.ev_key[e1] == B:
                    if consume:
                        _consume(m, A)
                    t = m.ev_t[e1]
                    if consume:
                        _consume(m, B)
                    _enqueue(m, c, R, B, t, notes)
                    return rid
                continue
            # one press in the window, a direction held now
            if d != A:
                continue
            if m.ev_key[e1] == B:
                t = m.ev_t[e1]
                if consume:
                    _consume(m, B)
                _enqueue(m, c, R, B, t, notes)
                return rid
            if not (R.flags & 2) or m.hold_k != B or not held(m):
                continue
            _enqueue(m, c, R, B, m.clock, notes)     # flag 2: no consume
            return rid
        else:
            e1 = _find(m, s_, 0, W, s_)
            if e1 == -1:
                return None                           # 0x4f19c0: the whole search ends
            e2 = _find(m, e1, 1, W, s_)
            if e2 == -1:
                continue
            if m.ev_key[e2] != A or m.ev_key[e1] != B:
                continue
            t = m.ev_t[e1]
            cnt = 0
            if three:
                e = _find(m, e2, 1, W, s_)
                if e == -1 or m.ev_key[e] != C:
                    continue
                cnt = 1
            if consume:
                _consume(m, A); _consume(m, B)
                if cnt:
                    # 0x4f1a99..0x4f1a9d: the key consumed is the low byte of
                    # the stack dword at [esp+0x48+4*row id], not the saved C
                    # (a game bug; TRICK.md 12.2). third_key() gives it where
                    # the binary fixes it; elsewhere it is a run-time value of
                    # the world update and nothing is consumed here (the
                    # play-time rule of TRICK.md 12.2).
                    key = third_key(rid, getattr(c, "P", None), getattr(c, "h_step", None), C)
                    if key is None:
                        notes.append("3-key row %d: third byte [esp+0x48+4*%d] is a run-time value (%s); "
                                     "not consumed" % (rid, rid, third_slot(rid)[0]))
                    else:
                        _consume(m, key)
            _enqueue(m, c, R, B, t, notes)
            return rid
    return None


# ---------------------------------------------------------------------------
# The three-key rows' third consume (TRICK.md 12.2)
#
# FUN_004f15c0 reads the byte at [ESP + 0x48 + 4*id] (0x4f1a99..0x4f1a9d).
# ESP there is E - 0x70 (SUB ESP,0x60 and four pushes; E = the entry ESP, the
# return address at [E]), so the dword is at E - 0x28 + 4*id. Only index 0 is
# written (0x4f1a53: the saved C, k1). The rest, from the call chain
# FUN_005279f0 -> (vtable 0x633880 slot 1) FUN_004cc3d0 -> FUN_004f1c30
# (at 0x4cc4de) -> FUN_004f1210 / FUN_004f15c0 (both entered with the same E):
# ids 1..7 read E-0x24..E-0xc, left by FUN_004f1210's callees (not traced);
# id 8 is E-8: FUN_004f1210's PUSH EDI (0x4f1211) =
# h (EDI = h in FUN_004cc3d0 from 0x4cc4c0); id 9 is E-4: its PUSH ESI
# (0x4f1210) = T = P+0xe2c; id 10 is [E] = 0x4f1c4d (the return address of
# the call at 0x4f1c48); id 11 is FUN_004f1c30's PUSH ESI (0x4f1c30) = P;
# id 12 the return address 0x4cc4e3; id 13 h (pushed at 0x4cc4d7); id 14
# FUN_004cc3d0's PUSH EDI (0x4cc400) = FUN_005279f0's player counter EDI
# (2 for the first player, 0x528312); id 15 its PUSH EBX (0x4cc3ff); id 16
# its PUSH ESI (0x4cc3d0) = FUN_005279f0's ESI = world+0x140 (0x52830c);
# id 17 the return address 0x528331; id 18 h (pushed at 0x52832d); id >= 19
# the local of FUN_005279f0 at its entry ESP - (0x36c - 4*id).

# FUN_005279f0's locals that it writes before the call at 0x52832e
# (CFG-tracked ESP; entry-relative offsets), by the id that reads them.
W279_LOCALS = {
    23: ("object pointer", 0x527efc),          # -0x310, the second object loop
    24: ("world pointer", 0x527a49),           # -0x30c, EBP = this
    25: ("object pointer or a 0/1 byte", 0x527e3c),   # -0x308; 0x52809e/0x5280b4 write BL
    26: ("0 on the paths that store it", 0x527bfc),    # -0x304
    28: ("list end pointer", 0x527e1a),        # -0x2fc
    44: ("written at 0x527ed8", 0x527ed8),     # -0x2bc
}
# (stack_slots.py derives these from the Ghidra export.)


def third_slot(rid):
    """(class, entry-relative offset) of the dword the third consume of row
    `rid` reads (see above)."""
    off = -0x28 + 4 * rid
    if rid == 0:
        return "saved C", off
    if rid <= 7:
        return "FUN_004f1210 callee frame", off
    fixed = {8: "h", 9: "T = P+0xe2c", 10: "return 0x4f1c4d", 11: "P", 12: "return 0x4cc4e3",
             13: "h", 14: "player counter (2)", 15: "FUN_005279f0 EBX", 16: "world+0x140",
             17: "return 0x528331", 18: "h"}
    if rid in fixed:
        return fixed[rid], off
    w = 0x36c - 4 * rid
    if rid in W279_LOCALS:
        return "world-update local -%#x: %s" % (w, W279_LOCALS[rid][0]), off
    return "world-update local -%#x: not written before the call" % w, off


def third_key(rid, P=None, h=None, C=None):
    """The key byte the third consume uses, where the binary fixes it (with
    the player pointer P and the step h when given); None where it is a
    run-time value. A byte with no press in the ring consumes nothing."""
    if rid == 0:
        return C
    if rid == 10:
        return 0x4d
    if rid == 12:
        return 0xe3
    if rid == 17:
        return 0x31
    if rid == 14:
        return 2
    if rid in (9, 11) and P is not None:
        return ((P + 0xe2c) if rid == 9 else P) & 0xff
    if rid in (8, 13, 18) and h is not None:
        return struct.unpack("<I", struct.pack("<f", float(h)))[0] & 0xff
    return None


def pressable(key):
    """A key FUN_004f1210 can write as a press: 1..0xc (0xd..0x10 are always 0)."""
    return key is not None and 1 <= key <= 0xc


# ---------------------------------------------------------------------------
# Rows the matcher can never queue (TRICK.md 12.5)

def never_match(R):
    """Skipped before the key test, or a key FUN_004f1210 never writes."""
    if R.k1 == 0xff or R.flags & 0x400:
        return True
    ks = [R.k1, R.k2] + ([R.k3] if R.k3 != 0xff else [])
    return any(not pressable(k) and not (1 <= k <= 8) for k in ks)


def path(R):
    """6: direction + button (2.2 step 6); 7: every other row."""
    three = R.k3 != 0xff
    return 6 if (not three and 1 <= R.k1 <= 8 and not 1 <= R.k2 <= 8) else 7


def shadowed(ids):
    """Rows of the list (in matcher order) that an earlier row always takes
    first: same keys and type, the earlier row's gates no stronger (no 0x80
    unless the later has it; flag 2 on the later only if on the earlier),
    and its window equal (path 6) or not shorter (path 7, whose early return
    on no newest press in the window ends the search anyway). Returns
    {later id: earlier id}."""
    rows = table(); out = {}
    for j, rid in enumerate(ids):
        R = rows[rid]
        if never_match(R):
            continue
        for qid in ids[:j]:
            Q = rows[qid]
            if never_match(Q) or (Q.k1, Q.k2, Q.k3, Q.type) != (R.k1, R.k2, R.k3, R.type):
                continue
            if Q.flags & 0x80 and not R.flags & 0x80:
                continue
            if R.flags & 2 and not Q.flags & 2:
                continue
            if Q.window == R.window or (path(R) == 7 and Q.window > R.window):
                out[rid] = qid
                break
    return out


def request(c, rid):
    """FUN_004c8e40(id)."""
    if rid != c.cur:
        c.req = rid; c.pend = 1
        c.loop = (table()[rid].flags >> 4) & 1


def dequeue(m, c, notes):
    """FUN_004f1b40. Returns the id requested, or None."""
    out = None
    if m.n != 0 and not c.f20:
        i = m.hd
        if float(m.clock) - float(m.q_enq[i]) < 3.0:
            m.hold_k = m.q_key[i]; m.hold_t = m.q_t[i]
            for e in range(32):
                if m.ev_down[e] and m.ev_key[e] and m.ev_key[e] != m.hold_k:
                    m.ev_key[e] = 0; m.ev_down[e] = 0
            rid = (m.q_ptr[i] - ROW0) // STRIDE
            if table()[rid].flags & 0x20:
                c.f20 = 1                            # 0x4f1bec
            request(c, rid)
            out = rid
        m.hd = (m.hd + 1) % 10
        m.n -= 1
    return out


def trick_input(c, h, sx, sy, buttons, notes):
    """FUN_004f1c30(h) as called at 0x4cc4de: skipped in modes 1, 3, 4, 8.
    Returns (row queued, id requested)."""
    if c.mode in (1, 3, 4, 8):
        return None, None
    m = c.m
    m.f1d4 = 0; m.f1d5 = 0
    c.h_step = h                     # pushed at 0x4cc4d7: the third consume's id 13
    read_keys(m, sx, sy, buttons)
    q = match(m, c, sx, sy, notes)
    rq = dequeue(m, c, notes)
    m.clock = f32(f32(h) + m.clock)
    if m.f1d4:
        m.last = -1
    return q, rq


# ---------------------------------------------------------------------------
# The animation tests on track 0 (TAKEOFF.md 3.4; limits_model.clip_finished)

def blend_done(tr):
    """FUN_004cd150: 0 while flag 0x800 is set and blend > elapsed."""
    if tr is None:
        return True
    return not (tr["flags"] & 0x800 and tr["blend"] > tr["elapsed"])


def clip_ratio(tr):
    """FUN_004cd020: time / end, capped at 1 (1 with no track or end 0)."""
    if tr is None or tr["end"] == 0.0:
        return 1.0
    v = float(tr["time"]) / float(tr["end"])
    return min(v, 1.0)


class NewClip:
    """A track just set by FUN_004ccc70(id, blend, loop): time and elapsed 0
    (TAKEOFF.md 3.2); end unknown here (install), flags with 0x800 (blend)."""

    def __init__(s, cid, blend, loop):
        s.cid, s.blend, s.loop = cid, f32(blend), loop

    def as_track(s):
        return dict(time=f32(0), end=f32(np.inf), blend=s.blend, elapsed=f32(0),
                    flags=0x800 | (4 if s.loop else 0), loops=-1 if s.loop else 0)


# ---------------------------------------------------------------------------
# The arms

def trick_exit_b(c, h, notes):
    """The trick exit of FUN_004d6380 (0xb/0xc), step 6, after the arm's
    other work; only when airborne (the landing exit runs first). True when
    the arm hands over to state 1 (done cleared)."""
    if not c.air:
        c.state = 0x11; c.f20 = 0
        notes.append("0x%x: airborne clear -> 0x11" % c.state)
        return False
    if c.pend and not c.f461:
        c.clk = f32(0); c.state = 1; c.start = 1
        notes.append("0xb/0xc: 0x1827 set, 0x461 clear -> 1")
        return True
    return False


def state1(c, h, track, notes, held_fn=None):
    """FUN_004d6620(h), one pass, on the record-N track `track` (None: no
    track). Returns ('1' | 0xb | 0x11, clip set or None). Steering, spin
    inputs, FUN_004d5bc0 and the score calls are listed, not run."""
    h = f32(h)
    m = c.m
    c.done = 1; c.base = c.state; c.in1 = 1
    c.clk = f32(h + c.clk)
    if c.f19c8:
        c.f462 = 1
    newclip = None
    if c.pend and (c.start or c.t1e8 > f32(0.5) or c.t1e8 < f32(0.07)):
        c.start = 0
        R = table()[c.req]
        clip, clip2 = R.clip, R.clip2
        if c.stance:
            clip = {0xb7: 0xb8, 0xb8: 0xb7}.get(clip, clip)
            clip2 = {9: 0x1e, 0x1e: 9}.get(clip2, clip2)
        c.clip, c.clip2 = clip, clip2
        newclip = NewClip(clip, 0.2, c.loop)
        track = newclip.as_track()
        c.looping = c.loop; c.req_prev = c.req; c.cur = c.req
        c.pend = 0; c.t1e8 = f32(0)
        notes.append("state 1: clip %d/%d blend 0.2 loop %d (row %d)" % (clip, clip2, c.loop, c.req))
    nxt = 1
    if c.looping and m.hold_k:
        h_ = held(m) if held_fn is None else held_fn()
        if not h_ and blend_done(track) and c.clk >= f32(0.5):
            c.state = 0xb; c.evl = -1; c.cur = -1; c.done = 0; nxt = 0xb
            notes.append("state 1: hold released, blend done, 0x19b4 >= 0.5 -> 0xb (pass goes on)")
    if not c.air:
        c.state = 0x11; c.done = 0; c.f20 = 0
        notes.append("state 1: airborne clear -> 0x11")
        nxt = 0x11
    else:
        typ = table()[c.cur].type if 0 <= c.cur < NROWS else None
        if c.cur < 0:
            notes.append("state 1: 0x1814 = %d reads table row %d (out of the table)" % (c.cur, c.cur))
        held6 = typ == 6
        if held6:
            c.yaw = 0; c.t184c = 0
        else:
            notes.append("state 1: stick-x/0x1858 spin cancel, 0xbf/0xbc, FUN_004cdb30 unless 0x1878")
        if not c.looping:
            if track is None or lm.clip_finished(track):
                if held6:
                    notes.append("state 1: held trick loops its clip (+1/+2)")
                else:
                    c.state = 0xb; c.evl = -1; c.cur = -1; c.done = 0; c.f20 = 0; nxt = 0xb
                    notes.append("state 1: clip ended -> 0xb")
            elif clip_ratio(track) > 0.1:
                _e80(c); c.cur = c.req
        else:
            if c.t1e8 > f32(0.07):
                _e80(c)
                if c.cur == c.evl:
                    notes.append("state 1: FUN_004f4570(3) score")
    c.t1e4 = f32(h + c.t1e4); c.t1e8 = f32(h + c.t1e8)
    return nxt, newclip


def _e80(c):
    """FUN_004c8e80: 0x1818 := 0x1814 (and 0x1824 := 1, FUN_004f3fc0) when they differ."""
    if c.evl != c.cur:
        c.f1824 = 1; c.evl = c.cur


def prologue6(c):
    """The mode-6 prologue's trick words (FLIP.md 1, 0x4d48fe..0x4d4952):
    0x19c8 for trick 0x27. A pending 0x27 is dropped whether or not the
    gate passes (every branch joins at 0x4d4952, 0x1827 := 0)."""
    c.f19c8 = 0
    if c.pend and c.req == 0x27:
        if c.d6c < f32(0.4) and not c.f461 and c.f45d and not c.f460:
            c.f19c8 = 1
        c.pend = 0


def c8f10(c):
    """FUN_004c8f10."""
    c.f20 = 0; c.pend = 0; c.req = -1; c.cur = -1; c.evl = -1


def c8f00(c):
    c.evl = -1; c.cur = -1
