"""Forced entry into a state (plan 6: 0x5e has no writer by constant; K0 found 0 steps).

Ride with the feedback steer; at a grounded riding stop (after --gap frames of
riding) write P+0x2c := STATE and P+0x34 := MODE (live memory only; a restart
undoes it), then record until the rider has been out of STATE for --after
frames. --before stops before each write are recorded too (the write lands in
the record after the last of them, flagged WRITTEN).

python3 force.py --out NAME --state 0x5e --mode 6 --entries 10
"""
import argparse
import collections
import os
import struct

import common
import coverage_real

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--state", type=lambda x: int(x, 0), required=True)
ap.add_argument("--mode", type=int, required=True)
ap.add_argument("--entries", type=int, default=10)
ap.add_argument("--gap", type=int, default=120)
ap.add_argument("--before", type=int, default=10)
ap.add_argument("--after", type=int, default=20)
ap.add_argument("--max-dwell", type=int, default=600)
a = ap.parse_args()

path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
lv = common.Live(path, "plan6 forced entry (force.py): P+0x2c := %#x, P+0x34 := %d written at "
                 "a grounded riding stop; the record after the write is WRITTEN." % (a.state, a.mode))
log = lambda *x: print(*x, flush=True)
steer = coverage_real.FeedbackSteer()
buf = collections.deque(maxlen=a.before)
dwell = []
try:
    log("beach", lv.beach, common.desc(lv.s))
    riding = 0
    while len(dwell) < a.entries:
        s = lv.s
        st = common.fld(s, "state") if s.regions else None
        if st in coverage_real.RIDING and not common.airborne(s):
            riding += 1
        else:
            riding = 0
        buf.append(s)
        if riding < a.gap:
            lv.step(steer.keys(s))
            continue
        for b in buf:
            lv.record(b)
        buf.clear()
        lv.rig.keys([])
        lv.write(s.pl + 0x2C, struct.pack("<I", a.state))
        lv.write(s.pl + 0x34, struct.pack("<I", a.mode))
        n = out = 0
        seq = []
        while out < a.after and n < a.max_dwell:
            s = lv.step([], record=True)
            if s.regions is None:
                break
            st = common.fld(s, "state")
            seq.append(st)
            n += 1
            out = 0 if st == a.state else out + 1
        k = sum(1 for x in seq if x == a.state)
        dwell.append(k)
        log("entry %d: %d records in %#x; then %s; %s" % (
            len(dwell), k, a.state, [hex(x) for x in dict.fromkeys(seq)], common.desc(s)))
        riding = 0
finally:
    lv.close()
    log("records", lv.rec.n, "dwell", dwell)
