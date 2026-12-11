"""Renderer reads for the graphics-match lanes (fog, IFL clock, projector), on the usual rig.

python3 visuals.py explore --frames N [--xmin X --xmax X --z-target Z] [--every K]
python3 visuals.py fog --out DIR [--seconds 5]
python3 visuals.py clock --out DIR [--frames 300]
python3 visuals.py projector --out DIR

Every subcommand attaches through coverage_real.Rig (fixed step, h pinned to 1/60, query
tap), steers with coverage_real.FeedbackSteer until the rider is riding (states 0x4a, 0x1c,
0x3d, 0x32, grounded, 10 frames in a row), then reads at the frame-begin stop. Read-only
apart from the rig's patches and the idle-timer reset; a PAUSED stop ends the run.

Addresses: renderer state block R = *(0x69c5ec) (read 0xa54200): +0x140 clear colour,
+0x148/+0x14c fog near/far, +0x150/+0x154 fog min/max, +0x158 fog colour, +0x17c time,
+0x180 frame index; fog distance f32 *(0x8cc8b8)+0x18; light eye offset f32 0x930d88/8c/90;
shadow clear byte 0x684628, light-camera gate byte 0x6846bc; projector records 0xa6ae40
(0x44 bytes, preceded by a texture pointer at 0xa6ae3c); wave vertex buffer 0x90e718
(51 x 31 records of 0x4c bytes, index 31*c + j); rider model M = *(WIPEOUT_CAM_2 + 0x1f8)
(WIPEOUT_CAM_2 = P+0x1a34), entity colour M+0x1cc.
"""
import argparse
import json
import math
import os
import struct
import time

import common  # noqa: F401 (puts tools/compare on the path)
import coverage_real
import snapshot
import tap_real

RIDING = {0x4A, 0x1C, 0x3D, 0x32}
G_CLOCK = 0x71C074
PTR_RENDER = 0x69C5EC
FOG_DIST_PTR = 0x8CC8B8
LIGHT_EYE = 0x930D88
PROJ = 0xA6AE40
VERTS = 0x90E718
NCOL, NROW, VSIZE = 51, 31, 0x4C


class Run:
    def __init__(self, a):
        self.rig = coverage_real.Rig()
        self.g = self.rig.g
        self.beach = tap_real.beach_name(self.rig.p)
        kw = {}
        for k in ("x_min", "x_max", "z_target"):
            v = getattr(a, k, None)
            if v is not None:
                kw[k] = v
        self.steer = coverage_real.FeedbackSteer(**kw)
        self.s = self.rig.stop()
        if self.s.flags & (snapshot.PAUSED | snapshot.DEMO):
            raise SystemExit("game is paused or in a demo: not riding")

    def u32(self, a):
        return struct.unpack("<I", self.g.read(a, 4))[0]

    def f32(self, a, n=1):
        v = struct.unpack("<%df" % n, self.g.read(a, 4 * n))
        return v if n > 1 else v[0]

    def state(self):
        s = self.s
        if s.regions is None:
            return None, 0
        pl = s.regions[0]
        return struct.unpack_from("<I", pl, tap_real.P_STATE)[0], pl[tap_real.P_AIRBORNE]

    def step(self):
        self.rig.unidle(self.s)
        self.rig.keys(self.steer.keys(self.s))
        self.rig.step()
        self.s = self.rig.stop()
        if self.s.flags & snapshot.PAUSED:
            raise SystemExit("PAUSED at frame %d" % self.s.frame)
        return self.s

    def ride_until_riding(self, need=10, limit=6000):
        run = 0
        for _ in range(limit):
            st, air = self.state()
            run = run + 1 if (st in RIDING and not air) else 0
            if run >= need:
                return
            self.step()
        raise SystemExit("not riding after %d frames" % limit)

    def close(self):
        try:
            self.rig.keys([])
        except Exception:
            pass
        self.rig.close()


