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

cams.bin record: u32 frame, u32 active ptr, u32 beach_cam ptr, 17 x u32 slot
pointers (P+0x1a0c..0x1a4c), then ACTIVE_SIZE bytes of *active, BEACH_SIZE bytes
of *beach_cam.

Added for the live batch (2026-12-10), columns appended after the plan-8 ones:
e00x..e00z (P+0xe00, the wave axis V), wipe_phase (P+0x18c8), mgr_ptr = the camera the
manager draws, *(*0x71bff4 + 0xb4) (player 0), mgr_name (its P slot name, or "other").
--wipe-extra: pelvis_x..z (the BIP01 PELVIS node's world translation, found by name in
the rider model *(WIPEOUT_CAM_2 + 0x1f8) as FUN_004e3bc0 does: node+0x4c, or node+0x50
when P+0x1dc is set and node+0x5c is 0..2; matrix translation +0x30) and w2e0..w300
(WIPEOUT_CAM_2 = P+0x1a34, f32 +0x2e0..+0x300) on every record, and wipe.bin on every
mode-3 record: u32 frame, u32 mgr ptr, u32 WIPEOUT_CAM_2 ptr, 3 f32 pelvis, then
WIPE_SIZE bytes of *WIPEOUT_CAM_2 (its 4x4 at +0x0c, translation +0x3c, as BEACH_CAM).
--long: bc2a0..bc2b0 (BEACH_CAM +0x2a0..+0x2b0, i32), bc2b4 (f32), g938748 (u32 at
0x938748), g938748v (u32 at that pointer), w90e3d4 (u32 at 0x90e3d4); the run ends
--after-index records after 0x90e3d4 first reads non-zero, or after --max-tries
wipe-outs (a try ends when mode 3 is entered).
--x-min/--x-max/--z-target set FeedbackSteer; --curl-xmin X (lefts) lowers x_min at
--curl-after instead of raising x_max; --end-after-respawn N stops N records after the
first respawn after a wipe-out that began at or after --curl-after (a run that starts
in a wipe-out does not count it); --snap-split N starts a new .snap part every N
records (<base>_pK.snap) to keep files under 300 MB.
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
CAM_NAMES = dict(NAMES)
CAM_NAMES.update({0x1A34: "WIPEOUT_CAM_2", 0x1A30: "WIPEOUT_CAM", 0x1A44: "DUCKDIVE_CAM",
                           0x1A1C: "LOOK_BACK_CAM", 0x1A2C: "FLYBY_CAM"})
ACTIVE_SIZE = 0x540
BEACH_SIZE = 0x400
P_ACTIVE = 0x1A08
P_CAMLATCH = 0x204
BREAK_FLAG = 0x952A20
VIEW = 0x954030
P_WIPECAM2 = 0x1A34
P_WIPE_PHASE = 0x18C8
P_AXIS = 0xE00
G_SESSION = 0x71BFF4
WIPE_SIZE = 0x540
SEG_INDEX = 0x90E3D4
BREAK_SCRIPT = 0x938748

COLS = ("rec frame clock dt flags state mode zone air rx ry rz vx vy vz speed yaw "
        "travel break active_ptr active_slot active_name active_vt latch "
        "ex ey ez lx ly lz rtx rty rtz upx upy upz "
        "dx dy dz dist_h dist bearing_eye look_bearing look_pitch "
        "rider_in_view_x rider_in_view_y rider_in_view_z "
        "e00x e00y e00z wipe_phase mgr_ptr mgr_name").split()
WIPE_COLS = ("pelvis_x pelvis_y pelvis_z w2e0 w2e4 w2e8 w2ec w2f0 w2f4 w2f8 w2fc "
             "w300").split()
LONG_COLS = "bc2a0 bc2a4 bc2a8 bc2ac bc2b0 bc2b4 g938748 g938748v w90e3d4".split()


