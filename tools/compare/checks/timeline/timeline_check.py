"""Check the wave timeline model (timeline_model.py, WAVE_TIMELINE.md)
against snapshot recordings.

    python3 tools/compare/checks/timeline/timeline_check.py [--game DIR]   (the Game folder or the folder holding it)
        [--no-render] [--example K] FILE.snap ...

For each file, two checks:

  single  every consecutive pair of records: the state is rebuilt from
          record N alone (plus the hidden words the recording does not hold,
          derived as WAVE_TIMELINE.md "Starting from a record" says), one
          tick with record N+1's dt, compared with record N+1.
  free    each run of consecutive records is started from its first record
          and then ticked with nothing reloaded, across wave starts, to its
          end. The inputs taken from outside the state are the dt, the
          moment of each respawn, the roll outcomes, the active body's x, and
          the wave's data (WAVEDATA record, grid box, x knots, mode curves),
          read from the record where a new wave is built.

The rolls are ORACLE-FED: the shared LCG is reseeded from
QueryPerformanceCounter at every respawn, so at each install the checker
reads which keyframe was installed and its mode back from the recording
(File.roll). "Bit-exact with nothing reloaded" holds given those two facts
per install; everything else is carried by the model. Each outcome is also
checked to be possible under the .BREAK weights, and for break record 0
against the rolled modes the recording holds.

Compared: the 13 `wave` words, c (wave2 +0), the current mode's six stage
starts, the mode distributions (exactly) and the 50 render columns (wave2
+8, unless --no-render). Exit status 1 if anything differs by more than
1e-6.

--example K prints the full inputs and outputs of the tick from record K-1
to record K of the first file.

Standard library only (runs under WSL's python3).
"""
import argparse
import json
import mmap
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import timeline_model as tm   # noqa: E402
from timeline_model import f  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))   # tools/compare
import dataroot  # noqa: E402
GAME = dataroot.game()
TOL = 1e-6
_FIX = struct.Struct("<IffIffI")
_W = struct.Struct("<fIffffffIIfII")   # the 13 wave words (SNAPSHOT.md order)

INT_WORDS = {"wphase", "wave", "stage", "mode", "flip"}

# wave2 offsets (SNAPSHOT.md)
W2_C = 0x0
W2_COLS = 0x8
W2_WAVE_INDEX = 0x150
W2_GRID_BOX = 0x190
W2_COLUMNS = 0x1a4 + 0x2804
W2_X_KNOTS = 0x29ac
W2_MODE = 0x5724
MODE_SIZE = 0x2f0
W2_WAVEDATA = 0x68dc


