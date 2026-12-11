"""SCORE.md as code: the special meter (P+0x1568) and the score object's
values (P+0x1008), read from kspsOLD.exe.

Every constant is read from the image at run time (score_consts); nothing
here is a recording value. The functions mirror the game's, named by
address. The x87 runs at 24-bit precision (WAVE_QUERY.md, CARRIED.md), so
every multiply, add and divide rounds to float32, in the game's order.

The meter object M = P+0x1568 (constructor FUN_004f6a60, reset FUN_004f6ac0):
  +0x04 player id (FUN_004ca6c0)       +0x08 value f32 [0, 1] (P+0x1570)
  +0x0c full u8 (P+0x1574)             +0x10 full-drain clock f32 (P+0x1578)
  +0x14 surface copy i32 (P+0x157c)    +0x18 busy u8 (P+0x1580)
  +0x1c event count i32 (P+0x1584)     +0x20 event window f32 (P+0x1588)
  +0x24 time full f32 (P+0x158c)       +0x28 perfect landings i32 (P+0x1590)
"""
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(CHECKS, "airfix"))
from pe import Image  # noqa: E402

f32 = np.float32

# Player offsets.
M = 0x1568
S = 0x1008
SURFACE = 0xfc          # 0 face, 1 air, 2 tube (FUN_004d6110 callers)
CURRENT = 0x1814        # current trick row id, -1 none
MODE, STATE = 0x34, 0x2c

_C = None


def consts():
    """The score and meter constants, read from the image."""
    global _C
    if _C is not None:
        return _C
    im = Image()
    rf = lambda a: f32(struct.unpack("<f", im.read(a, 4))[0])
    ri = lambda a: struct.unpack("<i", im.read(a, 4))[0]
    # The comments give the image's defaults; tuning() then overwrites the
    # keys the install's file sets (their values are never written here).
    c = dict(
        full_clear=rf(0x66c8c4),        # 0.5: below it the full flag clears
        drain_full=rf(0x66c8c8),        # 0.01: x * h while full
        drain_special=rf(0x66c8cc),     # 0.02 * h while a flag-0x80 trick runs
        drain=rf(0x66c8d0),             # 0.01 * h while not full
        grace=rf(0x66c8d4),             # 5.0 s per perfect landing
        repeat_cap=ri(0x66c8bc),        # 4: the 5th same trick in a combo scores 0
        mult_knee=ri(0x66c8c0),         # 7: entries past it add 0.5 each
        div=ri(0x66c8a8),               # 7500: points -> meter
        div_flag1=ri(0x66c8ac),         # 3500: points -> meter, row flag 1
        diff=[rf(0x66c89c), rf(0x66c8a0), rf(0x66c8a4)],   # wave letter A, B, C
        land=[rf(0x66c85c + 4 * i) for i in range(4)],     # chain K+0x14 0..3
        count=[rf(0x66c818 + 4 * i) for i in range(17)],   # chain/entry n -> n+1
        k_flag1=rf(0x66c86c), k_flag2=rf(0x66c870),       # chain flags 1, 2: x2
        repeat=[rf(0x66c874 + 4 * i) for i in range(5)],   # session count 0..4+
        repeat1=[rf(0x66c888 + 4 * i) for i in range(5)],  # same, row flag 1
        pos=[rf(0x66c808), rf(0x66c80c), rf(0x66c810)],    # S+0x1e4 band
        pos1=[rf(0x66c7fc), rf(0x66c800), rf(0x66c804)],   # E+0x18 band, flag 1
        e_flag1=rf(0x66c8b8),           # 1.2: entry flag 1 on a flag-1 row
        third=rf(0x62f0fc), two_thirds=rf(0x63751c),
        land_q2=rf(0x66c8b0), land_q3=rf(0x66c8b4),       # meter -0.5 / -0.9
        events=[ri(0x633300 + 4 * i) for i in range(0xad)],
        window=[f32(1.0), f32(0.75), f32(0.5), f32(0.25), f32(0.1), f32(0.05)],
        window_rest=f32(0.01),
        trick3=rf(0x62e3b4),            # 0.5: row 3's flat meter value
    )
    c["image"] = dict(c)            # the image's defaults, before the tuning file
    c["mouth"] = [rf(0x66c7f4), rf(0x66c7f8)]
    tuning(c)
    # The window table is immediates in FUN_004f6c50 (0x4f6c78..0x4f6ccc):
    # check them against the image rather than trust the list above.
    imm = [0x4f6c7b, 0x4f6c89, 0x4f6c97, 0x4f6ca5, 0x4f6cb3, 0x4f6cc1]
    got = [f32(struct.unpack("<f", im.read(a, 4))[0]) for a in imm]
    assert got == c["window"], got
    assert f32(struct.unpack("<f", im.read(0x4f6ccf, 4))[0]) == c["window_rest"]
    _C = c
    return c


