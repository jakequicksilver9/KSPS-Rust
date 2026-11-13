#!/usr/bin/env python3
"""Grab the real game's window with wave-grid points drawn on it through the
game's own view and projection (mirror_live.py's matrices). Read-only.

Marks a row of points along x at the given (y, z) -- by default along the
crest line at Sebastian -- coloured from red (low x) to blue (high x), plus
the rider (white). Shows which screen direction +x runs and where the break
is along x. Writes OUT_<frame>.png and OUT_<frame>_marked.png.

    python3 grid_marks.py OUT [--y 2.5] [--z 6.5] [--x0 -15 --x1 40 --step 5] [--count 1 --every 1]
"""
import argparse
import math
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive_real as dr  # noqa: E402
from mirror_live import VIEW, PROJ, to_screen, cross  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--y", type=float, default=2.5)
    ap.add_argument("--z", type=float, default=6.5)
    ap.add_argument("--x0", type=float, default=-15)
    ap.add_argument("--x1", type=float, default=40)
    ap.add_argument("--step", type=float, default=5)
    ap.add_argument("--count", type=int, default=1)
    ap.add_argument("--every", type=float, default=1.0)
    a = ap.parse_args()
    disp = dr.Display()
    desk = disp.find(dr.DESKTOP)
    m = dr.Mem(dr.find_pid())
    os.makedirs(os.path.dirname(a.out) or ".", exist_ok=True)
    for _ in range(a.count):
        rgb, w, h = disp.grab_rgb(desk)
        V, P = m.floats(VIEW, 16), m.floats(PROJ, 16)
        pl = m.u32(m.u32(dr.G_GAME) + 0x140)
        mat = m.floats(m.u32(pl + 8) + 0xC, 16)
        fr = m.u32(dr.G_FRAME)
        buf = bytearray(rgb)
        xs = []
        x = a.x0
        while x <= a.x1 + 1e-6:
            xs.append(x)
            x += a.step
        pts = []
        for i, x in enumerate(xs):
            k = i / max(1, len(xs) - 1)
            p = to_screen((x, a.y, a.z), V, P, w, h)
            cross(buf, w, h, p, (int(255 * (1 - k)), 0, int(255 * k)), r=5)
            pts.append((x, None if p is None else (round(p[0]), round(p[1]))))
        cross(buf, w, h, to_screen(mat[12:15], V, P, w, h), (255, 255, 255))
        dr.write_png("%s_%07d.png" % (a.out, fr), rgb, w, h)
        dr.write_png("%s_%07d_marked.png" % (a.out, fr), bytes(buf), w, h)
        print(fr, "rider", [round(v, 1) for v in mat[12:15]], "flag", m.u32(0x952A20),
              "rw_phase %.1f rw_rate %.2f" % (m.f32(0x938758), m.f32(0x948CC8)),
              "points", pts, flush=True)
        time.sleep(a.every)


if __name__ == "__main__":
    main()
