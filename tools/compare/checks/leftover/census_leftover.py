"""Census of states 0x57 and 0xf on the recordings (LEFTOVER.md 1, 6).

For every run of consecutive live records in 0x57 or 0xf: its length, the
state before and after, and at the run's last record N the inputs of the
0x57 exit test (FUN_004cf580 case 0x57, 0x4d0c36..0x4d0c9c): -(Z . normal)
with the normal P+0xd60 and the zone P+0xdb4 as record N holds them.

Usage: python census_leftover.py [files...] [--cache DIR]
Prints at most 40 lines; detail to .superpowers/lane/census_leftover.txt.
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402

REPO = lm.REPO
LANE = os.path.join(REPO, ".superpowers", "lane")
ALL = ["coverage_sebastian_1", "coverage_sebastian_2", "coverage_sebastian_3", "coverage_trestles_1",
       "coverage_wavehouse_1", "coverage_sebastian_1_lib", "coverage_sebastian_2_lib",
       "coverage_sebastian_3_lib", "coverage_trestles_1_lib", "coverage_wavehouse_1_lib",
       "query_sebastian_1", "query_sebastian_long_1", "query_trestles_1", "query_wavehouse_1",
       "query_wavehouse_2", "takeoff_sebastian_1", "takeoff_sebastian_2", "takeoff_trestles_1",
       "takeoff_wavehouse_1", "fm_ride", "fm_coast", "plan5_spin_sebastian_1", "plan5_duck_sebastian_1",
       "plan5_bog30_sebastian_1", "plan5_bog30_sebastian_2", "plan5_e30_sebastian_1"] + \
      ["plan5_late_sebastian_%d" % i for i in range(1, 8)] +       ["plan7_slide_ind_0xf", "plan7_slide_tre_1", "plan7_slide_seb_0xf"]
# Plan 7's recordings (state 0xf entries, 0xf -> 0x57 -> 0x12) sit one level
# up from snap/.
PLAN7 = ("plan7_slide_ind_0xf", "plan7_slide_tre_1", "plan7_slide_seb_0xf")


def snap_path(name):
    """The recording's path: captures/compare/snap/<name>.snap, else
    captures/compare/<name>.snap."""
    p = os.path.join(lm.SNAPS, name + ".snap")
    if os.path.exists(p):
        return p
    return os.path.join(os.path.dirname(lm.SNAPS), name + ".snap")


def args(argv):
    files, cache = [], os.path.join(LANE, "cache")
    it = iter(argv)
    for a in it:
        if a == "--cache":
            cache = next(it)
        else:
            files.append(a)
    return files or ALL, cache


def runs(rec, states):
    st = rec.st
    fl = rec.H[:, 3].astype(int)
    live = (fl & lm.SKIP_FLAGS) == 0
    k = 0
    n = len(st)
    while k < n:
        if live[k] and st[k] in states:
            j = k
            while j + 1 < n and live[j + 1] and st[j + 1] == st[k] and rec.H[j + 1, 0] == rec.H[j, 0] + 1:
                j += 1
            yield k, j
            k = j + 1
        else:
            k += 1


def main():
    files, cache = args(sys.argv[1:])
    out = open(os.path.join(LANE, "census_leftover.txt"), "w")
    tot = collections.Counter()
    exits = collections.Counter()
    lens = collections.defaultdict(list)
    test = collections.Counter()
    for name in files:
        path = snap_path(name)
        if not os.path.exists(path):
            continue
        rec = lm.load(path, cache)
        if rec.H.ndim < 2 or not len(rec.H):
            continue
        nz = rec.f(0xd60, 3)
        zone = rec.u(0xdb4)
        for a, b in runs(rec, (0x57, 0xf)):
            s = int(rec.st[a])
            prev = int(rec.st[a - 1]) if a > 0 else -1
            nxt = int(rec.st[b + 1]) if b + 1 < len(rec.st) else -1
            nmd = int(rec.md[b + 1]) if b + 1 < len(rec.st) else -1
            ok_next = b + 1 < len(rec.st) and rec.frame_ok(b)
            tot[(name, s)] += b - a + 1
            lens[s].append(b - a + 1)
            exits[(s, prev, nxt if ok_next else "cut")] += 1
            line = "%s %#x k=%d..%d len=%d prev=%#x next=%s/%s" % (
                name, s, a, b, b - a + 1, prev, hex(nxt) if ok_next else "cut", nmd)
            if s == 0x57:
                # exit test on each record of the run: which records satisfy it
                sat = [k for k in range(a, b + 1)
                       if -nz[k, 2] > np.float32(0.65) or zone[k] in (2, 0xf, 0x10)]
                line += " test@N:%s zone_last=%d nz_last=%.3f" % (
                    ",".join(str(k - a) for k in sat) or "-", zone[b], nz[b, 2])
                if ok_next:
                    test[("exit-test holds at last", bool(sat and sat[0] == b - a + 0 and b in sat),
                          "first sat==last" if sat and sat[0] == b else "first sat=%s" % (sat[0] - a if sat else None))] += 1
            print(line, file=out)
    print("records per file/state:", file=out)
    for k, v in sorted(tot.items()):
        print("  %s %#x %d" % (k[0], k[1], v), file=out)
    for s in (0x57, 0xf):
        L = lens[s]
        if L:
            print("%#x: %d runs, %d records, len min/med/max %d/%d/%d" % (
                s, len(L), sum(L), min(L), int(np.median(L)), max(L)))
    for k, v in sorted(exits.items(), key=lambda x: -x[1])[:16]:
        print("  run %#x  prev %#x -> next %s : %d" % (k[0], k[1], k[2] if isinstance(k[2], str) else hex(k[2]), v))
    for k, v in sorted(test.items(), key=str):
        print("  0x57 exit test:", k, v)
    print("detail: .superpowers/lane/census_leftover.txt")


if __name__ == "__main__":
    main()
