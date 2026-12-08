"""Lane C's LIVE_REQUEST (CARRIED.md item 4): log 0x71c07c, 0x71c080, the byte
0x71c084 and 0x71c088 with state and mode every frame, across wipe-outs (Down +
Left while riding) and duck dives (prone: G + Left to nose z > 0.707, then
G + Up). No writes but the idle timer. Stops after --ducks duck-dive exits and
--wipes wipe-outs.

python3 clock.py --csv PATH [--ducks 2 --wipes 2]
"""
import argparse
import struct

import common
import coverage_real

ap = argparse.ArgumentParser()
ap.add_argument("--csv", required=True)
ap.add_argument("--ducks", type=int, default=2)
ap.add_argument("--wipes", type=int, default=2)
ap.add_argument("--max", type=int, default=20000)
a = ap.parse_args()

lv = common.Live()
g = lv.rig.g
out = open(a.csv, "x")
out.write("frame,state,mode,c07c,c080,c084,c088\n")
ducks = wipes = 0
phase = "turn"
prev = None
steer = coverage_real.FeedbackSteer()
ride_n = 0
try:
    for i in range(a.max):
        s = lv.s
        c07c, c080 = struct.unpack("<2f", g.read(0x71C07C, 8))
        c084 = g.read(0x71C084, 1)[0]
        c088 = struct.unpack("<I", g.read(0x71C088, 4))[0]
        st = common.fld(s, "state") if s.regions else -1
        mode = common.fld(s, "mode") if s.regions else -1
        out.write("%d,%d,%d,%.6f,%.6f,%d,%d\n" % (s.frame, st, mode, c07c, c080, c084, c088))
        if prev == 7 and st != 7:
            ducks += 1
        if prev == 0x54 and st != 0x54:
            wipes += 1
        prev = st
        if ducks >= a.ducks and wipes >= a.wipes:
            break
        if st in (5, 6):
            ride_n = 0
            m = struct.unpack_from("<16f", s.regions[1], 0)
            if phase == "turn" and -m[2] > 0.707:
                phase = "paddle"
            keys = ["g", "Left"] if phase == "turn" else ["g", "Up"]
            if ducks >= a.ducks:          # stand up instead, to reach a wipe-out
                keys = ["Up", "f"] if i % 24 < 5 else ["Up"]
        elif st == 7:
            keys = ["g"]
        elif st in coverage_real.RIDING or st in (2, 0x4A):
            phase = "turn"
            ride_n += 1
            keys = steer.keys(s) if ride_n < 60 else ["Down", "Left"]
        else:
            phase = "turn"
            keys = []
        lv.step(keys)
finally:
    out.close()
    lv.close()
    print("ducks", ducks, "wipes", wipes)