class Pelvis:
    """The BIP01 PELVIS node of the rider model, looked up by name as FUN_0056f750 does
    (model+0x1f0..+0x1f4 node pointers, model+0x200 name records of 8 bytes, the name
    object at +4 with its text at *obj); cached per model pointer."""

    def __init__(self, g):
        self.g, self.model, self.node = g, None, None

    def u(self, a):
        return struct.unpack("<I", self.g.read(a, 4))[0]

    def find(self, model):
        a, b, names = self.u(model + 0x1F0), self.u(model + 0x1F4), self.u(model + 0x200)
        for i in range((b - a) // 4 if 0 < b - a < 4096 else 0):
            obj = self.u(names + 8 * i + 4)
            if self.g.read(self.u(obj), 13) == b"BIP01 PELVIS\0":
                return self.u(a + 4 * i)
        return None

    def pos(self, pl_ptr, wcam):
        if not wcam:
            return None
        model = self.u(wcam + 0x1F8)
        if model != self.model:
            self.model, self.node = model, self.find(model) if model else None
        if not self.node:
            return None
        m = self.u(self.node + 0x4C)
        k = struct.unpack("<i", self.g.read(self.node + 0x5C, 4))[0]
        if self.g.read(pl_ptr + 0x1DC, 1)[0] and 0 <= k <= 2:
            m = self.u(self.node + 0x50)
        return struct.unpack("<3f", self.g.read(m + 0x30, 12))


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
    ap.add_argument("--x-min", type=float, default=None)
    ap.add_argument("--x-max", type=float, default=None)
    ap.add_argument("--z-target", type=float, default=None)
    ap.add_argument("--curl-xmin", type=float, default=None,
                    help="lefts: at --curl-after lower x_min to this instead of raising x_max")
    ap.add_argument("--end-after-respawn", type=int, default=None)
    ap.add_argument("--wipe-extra", action="store_true")
    ap.add_argument("--long", action="store_true")
    ap.add_argument("--after-index", type=int, default=1200)
    ap.add_argument("--max-tries", type=int, default=3)
    ap.add_argument("--snap-split", type=int, default=0)
    a = ap.parse_args()
    if a.snap_split and a.snap.endswith(".snap"):
        snaps = [a.snap[:-5] + "_p%d.snap" % k for k in range(1, 1 + a.frames // a.snap_split + 1)]
    else:
        snaps = [a.snap]
    for f in [os.path.join(a.out, "camera.csv"), os.path.join(a.out, "cams.bin"),
              os.path.join(a.out, "wipe.bin")] + snaps:
        if os.path.exists(f):
            raise SystemExit("refusing to overwrite %s" % f)
    cols = COLS + (WIPE_COLS if a.wipe_extra else []) + (LONG_COLS if a.long else [])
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
        note = "camera recording (live/camera.py, %s)." % " ".join(sys.argv[1:])
        part = 0
        rec = coverage_real.Recorder(snaps[0], beach, coverage_real.H_NOTE + note)
        kw = {k: v for k, v in (("x_min", a.x_min), ("x_max", a.x_max),
                                ("z_target", a.z_target)) if v is not None}
        steer = coverage_real.FeedbackSteer(**kw)
        csvf = open(os.path.join(a.out, "camera.csv"), "w")
        csvf.write(",".join(cols) + "\n")
        binf = open(os.path.join(a.out, "cams.bin"), "wb")
        wipef = open(os.path.join(a.out, "wipe.bin"), "wb") if a.wipe_extra else None
        pelvis = Pelvis(rig.g)
        written, prev_active, n = True, None, 0
        prev_mode, wiped, respawned_at, index_at, tries = None, False, None, None, 0
        log = open(os.path.join(a.out, "run.log"), "w")
        log.write("beach %s\nargs %s\n" % (beach, " ".join(sys.argv[1:])))
        rd = lambda addr: struct.unpack("<I", rig.g.read(addr, 4))[0]
        while n < a.frames:
            if s.flags & snapshot.PAUSED:
                log.write("PAUSED at frame %d: stop\n" % s.frame)
                break
            if a.snap_split and n and n % a.snap_split == 0:
                rec.close()
                part += 1
                rec = coverage_real.Recorder(snaps[part], beach, coverage_real.H_NOTE + note +
                                             " Part %d, from record %d." % (part + 1, n))
                log.write("rec %d: snapshot part %s\n" % (n, snaps[part]))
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
                ax = struct.unpack_from("<3f", pl, P_AXIS)
                mgr = rd(rd(G_SESSION) + 0xB4)
                mslot = next((o for o in SLOTS if u(o) == mgr), None)
                mode = row["mode"]
                row.update(e00x=ax[0], e00y=ax[1], e00z=ax[2], wipe_phase=u(P_WIPE_PHASE),
                           mgr_ptr="%#x" % mgr,
                           mgr_name=(CAM_NAMES.get(mslot, "%#x" % mslot) if mslot else "other"))
                if a.wipe_extra:
                    wc = u(P_WIPECAM2)
                    pv3 = pelvis.pos(s.pl, wc)
                    if pv3:
                        row.update(pelvis_x=pv3[0], pelvis_y=pv3[1], pelvis_z=pv3[2])
                    if wc:
                        wv = struct.unpack("<9f", rig.g.read(wc + 0x2E0, 36))
                        row.update({"w%x" % (0x2E0 + 4 * i): wv[i] for i in range(9)})
                    if mode == 3:
                        wipef.write(struct.pack("<3I3f", s.frame, mgr, wc, *(pv3 or (0, 0, 0))))
                        wipef.write(rig.g.read(wc, WIPE_SIZE) if wc else bytes(WIPE_SIZE))
                if a.long:
                    bcv = slots[0]
                    if bcv:
                        iv = struct.unpack("<5i", rig.g.read(bcv + 0x2A0, 20))
                        row.update({"bc%x" % (0x2A0 + 4 * i): iv[i] for i in range(5)})
                        row["bc2b4"] = struct.unpack("<f", rig.g.read(bcv + 0x2B4, 4))[0]
                    gp = rd(BREAK_SCRIPT)
                    row.update(g938748="%#x" % gp, g938748v=rd(gp) if gp > 0x10000 else "",
                               w90e3d4=rd(SEG_INDEX))
                    if row["w90e3d4"] and index_at is None:
                        index_at = n
                        log.write("frame %d rec %d: 0x90e3d4 = %d\n" % (s.frame, n, row["w90e3d4"]))
                if mode == 3 and prev_mode is not None and prev_mode != 3:
                    wiped = wiped or (a.end_after_respawn is None or n >= a.curl_after)
                    tries += 1
                    log.write("frame %d rec %d: wipe-out %d (state %#x, x %.2f)\n"
                              % (s.frame, n, tries, row["state"], rx))
                if wiped and mode != 3 and prev_mode == 3 and respawned_at is None:
                    respawned_at = n
                    log.write("frame %d rec %d: respawn (mode %d)\n" % (s.frame, n, mode))
                prev_mode = mode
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
            csvf.write(",".join(_fmt(row.get(c)) for c in cols) + "\n")
            n += 1
            if n == a.curl_after:
                if a.curl_xmin is not None:
                    steer.x_min = a.curl_xmin
                    log.write("rec %d: x_min -> %g\n" % (n, a.curl_xmin))
                else:
                    steer.x_max = a.curl_xmax
                    log.write("rec %d: x_max -> %g\n" % (n, a.curl_xmax))
            if (a.end_after_respawn is not None and respawned_at is not None
                    and n >= respawned_at + a.end_after_respawn):
                log.write("rec %d: end (%d after the respawn)\n" % (n, a.end_after_respawn))
                break
            if a.long and index_at is not None and n >= index_at + a.after_index:
                log.write("rec %d: end (%d after 0x90e3d4 went non-zero)\n" % (n, a.after_index))
                break
            if a.long and index_at is None and tries >= a.max_tries:
                log.write("rec %d: end (%d wipe-outs, 0x90e3d4 still 0)\n" % (n, tries))
                break
            written = rig.unidle(s)
            rig.keys(steer.keys(s))
            rig.step()
            s = rig.stop()
        log.write("records %d\n" % n)
        log.close()
        csvf.close()
        binf.close()
        if wipef:
            wipef.close()
        print("records", n, "parts", part + 1, "wipe-outs", tries, "index at", index_at)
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