# FUN_004f5f00 (called from FUN_0050b730 at start-up) reads the install's
# scoring tuning file (SYSTEM.ST2) and overwrites the globals above. The key
# each global takes is the string pushed before its store (0x4f601c..0x4f6a10).
# Value kinds: "f" float, "i" read with %f then truncated (__ftol).
KEYS = [
    ("spin_180", "count", 1, "f"), ("spin_360", "count", 2, "f"), ("spin_540", "count", 3, "f"),
    ("spin_720", "count", 4, "f"), ("spin_900", "count", 5, "f"), ("spin_1080", "count", 6, "f"),
    ("spin_1260", "count", 7, "f"), ("spin_1440", "count", 8, "f"),
    ("rep_1", "repeat", 1, "f"), ("rep_2", "repeat", 2, "f"), ("rep_3", "repeat", 3, "f"),
    ("rep_n", "repeat", 4, "f"),
    ("wave_a", "diff", 0, "f"), ("wave_b", "diff", 1, "f"), ("wave_c", "diff", 2, "f"),
    ("mouth_near", "mouth", 0, "f"), ("mouth_far", "mouth", 1, "f"),
    ("mouth_high", "pos", 0, "f"), ("mouth_med", "pos", 1, "f"), ("mouth_low", "pos", 2, "f"),
    ("face_lip_high", "pos1", 0, "f"), ("face_lip_med", "pos1", 1, "f"),
    ("face_lip_low", "pos1", 2, "f"),
    ("land_perfect", "land", 0, "f"), ("land_regular", "land", 1, "f"),
    ("land_sloppy", "land", 2, "f"), ("land_junk", "land", 3, "f"),
    ("meter_fill_rate", "div", None, "i"), ("meter_fill_rate_face", "div_flag1", None, "i"),
    ("meter_drop_rate", "drain", None, "f"), ("meter_drop_rate_special", "drain_full", None, "f"),
    ("meter_drop_rate_special_face", "drain_special", None, "f"),
    ("meter_penalty_sloppy", "land_q2", None, "f"), ("meter_penalty_junk", "land_q3", None, "f"),
    ("meter_perfect_bonus", "grace", None, "f"),
    ("flag_series_from_floater", "k_flag1", None, "f"),
    ("flag_series_to_fakey", "k_flag2", None, "f"),
    ("face_at_mouth", "e_flag1", None, "f"),
    ("cap_link", "mult_knee", None, "i"), ("cap_cool", "repeat_cap", None, "i"),
]


def tuning_text():
    """The tuning file from the install (run time only, never stored)."""
    sys.path.insert(0, os.path.dirname(os.path.dirname(CHECKS)))   # tools
    sys.path.insert(0, os.path.dirname(CHECKS))                    # tools/compare
    import dataroot
    import st2
    with st2.Stash(os.path.join(dataroot.game(), "Data", "SYSTEM.ST2")) as st:
        return st.read(st.find("SCORING.DAT")).decode("latin1")


def tuning(c):
    """Apply the tuning file to c, as FUN_004f5f00 does; c["tuned"] lists the keys read."""
    words = []
    for line in tuning_text().splitlines():
        words += line.split("//")[0].split()
    vals = dict(zip(words[0::2], words[1::2]))
    c["tuned"] = []
    for key, name, idx, kind in KEYS:
        if key not in vals:
            continue
        v = f32(float(vals[key]))
        v = int(v) if kind == "i" else v
        if idx is None:
            c[name] = v
        else:
            c[name] = list(c[name]); c[name][idx] = v
        c["tuned"].append(key)


class Meter:
    """The meter object's words, as recorded in the player region."""
    __slots__ = ("v", "full", "t10", "fc", "busy", "k", "w", "t24", "n")

    @classmethod
    def at(cls, P, k):
        g = lambda o, t: np.frombuffer(P[k, M + o:M + o + 4].tobytes(), t)[0]
        m = cls()
        m.v = f32(g(8, np.float32)); m.full = int(P[k, M + 0xc])
        m.t10 = f32(g(0x10, np.float32)); m.fc = int(g(0x14, np.int32))
        m.busy = int(P[k, M + 0x18]); m.k = int(g(0x1c, np.int32))
        m.w = f32(g(0x20, np.float32)); m.t24 = f32(g(0x24, np.float32))
        m.n = int(g(0x28, np.int32))
        return m

    def copy(self):
        m = Meter()
        for a in Meter.__slots__:
            setattr(m, a, getattr(self, a))
        return m