def desc(s):
    if s.regions is None:
        return "frame %d no rider" % s.frame
    reg = coverage_real.regions_of(s.regions)
    pl = reg["player"]
    x, y, z = coverage_real.node_pos(reg)
    return ("frame %d clock %.3f st %#x mode %d zone %#x air %d pos %.2f %.2f %.2f v %.2f yaw %.2f"
            % (s.frame, s.clock, struct.unpack_from("<I", pl, 0x2C)[0],
               struct.unpack_from("<I", pl, 0x34)[0],
               struct.unpack_from("<I", pl, tap_real.P_ZONE)[0], pl[tap_real.P_AIRBORNE],
               x, y, z, coverage_real.motion(reg)[1], coverage_real.yaw(reg)))


def explore(a):
    r = Run(a)
    try:
        print("beach", r.beach, "P+0xe00", r.f32(r.s.pl + 0xE00, 3))
        for n in range(a.frames):
            if n % a.every == 0:
                print(desc(r.s), flush=True)
            r.step()
    finally:
        r.close()


def fog(a):
    os.makedirs(a.out, exist_ok=True)
    path = os.path.join(a.out, "fog.csv")
    if os.path.exists(path):
        raise SystemExit("refusing to overwrite %s" % path)
    r = Run(a)
    try:
        r.ride_until_riding()
        rows, log = [], []
        t0 = r.s.clock
        for k in range(a.seconds + 1):
            R = r.u32(PTR_RENDER)
            raw = struct.unpack("<8I", r.g.read(R + 0x140, 32))
            fl = struct.unpack("<8f", r.g.read(R + 0x140, 32))
            fd = r.u32(FOG_DIST_PTR)
            ox, oy, oz = r.f32(LIGHT_EYE, 3)
            rows.append([r.beach, "%.4f" % (r.s.clock - t0), ox, oy, oz, "%#010x" % raw[0],
                         fl[2], fl[3], fl[4], fl[5], "%#010x" % raw[6],
                         r.f32(fd + 0x18) if fd else ""])
            log.append("%s | R %#x +0x140..0x15c %s | fogptr %#x" % (
                desc(r.s), R, " ".join("%08x" % w for w in raw), fd))
            if k < a.seconds:
                for _ in range(60):
                    r.step()
        P = r.s.pl
        cam = r.u32(P + 0x1A34)
        M = r.u32(cam + 0x1F8) if cam else 0
        once = {"beach": r.beach, "frame": r.s.frame,
                "byte_0x684628": r.g.read(0x684628, 1)[0],
                "byte_0x6846bc": r.g.read(0x6846BC, 1)[0],
                "rider_model": "%#x" % M,
                "rider_model_vtable": "%#x" % (r.u32(M) if M else 0),
                "rider_colour_0x1cc": "%#010x" % (r.u32(M + 0x1CC) if M else 0),
                "player_0x1cc": "%#010x" % r.u32(P + 0x1CC)}
    finally:
        r.close()
    with open(path, "w") as f:
        f.write("beach,t,ox,oy,oz,clear,fnear,ffar,fmin,fmax,fcol,fogdist\n")
        for row in rows:
            f.write(",".join(_fmt(v) for v in row) + "\n")
    with open(os.path.join(a.out, "fog_once.json"), "w") as f:
        json.dump(once, f, indent=1)
    with open(os.path.join(a.out, "fog_run.log"), "w") as f:
        f.write("\n".join(log) + "\n")
    print("\n".join(log))
    print(json.dumps(once))


def clock(a):
    os.makedirs(a.out, exist_ok=True)
    path = os.path.join(a.out, "clock.csv")
    if os.path.exists(path):
        raise SystemExit("refusing to overwrite %s" % path)
    r = Run(a)
    rows = []
    try:
        r.ride_until_riding()
        first = desc(r.s)
        for n in range(a.frames):
            ptr = r.u32(PTR_RENDER)
            rows.append((r.s.frame, r.f32(G_CLOCK), "%#x" % ptr, r.f32(0xA54200 + 0x17C),
                         struct.unpack("<i", r.g.read(0xA54200 + 0x180, 4))[0],
                         "%.4f" % time.time(), "%#x" % (r.state()[0] or 0)))
            if n < a.frames - 1:
                r.step()
        last = desc(r.s)
    finally:
        r.close()
    with open(path, "w") as f:
        f.write("frame,clock,ptr,t17c,f180,wall,state\n")
        for row in rows:
            f.write(",".join(_fmt(v) for v in row) + "\n")
    print("first", first)
    print("last ", last)


