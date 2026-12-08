"""Check LEFTOVER.md on the recordings: one frame N -> N+1 from a record in
state 0x57 or 0xf (mode 2), and the first pass of each state (the frame
into its first record).

Groups (pairs N -> N+1, consecutive, inputs recorded; N live):
  0x57 stay   the model keeps 0x57 (ORACLE-FED board update: the query's
              outputs from N+1).
  0x57 exit   the model leaves for 0x12 (the exit test on record N's
              normal and zone, the launch, board_air): no ORACLE-FED read.
  0x57 other  the model or the record leaves for another state (the board
              update's crash test, ORACLE-FED zone; prologue exits).
  0xf         every 0xf pair (clip test on record N's `timers`).
  first 0x57 / first 0xf
              the frame into the run's first record: only the first pass's
              outputs (clip, steer_mode, settle words, the level-out
              rotation object after one driver tick), predicted from record
              N's node2 rows and N+1's h. N may be a recorder-written record
              (coverage cells): tagged 'written'.

Prediction inputs. From record N: everything the prologue, the arms, the
driver and the board update read (leftover_model.py). From N+1's header:
stick, buttons, h. ORACLE-FED from N+1, in 'stay'/'other' and 0xf pairs
only: limits_model.board_general's query outputs (solved point, normal,
water velocity, zone, surface point, s2, tube_refused, break flags), which
feed position, momentum, rows and the crash test. Files without wave2 take
the markers and grid box of the same beach's query recording
(settle_model.borrow_wave; static in x and z).

Scores per group: next state (state and mode; a hand-over into another
family counts when N+1's mode/state is among that family's), fields exact
(f32 equality), position |dp|, speed | |v|-|v_rec| | / |v_rec|, body rows
max |dR| (p95, max); the three errors over the pairs whose next state
is right.

Usage: python check_leftover.py [files...] [--cache DIR]
Prints at most 40 lines; detail to .superpowers/lane/leftover_detail.txt.
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import leftover_model as lo  # noqa: E402
import census_leftover as cen  # noqa: E402

lm, am, sm = lo.lm, lo.am, lo.sm
LANE = os.path.join(lm.REPO, ".superpowers", "lane")
DEFAULT = ["coverage_sebastian_2", "coverage_trestles_1", "coverage_wavehouse_1",
           "coverage_sebastian_2_lib", "coverage_trestles_1_lib", "coverage_wavehouse_1_lib",
           "query_trestles_1", "takeoff_sebastian_1", "takeoff_sebastian_2",
           "plan5_bog30_sebastian_1", "plan5_bog30_sebastian_2"] + list(cen.PLAN7)
F = [("base 0x30", "base", "i"), ("mode_copy 0x38", "mode_copy", "i"),
     ("steer_mode 0xd14", "sm", "i"), ("clip 0x210", "clip", "i"), ("clip2 0x216", "clip2", "i"),
     ("settle clk 0x1960", "f1960", "f"), ("settle T 0x1964", "f1964", "f"),
     ("0x1848", "f1848", "f"), ("0x1814", "i1814", "i"), ("0x1818", "i1818", "i"),
     ("0x461", ("bytes_", 0x461), "b"), ("0x15d8", ("bytes_", 0x15d8), "b"),
     ("rot count 0x184c", "rc", "i"), ("rot clk 0x1850", "rt", "f"), ("rot btn 0x1854", "r2", "f"),
     ("rot type 0x1858", "rtype", "i"), ("rot rate 0x185c", "rrate", "f"),
     ("rot dur5 0x1874", ("rtab", 5), "f"), ("rot active 0x1878", ("bytes_", 0x1878), "b"),
     ("rot sign 0x187c", "rsign", "f"), ("air_t 0xd6c", "air_t", "f"), ("air_T 0xd70", "air_T", "f"),
     ("airborne 0x454", "air", "b"), ("lean 0xd20", "lean", "f"), ("spin 0xdbc", "spin", "f")]
FIRST = ("steer_mode 0xd14", "clip 0x210", "clip2 0x216", "settle clk 0x1960", "settle T 0x1964", "rot count 0x184c",
         "rot clk 0x1850", "rot type 0x1858", "rot rate 0x185c", "rot dur5 0x1874", "rot active 0x1878",
         "rot sign 0x187c")


def get(s, attr):
    if isinstance(attr, tuple):
        return getattr(s, attr[0])[attr[1]]
    return getattr(s, attr)


def same(a, b, ty):
    if ty == "f":
        return np.float32(a) == np.float32(b)
    return int(a) == int(b)


def pct(a, q):
    return float(np.percentile(a, q)) if len(a) else float("nan")


def first_records(rec):
    """k such that record k+1 is the first record of a 0x57/0xf run and
    k -> k+1 are consecutive frames, k+1 live (k may be recorder-written)."""
    fl = rec.H[:, 3].astype(int)
    out = []
    for k in range(len(rec.st) - 1):
        s1 = int(rec.st[k + 1])
        if s1 not in (0x57, 0xf) or int(rec.md[k + 1]) != 2 or fl[k + 1] & lm.SKIP_FLAGS:
            continue
        if rec.H[k + 1, 0] != rec.H[k, 0] + 1:
            continue
        if int(rec.i(0x30)[k]) == s1 and int(rec.st[k]) == s1:
            continue
        if int(rec.i(0x30)[k + 1]) != s1:
            continue                       # the arm did not run in this frame (0xe's arm sets 0xf, done)
        out.append((k, s1, "written" if fl[k] & lm.snapshot.WRITTEN else "live"))
    return out


def first_pass(rec, k, s1):
    """The first pass's outputs at k+1 from record k: what the set-up and
    one driver tick and one settle leave."""
    s = lo.Lo(rec, k)
    s._beach = rec.beach
    h = float(rec.H[k + 1, 2])
    path = []
    if s1 == 0x57:
        lo.set_clip(s, 0x10f, 0x69); s.sm = 0
        lo.level_setup(s, -lo.Z, 1.5)
        s.f1960 = 0.0; s.f1964 = 1.0
        am.settle(s, 1, h)
    else:
        lo.set_clip(s, 0x15, 0)
        f = s.node_rows[2]
        if f[2] > lo.FACE_BACK:
            x = lo.X if f[0] > 0 else -lo.X
            t = x - lo.Z; t = t / np.linalg.norm(t)
            lo.level_setup(s, t, 1.0)
        else:
            path.append("nose back")
    s.base = s1
    lo.driver(s, h, int(rec.H[k + 1, 6]))
    return s, path


def main():
    argv = sys.argv[1:]
    cache = os.path.join(LANE, "cache")
    files = []
    it = iter(argv)
    for a in it:
        if a == "--cache":
            cache = next(it)
        else:
            files.append(a)
    files = files or DEFAULT
    det = open(os.path.join(LANE, "leftover_detail.txt"), "w")
    G = collections.defaultdict(lambda: dict(n=0, scored=0, state=0, dp=[], dv=[], dr=[],
                                             ex=collections.Counter(), tot=collections.Counter(),
                                             bad=collections.Counter(), status=collections.Counter()))
    for name in files:
        path = cen.snap_path(name)
        if not os.path.exists(path):
            continue
        rec = lm.load(path, cache)
        if rec.H.ndim < 2 or len(rec.H) < 2:
            continue
        borrowed = sm.borrow_wave(rec, cache)
        beach = lm.beach_constants(rec.beach)
        # first passes
        for k, s1, tag in first_records(rec):
            g = G["first %#x (%s)" % (s1, tag)]
            g["n"] += 1
            s, p = first_pass(rec, k, s1)
            o = lo.Lo(rec, k + 1)
            g["scored"] += 1
            for lab, attr, ty in F:
                if lab not in FIRST:
                    continue
                if s1 == 0xf and lab in ("settle clk 0x1960", "settle T 0x1964", "steer_mode 0xd14"):
                    continue
                g["tot"][lab] += 1
                if same(get(s, attr), get(o, attr), ty):
                    g["ex"][lab] += 1
                else:
                    g["bad"][lab] += 1
                    print("%s k=%d %s first %s: model %r rec %r %s" % (
                        name, k, tag, lab, get(s, attr), get(o, attr), p), file=det)
        # per-step pairs
        for k in range(len(rec.st) - 1):
            st, md = int(rec.st[k]), int(rec.md[k])
            if md != 2 or st not in (0x57, 0xf) or not rec.frame_ok(k):
                continue
            s, o, p, status = lo.step(rec, k, beach)
            if st == 0x57:
                if s.state == 0x57 and o.state == 0x57:
                    key = "0x57 stay"
                elif s.state == 0x12 or o.state == 0x12:
                    key = "0x57 exit"
                else:
                    key = "0x57 other"
            else:
                key = "0xf"
            g = G[key]
            g["n"] += 1
            g["status"][status] += 1
            if status in ("unmodelled", "no-clip"):
                print("%s k=%d %s %s %s" % (name, k, key, status, p), file=det)
                continue
            g["scored"] += 1
            if status == "chain":
                ok = (int(o.mode) == int(s.mode) and int(o.state) in lo.HANDOVER.get(int(s.mode), ()))
            else:
                ok = (int(s.state), int(s.mode)) == (int(o.state), int(o.mode))
            g["state"] += ok
            if not ok:
                print("%s k=%d %s NEXT model %#x/%d rec %#x/%d %s" % (
                    name, k, key, s.state, s.mode, o.state, o.mode, p), file=det)
            if status == "chain":
                continue
            for lab, attr, ty in F:
                if key == "0x57 other" and lab not in ("base 0x30",):
                    continue
                g["tot"][lab] += 1
                if same(get(s, attr), get(o, attr), ty):
                    g["ex"][lab] += 1
                else:
                    g["bad"][lab] += 1
                    if g["bad"][lab] <= 6:
                        print("%s k=%d %s %s: model %r rec %r" % (name, k, key, lab, get(s, attr), get(o, attr)),
                              file=det)
            if not ok:
                continue                           # a missed next state: no error figures
            if key == "0x57 other":
                print("%s k=%d other: model %#x/%d rec %#x/%d zone N+1 %d path %s" % (
                    name, k, s.state, s.mode, o.state, o.mode, int(o.zone),
                    "; ".join(x for x in p if "crash" in x or "prologue" in x)), file=det)
                continue
            g["dp"].append(float(np.linalg.norm(s.pos - o.pos)))
            vr = np.linalg.norm(o.mom / o.mass)
            g["dv"].append(abs(np.linalg.norm(s.mom / s.mass) - vr) / max(vr, 1e-6))
            g["dr"].append(float(np.abs(s.Rm - o.Rm).max()))
        print("%s: beach %s%s" % (name, rec.beach, ", wave2 borrowed from " + borrowed if borrowed else ""),
              file=det)
    lines = ["| group | pairs | scored | next state | fields exact | pos p95/max | speed p95/max | rows p95/max |",
             "|---|---|---|---|---|---|---|---|"]
    for key in sorted(G):
        g = G[key]
        tot = sum(g["tot"].values()); ex = sum(g["ex"].values())
        if key.startswith("first"):
            ns = "-"
        else:
            ns = "%d/%d" % (g["state"], g["scored"])
        lines.append("| %s | %d | %d | %s | %s | %s | %s | %s |" % (
            key, g["n"], g["scored"], ns, "%.1f %%" % (100.0 * ex / tot) if tot else "-",
            "%.2g/%.2g" % (pct(g["dp"], 95), max(g["dp"])) if g["dp"] else "-",
            "%.2g/%.2g" % (pct(g["dv"], 95), max(g["dv"])) if g["dv"] else "-",
            "%.2g/%.2g" % (pct(g["dr"], 95), max(g["dr"])) if g["dr"] else "-"))
    for ln in lines:
        print(ln)
    worst = collections.Counter()
    for key, g in G.items():
        for lab, v in g["bad"].items():
            worst["%s: %s" % (key, lab)] = v
    for lab, v in worst.most_common(12):
        print("  not exact: %s %d" % (lab, v))
    st = collections.Counter()
    for key, g in G.items():
        for k_, v in g["status"].items():
            st["%s %s" % (key, k_)] += v
    print("  status: " + ", ".join("%s %d" % kv for kv in sorted(st.items())))
    print("detail: .superpowers/lane/leftover_detail.txt")


if __name__ == "__main__":
    main()