class Snap:
    """Random access to a .snap file's records (memory-mapped)."""

    def __init__(self, path):
        self.path = path
        self._f = open(path, "rb")
        self.m = mmap.mmap(self._f.fileno(), 0, access=mmap.ACCESS_READ)
        if self.m[:8] != b"KSPSNAP1":
            raise ValueError("%s: not a snapshot file" % path)
        hl = struct.unpack_from("<I", self.m, 8)[0]
        self.header = json.loads(self.m[12:12 + hl].decode("utf-8"))
        self.off = {}
        o = 0
        for r in self.header["regions"]:
            self.off[r["name"]] = o
            o += r["size"]
        if "wave2" not in self.off:
            raise ValueError("%s has no wave2 region" % path)
        total = o
        self.pos = []      # payload offset or None
        self.fix = []
        p = 12 + hl
        n = len(self.m)
        while p + _FIX.size <= n:
            fx = _FIX.unpack_from(self.m, p)
            need = _FIX.size + (0 if fx[3] & 1 else total)
            if p + need > n:
                break
            self.fix.append(fx)
            self.pos.append(None if fx[3] & 1 else p + _FIX.size)
            p += need

    def __len__(self):
        return len(self.fix)

    def frame(self, k):
        return self.fix[k][0]

    def dt(self, k):
        return self.fix[k][2]

    def has(self, k):
        return self.pos[k] is not None

    def wave(self, k):
        v = _W.unpack_from(self.m, self.pos[k] + self.off["wave"])
        return dict(zip(tm.Wave.WORDS, v))

    def w2(self, k, o, fmt):
        return struct.unpack_from(fmt, self.m, self.pos[k] + self.off["wave2"] + o)

    def c(self, k):
        return self.w2(k, W2_C, "<f")[0]

    def cols(self, k):
        return list(self.w2(k, W2_COLS, "<50f"))

    def starts(self, k, m):
        return list(self.w2(k, W2_MODE + MODE_SIZE * m + 8, "<6f"))

    def body_x(self, k):
        return struct.unpack_from("<f", self.m, self.pos[k] + self.off["body"] + 0x20)[0]

    def grid_box(self, k):
        return self.w2(k, W2_GRID_BOX, "<4f")

    def wave_index(self, k):
        return self.w2(k, W2_WAVE_INDEX, "<15I")

    def wavedata(self, k):
        return self.w2(k, W2_WAVEDATA, "<10f")

    def x_knots(self, k):
        n = self.w2(k, W2_COLUMNS, "<I")[0]
        return list(self.w2(k, W2_X_KNOTS, "<%df" % n))

    def mode_floats(self, k, m, off, n):
        return list(self.w2(k, W2_MODE + MODE_SIZE * m + off, "<%df" % n))

    def curves(self, k):
        out = []
        for m in range(6):
            g = lambda off, n=6: self.mode_floats(k, m, off, n)   # noqa: E731
            c = dict(k=g(0x1c0), c3=g(0x1f0), c2=g(0x208), c1=g(0x220), c0=g(0x238),
                     origin=g(0x250, 1)[0], span=g(0x1d4, 1)[0])
            c["second"] = dict(k=g(0x25c), c3=g(0x28c), c2=g(0x2a4), c1=g(0x2bc), c0=g(0x2d4))
            out.append(c)
        return out

    def mode_dist(self, k, m):
        """The recorded distribution of mode m (object +0x20: n, x*, w*, v*;
        the arrays lie inside the object)."""
        o = W2_MODE + MODE_SIZE * m
        n, px, pw, pv = self.w2(k, o + 0x20, "<4I")
        base = tm.MODE_OBJ[m]
        rd = lambda p, c: list(self.w2(k, o + (p - base), "<%df" % c)) if c else []   # noqa: E731
        return tm.Dist(rd(px, n), rd(pw, n - 1), rd(pv, n - 1))


def beach_of(snap, game):
    """The `.BEACH` file stem for a recording: the beach id from the snap
    header, looked up in BEACHDATA.DAT (column 0 = id, column 1 = the level
    name the engine loads `<name>.BEACH` by, as WaveSetup::load does)."""
    key = lambda x: x.replace(" ", "").replace("-", "").upper()   # noqa: E731
    want = key(snap.header["beach"])
    rows = tm.beachdata_rows(game)
    for cols in rows:
        if key(cols[0]) == want:
            return cols[1].strip().upper()
    for cols in rows:     # find_beach_row's second try: the level name
        if len(cols) > 1 and key(cols[1]) == want:
            return cols[1].strip().upper()
    raise ValueError("%s: beach %r is not in BEACHDATA.DAT" % (snap.path, snap.header["beach"]))


