"""AIRFIX.md (c): airborne crashes with code 0xc (FUN_004ab790's hit,
FUN_004b0dd0 0x4b11a6 / FUN_004b50e0 0x4b58d0) in the recordings.

A pair N -> N+1 counts when N is airborne (P+0x454), N+1 is in mode 3 and
N+1's crash code (P+0xda0 = M+0xa34) is 0xc while N's was not. Measured
from the records only. Prints at most 40 lines.

    python tools/compare/checks/airfix/collide.py [SNAP ...]
"""
import collections
import glob
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))
import dataroot  # noqa: E402
import snapshot  # noqa: E402


def files(args):
    if args:
        return args
    return sorted(glob.glob(os.path.join(dataroot.snap_dir(), "*.snap"))
                  + glob.glob(os.path.join(dataroot.captures(), "compare", "plan[67]_*.snap")))


def main():
    air = crashes = 0
    hits = []
    codes = collections.Counter()
    for path in files(sys.argv[1:]):
        try:
            hdr, recs = snapshot.read(path)
        except Exception:
            continue
        prev = None
        for r in recs:
            pl = r.regions.get("player")
            if pl and prev is not None and r.frame == prev[0] + 1:
                ppl = prev[1]
                if ppl[0x454]:
                    air += 1
                    if struct.unpack_from("<I", pl, 0x34)[0] == 3 and struct.unpack_from("<I", ppl, 0x34)[0] != 3:
                        crashes += 1
                        code = struct.unpack_from("<I", pl, 0xda0)[0]
                        codes[code] += 1
                        if code == 0xc:
                            hits.append((os.path.basename(path), r.frame))
            prev = (r.frame, pl) if pl else None
    print("airborne pairs %d; crashes out of them %d; by code %s" % (
        air, crashes, dict(sorted((hex(k), v) for k, v in codes.items()))))
    print("code 0xc (the level-object hit): %d" % len(hits))
    for h in hits[:30]:
        print("  %s frame %d" % h)


if __name__ == "__main__":
    main()
