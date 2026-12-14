"""The wave timeline (WAVE_TIMELINE.md) as a stand-alone model.

Every operation is rounded to f32 in the binary's own order (the x87 runs at
24-bit precision): `f(a op b)` on Python floats gives the correctly rounded
f32 result for +, -, *, / of f32 operands.

Standard library only, so it runs under WSL's python3 as well as Windows.
Nothing here is game data: the few constants the tick reads from the image
(duration tables, the column weights, flags) are read from kspsOLD.exe at run
time by `Image`, and the schedule and wave lives from the install's .BREAK and
.BEACH files by `beach_files`.
"""
import glob
import math
import os
import struct
import sys

_F = struct.Struct("<f")


def f(x):
    """Round to f32."""
    return _F.unpack(_F.pack(x))[0]


def ftol(x):
    """FUN_00607c74: truncate toward zero (fistp with RC = 11)."""
    return int(math.trunc(x))


FLT_MAX = 3.4028234663852886e38
F01 = f(0.1)      # 0x62e344
F02 = f(0.2)      # 0x684540
F1E4 = f(1e-4)    # 0x62e534

# The flag values the model's code paths assume (WAVE_TIMELINE.md section 1).
# Image raises if kspsOLD.exe holds anything else.
EXPECTED_FLAGS = {"6841f0": 0, "6841f4": 0, "6841f8": 0, "6842cc": 0, "6842dc": 0,
                  "68427c": 0, "6842ac": 0, "684294": 0,
                  "6842d0": 1, "6842d4": 1, "6842d8": 1}

MODES = ["Rush", "BigRush", "Surge", "BigSurge", "Tongue", "BigTongue"]
# The six break-mode objects (WAVE_QUERY.md "The mode curve").
MODE_OBJ = [0x92bcd8, 0x90d5f0, 0x92c370, 0x951fd0, 0x951bf8, 0x90e0d0]


# ---------------------------------------------------------------------------
# Constants read from the image
# ---------------------------------------------------------------------------

class Image:
    """The handful of kspsOLD.exe constants the tick reads."""

    def __init__(self, path):
        d = open(path, "rb").read()
        pe = struct.unpack_from("<I", d, 0x3c)[0]
        if struct.unpack_from("<I", d, pe + 8)[0] != 0x3f40da1b:
            raise ValueError("%s is not the analysed build (PE timestamp 0x3f40da1b)" % path)
        nsec = struct.unpack_from("<H", d, pe + 6)[0]
        opt = struct.unpack_from("<H", d, pe + 20)[0]
        base = struct.unpack_from("<I", d, pe + 24 + 28)[0]
        self._secs = []
        off = pe + 24 + opt
        for _ in range(nsec):
            vsz, va, rsz, raw = struct.unpack_from("<IIII", d, off + 8)
            self._secs.append((base + va, rsz, raw))
            off += 40
        self._d = d
        # Stage durations: the table each mode object's +4 points at.
        self.durations = [[self.f32(p + 4 * i) for i in range(6)]
                          for p in (0x684358, 0x684390, 0x6843c8, 0x684400, 0x684468, 0x6844d0)]
        self.col_weights = [self.f32(0x684134 + 4 * i) for i in range(16)]   # base column masses
        self.focus_weight = self.f32(0x684170)    # 2.0, the rider's column weight
        self.focus_frac = self.f32(0x684174)      # 0.1, [0x950e14] = (xhi - xlo) * this
        self.probe_steps = self.u32(0x684334)     # 200, FUN_005bd2e0 step divisor
        self.build_time = self.f32(0x6841bc)      # 5, phase 0 length
        self.close_time = self.f32(0x6841c0)      # 5, phase 2 length
        self.min_life = self.f32(0x6840e8)        # 15
        self.phase_rate = self.f32(0x6840dc)      # 1, 0x952a18 per tick
        flags = {"6841f0": 0x6841f0, "6841f4": 0x6841f4, "6841f8": 0x6841f8, "6842cc": 0x6842cc,
                 "6842d0": 0x6842d0, "6842d4": 0x6842d4, "6842d8": 0x6842d8, "6842dc": 0x6842dc,
                 "68427c": 0x68427c, "6842ac": 0x6842ac, "684294": 0x684294}
        self.flags = {k: self.u32(a) for k, a in flags.items()}
        bad = {k: v for k, v in self.flags.items() if v != EXPECTED_FLAGS[k]}
        if bad:
            raise ValueError("image flags differ from the ones this model assumes: %r" % bad)
        self.roll_scale = self.f32(0x62e364)      # f32(1/32767), FUN_005bddf0's draw scale

    def raw(self, va, n):
        for v0, rsz, raw in self._secs:
            if v0 <= va < v0 + rsz:
                o = va - v0
                return self._d[raw + o:raw + o + n]
        raise ValueError("%#x is not file-backed" % va)

    def f32(self, va):
        return struct.unpack("<f", self.raw(va, 4))[0]

    def u32(self, va):
        return struct.unpack("<I", self.raw(va, 4))[0]