class File:
    def __init__(self, path, game, image):
        self.s = Snap(path)
        self.img = image
        lives, kfs = tm.beach_files(game, beach_of(self.s, game))
        k0 = next(k for k in range(len(self.s)) if self.s.has(k))
        wi = self.s.wave_index(k0)
        # Wave table rows (0x90e420 + 20w; wave2 +0x150 starts at row 0 +8):
        # +0x10 is the row's break record. The checker takes the .BEACH
        # row's .BREAK file as that record, so they must coincide.
        self.brk = [wi[2], wi[7], wi[12]]
        if self.brk != list(range(len(lives))):
            raise RuntimeError("%s: break records %r are not the .BEACH rows" % (path, self.brk))
        for w, life_bits in ((1, wi[4]), (2, wi[9])):
            if struct.unpack("<f", struct.pack("<I", life_bits))[0] != lives[w]:
                raise RuntimeError("%s: wave %d life differs from the .BEACH row" % (path, w))
        self.lives = lives
        self.kfs = kfs
        self.times = [[t for t, _ in kfs[b]] for b in self.brk]
        self.nwaves = len(lives)
        self.check_record0(k0)
        self._possible = {}
        self.roll_checks = {"possible": 0, "impossible": [], "record0_same": 0, "record0_diff": []}
        # Install events: a record where the current mode or its first two
        # stage starts change, or a wave starts.
        self.events = {}
        prev = None
        for k in range(len(self.s)):
            if not self.s.has(k):
                prev = None
                continue
            r = self.s.wave(k)
            m = r["mode"]
            st = self.s.starts(k, m)
            if prev is not None:
                pm, pst, pclock = prev
                if m != pm or st[:2] != pst[:2] or (r["clock"] == 0.0 and pclock != 0.0):
                    self.events[k] = (r["clock"], m, st[0], st[1])
            prev = (m, self.s.starts(k, m), r["clock"])
        self.issues = []

    def wave_start_at(self, k):
        return (k > 0 and self.s.has(k) and self.s.has(k - 1)
                and self.s.wave(k)["clock"] == 0.0 and self.s.wave(k - 1)["clock"] != 0.0)

    def check_record0(self, k):
        """Break record 0 (0x90d850) overlaps the BigRush window from +0x260:
        its count (+8 = window +0x268) and keyframes j < 4 (chosen +0x26c,
        time +0x270, weights +0x274 + 0x20j) must be the parsed row-0 file."""
        o = W2_MODE + MODE_SIZE * 1
        n = self.s.w2(k, o + 0x268, "<I")[0]
        kf = self.kfs[0]
        if n != len(kf):
            raise RuntimeError("break record 0 count %d, .BREAK row 0 has %d" % (n, len(kf)))
        for j in range(min(n, 4)):
            vals = self.s.w2(k, o + 0x270 + 0x20 * j, "<7f")
            if vals[0] != kf[j][0] or list(vals[1:]) != kf[j][1]:
                raise RuntimeError("break record 0 keyframe %d %r differs from the file %r" % (j, vals, kf[j]))

    # -- roll oracle (ORACLE-FED) ---------------------------------------------
    # The rolls draw from the game's shared LCG (*[0x6edea8]), reseeded from
    # QueryPerformanceCounter at every respawn and stepped by other code in
    # between, so they cannot be computed offline. The checker takes them
    # from the recording: at each install it reads which keyframe was
    # installed (the one whose time gives the recorded stage starts) and the
    # mode, and answers every roll before that keyframe "none" (6). These
    # two facts per install are the only thing fed in; every outcome is then
    # checked to be one the keyframe's weights allow, and for break record 0
    # against the rolled modes the recording holds (BigRush window +0x26c).
    def _match(self, w, j0, ev):
        clock, mode, s0, s1 = ev
        for j in range(j0, 8):
            t = w.times[w.wave]
            tj = t[j] if j < len(t) else 0.0
            d = f(tj - clock)
            d0 = d if d != 0.0 else f((0.0 if w.infinite else w.remaining) + 1.0)
            if s0 == clock and f(clock + d0) == s1:
                if j >= len(t) and mode != 0:
                    continue
                return j
        return None

    def roll(self, w, wave, j):
        """ORACLE-FED. Outcome of keyframe j's roll, read back from the
        install the recording shows at the current record: every keyframe
        before the one installed rolled 'none' (6)."""
        ev = self.events.get(w.k)
        if ev is None:
            self.issues.append("record %d: install with no recorded install" % w.k)
            return 6
        js = self._match(w, j, ev)
        if js is None:
            self.issues.append("record %d: recorded install matches no keyframe" % w.k)
            return ev[1]
        out = 6 if j < js else ev[1]
        weights = self.kfs[self.brk[wave]][j][1]
        key = tuple(weights)
        if key not in self._possible:
            self._possible[key] = tm.possible_outcomes(weights, self.img.roll_scale)
        if out in self._possible[key]:
            self.roll_checks["possible"] += 1
        else:
            self.roll_checks["impossible"].append((w.k, j, out))
        if self.brk[wave] == 0 and j <= 4:
            rec = self.s.w2(w.k, W2_MODE + MODE_SIZE * 1 + 0x26c + 0x20 * j, "<I")[0]
            if rec == out:
                self.roll_checks["record0_same"] += 1
            else:
                self.roll_checks["record0_diff"].append((w.k, j, out, rec))
        return out

    # -- state -------------------------------------------------------------
    def build(self, w, k):
        """Wave-build inputs from record k (FUN_005bbb30, FUN_005bd140)."""
        s = self.s
        xlo, xhi, zlo, zhi = s.grid_box(k)
        wd = s.wavedata(k)
        tm.set_speeds(w, wd[6], wd[7], wd[8], wd[9], wd[2], wd[3], xlo, xhi, zlo, zhi)
        w.xlo, w.xhi = xlo, xhi
        w.base = tm.base_dist(s.x_knots(k), self.img.col_weights)
        curves = s.curves(k)
        w.dists = [tm.mode_dist(curves, m, w.base, xlo, xhi, w.flip, self.img.probe_steps)
                   for m in range(6)]

    def check_dists(self, w, k):
        bad = [tm.MODES[m] for m in range(6) if w.dists[m] != self.s.mode_dist(k, m)]
        return bad

    def state_from(self, k):
        """The timeline state at record k (WAVE_TIMELINE.md "Starting from a
        record")."""
        r = self.s.wave(k)
        w = tm.Wave()
        for n in tm.Wave.WORDS:
            setattr(w, n, r[n])
        w.c = self.s.c(k)
        w.D = [list(d) for d in self.img.durations]
        w.S = [self.s.starts(k, m) for m in range(6)]
        w.lives = self.lives; w.times = self.times; w.nwaves = self.nwaves
        w.build = self.img.build_time; w.close = self.img.close_time; w.min_life = self.img.min_life
        w.roll = lambda wave, j: self.roll(w, wave, j)
        w.k = k
        self.build(w, k)
        # The life began at clock 0 (lives are 1000 s: no life has ended).
        clock = w.clock; w.clock = 0.0; w.ls = 0.0
        tm.life_phases(w)
        w.clock = clock; w.wphase = r["wphase"]; w.wk = r["wk"]
        # The installed keyframe: the one whose time gives the recorded starts.
        m = w.mode
        j = self._match(w, 0, (w.S[m][0], m, w.S[m][0], w.S[m][1]))
        if j is None:
            raise RuntimeError("record %d: no keyframe gives the recorded stage starts" % k)
        t = w.times[w.wave]
        d = f((t[j] if j < len(t) else 0.0) - w.S[m][0])
        w.D[m][0] = d if d != 0.0 else 1.0
        # Zero slots all match alike. A zero slot installed after clock 0 but
        # inside the build phase can only follow the zero slot installed at
        # the wave start (stage 0 ends in the build only for that 1 s stage),
        # so the cursor is one past the first zero slot.
        if j >= len(t) and w.S[m][0] != 0.0 and w.S[m][0] < w.ps[1]:
            j = len(t) + 1
        w.cursor = j
        return w

    def step(self, w, k, render):
        """Tick w (the state of record k-1) to record k. Returns the render
        columns (or None)."""
        w.k = k
        pre = (w.wphase, w.wk, w.stage, w.sk, w.mode)
        tm.tick(w, self.s.dt(k))
        ws = self.wave_start_at(k)
        if ws:
            # The respawn (FUN_005bdfd0(1) -> FUN_005be040), after the tick.
            w.wave = (w.wave + 1) % w.nwaves
            tm.wave_start(w)
            self.build(w, k)
        if not render:
            return None
        if ws:
            # FUN_005bdd10 recomputes the table after the wave starts, with
            # the new state and the respawned body.
            ph, wk, st, sk, mode = w.wphase, w.wk, w.stage, w.sk, w.mode
            bx = self.s.body_x(k)
        else:
            ph, wk, st, sk, mode = pre
            bx = self.s.body_x(k - 1)
        return tm.render_cols(w.base, ph, wk, st, sk, w.dists[mode], bx, w.xlo, w.xhi, w.flip,
                              50, self.img.focus_weight, self.img.focus_frac)[:50]

    def compare(self, w, k, cols):
        r = self.s.wave(k)
        e = {}
        for n in tm.Wave.WORDS:
            e[n] = abs(getattr(w, n) - r[n])
        e["c"] = abs(w.c - self.s.c(k))
        e["starts"] = max(abs(a - b) for a, b in zip(w.S[w.mode], self.s.starts(k, w.mode)))
        if cols is not None:
            e["cols"] = max(abs(a - b) for a, b in zip(cols, self.s.cols(k)))
        return e


