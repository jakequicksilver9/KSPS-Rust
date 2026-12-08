"""Summarise J in recordings: per zone, the J releases from mode 5 (record N
has J down in mode 5, N+1 has J up: N's state and zone -> N+1's state), the
0x57 exits, and the records with J held while the nose points along +z
(nose z > 0.7) per zone and mode. Consecutive frames only.

python3 jsummary.py FILE.snap...
"""
import collections
import math
import os
import struct
import sys

import common
import coverage_real
import snapshot

rel = collections.Counter()
exits57 = collections.Counter()
jup = collections.Counter()
for f in sys.argv[1:]:
    _, recs = snapshot.read(f if os.path.isabs(f) else os.path.join(common.CAPTURES, f))
    prev = None
    for r in recs:
        if r.flags & snapshot.NO_RIDER:
            prev = None
            continue
        p = coverage_real.regions_of(r.regions)["player"]
        st, mode, zone = (struct.unpack_from("<I", p, o)[0] for o in (0x2C, 0x34, 0xDB4))
        m = struct.unpack_from("<16f", coverage_real.regions_of(r.regions)["node"], 0)
        if r.buttons & 2 and -m[2] > 0.7:
            jup[(mode, zone)] += 1
        if prev and prev[0] == r.frame - 1:
            _, pst, pmode, pzone, pj = prev
            if pmode == 5 and pj and not r.buttons & 2:
                rel[(pzone, pst, st)] += 1
            if pst == 0x57 and st != 0x57:
                exits57[(pzone, st)] += 1
        prev = (r.frame, st, mode, zone, bool(r.buttons & 2))
print("J releases from mode 5 (zone: state -> next state: count):")
for (z, a, b), n in sorted(rel.items()):
    print("  zone %#x: %#x -> %#x  %d" % (z, a, b, n))
print("0x57 exits (zone: next state):")
for (z, b), n in sorted(exits57.items()):
    print("  zone %#x -> %#x  %d" % (z, b, n))
print("J held, nose z > 0.7 (mode, zone: records):")
for (mo, z), n in sorted(jup.items()):
    print("  mode %d zone %#x  %d" % (mo, z, n))
