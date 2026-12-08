#!/usr/bin/env python3
"""Grab the real game's window while a shipped demo plays, named by replay time.

Runs *inside WSL* as root, with the game left on its title screen so the
attract mode plays the demos. Every --every seconds of wall time, while the
replay object is playing (mode 2), it grabs the window and writes
`<demo>_t<clock>_c<cursor>.png`, where clock is the game clock (during a demo
the recording's own time, REAL_TAP.md) and cursor the replay frame. Also
writes `index.csv` with the rider's position and state at the grab. Pair the
frames with the viewer's KSPS_DEMO_START=<clock> (the viewer's demo clock is
the track's time). Read-only on the game.

    python3 demo_snaps.py --out DIR [--every 1.0] [--duration 400]
"""

import argparse
import math
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive_real as dr  # noqa: E402
from mirror_live import VIEW, PROJ, to_screen, cross  # noqa: E402

DEMOS = {3512: "REPLAY0", 2851: "REPLAY4", 4183: "REPLAY8"}
R = 0x6E3078


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--every", type=float, default=1.0)
    ap.add_argument("--duration", type=float, default=400)
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    disp = dr.Display()
    t_end = time.time() + a.duration
    m = None
    while time.time() < t_end and m is None:
        pid = dr.find_pid()
        if pid:
            m = dr.Mem(pid)
        else:
            time.sleep(1)
    idx = open(os.path.join(a.out, "index.csv"), "a", buffering=1)
    idx.write("file,demo,clock,cursor,frame,x,y,z,state,yaw,break_flag,"
              "screen_dx,screen_dy_of_x_plus_4,cam_right_x,cam_right_z\n")
    nxt = 0.0
    while time.time() < t_end:
        time.sleep(0.02)
        try:
            if m.u32(R + 0x14) != 2:
                continue
            nfr = m.u32(R + 0x4C)
            if time.time() < nxt:
                continue
            desk = disp.find(dr.DESKTOP)
            f0 = m.u32(dr.G_FRAME)
            rgb, w, h = disp.grab_rgb(desk)
            f1 = m.u32(dr.G_FRAME)
            clock = m.f32(dr.G_CLOCK)
            cur = m.u32(R + 0x2C)
            pl = m.u32(m.u32(dr.G_GAME) + 0x140)
            mat = m.floats(m.u32(pl + 0x08) + 0x0C, 16)
            st = m.u32(pl + 0x2C)
            V, P = m.floats(VIEW, 16), m.floats(PROJ, 16)
            flag = m.u32(0x952A20)
        except (OSError, TypeError, struct.error):
            time.sleep(0.5)
            pid = dr.find_pid()
            if pid:
                m = dr.Mem(pid)
            continue
        import math
        yaw = math.atan2(-mat[2], -mat[0])
        name = "%s_t%07.2f_c%04d.png" % (DEMOS.get(nfr, "R%d" % nfr), clock, cur)
        if rgb:
            dr.write_png(os.path.join(a.out, name), rgb, w, h)
            # Marked copy: the rider (white) and points along grid x through
            # him, red at x-12 to blue at x+12, through the game's own view
            # and projection (mirror_live.py), so the screen direction of +x
            # can be read off the picture.
            buf = bytearray(rgb)
            pos = mat[12:15]
            sx = []
            for i, dx in enumerate((-12, -8, -4, 4, 8, 12)):
                k = i / 5
                p = to_screen((pos[0] + dx, pos[1], pos[2]), V, P, w, h)
                cross(buf, w, h, p, (int(255 * (1 - k)), 0, int(255 * k)), r=5)
                sx.append(p)
            r0 = to_screen(pos, V, P, w, h)
            cross(buf, w, h, r0, (255, 255, 255))
            dr.write_png(os.path.join(a.out, name[:-4] + "_marked.png"), bytes(buf), w, h)
            plus_x = ""
            if r0 and sx[3]:
                plus_x = "%+.0f,%+.0f" % (sx[3][0] - r0[0], sx[3][1] - r0[1])
            idx.write("%s,%s,%.4f,%d,%d-%d,%.3f,%.3f,%.3f,%x,%.3f,%d,%s,%.3f,%.3f\n" % (
                name, DEMOS.get(nfr, nfr), clock, cur, f0, f1, mat[12], mat[13], mat[14], st, yaw,
                flag, plus_x, V[0], V[8]))
        nxt = time.time() + a.every


if __name__ == "__main__":
    main()