# ---------------------------------------------------------------------------
# Shipped files: wave lives (.BEACH) and the break schedule (.BREAK)
# ---------------------------------------------------------------------------

def _stash_files(game_dir, names):
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path.insert(0, os.path.join(here, "..", "..", ".."))   # tools/st2.py
    import st2
    names = {n.upper() for n in names}
    out = {}
    for p in sorted(glob.glob(os.path.join(game_dir, "**", "*.ST2"), recursive=True), key=len):
        try:
            s = st2.Stash(p)
        except Exception:
            continue
        with s:
            for e in s.entries:
                try:
                    n = e.name.upper().replace("\\", "/").split("/")[-1]
                except Exception:
                    continue
                if n in names and n not in out:
                    out[n] = s.read(e).decode("latin-1")
        if len(out) == len(names):
            break
    return out


def parse_break(text):
    """Keyframes of a .BREAK as the engine stores them (FUN_005bd630, as
    breakfile.rs `BreakScript::add` reads it): a list of (time, weights[6]).
    A line goes to the first keyframe whose time is not before its own
    (which takes the line's time), else a new one at the end; a weight that
    would take the keyframe's total past 1.01 is cut back to a total of 1.
    Only `break` lines with an exactly spelled mode name count."""
    kfs = []
    for line in text.split(chr(0))[0].splitlines():
        t = line.split("//")[0].split()
        if len(t) >= 3 and t[0] == "break" and t[1] in MODES:
            time = f(float(t[2]))
            weight = f(float(t[3])) if len(t) >= 4 else 1.0
            at = next((i for i, k in enumerate(kfs) if time <= k[0]), len(kfs))
            if at == len(kfs):
                kfs.append([time, [0.0] * 6])
            ws = kfs[at][1]
            total = weight
            for x in ws:
                total = f(total + x)
            rec = weight if not total > f(1.01) else f(weight - f(total - 1.0))
            m = MODES.index(t[1])
            ws[m] = f(ws[m] + rec)
            kfs[at][0] = time
    return [(k[0], k[1]) for k in kfs]


# ---------------------------------------------------------------------------
# The rolls: FUN_005bddf0
# ---------------------------------------------------------------------------

class Lcg:
    """The game's shared generator at *[0x6edea8]: state = state * 0x41c64e6d
    + 0x3039 (mod 2^32); a draw is bits 16..30 of the new state."""

    def __init__(self, seed):
        self.state = seed & 0xffffffff

    def draw(self):
        self.state = (self.state * 0x41c64e6d + 0x3039) & 0xffffffff
        return (self.state >> 16) & 0x7fff


ROLL_SCALE = f(1.0 / 32767.0)    # [0x62e364] = 0x38000100


def roll_keyframe(weights, draw, scale=ROLL_SCALE):
    """One keyframe's roll: r = draw * scale; the first mode whose running
    weight sum exceeds r; 6 (no break) if none does."""
    r = f(float(draw) * scale)
    s = 0.0
    for m in range(6):
        s = f(s + weights[m])
        if s > r:
            return m
    return 6


