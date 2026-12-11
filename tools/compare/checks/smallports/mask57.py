"""0x57/0x59 position errors in the coverage recordings against their placed
trials (cells.json): which pairs exceed 0.02, by the trial's situation and
start state, and the error's size. Input: the probe's lines
'<file> <frame> <state> <pos_err>' (small_tests::probe_0x57_0x59_pos)."""
import collections, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
import dataroot  # noqa

rows = [l.split() for l in open(sys.argv[1])]
trials = {}
for f in {r[0] for r in rows}:
    p = os.path.join(dataroot.snap_dir(), f.replace(".snap", ".cells.json"))
    if os.path.exists(p):
        trials[f] = json.load(open(p))["trials"]
tab = collections.Counter()
sizes = collections.Counter()
for f, fr, st, e in rows:
    fr, st, e = int(fr), int(st), float(e)
    t = next((t for t in trials.get(f, []) if t["place_frame"] <= fr <= t["end_frame"]), None)
    key = (f, "%#x" % st, t["situation"] if t else "-", t["start_state"] if t else "-", "bad" if e > 0.02 else "ok")
    tab[key] += 1
    if e > 0.02:
        sizes[round(e, 3)] += 1
for k in sorted(tab):
    print(*k, tab[k])
print("bad pair error sizes:", dict(sizes.most_common(8)))
