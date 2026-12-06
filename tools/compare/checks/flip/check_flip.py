"""Check FLIP.md on the recordings: one frame N -> N+1 from a record in a
flip state (mode 6: 0x58, 0x59, 0xb, 0xc, 1, 0x5e), plus the entry into
0x58 from mode 2.

Groups (pairs N -> N+1, consecutive and live):
  entry  record N in mode 2 whose words make the upside-down test choose
         0x58 (flip_model.upside58; record N only).
  0x58, 0x59, 0xb, 0xc, 1, 0x5e   record N in that state, mode 6.

Prediction inputs. From record N: state, base, mode, airborne 0x454, the
flag bytes 0x45c..0x462, 0x1827, 0x1878, 0x15d8, 0x19c8, settle clock
0x1960/0x1964, air clock 0xd6c/0xd70, zone, normal 0xd60, node2 rows,
body position, momentum, mass and rows, clip 0x210, the turn's words, the
lean set 0x430/0x434, break_active/break_mode (0x474/0x478). The step's
own inputs from record N+1's header: h, stick_x. Shipped data: the beach
row (gravity, break flag).
ORACLE-FED: only the contact test of the board update (height < 0.05 from
record N+1's solved point 0xcfc), which decides whether the frame is free
flight or a landing; the free-flight position itself uses no record-N+1
value. The next state uses none (airborne is record N's).

Scores per group: next state and mode; position |dp| of the free-flight
prediction over every pair (prediction, record N only); on the pairs the
contact test calls free flight, |dmom|/|mom| (the test is oracle-fed);
words exact (base, 0x1960, 0x1964, clip 0x210, maneuver, lean set, the
turn's words, 0xd6c, 0xd70 at the entry); body rows (0x58, entry, 0x59).

Usage: python check_flip.py [files...] [--cache DIR] [--detail FILE] [--exact-acos]
Default files: the recordings with flip states (census_flip.py).
Prints at most 40 lines; per-pair detail goes to --detail (default
.superpowers/lane/flip_detail.txt).
--exact-acos replaces the 8192-step acos table of the slerp by acos (the
ablation: the recordings tell them apart on 0x59's rows).
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402
import flip_model as fm  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
DEFAULT = ["coverage_sebastian_1", "coverage_sebastian_2", "coverage_sebastian_2_lib",
           "coverage_sebastian_3_lib", "coverage_trestles_1", "coverage_trestles_1_lib",
           "coverage_wavehouse_1", "coverage_wavehouse_1_lib", "query_sebastian_long_1",
           "query_trestles_1", "takeoff_sebastian_1", "takeoff_sebastian_2"]
GROUPS = ["entry", 0x58, 0x59, 0xb, 0xc, 1, 0x5e]
# (label, prediction attribute, record offset, kind)
WORDS = [("base 0x30", "base", 0x30, "i"), ("0x1960", "f1960", 0x1960, "f"),
         ("0x1964", "f1964", 0x1964, "f"), ("clip 0x210", "clip", 0x210, "h"),
         ("man 0xdd4", "man", 0xdd4, "i"), ("lean_max 0x448", "lmax", 0x448, "f"),
         ("turn_scale 0x44c", "e0", 0x44c, "f"), ("steer_mode 0xd14", "sm", 0xd14, "i"),
         ("turn_rate 0xdd8", "rate", 0xdd8, "f"), ("amount 0xd18", "amount", 0xd18, "f"),
         ("0xd1c", "lrate", 0xd1c, "f"), ("turned 0xdc4", "turned", 0xdc4, "f"),
         ("0xdc0", "turned_abs", 0xdc0, "f"), ("0x15c8", "sc", 0x15c8, "f"),
         ("0x15cc", "sa", 0x15cc, "f"), ("air clock 0xd6c", "d6c", 0xd6c, "f"),
         ("0xd70", "d70", 0xd70, "f"), ("mode_copy 0x38", "mode_copy", 0x38, "i"),
         ("spin 0xdbc", "spin", 0xdbc, "f")]
# Words the arm does not write for a group (compared only where written).
SKIP = {"entry": {"0x1960", "0x1964", "clip 0x210", "man 0xdd4", "lean_max 0x448",
                  "turn_scale 0x44c", "turn_rate 0xdd8", "amount 0xd18", "0xd1c", "turned 0xdc4",
                  "0xdc0", "0x15c8", "0x15cc"},
        0x58: {"man 0xdd4", "lean_max 0x448", "turn_scale 0x44c", "steer_mode 0xd14",
               "turn_rate 0xdd8", "amount 0xd18", "0xd1c", "turned 0xdc4", "0xdc0", "0x15c8",
               "0x15cc", "0xd70"},
        0x59: {"clip 0x210", "man 0xdd4", "lean_max 0x448", "turn_scale 0x44c", "steer_mode 0xd14",
               "turn_rate 0xdd8", "amount 0xd18", "0xd1c", "turned 0xdc4", "0xdc0", "0x15c8",
               "0x15cc", "0xd70"},
        0xb: {"0x1960", "0x1964", "0xd70"}}
SKIP[0xc] = SKIP[0xb]


def word(rec1, off, kind, k):
    P = rec1.P[k]
    if kind == "i":
        return int(np.frombuffer(P[off:off + 4].tobytes(), np.int32)[0])
    if kind == "h":
        return int(np.frombuffer(P[off:off + 2].tobytes(), np.int16)[0])
    return float(np.frombuffer(P[off:off + 4].tobytes(), np.float32)[0])


def same(a, b, kind):
    if kind == "f":
        return abs(float(np.float32(a)) - b) <= 1e-5 * max(1.0, abs(b))
    return int(a) == b


def pct(a, q):
    return float(np.percentile(a, q)) if len(a) else float("nan")


def args(argv):
    cache = os.path.join(REPO, ".superpowers", "lane", "cache")
    detail = os.path.join(REPO, ".superpowers", "lane", "flip_detail.txt")
    names, exact = [], False
    it = iter(argv)
    for a in it:
        if a == "--cache":
            cache = next(it)
        elif a == "--detail":
            detail = next(it)
        elif a == "--exact-acos":
            exact = True
        else:
            names.append(a)
    return names or DEFAULT, cache, detail, exact


def main(argv):
    names, cache, detail, exact = args(argv)
    if exact:
        orig = fm.slerp
        fm.slerp = lambda a, b, t, exact=False: orig(a, b, t, True)
    G = {g: collections.defaultdict(list) for g in GROUPS}
    lines = []
    nfiles = 0
    for name, rec in lm.recordings(names + ["--cache", cache]):
        nfiles += 1
        beach = lm.beach_constants(rec.beach)
        st, md = rec.st, rec.md
        upy = rec.N2[:, 20:24].copy().view(np.float32)[:, 0]
        ny = rec.f(0xd64)
        for k in range(len(st) - 1):
            if not rec.frame_ok(k):
                continue
            if md[k] == 6 and st[k] in GROUPS:
                g = int(st[k])
            elif md[k] == 2 and upy[k] < 0 and ny[k] < 0:
                s0 = fm.Flip(rec, k)
                if not fm.upside58(s0, 0.0):
                    continue
                g = "entry"
            else:
                continue
            s, o, info = fm.step(rec, k, beach)
            d = G[g]
            nxt = (s.state, s.mode) == (o.state, o.mode)
            d["n"].append(1)
            d["next"].append(nxt)
            if not nxt:
                d["miss"].append("%s rec %d: pred %#x/%d got %#x/%d chain %s contact %s" % (
                    name, k, s.state, s.mode, o.state, o.mode, ",".join(info["chain"]), info["contact"]))
            dp = float(np.linalg.norm(info["free"] - o.pos))
            d["dp"].append(dp)
            if not info.get("landing") and s.mode == 6 and s.state not in (0x11, 0x57):
                d["dp_model"].append(float(np.linalg.norm(s.pos - o.pos)))
            if info.get("landing"):
                d["landing"].append(1)
            d["contact"].append(bool(info["contact"]))
            if info["contact"]:
                d["dp_placed"].append(float(np.linalg.norm(info["placed"] - o.pos)))
            if s.air and s.mode == 6 and s.state not in (0x11, 0x57) and not info["contact"]:
                v1 = np.linalg.norm(o.mom)
                d["dv"].append(float(np.linalg.norm(s.mom - o.mom) / max(v1, 1e-6)))
                dq = float(np.linalg.norm(s.pos - o.pos))
                d["dp_free"].append(dq)
                d["dp_free_pull" if info.get("pull") else "dp_free_nopull"].append(dq)
                if dq > 1e-4 and len(d["freemiss"]) < 5:
                    d["freemiss"].append("%s rec %d: free-flight dp %.2e" % (name, k, dq))
            for lab, att, off, kind in WORDS:
                if lab in SKIP.get(g, ()) or not nxt or s.state in (0x11, 0x57):
                    continue
                if lab == "spin 0xdbc" and s.b[0x1878]:
                    continue      # the spin controller 0x184c (AIR.md) turns it too
                ok = same(getattr(s, att), word(rec, off, kind, k + 1), kind)
                d["w:" + lab].append(ok)
                if not ok and len(d["wmiss:" + lab]) < 5:
                    d["wmiss:" + lab].append("%s rec %d: pred %r got %r" % (
                        name, k, getattr(s, att), word(rec, off, kind, k + 1)))
            free_rows = (g in ("entry", 0x58, 0x59) or (s.b[0x45e] and not s.b[0x462])) and not s.b[0x1878]
            if free_rows and nxt and s.state not in (0x11, 0x57) and not info["contact"]:
                e = lm.vmax(s.Rm, o.Rm)
                d["rows"].append(e)
                if e > 1e-4 and len(d["rowmiss"]) < 8:
                    d["rowmiss"].append("%s rec %d: rows err %.2e clock %.4f/%.4f" % (
                        name, k, e, s.f1960, s.f1964))
    out = ["check_flip: %d files; detail %s%s" % (nfiles, detail, " (--exact-acos)" if exact else "")]
    out.append("group   pairs  next%  pos p95/max: N only | +oracle contact&pull (landings out)  "
               "|dv|/|v| p95  rows max (>1e-6)")
    det = []
    for g in GROUPS:
        d = G[g]
        n = len(d["n"])
        lab = g if g == "entry" else "%#x" % g
        if not n:
            out.append("%-6s      0 pairs" % lab)
            continue
        dp = np.array(d["dp"]); dm = np.array(d["dp_model"])
        out.append("%-6s %6d %6.2f  %.1e/%.1e | %.1e/%.1e (%d of %d; %d landings)  %s  %s" % (
            lab, n, 100.0 * np.mean(d["next"]), pct(dp, 95), dp.max(),
            pct(dm, 95), dm.max() if len(dm) else float("nan"), len(dm), n, len(d["landing"]),
            "%.1e" % pct(d["dv"], 95) if d["dv"] else "-",
            ("%.1e (%d)" % (max(d["rows"]), sum(1 for e in d["rows"] if e > 1e-6)))
            if d["rows"] else "-"))
        det.append("== %s: %d contact frames, placed max %s" % (
            lab, sum(d["contact"]), "%.1e" % max(d["dp_placed"]) if d["dp_placed"] else "-"))
        bad = ["%s %d/%d" % (key[2:], len(v) - sum(v), len(v)) for key, v in d.items()
               if key.startswith("w:") and sum(v) < len(v)]
        nw = sum(1 for key in d if key.startswith("w:"))
        out.append("        words exact: %d of %d%s" % (nw - len(bad), nw,
                                                     ("; off: " + ", ".join(bad)) if bad else ""))
        det += ["  next miss: " + m for m in d["miss"]]
        det += ["  rows: " + m for m in d["rowmiss"]]
        det += ["  free: " + m for m in d["freemiss"]]
        det += ["  %s: %s" % (key[5:], m) for key in d if key.startswith("wmiss:") for m in d[key]]
        if d["dp_free"]:
            det.append("  free-flight frames %d: dp max %.2e" % (len(d["dp_free"]), max(d["dp_free"])))
            for key in ("dp_free_nopull", "dp_free_pull"):
                if d[key]:
                    det.append("    %s %d: dp p95 %.2e max %.2e" % (key, len(d[key]), pct(d[key], 95), max(d[key])))
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as f:
        f.write("\n".join(det) + "\n")
    misses = sum(len(G[g]["miss"]) for g in GROUPS)
    out.append("next-state misses: %d (listed in the detail file)" % misses)
    print("\n".join(out[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