def run_file(path, game, image, render):
    F = File(path, game, image)
    s = F.s
    n = len(s)
    ok = True
    # contiguous segments
    segs = []
    a = None
    for k in range(n):
        cont = a is not None and s.has(k) and s.frame(k) == s.frame(k - 1) + 1
        if not cont:
            if a is not None and k - a > 1:
                segs.append((a, k))
            a = k if s.has(k) else None
    if a is not None and n - a > 1:
        segs.append((a, n))

    # single step
    worst = {}; bad = 0; pairs = 0; firsts = []
    for a, b in segs:
        for k in range(a + 1, b):
            w = F.state_from(k - 1)
            cols = F.step(w, k, render)
            e = F.compare(w, k, cols)
            pairs += 1
            for x, y in e.items():
                worst[x] = max(worst.get(x, 0.0), y)
            if max(e.values()) > TOL:
                bad += 1
                if len(firsts) < 5:
                    firsts.append((k, {x: y for x, y in e.items() if y > TOL}))
    ok &= bad == 0
    print("%s  single: %d pairs, %d over 1e-6, worst %s" % (
        os.path.basename(path), pairs, bad, fmt_worst(worst)))
    for x in firsts:
        print("    record", x[0], x[1])

    # free run
    worst = {}; bad = 0; steps = 0; starts = 0; firsts = []; dist_bad = []
    for a, b in segs:
        w = F.state_from(a)
        d = F.check_dists(w, a)
        if d:
            dist_bad.append((a, d))
        for k in range(a + 1, b):
            cols = F.step(w, k, render)
            if F.wave_start_at(k):
                starts += 1
                d = F.check_dists(w, k)
                if d:
                    dist_bad.append((k, d))
            e = F.compare(w, k, cols)
            steps += 1
            for x, y in e.items():
                worst[x] = max(worst.get(x, 0.0), y)
            if max(e.values()) > TOL:
                bad += 1
                if len(firsts) < 5:
                    firsts.append((k, {x: y for x, y in e.items() if y > TOL}))
    ok &= bad == 0 and not dist_bad and not F.issues
    print("%s  free:   %d runs, %d records ticked, %d wave starts, %d over 1e-6, worst %s;"
          " mode distributions %s" % (
              os.path.basename(path), len(segs), steps, starts, bad, fmt_worst(worst),
              "exact" if not dist_bad else "DIFFER %s" % dist_bad[:3]))
    for x in firsts:
        print("    record", x[0], x[1])
    for x in F.issues[:5]:
        print("    roll oracle:", x)
    rc = F.roll_checks
    ok &= not rc["impossible"] and not rc["record0_diff"]
    print("%s  rolls (ORACLE-FED): %d outcomes read back, %d impossible under the .BREAK weights;"
          " break record 0: %d agree with the recorded rolled modes, %d differ" % (
              os.path.basename(path), rc["possible"] + len(rc["impossible"]), len(rc["impossible"]),
              rc["record0_same"], len(rc["record0_diff"])))
    for x in (rc["impossible"] + rc["record0_diff"])[:5]:
        print("    ", x)
    return ok


