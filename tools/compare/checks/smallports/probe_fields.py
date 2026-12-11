"""Print the per-file values of P+0x6c, P+0x90, P+0xb4, P+0xd8 (the pick clips'
bases, FUN_004cf580 0x4d1954..) and the clip ids seen on entries into 0x1c/0x3d."""
import os, sys, collections
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
import dataroot, snapshot  # noqa

def u32(b, o): return int(np.frombuffer(b, "<u4", 1, o)[0])
def i32(b, o): return int(np.frombuffer(b, "<i4", 1, o)[0])

for path in sys.argv[1:]:
    header, recs = snapshot.read(path)
    vals = collections.Counter()
    for r in recs:
        g = r.regions
        if not g or r.flags & (snapshot.NO_RIDER | snapshot.WRITTEN):
            continue
        p = g["player"]
        vals[(i32(p, 0x6c), i32(p, 0x90), i32(p, 0xb4), i32(p, 0xd8), u32(p, 0x190c))] += 1
    print(os.path.basename(path), header.get("beach"), dict(vals))