def set_value(m, v):
    """FUN_004f6d80."""
    c = consts()
    v = f32(v)
    m.v = v
    if v < c["full_clear"]:
        m.t10 = f32(0); m.full = 0
    if v >= 0:
        if v > 1:
            m.v = f32(1)
    else:
        m.v = f32(0)
    if m.v == f32(1):
        m.full = 1          # (sound 0x68 on the rising edge)


def add(m, d):
    """FUN_004f6d20: the meter rises by a positive change of the combo value."""
    if d > 0:
        set_value(m, f32(d) + m.v)


def sub(m, d):
    """FUN_004f6d50."""
    if d > 0:
        set_value(m, m.v - f32(d))


def on_event(m, code, arg):
    """FUN_004f6c50, the meter's listener (code, player, arg); player matched."""
    c = consts()
    if code == 4:
        k = m.k
        m.w = c["window"][k] if 0 <= k <= 5 else c["window_rest"]
        m.k = k + 1
    elif code == 0:
        m.n = m.n + 1 if arg & 1 else 0
    elif code == 7:
        m.n = 0


def trick_id(P, k):
    """FUN_004d6170 on record k: the running trick's row (-1 none)."""
    g = lambda o: int(np.frombuffer(P[k, o:o + 4].tobytes(), np.int32)[0])
    if g(MODE) == 7:
        if g(STATE) == 0x4e:
            return 0x14
        r = g(0x1974)
        return g(0x1990) if r == -1 else r
    return g(CURRENT)


def update(m, h, fc, tid, cnt, row_flags):
    """FUN_004f6ae0(h, P+0xfc, id, count of id in the combo), every frame
    after the board update (0x4cc55b). Returns the drain applied."""
    c = consts()
    h = f32(h)
    m.fc = fc
    m.busy = 1 if (fc in (1, 2) or tid != -1) else 0
    m.t24 = f32(h + m.t24) if m.full else f32(0)
    d = None
    if not m.full:
        if fc != 2:
            d = f32(c["drain"] * h)
    elif fc not in (1, 2):
        if tid != -1 and row_flags(tid) & 0x80:
            d = f32(c["drain_special"] * h)
        elif not (m.busy and cnt < 4):
            t = f32(h + m.t10)
            m.t10 = t
            f1 = f32(m.n) * c["grace"]
            x = t if t < f1 else max(f32(t - f1), f32(0))
            d = f32(f32(c["drain_full"] * x) * h)
    if d is not None:
        sub(m, d)
    if fc == 0 and not m.busy and m.w > 0:
        m.w = f32(m.w - h)
        if m.w < 0:
            m.k = 0; m.w = f32(0)
    return d


def entry_points(kind, rid, eflags, hold, n, pos, e18, prior, rows, mode1=False):
    """FUN_004f59c0: one combo entry's points. kind 0 trick (rid = row), 1
    event (rid = event id). hold E+0xc, n E+0x10, pos E+0x14 (S+0x1e4 when
    added), e18 E+0x18 (0.5 when added), prior E+0x1c (the session count)."""
    c = consts()
    if eflags & 2:
        return 0
    if kind != 0:
        return int(c["events"][rid])
    r = rows[rid]
    fl = r.flags
    base = f32(r.points)
    q = f32(1)
    if not fl & 4:
        q = c["pos"][0] if pos < c["third"] else (c["pos"][1] if pos <= c["two_thirds"] else c["pos"][2])
    m14 = f32(hold) if fl & 0x12 else f32(1)
    mult = f32(1) if n < 1 else (c["count"][n] if n <= 16 else c["count"][16])
    if mode1:
        rep = f32(1)
    else:
        tab = c["repeat1"] if fl & 1 else c["repeat"]
        rep = tab[min(prior, 4)]
    k10 = c["e_flag1"] if (eflags & 1 and fl & 1) else f32(1)
    k4 = f32(1)
    if fl & 1:
        k4 = c["pos1"][0] if e18 < c["third"] else (c["pos1"][1] if e18 <= c["two_thirds"] else c["pos1"][2])
    # 0x4f5ba6..0x4f5bbc: ((((L x Fm) x R) x N) x Hd) x Mo) x B, each product
    # rounded to float32 by the 24-bit x87, then __ftol (0x607c74) truncates
    v = f32(k4 * k10)
    for x in (rep, mult, m14, q, base):
        v = f32(v * f32(x))
    return int(v)


