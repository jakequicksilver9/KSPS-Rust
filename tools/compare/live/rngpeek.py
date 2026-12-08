"""Read-only, stepping: the dwords at two pointer globals and what they point to, per
frame (LIVE_REQUEST A3: 0x6ed9b8, 0x6edea8). Holds the given keys (default none).

python3 rngpeek.py [--frames 30] [--keys Left] [--addrs 0x6ed9b8,0x6edea8]
"""
import argparse
import struct

import common

ap = argparse.ArgumentParser()
ap.add_argument("--frames", type=int, default=30)
ap.add_argument("--keys", default="")
ap.add_argument("--addrs", default="0x6ed9b8,0x6edea8")
a = ap.parse_args()
addrs = [int(x, 0) for x in a.addrs.split(",")]
keys = [k for k in a.keys.split(",") if k]
lv = common.Live()
u32 = lambda x: struct.unpack("<I", lv.rig.g.read(x, 4))[0]
try:
    print("beach", lv.beach, common.desc(lv.s), flush=True)
    for n in range(a.frames):
        row = []
        for ad in addrs:
            ptr = u32(ad)
            row.append("[%#x]=%#x -> %#010x" % (ad, ptr, u32(ptr) if ptr else 0))
        print("frame %d st %#x: %s" % (lv.s.frame, common.fld(lv.s, "state") if lv.s.regions else -1,
                                     "  ".join(row)), flush=True)
        lv.step(keys)
finally:
    lv.close()
