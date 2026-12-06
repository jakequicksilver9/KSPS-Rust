"""A natural late take-off 0x56 (EXTRA.md 2), seen at Trestles right after a
duck dive: prone, G + Left to nose z > 0.707, G + Up into the duck dive 0x07;
when it ends (back in 5, the wave not restarted on this beach), Up with F taps
(5 of every 24 frames) to stand up. Records from the duck dive's last 30
stops through the stand-up 2 and whatever follows (0x4a or 0x56) until
--after stops past the stand-up's end. Then wipes out (Down + Left) and repeats.

python3 late.py --out NAME --entries 4
"""
import argparse
import collections
import os
import struct

import common
import coverage_real

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--entries", type=int, default=4)
ap.add_argument("--after", type=int, default=80)
ap.add_argument("--fphase", type=int, default=0, help="offset of the F-tap cycle")
ap.add_argument("--max", type=int, default=60000)
a = ap.parse_args()

path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
lv = common.Live(path, "plan6 late take-off (late.py): duck dive, then Up + F taps; records "
                 "from the duck dive's end through the stand-up; frames have gaps.")
log = lambda *x: print(*x, flush=True)
buf = collections.deque(maxlen=30)
phase, rec_on, after, n_up = "turn", False, 0, 0
done, results = 0, []
prev = None
seq = []
try:
    log("beach", lv.beach, common.desc(lv.s))
    for i in range(a.max):
        s = lv.s
        st = common.fld(s, "state") if s.regions else None
        if rec_on:
            lv.record(s)
            seq.append(st)
        else:
            buf.append(s)
        if prev == 7 and st != 7:
            rec_on, after, n_up, seq = True, -1, 0, [st]
            for b in buf:
                lv.record(b)
            lv.record(s)
            buf.clear()
            phase = "standup"
        if rec_on and prev == 2 and st != 2:
            after = 0
        if rec_on and after >= 0:
            after += 1
            if after > a.after:
                rec_on = False
                done += 1
                got = [hex(x) for x in dict.fromkeys(x for x in seq if x is not None)]
                n56 = sum(1 for x in seq if x == 0x56)
                results.append(n56)
                log("entry %d: %s; %d records in 0x56" % (done, got, n56))
                phase = "wipe"
                if done >= a.entries:
                    break
        prev = st
        if st in (5, 6):
            if phase == "standup":
                n_up += 1
                keys = ["Up", "f"] if (n_up + a.fphase) % 24 < 5 else ["Up"]
            else:
                if phase not in ("turn", "paddle"):
                    phase = "turn"
                m = struct.unpack_from("<16f", s.regions[1], 0)
                if phase == "turn" and -m[2] > 0.707:
                    phase = "paddle"
                keys = ["g", "Left"] if phase == "turn" else ["g", "Up"]
        elif st == 7:
            keys = ["g"]
        elif st in coverage_real.RIDING or st in (0x4A,):
            keys = ["Down", "Left"] if not rec_on else []
        else:
            keys = []
        lv.step(keys)
finally:
    lv.close()
    log("records", lv.rec.n, "0x56 per entry", results)