def entry_meter(kind, rid, points, rows):
    """FUN_004f5bf0: an entry's share of the meter."""
    c = consts()
    if kind == 0:
        if rid == 3:
            return c["trick3"]
        if rows[rid].flags & 1:
            return f32(f32(points) / f32(c["div_flag1"]))
    return f32(f32(points) / f32(c["div"]))


def chain_mult(n, land, flags):
    """FUN_004f5930: a chain's multiplier (n K+0x10, land K+0x14, flags K+0x18)."""
    c = consts()
    n = min(n, 16)
    k = c["k_flag1"] if flags & 1 else f32(1)
    b = c["k_flag2"] if flags & 2 else f32(1)
    # 0x4f5970..0x4f5980: ((land x T[n]) x fakie) x floater
    return f32(f32(f32(c["land"][land] * c["count"][n]) * b) * k)


def difficulty(letter):
    """FUN_004f5510: the current wave's letter (0x90e420 + 20 rw_wave)."""
    c = consts()
    return {"A": c["diff"][0], "C": c["diff"][2]}.get(letter, c["diff"][1])


# ---------------------------------------------------------------------------
# The combo (C = S+0x1b4): chains of entries, as the heap holds them.

class Entry:
    __slots__ = ("kind", "rid", "eflags", "hold", "n", "pos", "lip", "prior", "pts")

    def __init__(s, kind, rid, pos=f32(0.5), prior=0, eflags=0, pts=None):
        s.kind = kind; s.rid = rid; s.eflags = eflags; s.hold = f32(0); s.n = 0
        s.pos = f32(pos); s.lip = f32(0.5); s.prior = prior
        s.pts = pts            # events whose id is unknown: their points

    def copy(s):
        e = Entry(s.kind, s.rid)
        for a in Entry.__slots__:
            setattr(e, a, getattr(s, a))
        return e


class Chain:
    __slots__ = ("n", "land", "flags", "entries")

    def __init__(s):
        s.n = 0; s.land = 1; s.flags = 0; s.entries = []   # FUN_004f5540 defaults

    def copy(s):
        c = Chain(); c.n = s.n; c.land = s.land; c.flags = s.flags
        c.entries = [e.copy() for e in s.entries]
        return c


def entry_pts(e, rows, mode1):
    if e.kind == 1:
        return int(consts()["events"][e.rid]) if e.pts is None else e.pts
    return entry_points(0, e.rid, e.eflags, e.hold, e.n, e.pos, e.lip, e.prior, rows, mode1)


def meter_value(chains, rows, wave, mode1=True):
    """FUN_004f51b0: the combo's meter value."""
    tot = f32(0)
    for c in chains:
        s = f32(0)
        for e in c.entries:
            if e.kind == 1 and e.pts is not None:
                x = f32(f32(e.pts) / f32(consts()["div"]))
            else:
                x = entry_meter(e.kind, e.rid, entry_pts(e, rows, mode1), rows)
            s = f32(x + s)
        v = f32(chain_mult(c.n, c.land, c.flags) * s)        # FUN_004f55f0
        tot = f32((f32(v + v) if c.land == 0 else v) + tot)
    return f32(f32(wave) * tot)


def combo_points(chains, rows, wave, mode1=True):
    """FUN_004f50c0: the combo's points when banked."""
    c_ = consts()
    base = f32(0)
    for c in chains:                                          # FUN_004f5160
        s = f32(0)
        for e in c.entries:                                   # FUN_004f5580
            s = f32(s + f32(entry_pts(e, rows, mode1)))
        base = f32(base + f32(int(f32(chain_mult(c.n, c.land, c.flags) * s))))
    b = int(f32(f32(wave) * base))
    x = f32(0)                                                # FUN_004f52b0
    knee = f32(c_["mult_knee"])
    for c in chains:
        for e in c.entries:
            counted = ((e.kind == 0 and not rows[e.rid].flags & 0x20000 and not e.eflags & 2)
                       or (e.kind == 1 and e.rid == 0x40))
            if counted:
                x = f32(x + (f32(1) if x < knee else f32(0.5)))
    if x <= 1.0:
        x = f32(1.0)
    return int(f32(f32(b) * x))