def vertex(raw, c, j):
    o = VSIZE * (NROW * c + j)
    d = struct.unpack_from("<19I", raw, o)
    fl = struct.unpack_from("<19f", raw, o)
    return {"col": c, "row": j, "addr": "%#x" % (VERTS + o), "pos": fl[0:3], "N": fl[3:6],
            "colour": "%#010x" % d[6], "uv": fl[7:9], "d9_12": fl[9:13], "d13_15": fl[13:16],
            "d16_17": fl[16:18], "foam_byte": raw[o + 72], "dwords": ["%08x" % w for w in d]}


def projector(a):
    os.makedirs(a.out, exist_ok=True)
    path = os.path.join(a.out, "projector.json")
    if os.path.exists(path):
        raise SystemExit("refusing to overwrite %s" % path)
    r = Run(a)
    try:
        r.ride_until_riding()
        s = r.s
        reg = coverage_real.regions_of(s.regions)
        P = s.pl
        raw = r.g.read(VERTS, NCOL * NROW * VSIZE)
        rx, ry, rz = coverage_real.node_pos(reg)
        best = min(((struct.unpack_from("<f", raw, VSIZE * (NROW * c + j))[0] - rx) ** 2 +
                    (struct.unpack_from("<f", raw, VSIZE * (NROW * c + j) + 8)[0] - rz) ** 2,
                    c, j) for c in range(NCOL) for j in range(NROW))
        _, c0, j0 = best
        picks = [(c0, j0), (min(c0 + 1, NCOL - 1), j0), (c0, min(j0 + 1, NROW - 1))]
        bn = r.u32(P + 0xE18)
        bnm = r.u32(bn + 0x4C) if bn else 0
        out = {
            "beach": r.beach, "frame": s.frame, "clock": s.clock, "state": "%#x" % r.state()[0],
            "proj_tex_ptr_0xa6ae3c": "%#x" % r.u32(PROJ - 4),
            "proj_0xa6ae40_f32x17": r.f32(PROJ, 17),
            "proj_0xa6ae40_hex": ["%08x" % w for w in struct.unpack("<17I", r.g.read(PROJ, 68))],
            "proj_next_0xa6ae84_f32x17": r.f32(PROJ + 0x44, 17),
            "projector_count_byte": None,
            "projector_count_note": "projector_list is FUN_004a8ab0's param_2[5], a per-draw "
                                    "argument: no static address reachable from the frame-begin stop",
            "light_eye_0x930d88": r.f32(LIGHT_EYE, 3),
            "rider_node_pos": (rx, ry, rz),
            "body_pos": coverage_real.body_pos(reg),
            "board_node_P_e18_4c_t": r.f32(bnm + 0x30, 3) if bnm else None,
            "board_node_ptrs": ["%#x" % bn, "%#x" % bnm],
            "view_0x954030": struct.unpack_from("<16f", reg["view"], 0x40),
            "proj_0x953ff0": struct.unpack_from("<16f", reg["view"], 0),
            "wave_vertices": [vertex(raw, c, j) for c, j in picks],
        }
    finally:
        r.close()
    with open(path, "w") as f:
        json.dump(out, f, indent=1)
    print(json.dumps({k: out[k] for k in ("frame", "state", "proj_0xa6ae40_f32x17",
                                          "light_eye_0x930d88", "rider_node_pos")}))


def _fmt(v):
    if v is None:
        return ""
    if isinstance(v, float):
        return "%.6f" % v
    return str(v)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["explore", "fog", "clock", "projector"])
    ap.add_argument("--out")
    ap.add_argument("--frames", type=int, default=300)
    ap.add_argument("--every", type=int, default=30)
    ap.add_argument("--seconds", type=int, default=5)
    ap.add_argument("--xmin", dest="x_min", type=float)
    ap.add_argument("--xmax", dest="x_max", type=float)
    ap.add_argument("--z-target", dest="z_target", type=float)
    a = ap.parse_args()
    if a.cmd != "explore" and not a.out:
        raise SystemExit("--out is required")
    {"explore": explore, "fog": fog, "clock": clock, "projector": projector}[a.cmd](a)


if __name__ == "__main__":
    main()
