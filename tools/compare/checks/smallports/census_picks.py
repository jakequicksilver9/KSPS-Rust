"""Count pick entries into 0x1c/0x3d per maneuver (0xdd4 of record N+1):
which recordings hold the picks 0x33 (0), 0x2d (1), 0x26 (2), 0x27 (0xf).
Also the 0x11-in-zone-7 and 0x58 pairs (F2)."""
import os, sys, collections
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
import snapshot  # noqa

SKIP = snapshot.NO_RIDER | snapshot.PAUSED | snapshot.WRITTEN
def u32(b, o): return int(np.frombuffer(b, "<u4", 1, o)[0])

for path in sys.argv[1:]:
    try:
        header, recs = snapshot.read(path)
    except Exception as e:  # noqa
        print(os.path.basename(path), "unreadable", e); continue
    c = collections.Counter()
    prev = None
    for r in recs:
        g = r.regions
        if not g or r.flags & SKIP:
            prev = None; continue
        p = g["player"]
        st, man, zone = u32(p, 0x2c), u32(p, 0xdd4), u32(p, 0xdb4)
        if prev and prev[0] == r.frame - 1:
            if st in (0x1c, 0x3d) and prev[1] not in (0x1c, 0x3d):
                c["pick%x" % man] += 1
            if prev[1] == 0x11 and prev[2] == 7:
                c["0x11z7"] += 1
            if prev[1] == 0x58:
                c["from58"] += 1
        prev = (r.frame, st, zone)
    print(os.path.basename(path), header.get("beach"), dict(c), flush=True)
