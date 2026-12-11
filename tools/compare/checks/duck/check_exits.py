"""The duck dive's runs and exits in the recordings (DUCK.md sections 2 and 7).

Prints, over the named recordings (default: every free-surf recording with
state 0x47):
  - the 0x47 runs: count, length in records (min, median, max), the record
    state before and after each run, and how many 0x48 records there are;
  - each 0x47 -> other transition between consecutive records, by target,
    with record N+1's stick_y against the 0.85 threshold ([0x633624]);
  - for every 0x47 record N of a file with wave2: (record N's zone == 9,
    node z > marker 0x28 z, the facing test) against record N+1's state.
    The arm 0x4d0d83..0x4d0e52 enters the tube (FUN_004da400) when all three
    hold.

Inputs: record N's state, zone (P+0xdb4), node, marker 0x28 (wave2); record
N+1's state and stick. Nothing is predicted from N+1; nothing is fitted.

usage: python check_exits.py [stems...]
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402

DEFAULT = ["query_sebastian_1", "query_wavehouse_1", "query_trestles_1", "query_wavehouse_2",
           "plan5_bog30_sebastian_1", "plan5_bog30_sebastian_2", "plan5_duck_sebastian_1",
           "coverage_sebastian_1", "coverage_sebastian_2", "coverage_sebastian_3",
           "coverage_trestles_1", "coverage_wavehouse_1"]
STICK = 0.8500000238418579


def main(argv):
    runs = []
    n48 = 0
    before, after = collections.Counter(), collections.Counter()
    exits = collections.Counter()
    tube = collections.Counter()
    for name, rec in lm.recordings(argv or DEFAULT):
        st = rec.st
        n = len(st)
        n48 += int((st == 0x48).sum())
        beach = lm.beach_constants(rec.beach)
        k = 0
        while k < n:
            if st[k] != 0x47:
                k += 1
                continue
            j = k
            while j + 1 < n and st[j + 1] == 0x47:
                j += 1
            runs.append(j - k + 1)
            before[hex(st[k - 1]) if k else "-"] += 1
            after[hex(st[j + 1]) if j + 1 < n else "-"] += 1
            k = j + 1
        for k in range(n - 1):
            if st[k] != 0x47 or not rec.frame_ok(k):
                continue
            if st[k + 1] != 0x47:
                sy = float(rec.H[k + 1, 5])
                exits[(hex(st[k + 1]), "stick_y > 0.85" if sy > STICK else "stick_y <= 0.85")] += 1
            if not rec.W2[k].any():
                continue
            s = lm.State(rec, k)
            mz = rec.marker(0x28, k)[2]
            zx = s.node_rows[2][0]
            br = beach["breaks"]
            facing = (zx < 0 and br) or (zx >= 0 and not br) or (zx == 0 and br)
            tube[(s.zone == 9, bool(s.node_t[2] > mz), bool(facing), hex(st[k + 1]))] += 1
    r = np.array(runs)
    print("0x47 runs: %d, records per run min %d median %d max %d; 0x48 records: %d"
          % (len(r), r.min(), int(np.median(r)), r.max(), n48))
    print("state before a run:", dict(before))
    print("state after a run: ", dict(after))
    print("0x47 -> other, consecutive records:")
    for key in sorted(exits):
        print("   %-6s %-16s %d" % (key[0], key[1], exits[key]))
    print("0x47 records with wave2: (zone 9, node z > marker 0x28 z, facing) -> state N+1:")
    for key in sorted(tube, key=str):
        print("   %-5s %-5s %-5s %-5s %d" % (key + (tube[key],)))


if __name__ == "__main__":
    main(sys.argv[1:])
