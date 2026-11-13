#!/usr/bin/env python3
"""Live evidence for "is the picture mirrored?": inject Left (and Right) from
straight riding, grab the window, and project the rider and his board's nose
through the game's own view and projection matrices.

Runs inside WSL as root with the game in a free surf. Read-only on memory;
input only as key events (probe_real.Rig).

The matrices were found by view_scan.py: the in-ride camera's view matrix at
0x954030 (eye 5.56 units from the rider, 0.1 up; rows orthonormal) and the
projection just before it at 0x953ff0, whose m23 is +1 (the
D3DXMatrixPerspectiveLH form: view-space +z goes into the screen). Both are
row-vector matrices (v' = v . M), as the engine multiplies.

For every grab it writes the PNG as the game drew it, plus a copy with
markers where the matrices put the rider (white cross) and a point 2 units
along his board's nose (red cross), and a row in OUT/marks.csv with those
screen positions and the camera's world-space axes. If the matrices are the
ones that drew the picture, the crosses sit on the rider and his nose.

    python3 mirror_live.py --out DIR [--hold 0.6]
"""
import argparse
import math
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive_real as dr  # noqa: E402
import probe_real as pr  # noqa: E402

VIEW = 0x954030
PROJ = 0x953FF0


def mul(v, M):
    return [sum(v[k] * M[4 * k + j] for k in range(4)) for j in range(4)]


def to_screen(p, V, P, w=640, h=480):
    c = mul(mul([p[0], p[1], p[2], 1.0], V), P)
    if c[3] <= 1e-6:
        return None
    return ((c[0] / c[3] + 1) / 2 * w, (1 - c[1] / c[3]) / 2 * h)


def cross(rgb, w, h, pt, color, r=7):
    if pt is None:
        return
    x0, y0 = int(round(pt[0])), int(round(pt[1]))
    for d in range(-r, r + 1):
        for x, y in ((x0 + d, y0), (x0, y0 + d), (x0 + d, y0 + 1), (x0 + 1, y0 + d)):
            if 0 <= x < w and 0 <= y < h:
                o = (y * w + x) * 3
                rgb[o:o + 3] = bytes(color)


class Shooter:
    def __init__(self, rig, out):
        self.rig, self.out = rig, out
        os.makedirs(out, exist_ok=True)
        self.csv = open(os.path.join(out, "marks.csv"), "a", buffering=1)
        self.csv.write("file,frame,clock,label,x,y,z,yaw,st,rider_sx,rider_sy,nose_sx,nose_sy,"
                       "nose_screen_angle_deg,cam_right_x,cam_right_z,cam_look_x,cam_look_z,"
                       "proj_m23\n")

    def shot(self, label):
        rig = self.rig
        m = rig.m
        rgb, w, h = rig.disp.grab_rgb(rig.desk)
        s = rig.read()
        V = m.floats(VIEW, 16)
        P = m.floats(PROJ, 16)
        pl = m.u32(m.u32(dr.G_GAME) + 0x140)
        mat = m.floats(m.u32(pl + 8) + 0xC, 16)
        pos = mat[12:15]
        nose = (-mat[0], -mat[1], -mat[2])
        tip = [pos[k] + 2.0 * nose[k] for k in range(3)]
        a = to_screen(pos, V, P, w, h)
        b = to_screen(tip, V, P, w, h)
        ang = math.degrees(math.atan2(-(b[1] - a[1]), b[0] - a[0])) if a and b else float("nan")
        name = "%07d_%s" % (s.frame, label)
        if rgb:
            dr.write_png(os.path.join(self.out, name + ".png"), rgb, w, h)
            buf = bytearray(rgb)
            cross(buf, w, h, a, (255, 255, 255))
            cross(buf, w, h, b, (255, 0, 0))
            dr.write_png(os.path.join(self.out, name + "_marked.png"), bytes(buf), w, h)
        # Columns of the view's 3x3 are the camera's axes in the world.
        right = (V[0], V[4], V[8])
        look = (V[2], V[6], V[10])
        self.csv.write("%s,%d,%.4f,%s,%.3f,%.3f,%.3f,%.4f,%x,%s,%s,%.1f,%.3f,%.3f,%.3f,%.3f,%g\n" % (
            name, s.frame, s.clock, label, pos[0], pos[1], pos[2],
            math.atan2(nose[2], nose[0]), s.st,
            "%.1f,%.1f" % a if a else ",", "%.1f,%.1f" % b if b else ",", ang,
            right[0], right[2], look[0], look[2], P[11]))
        return ang


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--hold", type=float, default=0.6)
    ap.add_argument("--rounds", type=int, default=2)
    a = ap.parse_args()
    # probe_real.Rig's options
    a.log = os.path.join(a.out, "keys.csv")
    a.marks = os.path.join(a.out, "events.csv")
    a.snaps = None
    a.x_min, a.x_max, a.room = -5.0, 24.0, 10.0
    os.makedirs(a.out, exist_ok=True)
    rig = pr.Rig(a)
    sh = Shooter(rig, a.out)
    try:
        for r in range(a.rounds):
            for key in ("Left", "Right"):
                for direction in (1, -1):
                    s = rig.setup(direction, z_target=5.8)
                    if s is None:
                        rig.mark("mirror_skip", "%s %+d" % (key, direction))
                        continue
                    rig.wait_clock(0.3, set())
                    tag = "r%d_%s_d%+d" % (r, key, direction)
                    a0 = sh.shot(tag + "_0pre")
                    rig.mark("mirror_hold", tag)
                    rig.hold_only({key})
                    c0 = rig.tick().clock
                    marks = [a.hold * k / 4 for k in (1, 2, 3, 4)]
                    angs = []
                    while marks:
                        s = rig.tick()
                        if s.clock - c0 >= marks[0]:
                            angs.append(sh.shot(tag + "_h%.2f" % marks.pop(0)))
                    rig.hold_only(set())
                    rig.mark("mirror_release", tag,
                             screen_turn_deg="%+.0f" % pr.math.degrees(
                                 pr.wrap(math.radians(angs[-1] - a0))) if angs else "")
                    rig.wait_clock(1.0, set())
    finally:
        rig.close()


if __name__ == "__main__":
    main()