def roll_wave(keyframes, lcg, scale=ROLL_SCALE):
    """FUN_005bddf0: one draw per keyframe, in keyframe order."""
    return [roll_keyframe(w, lcg.draw(), scale) for _, w in keyframes]


def possible_outcomes(weights, scale=ROLL_SCALE):
    """Every outcome some draw 0..32767 gives."""
    out = set()
    for d in range(32768):
        out.add(roll_keyframe(weights, d, scale))
        if len(out) == 7:
            break
    return out


def beachdata_rows(game_dir):
    """BEACHDATA.DAT as rows of comma-split, stripped columns (column 0 the
    beach id, column 1 the level name; comment lines skipped)."""
    text = next(iter(_stash_files(game_dir, ["BEACHDATA.DAT"]).values()), None)
    if text is None:
        raise ValueError("no BEACHDATA.DAT under %s" % game_dir)
    rows = []
    for line in text.splitlines():
        line = line.split("//")[0]
        cols = [c.strip() for c in line.split(",")]
        if len(cols) > 1 and cols[0]:
            rows.append(cols)
    return rows


def beach_files(game_dir, beach):
    """(lives, keyframes [(time, weights)]) per .BEACH wave row."""
    b = _stash_files(game_dir, [beach + ".BEACH"]).get(beach.upper() + ".BEACH")
    if b is None:
        raise ValueError("no %s.BEACH under %s" % (beach, game_dir))
    rows = [l.split("//")[0].split() for l in b.splitlines()]
    rows = [r for r in rows if r[:1] == ["wave"]]
    lives = [f(float(r[-1])) for r in rows]
    names = [r[3].upper() + ".BREAK" for r in rows]
    files = _stash_files(game_dir, names)
    kfs = [parse_break(files[n]) if n in files else [] for n in names]
    return lives, kfs


# ---------------------------------------------------------------------------
# The tick: FUN_005bb5d0
# ---------------------------------------------------------------------------

class Wave:
    """The timeline state: the 13 recorded words, c, and what the tick keeps
    outside the recording (see WAVE_TIMELINE.md "State")."""

    def __init__(self):
        self.clock = 0.0; self.wphase = 0; self.wk = 0.0; self.phase = 0.0
        self.phase_z = 0.0; self.rate = 0.0; self.vel = 0.0; self.life = 0.0
        self.wave = 0; self.stage = 0; self.sk = 0.0; self.mode = 0; self.flip = 1
        self.c = 0.0
        self.vz = 0.0          # 0x948cc4
        self.fx = 0.0          # 0x938764
        self.fz = 0.0          # 0x93875c
        self.ls = 0.0          # 0x952a34 life start
        self.lk = 0.0          # 0x952a30 life progress
        self.ps = [0.0, 0.0, 0.0]   # 0x952a48 phase starts
        self.pd = [0.0, 0.0, 0.0]   # 0x952a3c phase lengths
        self.D = None          # six duration tables (D[m][0] is written by installs)
        self.S = [[0.0] * 6 for _ in range(6)]   # mode object +8: stage starts
        self.cursor = 0        # keyframe index of 0x938748
        self.infinite = True   # 0x71c084
        self.remaining = 0.0   # [0x71c080] - [0x71c07c]
        # wave-build constants (FUN_005bbb30)
        self.sx = self.sz = self.bc0 = self.bb8 = self.ex = self.ez = 0.0
        # schedule: per wave, keyframe times; break record per wave; lives
        self.times = [[], [], []]; self.brk = [0, 1, 2]; self.lives = [1000.0] * 3; self.nwaves = 3
        self.build = 5.0       # [0x6841bc] phase 0 length
        self.close = 5.0       # [0x6841c0] phase 2 length
        self.min_life = 15.0   # [0x6840e8]
        self.roll = None       # roll(wave, j) -> chosen mode index for keyframe j (6 = none)

    WORDS = ["clock", "wphase", "wk", "phase", "phase_z", "rate", "vel", "life",
             "wave", "stage", "sk", "mode", "flip"]


