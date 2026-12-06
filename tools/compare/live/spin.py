"""The rail grab 0x2c/0x2b (LIVE_NOTES "Reaching rare states"): standing,
G + F + Right (Left) pressed in the same frame and held 30-90 frames. Records
the 30 stops before each press, the hold and 30 after.

python3 spin.py --out NAME --entries 20
"""
import argparse
import collections
import os
import random

import common
import coverage_real

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--entries", type=int, default=20)
ap.add_argument("--seed", type=int, default=1)
a = ap.parse_args()
rng = random.Random(a.seed)
path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
lv = common.Live(path, "plan6 rail grab (spin.py): G+F+arrow pressed together while standing; "
                 "30 stops before, the hold, 30 after; frames have gaps.")
log = lambda *x: print(*x, flush=True)
steer = coverage_real.FeedbackSteer()
buf = collections.deque(maxlen=30)
ride = 0
done = 0
try:
    while done < a.entries:
        s = lv.s
        buf.append(s)
        ok = (s.regions is not None and common.fld(s, "state") in coverage_real.RIDING
              and not common.airborne(s))
        ride = ride + 1 if ok else 0
        if ride < 60:
            lv.step(steer.keys(s))
            continue
        for b in buf:
            lv.record(b)
        buf.clear()
        arrow = rng.choice(["Left", "Right"])
        n = rng.randint(30, 90)
        seq = []
        for i in range(n):
            s = lv.step(["g", "f", arrow], record=True)
            seq.append(common.fld(s, "state") if s.regions else None)
        for i in range(30):
            s = lv.step([], record=True)
            seq.append(common.fld(s, "state") if s.regions else None)
        done += 1
        ride = 0
        log("entry %d %s %d: %s" % (done, arrow, n, [hex(x) for x in dict.fromkeys(seq) if x is not None]))
finally:
    lv.close()
    log("records", lv.rec.n)
