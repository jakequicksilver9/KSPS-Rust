"""More 0x58 entries (mode 6, 'upside down') from placed starts.

Takes the stops K = --back frames (a range) before each 0x58 entry in a
recording of THIS game session (coverage_real.place refuses another
session), writes one back, holds a random arrow (Left/Right, with C at
--carve probability, Up/Down at --updown) for the whole run, and records the
placed stop (WRITTEN) and the next --frames stops. Counts entries into 0x58.

python3 hunt58.py --src plan6_air_tre_1.snap --out NAME --trials 200
"""
import argparse
import os
import random

import common
import coverage_real
import snapshot

ap = argparse.ArgumentParser()
ap.add_argument("--src", required=True, nargs="+")
ap.add_argument("--out", required=True)
ap.add_argument("--trials", type=int, default=100)
ap.add_argument("--back", default="5,40")
ap.add_argument("--frames", type=int, default=50)
ap.add_argument("--carve", type=float, default=0.4)
ap.add_argument("--updown", type=float, default=0.3)
ap.add_argument("--seed", type=int, default=1)
a = ap.parse_args()
lo, hi = (int(x) for x in a.back.split(","))
rng = random.Random(a.seed)

starts = []
for src in a.src:
    _, recs = snapshot.read(os.path.join(common.CAPTURES, src))
    recs = [r for r in recs if not r.flags & snapshot.NO_RIDER]
    for i, r in enumerate(recs):
        if coverage_real.state_of(r.regions) == 0x58 and i and \
                coverage_real.state_of(recs[i - 1].regions) != 0x58:
            for k in range(lo, hi + 1):
                j = i - k
                if j >= 0 and recs[j].frame == r.frame - k and \
                        coverage_real.state_of(recs[j].regions) in coverage_real.RIDING:
                    starts.append(recs[j])
print("starts", len(starts), flush=True)
if not starts:
    raise SystemExit("no start")
path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
lv = common.Live(path, "plan6 0x58 hunt (hunt58.py): each run starts with a record written "
                 "back from %s (WRITTEN), then one record per frame under one held key set."
                 % ",".join(a.src))
log = lambda *x: print(*x, flush=True)
entries = steps = 0
try:
    for t in range(a.trials):
        st0 = rng.choice(starts)
        keys = [rng.choice(["Left", "Right"])]
        if rng.random() < a.carve:
            keys.append("c")
        if rng.random() < a.updown:
            keys.append(rng.choice(["Up", "Down"]))
        for _ in range(4):
            lv.step([])
        coverage_real.place(lv.rig.g, lv.rig.p, st0.regions)
        lv.written = True
        lv.s = lv.rig.stop()
        lv.record()
        seq = []
        for i in range(a.frames):
            s = lv.step(keys, record=True)
            seq.append(common.fld(s, "state") if s.regions else None)
        e = sum(1 for i, x in enumerate(seq) if x == 0x58 and (i == 0 or seq[i - 1] != 0x58))
        n = seq.count(0x58)
        entries += e
        steps += n
        log("trial %d: start frame %d keys %s: 0x58 entries %d steps %d; states %s" % (
            t, st0.frame, "+".join(keys), e, n, [hex(x) for x in dict.fromkeys(seq) if x is not None]))
finally:
    lv.close()
    log("records", lv.rec.n, "0x58 entries", entries, "steps", steps)