def set_speeds(w, speedx, speedz, easex, easez, scale2, scale3, xlo, xhi, zlo, zhi):
    """FUN_005bbb30 (wave build): the grid scales and the scaled base speeds."""
    a = scale2 if w.flip else f(-scale2)
    w.sx = f(a / f(xhi - xlo))                 # 0x92bcbc
    w.sz = f(scale3 / f(zhi - zlo))            # 0x92bcb8
    w.bc0 = f(speedx * w.sx)                   # 0x951bc0
    w.bb8 = f(speedz * w.sz)                   # 0x951bb8
    w.ex = easex                               # 0x6841d8
    w.ez = easez                               # 0x6841dc


def speeds(w, dt):
    """FUN_005beac0."""
    ph = w.wphase; p = w.wk
    if ph == 0:
        a = f(1.0 - p)
        w.vel = f(f(f(f(w.ex * a) + 1.0) * p) * w.bc0)
        w.vz = f(f(f(f(a * w.ez) + 1.0) * p) * w.bb8)
    elif ph == 1:
        w.vel = w.bc0; w.vz = w.bb8
    elif ph == 2:
        a = f(1.0 - p)
        w.vel = f(w.bc0 * a); w.vz = f(a * w.bb8)
    if w.stage == 5:
        w.vel = f(f(w.sx / w.D[w.mode][5]) + w.bc0)
    if w.flip:
        w.vel = f(-w.vel)
    v = f(f(dt * w.vel) + w.fx); r = f(v - ftol(v))
    w.fx = f(r + 1.0) if r < 0 else r
    v = f(f(dt * w.vz) + w.fz); r = f(v - ftol(v))
    w.fz = f(r + 1.0) if r < 0 else r
    w.rate = f(w.vel / w.sx)
    w.c = f(w.vz / w.sz)
    w.phase = f(f(dt * w.rate) + w.phase)
    w.phase_z = f(f(dt * w.c) + w.phase_z)


def stages(w):
    """FUN_005bece0 (flags 0x6841f8, 0x6841f0, 0x6842ac, 0x68427c, 0x6841f4
    clear, as in the image)."""
    w.lk = f(f(w.clock - w.ls) / f(w.life - w.ls))
    if w.lk >= 1.0:
        life_end(w)
    ph = w.wphase
    w.wk = f(f(w.clock - w.ps[ph]) / w.pd[ph])
    if w.wk >= 1.0:
        w.wphase = (ph + 1) % 3; w.wk = 0.0          # FUN_005bdfb0
    st = w.stage; D = w.D[w.mode]; S = w.S[w.mode]
    T = 0.0 if w.infinite else w.remaining
    end = f(f(f(D[5] + S[5]) - w.clock) + 15.0)
    if D[st] == 0.0:
        w.sk = 1.0; done = True
    else:
        w.sk = f(f(w.clock - S[st]) / D[st]); done = w.sk >= 1.0
    if done and (w.infinite or not (T <= end) or st != 0):
        advance(w)


def advance(w):
    """FUN_005beec0."""
    if w.stage != 0 or w.wphase == 1:
        w.stage = (w.stage + 1) % 6; w.sk = 0.0
        if w.stage != 0:
            return
    next_keyframe(w)


def keyframe(w, j):
    """(chosen, time) of keyframe j of the current wave's break record. Slots
    past the count up to 8 hold zeros (mode 0 = Rush, time 0)."""
    t = w.times[w.wave]
    if j < len(t):
        return w.roll(w.wave, j), t[j]
    if j < 8:
        return 0, 0.0
    raise RuntimeError("keyframe cursor ran past slot 8 (into the next break record)")


