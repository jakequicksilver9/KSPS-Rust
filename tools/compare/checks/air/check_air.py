"""Check AIR.md on the recordings: one frame N -> N+1 from a record in the
mode-6 states 0x25, 0x12, 0x11, and the frames that enter 0x25/0x12 from
mode 5.

Groups (pairs N -> N+1, consecutive and live, inputs recorded):
  entry  N in mode 5 (0x23, 0x2f, 0x1d, 0x3e) and the model or the record
         puts N+1 in 0x25/0x12: SETTLE.md's arms, then the first pass and
         the launch FUN_004af8d0.
  0x25   N in 0x25: the hop up (clip 0x113).
  0x12   N in 0x12 (first pass after 0x57, or staying while the clip 0x10e
         blends in).
  0x11   N in 0x11: the hop down (clip 0x13/0x14), exits to mode 2 / 0x54.

Prediction inputs. From record N: state, mode, base, the bytes 0x45c..0x462,
0x1827, 0x1878, 0x181c, the air clocks 0xd6c/0xd70, the spin 0xdbc, the
turn words, body position/momentum/rows, the board node's rows (node2),
the rotation object 0x184c..0x188c, the rider stats 0x19f4.., the jump axis
0xe0c, water velocity 0xd54, the surface point 0xdf4. The step's own
inputs from N+1's header: stick_x, stick_y, buttons, h. The clip tests use
record N's controller (`timers` region) or, without it, the controller
rebuilt from the run's own records <= N (HISTORY; AIR.md 10).
ORACLE-FED, only state 0x11's board update (limits_model.board_general, the
general path): record N+1's wave-query outputs. Its exits to 0x54 come
from that path's crash test, so they are labelled ORACLE-FED too.

Scores per group: next state (state and mode; for a frame that goes on in
another family's arm, N+1's mode and that family's states); fields exact;
position |dp|, speed |d|v||/|v|, body rows max |dR| (p95, max).

Usage: python check_air.py [files...] [--cache DIR] [--detail FILE]
       python check_air.py --census
Prints at most 40 lines; detail to .superpowers/lane/air_detail.txt.
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import air_model as am  # noqa: E402

lm, sm = am.lm, am.sm
REPO = am.REPO
DEFAULT = ["coverage_sebastian_1", "coverage_sebastian_2", "coverage_trestles_1",
           "coverage_wavehouse_1", "coverage_sebastian_2_lib", "coverage_trestles_1_lib",
           "coverage_wavehouse_1_lib", "coverage_sebastian_3_lib", "query_trestles_1",
           "query_sebastian_long_1", "takeoff_sebastian_1", "takeoff_sebastian_2",
           "takeoff_wavehouse_1"]
F = [("base 0x30", "base", 0x30, "i"), ("man 0xdd4", "man", 0xdd4, "i"),
     ("lean_max 0x448", "lmax", 0x448, "f"), ("turn_scale 0x44c", "e0", 0x44c, "f"),
     ("mode_copy 0x38", "mode_copy", 0x38, "i"), ("0xfc", "ifc", 0xfc, "i"),
     ("0x15b0", "b15b0", 0x15b0, "b"), ("0x1960", "f1960", 0x1960, "f"),
     ("0x1964", "f1964", 0x1964, "f"), ("0x1e0", "f1e0", 0x1e0, "f"), ("0x1e4", "f1e4", 0x1e4, "f"),
     ("0x200", "f200", 0x200, "f"), ("steer_mode 0xd14", "sm", 0xd14, "i"),
     ("amount 0xd18", "amount", 0xd18, "f"), ("0xd1c", "lrate", 0xd1c, "f"),
     ("turn_rate 0xdd8", "rate", 0xdd8, "f"), ("turned 0xdc4", "turned", 0xdc4, "f"),
     ("0x15c8", "sc", 0x15c8, "f"), ("0x15cc", "sa", 0x15cc, "f"),
     ("air_t 0xd6c", "air_t", 0xd6c, "f"), ("air_T 0xd70", "air_T", 0xd70, "f"),
     ("spin 0xdbc", "spin", 0xdbc, "f"), ("airborne 0x454", "air", 0x454, "b"),
     ("lean 0xd20", "lean", 0xd20, "f"), ("0x1878", ("bytes_", 0x1878), 0x1878, "b"),
     ("0x19c8", ("bytes_", 0x19c8), 0x19c8, "b"), ("0x45c", ("bytes_", 0x45c), 0x45c, "b"),
     ("0x45d", ("bytes_", 0x45d), 0x45d, "b"), ("0x45e", ("bytes_", 0x45e), 0x45e, "b"),
     ("0x462", ("bytes_", 0x462), 0x462, "b"), ("0x181c", "i181c", 0x181c, "i"),
     ("rot type 0x1858", "rtype", 0x1858, "i"), ("rot rate 0x185c", "rrate", 0x185c, "f"),
     ("rot dur4 0x1870", ("rtab", 4), 0x1870, "f"), ("rot sign 0x187c", "rsign", 0x187c, "f"),
     ("rot t 0x1850", "rt", 0x1850, "f")]
# Written by the general path in 0x11 (ORACLE-FED there): compared only in 'full' pairs.
BOARD = ("lean", "air", "air_t")
CHAIN_STATES = {"0xc": (6, (0xc, 0xb, 1, 0x11, 0x58, 0x59)), "0xb": (6, (0xb, 0xc, 1, 0x11, 0x58, 0x59)),
                "0x4a": (2, None), "0x57": (2, None)}


def pct(a, q):
    return float(np.percentile(a, q)) if len(a) else float("nan")


def get(s, attr):
    if isinstance(attr, tuple):
        return getattr(s, attr[0])[attr[1]]
    return getattr(s, attr)


def group_of(rec, k):
    st, md = int(rec.st[k]), int(rec.md[k])
    if md == 6 and st in (0x25, 0x12, 0x11):
        return "%#x" % st
    if md == 5 and st in (0x23, 0x2f, 0x1d, 0x3e):
        return "entry"
    return None


def census(cache):
    """Every recording in the snap directory: mode-6 records by state, and
    the transitions (consecutive live pairs) into and out of 0x25, 0x12,
    0x11; and the 0x25/0x12/0x11 run lengths in the demo recordings
    (no inputs, PAUSED-flagged: their whole runs, exits included)."""
    import glob
    per = collections.Counter(); tr = collections.Counter(); demo = collections.defaultdict(list)
    spin = collections.Counter(); starts = 0; d25 = []
    for p in sorted(glob.glob(os.path.join(lm.SNAPS, "*.snap"))):
        try:
            rec = lm.load(p, cache)
        except Exception as e:  # noqa: BLE001 (a malformed or foreign file)
            print("skip %s: %s" % (os.path.basename(p), e)); continue
        if rec.H.ndim != 2 or len(rec.st) < 2:
            continue
        st, md = rec.st, rec.md
        for x in st[md == 6]:
            per[int(x)] += 1
        fr = rec.H[:, 0].astype(int)
        act = rec.b(0x1878); typ = rec.i(0x1858); base = rec.i(0x30)
        for k in np.nonzero((md == 6) & (act != 0) & (typ < 4))[0]:
            spin[int(st[k])] += 1
        for k in range(len(st) - 1):
            if fr[k + 1] == fr[k] + 1 and act[k] == 0 and act[k + 1] != 0 and typ[k + 1] < 4:
                starts += 1
            a = (int(st[k]), int(md[k])); b = (int(st[k + 1]), int(md[k + 1]))
            if a == b or fr[k + 1] != fr[k] + 1:
                continue
            if rec.frame_ok(k) and (a[0] in (0x25, 0x12, 0x11) or b[0] in (0x25, 0x12, 0x11)) \
                    and 6 in (a[1], b[1]):
                tr["%#x/%d -> %#x/%d" % (a + b)] += 1
            if os.path.basename(p).startswith("fm_demo") and a[1] == 6 and a[0] in (0x25, 0x12, 0x11):
                j = k
                while j > 0 and st[j - 1] == st[k] and md[j - 1] == 6 and fr[j - 1] == fr[j] - 1:
                    j -= 1
                demo["%#x -> %#x" % (a[0], b[0])].append(k - j + 1)
                if a[0] == 0x25:
                    d25.append((k - j + 1, float(np.float32(rec.H[j:k + 1, 2]).sum()), int(base[j])))
    print("mode-6 records by state: " + ", ".join("%#x %d" % kv for kv in sorted(per.items())))
    for key, v in tr.most_common(28):
        print("  %s: %d" % (key, v))
    for key, v in sorted(demo.items()):
        print("demo runs %s: %d, length min %d max %d" % (key, len(v), min(v), max(v)))
    for n_, sh, b0 in d25:
        print("demo 0x25 run: %d records, sum of their h %.4f, base on its first record %#x" % (n_, sh, b0))
    print("mode-6 records with a spin (type 0..3) running: " + ", ".join("%#x %d" % kv for kv in sorted(spin.items()))
          + "; spin starts seen (0x1878 0 -> 1, type < 4): %d" % starts)


def main(argv):
    if "--census" in argv:
        return census(os.path.join(REPO, ".superpowers", "lane", "cache"))
    detail = os.path.join(REPO, ".superpowers", "lane", "air_detail.txt")
    cache = os.path.join(REPO, ".superpowers", "lane", "cache"); names = []
    it = iter(argv)
    for a in it:
        if a == "--detail":
            detail = next(it)
        elif a == "--cache":
            cache = next(it)
        else:
            names.append(a)
    lengths = am.clip_lengths()
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    out = open(detail, "w")
    n = collections.Counter(); agree = collections.Counter(); trans = collections.Counter()
    fld = collections.Counter(); miss = collections.Counter(); status = collections.Counter()
    moved = collections.Counter(); src = collections.Counter(); clipv = collections.Counter()
    dp = collections.defaultdict(list); dv = collections.defaultdict(list); dr = collections.defaultdict(list)
    branches = collections.Counter(); borrowed = []
    for name, rec in lm.recordings((names or DEFAULT) + ["--cache", cache]):
        beach = lm.beach_constants(rec.beach)
        b = sm.borrow_wave(rec, cache)
        if b:
            borrowed.append(name)
        for k in range(len(rec.st) - 1):
            if not rec.frame_ok(k):
                continue
            g = group_of(rec, k)
            if g is None:
                continue
            if rec.T is not None and int(rec.md[k]) == 6:
                hc = am.history_clip(rec, k, lengths); tr = rec.track(k)
                if hc is not None and tr is not None:
                    clipv["history == timers (time, elapsed)"] += 1
                    clipv["agree"] += abs(hc.time - tr["time"]) < 1e-6 and abs(hc.elapsed - tr["elapsed"]) < 1e-6 \
                        and abs(hc.end - tr["end"]) < 1e-6
            s, o, path, st = am.step(rec, k, lengths, beach)
            if g == "entry" and not (s.state in (0x25, 0x12) and s.mode == 6) \
                    and not (o.state in (0x25, 0x12) and o.mode == 6):
                continue
            sub = g
            if g == "0x12":
                sub = "0x12 first" if rec.i(0x30)[k] != 0x12 else "0x12 stay"
            n[sub] += 1; status[(sub, st)] += 1
            for t in path:
                branches[(sub, t)] += 1
            src[(sub, "clip:" + ("history" if rec.T is None else "timers"))] += 1
            if st in ("unmodelled", "no-clip"):
                out.write("%s k=%d %s UNMODELLED %s rec->%#x/%d\n" % (name, k, sub, path, o.state, o.mode))
                continue
            if st == "chain":
                md, sts = CHAIN_STATES[s.chain]
                good = o.mode == md and (sts is None or o.state in sts) and o.state != int(rec.st[k])
                lab = "->%s (%s)" % (s.chain, "mode %d" % md)
            else:
                good = (s.state, s.mode) == (o.state, o.mode)
                lab = "->%#x/%d" % (s.state, s.mode)
            agree[sub] += good
            trans[(sub, "%s rec %#x/%d" % (lab, o.state, o.mode), "ok" if good else "MISS")] += 1
            if not good:
                out.write("%s k=%d frame %d %s pred %s rec %#x/%d path %s\n"
                          % (name, k, rec.H[k, 0], sub, lab, o.state, o.mode, path))
                continue
            if st == "chain":
                continue
            for label, attr, off, ty in F:
                if attr in BOARD and st != "full":
                    continue
                r = {"i": o.i, "f": o.f}[ty](off) if ty != "b" else int(rec.P[k + 1][off])
                r0 = {"i": rec.i, "f": rec.f}[ty](off)[k] if ty != "b" else int(rec.P[k][off])
                moved[(sub, label)] += bool(r0 != r)
                p = get(s, attr)
                same = abs(p - r) <= 1e-5 * max(1.0, abs(r)) if ty == "f" else p == r
                fld[(sub, label)] += 1
                if not same:
                    miss[(sub, label)] += 1
                    if miss[(sub, label)] <= 4:
                        out.write("%s k=%d %s field %s pred %r rec %r (N %r) path %s\n"
                                  % (name, k, sub, label, p, r, r0, path))
            e = float(np.linalg.norm(s.pos - o.pos))
            vp = np.linalg.norm(s.mom / s.mass); vr = np.linalg.norm(o.mom / o.mass)
            ev = abs(vp - vr) / max(vr, 1e-6)
            er = lm.vmax(s.Rm, o.Rm)
            key = (sub, st)
            dp[key].append(e); dv[key].append(ev); dr[key].append(er)
            if e > 0.02 or ev > 0.02 or er > 1e-4:
                out.write("%s k=%d frame %d %s %s |dp| %.4f dv %.4f dR %.1e path %s\n"
                          % (name, k, rec.H[k, 0], sub, st, e, ev, er, path))
    out.close()
    L = []
    for g in ("entry", "0x25", "0x12 first", "0x12 stay", "0x11"):
        if not n[g]:
            continue
        um = status[(g, "unmodelled")]; nc = status[(g, "no-clip")]
        sc = n[g] - um - nc
        L.append("%-10s pairs %d scored %d next state %d/%d (%.2f%%)  [%s]" % (
            g, n[g], sc, agree[g], sc, 100.0 * agree[g] / max(sc, 1),
            ", ".join("%s %d" % (k[1], v) for k, v in sorted(src.items()) if k[0] == g)))
        for key in sorted(k for k in trans if k[0] == g):
            L.append("   %s %s: %d" % (key[1], key[2], trans[key]))
        bad = ["%s %d/%d" % (lab, miss[(g, lab)], fld[(g, lab)]) for lab, _, _, _ in F if miss[(g, lab)]]
        L.append("   fields: %s" % ("all exact" if not bad else "miss " + ", ".join(bad)))
        for key in sorted(k for k in dp if k[0] == g):
            a, b_, c = np.array(dp[key]), np.array(dv[key]), np.array(dr[key])
            tag = "ORACLE-FED query" if key[1] == "board-oracle" else "from N"
            L.append("   %-16s n %4d |dp| p95 %.1e max %.1e  dv p95 %.1e max %.1e  dR p95 %.1e max %.1e"
                     % (tag, len(a), pct(a, 95), a.max(), pct(b_, 95), b_.max(), pct(c, 95), c.max()))
        if um or nc:
            L.append("   not scored: unmodelled %d, no clip state (run starts on a written record) %d"
                     % (um, nc))
    otb = [(k[0], k[1], v) for k, v in branches.items() if "over the back" in k[1]]
    if otb:
        free = sum(v for g, t, v in otb if "y free" in t)
        L.append("over-the-back launches (0x6ecee0 taken 0): %d, mom.y unclamped in %d"
                 % (sum(v for _, _, v in otb), free))
    if clipv:
        L.append("clip HISTORY vs timers region (takeoff files): %d/%d equal"
                 % (clipv["agree"], clipv["history == timers (time, elapsed)"]))
    if borrowed:
        L.append("markers borrowed (no wave2): %s" % ", ".join(borrowed))
    with open(detail, "a") as fo:
        fo.write("branches:\n" + "\n".join("%s: %s %d" % (k[0], k[1], v) for k, v in sorted(branches.items())) + "\n")
    L.append("detail: %s" % detail)
    print("\n".join(L[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
