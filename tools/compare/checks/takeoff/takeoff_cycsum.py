"""Summarise takeoff_cycles.sh output: end states, and the position and
momentum maxima per cycle (all, and prone / stand-up parts)."""
import re, statistics as st, collections, sys

for f in sys.argv[1:]:
    rows, diverged, resp = [], 0, []
    for l in open(f):
        if l.startswith("RESPAWN"):
            resp.append(("exact" in l, float(l.split("momentum err")[1])))
            continue
        if "diverged" in l:
            diverged += 1
            continue
        if "steps 0" in l:
            continue
        d = dict(re.findall(r"(start|steps|end_state) (\S+)", l))
        nums = [float(x) for x in re.findall(r"[-0-9.]+e-?\d+", l)]
        rows.append((d["end_state"], int(d["steps"]), *nums))
    c = collections.Counter(r[0] for r in rows)
    ok = [r for r in rows if r[0] == "0x4a"]
    if not rows:
        print(f, "no cycles")
        continue
    print(f, dict(c), "state divergences", diverged, "steps %d..%d" % (min(r[1] for r in rows), max(r[1] for r in rows)))
    if resp:
        print("  predicted respawns: controller exact %d/%d, momentum err max %.2e"
              % (sum(r[0] for r in resp), len(resp), max(r[1] for r in resp)))
    if not ok:
        continue
    print("  to 0x4a: momentum < 1e-4 in %d/%d; pos max %.2e, mom max %.2e (median %.2e); prone pos %.2e mom %.2e; stand pos %.2e mom %.2e" % (
        sum(r[3] < 1e-4 for r in ok), len(ok), max(r[2] for r in ok), max(r[3] for r in ok), st.median(r[3] for r in ok),
        max(r[6] for r in ok), max(r[7] for r in ok), max(r[8] for r in ok), max(r[9] for r in ok)))