def next_keyframe(w):
    """FUN_005bd860."""
    w.cursor += 1
    w.mode = keyframe(w, w.cursor)[0]
    skip_none(w)
    install(w, f(keyframe(w, w.cursor)[1] - w.clock))


def skip_none(w):
    """FUN_005bd8a0: walk past keyframes that rolled no mode (6)."""
    while w.mode == 6:
        w.cursor += 1
        w.mode = keyframe(w, w.cursor)[0]


def install(w, d):
    """FUN_005bd8d0."""
    D = w.D[w.mode]; S = w.S[w.mode]
    D[0] = d if d != 0.0 else f((0.0 if w.infinite else w.remaining) + 1.0)
    S[0] = f(0.0 + w.clock)
    for i in range(1, 6):
        S[i] = f(D[i - 1] + S[i - 1])
    w.stage = 0; w.sk = 0.0


def life_phases(w):
    """FUN_005bdf00."""
    a = f(w.life - w.clock)
    d0, d2 = w.build, w.close
    d1 = f(f(a - d0) - d2)
    if d1 < 0:
        h = f(a * 0.5); d0 = d2 = h; d1 = 0.0
    w.pd = [d0, d1, d2]
    w.wphase = 0; w.wk = 0.0
    p0 = w.clock; p1 = f(p0 + d0)
    w.ps = [p0, p1, f(p1 + d1)]


def wave_start(w):
    """FUN_005bdd10, timeline part (the wave build FUN_005bb870 and the
    render tables are separate)."""
    life = w.lives[w.wave]
    if life < w.min_life:
        life = w.min_life
    w.lk = 0.0; w.ls = 0.0; w.life = life
    w.clock = 0.0                                   # FUN_005bafc0
    life_phases(w)
    w.cursor = 0                                    # FUN_005bddf0 rolls, then
    w.mode = keyframe(w, 0)[0]
    skip_none(w)
    install(w, f(keyframe(w, w.cursor)[1] - w.clock))


def life_end(w):
    """FUN_005be040 (reached from the tick when rw_clock passes rw_life, and
    from the respawn through FUN_005bdfd0(1))."""
    # 0x5be055: fcomp 0; test ah, 5; jnp ret -- returns only when T < 0
    # (T == 0 and an unordered T both advance).
    if w.infinite or not (w.remaining < 0.0):
        w.wave = (w.wave + 1) % w.nwaves
        wave_start(w)


def tick(w, dt):
    """FUN_005bb5d0, the timeline words. FUN_005bf230 (the render column
    table) is `render_cols` below; it runs between the clock and the speeds
    and reads none of what they write."""
    w.clock = f(dt + w.clock)
    speeds(w, dt)
    stages(w)


# ---------------------------------------------------------------------------
# The render column table: FUN_005bf230 and its helpers
# ---------------------------------------------------------------------------

class Dist:
    """A piecewise-constant distribution: knots x[0..n-1], widths
    w[i] = x[i+1] - x[i] and masses v[i] for the n-1 segments."""

    def __init__(self, x, w, v):
        self.x = list(x); self.w = list(w); self.v = list(v)

    def copy(self):
        return Dist(self.x, self.w, self.v)

    def __eq__(self, o):
        return self.x == o.x and self.w == o.w and self.v == o.v


def shifted(src, scale, off):
    """FUN_005bfa60."""
    return Dist([f(f(scale * x) + off) for x in src.x], [f(scale * w) for w in src.w], src.v)


def mass(s):
    """FUN_005bfef0."""
    t = 0.0
    for v in s.v:
        t = f(t + v)
    return t


