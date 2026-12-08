"""Census of mode 6 (FUN_004d48d0) in every recording: which states occur
with mode 6, how runs of the FLIP.md states (1, 2, 0xb, 0xc, 0x58, 0x59,
0x5e) start and end, and which transitions N -> N+1 occur from them.

Reads only record headers and the player region's state 0x2c, base 0x30,
mode 0x34 (every record, inputs or not; pairs only where frame_ok).

Usage: python census_flip.py [files...] [--cache DIR] [--detail FILE]
Default files: every *.snap in the snap directory with a player region.
Prints at most 40 lines; detail to --detail (default
.superpowers/lane/flip_census.txt).
"""
import collections
import glob
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
FLIP = (1, 2, 0xb, 0xc, 0x58, 0x59, 0x5e)


def args(argv):
    cache = os.path.join(REPO, ".superpowers", "lane", "cache")
    detail = os.path.join(REPO, ".superpowers", "lane", "flip_census.txt")
    names = []
    it = iter(argv)
    for a in it:
        if a == "--cache":
            cache = next(it)
        elif a == "--detail":
            detail = next(it)
        else:
            names.append(a)
    if not names:
        names = sorted(os.path.splitext(os.path.basename(p))[0]
                       for p in glob.glob(os.path.join(lm.SNAPS, "*.snap"))
                       if os.path.getsize(p) > 1 << 20)
    return names, cache, detail


def main(argv):
    names, cache, detail = args(argv)
    sm = collections.Counter()          # (state, mode) with mode 6 or state in FLIP
    trans = collections.Counter()       # (s, m) -> (s', m') pairs from FLIP states in mode 6
    runs = collections.defaultdict(list)
    out = []
    for name in names:
        try:
            rec = lm.load(os.path.join(lm.SNAPS, name + ".snap"), cache)
        except Exception as e:  # noqa: BLE001
            out.append("%s: not read (%s)" % (name, e))
            continue
        st, md, base = rec.st, rec.md, rec.u(0x30)
        fl = rec.H[:, 3].astype(int)
        n = len(st)
        live = [not (fl[k] & lm.SKIP_FLAGS) for k in range(n)]
        for k in range(n):
            if not live[k]:
                continue
            if md[k] == 6 or (st[k] in FLIP and md[k] in (6,)):
                sm[(int(st[k]), int(md[k]))] += 1
            if md[k] != 6 and st[k] in FLIP:
                sm[(int(st[k]), int(md[k]))] += 1
        for k in range(n - 1):
            if md[k] == 6 and st[k] in FLIP and rec.frame_ok(k):
                key = ((int(st[k]), 6), (int(st[k + 1]), int(md[k + 1])))
                trans[key] += 1
                if key[0] != key[1]:
                    out.append("%s rec %d frame %d: %#x/6 -> %#x/%d (base N %#x, N+1 %#x)" % (
                        name, k, int(rec.H[k, 0]), st[k], st[k + 1], md[k + 1], base[k], base[k + 1]))
        # runs of mode-6 records
        k = 0
        while k < n:
            if live[k] and md[k] == 6:
                j = k
                while j + 1 < n and live[j + 1] and md[j + 1] == 6 and rec.H[j + 1, 0] == rec.H[j, 0] + 1:
                    j += 1
                seq = []
                for q in range(k, j + 1):
                    if not seq or seq[-1][0] != st[q]:
                        seq.append([int(st[q]), 1])
                    else:
                        seq[-1][1] += 1
                before = (int(st[k - 1]), int(md[k - 1])) if k > 0 and live[k - 1] else None
                after = (int(st[j + 1]), int(md[j + 1])) if j + 1 < n and live[j + 1] else None
                runs[name].append((int(rec.H[k, 0]), before, seq, after))
                k = j + 1
            else:
                k += 1
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as f:
        f.write("(state, mode) counts, live records:\n")
        for (s, m), c in sorted(sm.items()):
            f.write("  %#x mode %d: %d\n" % (s, m, c))
        f.write("\ntransitions from FLIP states in mode 6 (frame_ok pairs):\n")
        for (a, b), c in sorted(trans.items()):
            f.write("  %#x/%d -> %#x/%d: %d\n" % (a[0], a[1], b[0], b[1], c))
        f.write("\nstate changes:\n")
        for line in out:
            f.write("  " + line + "\n")
        f.write("\nmode-6 runs: start frame, (state, mode) before, [state, count]..., after\n")
        for name, rs in runs.items():
            for fr, bef, seq, aft in rs:
                f.write("  %s %d %s %s %s\n" % (name, fr, bef and "%#x/%d" % bef,
                                                 " ".join("%#x*%d" % (s, c) for s, c in seq),
                                                 aft and "%#x/%d" % aft))
    lines = ["mode 6 census over %d files (detail: %s)" % (len(names), detail)]
    lines.append("states seen in mode 6: " + ", ".join(
        "%#x:%d" % (s, c) for (s, m), c in sorted(sm.items()) if m == 6))
    lines.append("FLIP states outside mode 6: " + (", ".join(
        "%#x/m%d:%d" % (s, m, c) for (s, m), c in sorted(sm.items()) if m != 6) or "none"))
    lines.append("transitions from FLIP states (mode 6):")
    for (a, b), c in sorted(trans.items()):
        if a != b:
            lines.append("  %#x -> %#x/%d: %d" % (a[0], b[0], b[1], c))
    lines.append("runs of mode 6: %d" % sum(len(v) for v in runs.values()))
    print("\n".join(lines[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