def fmt_worst(worst):
    nz = {x: "%.1e" % y for x, y in worst.items() if y > 0}
    return nz if nz else "0 (bit-exact)"


def example(path, game, image, k):
    F = File(path, game, image)
    s = F.s
    if not (s.has(k) and s.has(k - 1) and s.frame(k) == s.frame(k - 1) + 1):
        raise SystemExit("records %d and %d are not consecutive" % (k - 1, k))
    w = F.state_from(k - 1)
    print("file %s, tick from record %d (frame %d) to record %d (frame %d)" % (
        os.path.basename(path), k - 1, s.frame(k - 1), k, s.frame(k)))
    print("dt = %r" % s.dt(k))
    print("before (record %d):" % (k - 1))
    for n in tm.Wave.WORDS:
        print("  %-8s %r" % (n, getattr(w, n)))
    print("  c        %r" % w.c)
    print("hidden state (derived):")
    print("  life phase starts %r, lengths %r" % (w.ps, w.pd))
    print("  keyframe cursor %d of %r (wave %d, break record %d)" % (
        w.cursor, w.times[w.wave], w.wave, F.brk[w.wave]))
    print("  mode %s durations %r, starts %r" % (tm.MODES[w.mode], w.D[w.mode], w.S[w.mode]))
    print("wave constants: sx %r sz %r bc0 %r bb8 %r ex %r ez %r" % (
        w.sx, w.sz, w.bc0, w.bb8, w.ex, w.ez))
    print("grid x [%r, %r]; body x at record %d: %r" % (w.xlo, w.xhi, k - 1, s.body_x(k - 1)))
    cols = F.step(w, k, True)
    r = s.wave(k)
    print("after: model vs record %d" % k)
    for n in tm.Wave.WORDS:
        print("  %-8s %-24r %-24r %s" % (n, getattr(w, n), r[n], "" if getattr(w, n) == r[n] else "DIFF"))
    print("  %-8s %-24r %-24r" % ("c", w.c, s.c(k)))
    print("  starts   %r\n           %r" % (w.S[w.mode], s.starts(k, w.mode)))
    rc = s.cols(k)
    print("  cols[0,1,25,48,49] %r\n                     %r" % (
        [cols[i] for i in (0, 1, 25, 48, 49)], [rc[i] for i in (0, 1, 25, 48, 49)]))
    print("  cols max |diff| %r" % max(abs(a - b) for a, b in zip(cols, rc)))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("files", nargs="+")
    ap.add_argument("--game", default=GAME, help="the game install (default: %(default)s)")
    ap.add_argument("--no-render", action="store_true", help="skip the render columns")
    ap.add_argument("--example", type=int, help="print the tick into record K of the first file")
    a = ap.parse_args(argv)
    if not os.path.exists(os.path.join(a.game, "kspsOLD.exe")) and \
            os.path.exists(os.path.join(a.game, "Game", "kspsOLD.exe")):
        a.game = os.path.join(a.game, "Game")      # --game given the install root
    image = tm.Image(os.path.join(a.game, "kspsOLD.exe"))
    if a.example is not None:
        example(a.files[0], a.game, image, a.example)
        return 0
    ok = True
    for p in a.files:
        ok &= run_file(p, a.game, image, not a.no_render)
    print("PASS" if ok else "FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