def clip(s, lo, hi):
    """FUN_005bfb00, in place."""
    n = len(s.x); i = 0
    while i < n and not (s.x[i] >= lo):
        i += 1
    if i == n:
        # Every knot is below lo. The binary reads x[n], which in the
        # allocator's layout is w[0]; when that is above lo the struct
        # collapses to the single knot lo.
        if n >= 2 and s.w[0] > lo and s.x[n - 1] < lo:
            s.x = [lo]
        else:
            s.x = []
        s.w = []; s.v = []
        return
    if i > 0:
        if s.x[i] > lo and s.x[i - 1] < lo:
            i -= 1; s.x[i] = lo; wo = s.w[i]
            s.w[i] = f(s.x[i + 1] - lo); s.v[i] = f(f(s.w[i] / wo) * s.v[i])
        s.x = s.x[i:]; s.w = s.w[i:]; s.v = s.v[i:]
    n = len(s.x); k = 0
    while k < n and s.x[k] <= hi:
        k += 1
    if k < n:
        if s.x[k] > hi and s.x[k - 1] < hi:
            s.x[k] = hi; wo = s.w[k - 1]
            s.w[k - 1] = f(hi - s.x[k - 1]); s.v[k - 1] = f(f(s.w[k - 1] / wo) * s.v[k - 1])
            k += 1
    s.x = s.x[:k]; s.w = s.w[:k - 1]; s.v = s.v[:k - 1]


def with_left(src, lo, m):
    """FUN_005bfc30: a segment [lo, x0] of mass m in front, if lo < x0."""
    d = src.copy()
    if lo < src.x[0]:
        d.x.insert(0, lo); d.w.insert(0, f(src.x[0] - lo)); d.v.insert(0, m)
    return d


def with_right(src, hi, m):
    """FUN_005bfce0: a segment [x_last, hi] of mass m behind, if hi > x_last."""
    d = src.copy()
    if not (hi <= src.x[-1]):
        d.w.append(f(hi - src.x[-1])); d.x.append(hi); d.v.append(m)
    return d


def squeeze_left(src, m):
    """FUN_005bfda0: clip to [x0 + e, x_last], e = (x_last - x0) * 1e-4, and
    put a sliver [x0, x0 + e] of mass m in front."""
    x0 = src.x[0]; xl = src.x[-1]; e = f(f(xl - x0) * F1E4)
    d = src.copy(); lo = f(e + x0); clip(d, lo, xl)
    d.x.insert(0, x0); d.w.insert(0, f(lo - x0)); d.v.insert(0, m)
    return d


def squeeze_right(src, m):
    """FUN_005bfe60: the mirror of squeeze_left."""
    x0 = src.x[0]; xl = src.x[-1]; e = f(f(xl - x0) * F1E4)
    d = src.copy(); hi = f(xl - e); clip(d, x0, hi)
    d.w.append(f(xl - hi)); d.x.append(xl); d.v.append(m)
    return d


def merge(A, B, mode, t):
    """FUN_005bef10: the union of the two knot sets; each new segment's mass
    from A's and B's masses over it (mode 0: (1-t)*a + t*b; mode 2: a times
    B's segment mass), trimmed to the first..last segment with mass > 0."""
    if mode not in (0, 2):
        raise NotImplementedError("merge mode %d (not used by the tick)" % mode)
    ox = []; ow = []; ov = []
    nmax = len(A.x) + len(B.x)
    ia = ib = 0
    ax = A.x[0]; bx = B.x[0]; av = ainv = bv = binv = 0.0
    prev = f(1e10); first = last = 0; j = 0
    while j < nmax:
        d = f(ax - bx)
        if d < 0:
            x = ax; adv_a, adv_b = True, False
        elif d == 0:
            nmax -= 1; x = ax; adv_a, adv_b = True, True
        else:
            x = bx; adv_a, adv_b = False, True
        if j > 0:
            wseg = f(x - prev); ow.append(wseg)
            ma = f(f(ainv * wseg) * av)
            mb = f(f(wseg * binv) * bv)
            if mode == 0:
                val = f(f(f(1.0 - t) * ma) + f(mb * t))
            else:
                val = f(ma * bv)
            if val > 0:
                if last == 0:
                    first = j - 1
                last = j
            ov.append(val)
        ox.append(x)
        if adv_a:
            ia += 1
            if ia < len(A.x):
                ax = A.x[ia]; av = A.v[ia - 1]; ainv = f(1.0 / A.w[ia - 1])
            else:
                ax = FLT_MAX; av = ainv = 0.0
        if adv_b:
            ib += 1
            if ib < len(B.x):
                bx = B.x[ib]; bv = B.v[ib - 1]; binv = f(1.0 / B.w[ib - 1])
            else:
                bx = FLT_MAX; bv = binv = 0.0
        prev = x; j += 1
    return Dist(ox[first:last + 1], ow[first:last], ov[first:last])


