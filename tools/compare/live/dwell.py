"""Runs of one state in recordings: per run, the next state, the number of
records and the summed step h (body+0x80) from the first record in the state
to the first record after it (consecutive frames only).

python3 dwell.py 0x25 FILE.snap...
"""
import collections
import os
import struct
import sys

import common
import coverage_real
import snapshot

want = int(sys.argv[1], 0)
by = collections.defaultdict(list)
for f in sys.argv[2:]:
    _, recs = snapshot.read(f if os.path.isabs(f) else os.path.join(common.CAPTURES, f))
    run = None
    prev = None
    for r in recs:
        if r.flags & snapshot.NO_RIDER:
            run = prev = None
            continue
        reg = coverage_real.regions_of(r.regions)
        st = struct.unpack_from("<I", reg["player"], 0x2C)[0]
        h = struct.unpack_from("<f", reg["body"], 0x80)[0]
        if prev is not None and r.frame != prev + 1:
            run = None
        if run is not None:
            if st == want:
                run[0] += 1
                run[1] += h
            else:
                run[1] += h
                by[st].append((run[0], run[1]))
                run = None
        elif st == want and prev is not None:
            run = [1, 0.0]       # h of the entry step is the entry record's; counted from here
        prev = r.frame
for nxt, runs in sorted(by.items()):
    ns = sorted(x[0] for x in runs)
    hs = sorted(round(x[1], 5) for x in runs)
    print("%#x -> %#x: %d runs; records %s; summed h (entry record excluded, exit record included) %s"
          % (want, nxt, len(runs), collections.Counter(ns).most_common(4),
             collections.Counter(hs).most_common(4)))
