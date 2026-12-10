"""Record the in-ride camera during a feedback ride (plan 8, graphics-match).

python3 camera.py --out DIR [--frames N] [--curl-after K] [--curl-xmax X] [--shot-every M]

Per record: the snapshot (snap_real regions, h pinned, query tap: the usual rig),
one CSV row (camera.csv) and one binary camera dump (cams.bin), plus a PNG of the
game window every M records while grounded and on every change of the active
camera (shots/f<frame>.png). Read-only apart from the rig's patches and the idle
timer reset. A PAUSED stop ends the run (it never presses anything in a menu).

Addresses (from the decomp export, FUN_004ca6e0 / FUN_004ccc00 / FUN_004d6f30):
P+0x1a08 active camera; P+0x1a0c BEACH_CAM (vtable 0x635288); P+0x1a3c
FOLLOW_CLOSE_CAM; P+0x1a48 FPS_CAM; other slots P+0x1a10..0x1a4c. The view
matrix 0x954030 (row-vector, eye = -t R^T) and projection 0x953ff0 are the
snapshot's `view` region. Break flag 0x952a20.

cams.bin record: u32 frame, u32 active ptr, u32 beach_cam ptr, 16 x u32 slot
pointers (P+0x1a0c..0x1a4c), then ACTIVE_SIZE bytes of *active, BEACH_SIZE bytes
of *beach_cam.
"""
import argparse
import math
import os
import struct
import sys

import common
import coverage_real
import snapshot
import tap_real

SLOTS = [0x1A0C + 4 * i for i in range(17)]          # 0x1a0c..0x1a4c (0x1a28 included)
NAMES = {0x1A0C: "BEACH_CAM", 0x1A3C: "FOLLOW_CLOSE_CAM", 0x1A48: "FPS_CAM"}
ACTIVE_SIZE = 0x540
BEACH_SIZE = 0x400
P_ACTIVE = 0x1A08
P_CAMLATCH = 0x204
BREAK_FLAG = 0x952A20
VIEW = 0x954030

COLS = ("rec frame clock dt flags state mode zone air rx ry rz vx vy vz speed yaw "
        "travel break active_ptr active_slot active_name active_vt latch "
        "ex ey ez lx ly lz rtx rty rtz upx upy upz "
        "dx dy dz dist_h dist bearing_eye look_bearing look_pitch "
        "rider_in_view_x rider_in_view_y rider_in_view_z").split()