def sample(S, m):
    """FUN_005bf930: m+1 positions splitting S's mass into m equal parts
    (out[0] = x0, out[m] = x_last)."""
    tot = 0.0
    for v in S.v:
        tot = f(tot + v)
    out = [S.x[0]]; cx = S.x[0]; X = S.x[0]; A = 1.0; dens = 1.0; rem = 0.0
    M = float(m); xi = 1; wi = 0
    for _ in range(m - 1):
        if A > rem:
            a = A
            while True:
                a = f(a - rem); rem = S.w[wi]; vv = S.v[wi]; wi += 1
                nxt = S.x[xi]; xi += 1
                a = f(a / dens); dens = f(f(rem * tot) / f(M * vv)); a = f(a * dens)
                X = f(cx + a); cx = nxt
                if not (a > rem):
                    break
            A = a
        out.append(X); X = f(X + dens); A = f(A + dens)
    out.append(S.x[-1])
    return out


def render_cols(base, wphase, wk, stage, sk, mode_dist, body_x, xlo, xhi, flip,
                count=50, focus_weight=2.0, focus_frac=F01):
    """FUN_005bf230, column half (flags 0x6842cc clear, 0x6842d0, 0x6842d4,
    0x6842d8 set). Returns the count+1 table entries at 0x951088. body_x is
    the active player's body x at the tick (None: no player)."""
    W = f(xhi - xlo)
    e = base
    if wphase == 0 and wk < 1.0:
        s = shifted(base, 1.0, f(-f(W * f(1.0 - wk))))
        s1 = mass(s); clip(s, xlo, xhi); s2 = mass(s)
        m = f(f(f(1.0 - wk) * F02) * s1)
        b = with_right(s, xhi, m)
        r = f(f(s1 - s2) - m)
        if not r > 0:
            raise RuntimeError("phase-0 sweep left no mass to squeeze (binary reads an unfilled struct)")
        e = squeeze_left(b, r)
    elif wphase == 2 and wk > 0.0:
        s = shifted(base, 1.0, f(W * wk))
        s1 = mass(s); clip(s, xlo, xhi); s2 = mass(s)
        m = f(f(F02 * wk) * s1)
        b = with_left(s, xlo, m)
        r = f(f(s1 - s2) - m)
        if not r > 0:
            raise RuntimeError("phase-2 sweep left no mass to squeeze (binary reads an unfilled struct)")
        e = squeeze_right(b, r)
    if stage == 1:
        e = merge(e, mode_dist, 0, sk)
    elif stage in (2, 3, 4):
        e = mode_dist
    elif stage == 5:
        e = merge(e, mode_dist, 0, f(1.0 - sk))
    if body_x is not None:
        lo = f(xlo + F01); hi = f(xhi - F01)
        c = body_x if body_x > lo else lo
        if not (c < hi):
            xb = hi
        elif body_x > lo:
            xb = body_x
        else:
            xb = lo
        if flip:
            xb = f(f(xlo + xhi) - xb)
        h = f(f(W * focus_frac) * 0.5)
        x0 = e.x[0]; xl = e.x[-1]
        a = f(x0 + F01); b = f(xb - h); x1 = a if a > b else b
        a2 = f(xl - F01); b2 = f(h + xb); x2 = a2 if a2 < b2 else b2
        F = Dist([x0, x1, x2, xl], [f(x1 - x0), f(x2 - x1), f(xl - x2)], [1.0, focus_weight, 1.0])
        e = merge(e, F, 2, 0.0)
    out = sample(e, count)
    if flip:
        S = f(xlo + xhi); pre = out[:]
        for i in range(count // 2 + 1):
            out[i] = f(S - pre[count - i]); out[count - i] = f(S - pre[i])
    return out


# ---------------------------------------------------------------------------
# Wave build: the mode distributions (FUN_005bd2e0)
# ---------------------------------------------------------------------------

def _seg6(k, t):
    lo, hi = 0, 5
    while hi - lo > 1:
        mid = (lo + hi) // 2
        if t > k[mid]:
            lo = mid
        else:
            hi = mid
    return lo


def _cubic6(c, t):
    i = _seg6(c["k"], t); u = f(t - c["k"][i])
    return f(f(f(f(f(f(c["c3"][i] * u) + c["c2"][i]) * u) + c["c1"][i]) * u) + c["c0"][i])


def probe_line(curves, m, x, xlo, xhi, flip, span):
    """FUN_005be2b0 as the probe runs it: stage 2, phase 1, ripple off.
    curves[m]: the mode object's curve (+0x1c0..+0x250) and, for Tongue,
    its second shape (+0x25c..). span: the slot-2 span the body caches."""
    v = f(f(xhi + xlo) - x) if flip else x
    c = curves[m]
    if m < 4:   # slot 1 at stage 2 is slot 2 (s = 1)
        u = f(f(v - c["origin"]) + f(0.0 * span))
        t = u if u > 0.0 else 0.0
        if not (t < span):
            t = span
        r = f(f(_cubic6(c, t) + v) - t)
    else:       # Tongue: the second shape at the raw x
        r = _cubic6(c["second"], v)
    if r < xlo:
        r = xlo
    elif r > xhi:
        r = xhi
    W = f(xhi - xlo); s = f(f(r - xlo) / W)
    return f(f(s * W) + xlo)


def mode_dist(curves, m, base, xlo, xhi, flip, steps=200):
    """FUN_005bd2e0 for mode m: walk x across the grid in steps of
    mass(base) * w / (v * steps) of the base segment the breaking line is in,
    and put a knot wherever the line leaves that segment, its mass the
    number of steps since the last knot."""
    n = len(base.x)
    tot = mass(base)
    # slot 2's span is cached through a pointer by the first object to run
    # each body: Rush for 0x5c6df0 (modes 0, 1), Surge for 0x5c6c40 (2..5).
    span = curves[0]["span"] if m < 2 else curves[2]["span"]
    xs = [xlo]; ws = []; vs = []
    x = xlo; out = False; cnt = 0; it = 0; seg = 0
    while x <= xhi:
        xq = f(f(xhi + xlo) - x) if flip else x
        L = probe_line(curves, m, xq, xlo, xhi, flip, span)
        if it > 0 and (L < base.x[seg] or L > base.x[seg + 1]):
            out = True
        lo, hi = 0, n - 1
        while hi - lo > 1:
            mid = (lo + hi) // 2
            if base.x[mid] >= L:
                hi = mid
            else:
                lo = mid
        seg = lo
        step = f(f(tot * base.w[seg]) / f(base.v[seg] * float(steps)))
        if out:
            xs.append(x); ws.append(f(xs[-1] - xs[-2])); vs.append(float(cnt)); cnt = 0; out = False
        x = f(step + x); it += 1; cnt += 1
    if not (xs[-1] > xhi):
        xs.append(xhi); ws.append(f(xs[-1] - xs[-2])); vs.append(float(cnt))
    else:
        xs[-1] = xhi; ws[-1] = f(xs[-1] - xs[-2])
    return Dist(xs, ws, vs)


def base_dist(x_knots, weights):
    """The column distribution 0x90ccbc: the grid's x knots, widths
    0x92c618[i] = x[i+1] - x[i] (FUN_005bb870), masses from 0x684134."""
    n = len(x_knots)
    return Dist(x_knots, [f(x_knots[i + 1] - x_knots[i]) for i in range(n - 1)], weights[:n - 1])