def view_of(m):
    """Row-vector view matrix (16 f32) -> eye, look (col 2), right (col 0), up (col 1)."""
    R = [[m[r * 4 + c] for c in range(3)] for r in range(3)]
    t = m[12:15]
    eye = [-(t[0] * R[i][0] + t[1] * R[i][1] + t[2] * R[i][2]) for i in range(3)]
    col = lambda c: [R[i][c] for i in range(3)]
    return eye, col(2), col(0), col(1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True, help="output directory (must not hold camera.csv)")
    ap.add_argument("--snap", required=True, help="new .snap path")
    ap.add_argument("--frames", type=int, default=5000)
    ap.add_argument("--curl-after", type=int, default=2500,
                    help="records before x_max is raised (ride toward the curl)")
    ap.add_argument("--curl-xmax", type=float, default=80.0)
    ap.add_argument("--shot-every", type=int, default=150)
    a = ap.parse_args()
    for f in (os.path.join(a.out, "camera.csv"), os.path.join(a.out, "cams.bin"), a.snap):
        if os.path.exists(f):
            raise SystemExit("refusing to overwrite %s" % f)
    os.makedirs(os.path.join(a.out, "shots"), exist_ok=True)
    import drive_real
    disp = drive_real.Display()
    win = disp.find(drive_real.DESKTOP)

    rig = coverage_real.Rig()
    rec = None
    try:
        s = rig.stop()
        if s.flags & snapshot.PAUSED:
            raise SystemExit("game is paused: not riding")
        beach = tap_real.beach_name(rig.p)
        rec = coverage_real.Recorder(a.snap, beach, coverage_real.H_NOTE +
                                     "plan 8 camera recording (live/camera.py).")
        steer = coverage_real.FeedbackSteer()
        csvf = open(os.path.join(a.out, "camera.csv"), "w")
        csvf.write(",".join(COLS) + "\n")
        binf = open(os.path.join(a.out, "cams.bin"), "wb")
        written, prev_active, n = True, None, 0
        log = open(os.path.join(a.out, "run.log"), "w")
        log.write("beach %s\n" % beach)
        while n < a.frames:
            if s.flags & snapshot.PAUSED:
                log.write("PAUSED at frame %d: stop\n" % s.frame)
                break
            rec.write(s, written=written)
            rec.w.flush()
            row = {"rec": n, "frame": s.frame, "clock": s.clock, "dt": s.dt, "flags": s.flags}
            if s.regions is not None:
                reg = coverage_real.regions_of(s.regions)
                pl = reg["player"]
                u = lambda o: struct.unpack_from("<I", pl, o)[0]
                rx, ry, rz = coverage_real.node_pos(reg)
                v, sp, _ = coverage_real.motion(reg)
                act = u(P_ACTIVE)
                slots = [u(o) for o in SLOTS]
                slot = next((o for o in SLOTS if u(o) == act), None)
                vt = struct.unpack("<I", rig.g.read(act, 4))[0] if act else 0
                m = struct.unpack_from("<16f", reg["view"], 0x40)
                eye, look, right, up = view_of(m)
                d = [eye[i] - (rx, ry, rz)[i] for i in range(3)]
                dh = math.hypot(d[0], d[2])
                # the rider in view space (row vector: p . M)
                pv = [rx * m[c] + ry * m[4 + c] + rz * m[8 + c] + m[12 + c] for c in range(3)]
                row.update(
                    state=u(tap_real.P_STATE), mode=u(0x34), zone=u(tap_real.P_ZONE),
                    air=pl[tap_real.P_AIRBORNE], rx=rx, ry=ry, rz=rz, vx=v[0], vy=v[1],
                    vz=v[2], speed=sp, yaw=coverage_real.yaw(reg),
                    travel=math.atan2(v[2], v[0]),
                    active_ptr="%#x" % act,
                    active_slot=("%#x" % slot) if slot else "",
                    active_name=NAMES.get(slot, "") if slot else "other",
                    active_vt="%#x" % vt, latch=pl[P_CAMLATCH],
                    ex=eye[0], ey=eye[1], ez=eye[2], lx=look[0], ly=look[1], lz=look[2],
                    rtx=right[0], rty=right[1], rtz=right[2], upx=up[0], upy=up[1], upz=up[2],
                    dx=d[0], dy=d[1], dz=d[2], dist_h=dh, dist=math.sqrt(dh * dh + d[1] ** 2),
                    bearing_eye=math.degrees(math.atan2(d[2], d[0])),
                    look_bearing=math.degrees(math.atan2(look[2], look[0])),
                    look_pitch=math.degrees(math.asin(max(-1, min(1, look[1])))),
                    rider_in_view_x=pv[0], rider_in_view_y=pv[1], rider_in_view_z=pv[2])
                row["break"] = struct.unpack("<I", rig.g.read(BREAK_FLAG, 4))[0]
                bc = slots[0]
                binf.write(struct.pack("<3I", s.frame, act, bc) + struct.pack("<17I", *slots))
                binf.write(rig.g.read(act, ACTIVE_SIZE) if act else bytes(ACTIVE_SIZE))
                binf.write(rig.g.read(bc, BEACH_SIZE) if bc else bytes(BEACH_SIZE))
                shoot = (act != prev_active) or (n % a.shot_every == 0)
                if act != prev_active:
                    log.write("frame %d rec %d active %#x (%s) state %#x\n"
                              % (s.frame, n, act, row["active_name"], row["state"]))
                prev_active = act
                if shoot:
                    rgb, gw, gh = disp.grab_rgb(win)
                    if rgb:
                        drive_real.write_png(os.path.join(a.out, "shots", "f%07d.png" % s.frame),
                                             rgb, gw, gh)
            csvf.write(",".join(_fmt(row.get(c)) for c in COLS) + "\n")
            n += 1
            if n == a.curl_after:
                steer.x_max = a.curl_xmax
                log.write("rec %d: x_max -> %g\n" % (n, a.curl_xmax))
            written = rig.unidle(s)
            rig.keys(steer.keys(s))
            rig.step()
            s = rig.stop()
        log.write("records %d\n" % n)
        log.close()
        csvf.close()
        binf.close()
        print("records", n)
    finally:
        try:
            rig.keys([])
        except Exception:
            pass
        if rec:
            rec.close()
        rig.close()


def _fmt(v):
    if v is None:
        return ""
    if isinstance(v, float):
        return "%.5f" % v
    return str(v)


if __name__ == "__main__":
    main()
