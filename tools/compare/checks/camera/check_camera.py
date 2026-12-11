"""Check the in-ride camera (BEACH_CAM, CAMERA.md) against the Sebastian camera recording.

What it predicts, and from what (CAMERA.md section 9 has the table):

  step   One update of BEACH_CAM per record N: FUN_004e1620 (the update, vtable
         slot +0x38) with FUN_004e2770 (the wanted offset, slot +0x324) and the
         spring FUN_004df3e0. Camera state from record N-1 (cams.bin: the unit
         offset +0x328, its length +0x334, the spring +0x2b8..+0x2e4, the eye
         offset +0x338 * +0x344); inputs from record N (rider node, h, P+0x34,
         zone P+0xdb4, the board node z, the wave markers, P+0xe00). Predicts
         the spring's target (recovered exactly from record N's spring state as
         D + y2) and the eye (+0x3c). Nothing from N+1.
  chain  The same model run on its own state from the first respawn to the
         end of the file: snap at each respawn (FUN_004e0f60), no update in
         mode 3 (the wipe-out runs WIPEOUT_CAM_2 instead). Inputs from record N
         only. Scored on the eye's bearing / distance against camera.csv (the
         view matrix), on the records where the view is BEACH_CAM's.
         Beside it, for comparison: the viewer's chase_cam model as it stands
         (2-D ease_dir, no length ease, no curl branch, the spring's difference
         term one call late; the prone branch kept from the game), then each
         difference alone.
  wipe   BEACH_CAM frozen on every mode-3 record after the first; the view
         leaving the frozen eye on the record wipe_phase (P+0x18c8) becomes 4
         or 5 (FUN_004e3bc0's bVar5 branch).

Constants are read from kspsOLD.exe or BEACHDATA.DAT, including the two
vectors the snapshot does not hold: DAT_006e6814 = (1, 0, 0) (static
initializer 0x4a9e10) and DAT_006e91e0 = (0, 0, 1) (initializer 0x4a9e70).
As a control the curl records are also scored with three other values of
DAT_006e6814: the recording cannot tell (1, 0, 0) from -P+0xe00 (both pass),
so the static value comes from the binary, not from this fit.

usage: python check_camera.py      (detail: .superpowers/lane/camera.txt)
"""
import csv
import math
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))        # tools/compare (dataroot, snapshot)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))  # tools (st2)
import dataroot  # noqa: E402
import snapshot  # noqa: E402
import st2  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
LANE = os.path.join(REPO, '.superpowers', 'lane')
REC = os.path.join('live', 'camera', 'sebastian')

# Constants (kspsOLD.exe; CAMERA.md 2..4 give the addresses).
BACK = 5.8              # DAT_006355b0
YAW = -35.0             # DAT_006355c0
DIR_RATE = 4.0          # DAT_0062e328 (also the length ease)
TUBE_RATE = 4.5         # DAT_00633620
TUBE_DIST = 6.0         # DAT_0062e420
TUBE_ZMAX = -0.25       # DAT_0063366c
CLAMP_BASE = 45.0       # DAT_0066a114
CLAMP_HAND = 10.0       # DAT_0066a118
HEIGHT = 1.0            # DAT_006e2434 := DAT_0066a108 on every reset
PRONE_V = 2.7           # DAT_0066a148
PRONE_W = 3.3           # DAT_0066a14c
PRONE_RATE = 0.8        # 0x3f4ccccd
RATE_K = 0.667 * 1.0 * 1.1   # DAT_00635270 * DAT_0066a13c * DAT_0063526c
E1 = 0.3678794503211975  # DAT_006348e0 (double)
POLE = 6.928199768066406  # DAT_006348dc
DT_MIN, DT_MAX = 0.014, 0.1   # DAT_006348e8, DAT_0062e344

# Marker indices FUN_004e2770 reads (FUN_005c2470(k) = 0x952270 + 32k).
M_TUBE_Z, M_MID_A, M_MID_B = 0x28, 0x25, 0x24
RIDING = (0x4a, 0x1c, 0x3d, 0x32)
W6814 = (1.0, 0.0, 0.0)  # DAT_006e6814, static initializer 0x4a9e10 (.bss, no other writer)
W91E0 = (0.0, 0.0, 1.0)  # DAT_006e91e0, static initializer 0x4a9e70


def f32(x):
    return float(np.float32(x))


# --------------------------------------------------------------------------
# data

def beachdata_row(game, stem):
    with st2.Stash(os.path.join(game, 'Data', 'SYSTEM.ST2')) as s:
        for e in s.entries:
            try:
                name = e.name
            except Exception:
                continue
            if name.upper().endswith('BEACHDATA.DAT'):
                text = s.read(e).decode('latin-1')
                break
    for line in text.splitlines():
        cols = [c.strip() for c in line.split(',')]
        if cols and cols[0].upper() == stem:
            return cols
    raise KeyError(stem)


def load_csv(path):
    with open(path) as f:
        rows = list(csv.DictReader(f))
    skip = ('active_ptr', 'active_slot', 'active_name', 'active_vt')
    return {k: np.array([float(r[k]) for r in rows]) for k in rows[0] if k not in skip}


def load_cams(path, n):
    raw = np.fromfile(path, dtype=np.uint8).reshape(n, 2448)
    hdr = raw[:, :80].copy().view(np.uint32)
    bc = raw[:, 80 + 0x540:80 + 0x540 + 0x400].copy().view(np.float32)
    return hdr, bc


def F(bc, off):
    return bc[:, off // 4].astype(np.float64)


def V3(bc, off):
    return np.stack([F(bc, off), F(bc, off + 4), F(bc, off + 8)], 1)


def load_snap(path):
    _, it = snapshot.read(path)
    out = {k: [] for k in ('e00', 'mode', 'zone', 'n2z', 'm', 'phase', 'dt',
                           'bact', 'btype', 'bstage', 'bk')}
    for r in it:
        p, w2, n2 = r.regions['player'], r.regions['wave2'], r.regions['node2']
        # The board update's copy of the break-script state (FUN_005c23e0 at
        # 0x4b253a into P+0x474..0x484; field_map break_active .. break_stage_k).
        out['bact'].append(p[0x474])
        out['btype'].append(struct.unpack_from('<i', p, 0x478)[0])
        out['bstage'].append(struct.unpack_from('<i', p, 0x480)[0])
        out['bk'].append(struct.unpack_from('<f', p, 0x484)[0])
        out['e00'].append(struct.unpack_from('<3f', p, 0xe00))
        out['mode'].append(struct.unpack_from('<I', p, 0x34)[0])
        out['zone'].append(struct.unpack_from('<I', p, 0xdb4)[0])
        out['phase'].append(struct.unpack_from('<I', p, 0x18c8)[0])
        out['n2z'].append(struct.unpack_from('<f', n2, 0x38)[0])
        out['m'].append([struct.unpack_from('<3f', w2, 0x4d74 + 8 + 32 * k) for k in range(58)])
        out['dt'].append(r.dt)
    return {k: np.array(v, dtype=np.float64 if k in ('e00', 'n2z', 'm', 'dt', 'bk') else np.int64)
            for k, v in out.items()}


# --------------------------------------------------------------------------
# model

class Cam:
    """BEACH_CAM's state: +0x328 unit offset, +0x334 length, +0x2b8 spring,
    +0x338*+0x344 the eye offset, +0x34c the snap byte."""

    def __init__(self):
        self.vdir = np.zeros(3)      # the viewer's 2-D eased direction
        self.u = np.zeros(3)
        self.L = 0.0
        self.y1 = np.zeros(3)
        self.y2 = np.zeros(3)
        self.D = np.zeros(3)
        self.Dp = np.zeros(3)
        self.E = np.zeros(3)
        self.snap = True

    @classmethod
    def from_record(cls, bc, n):
        c = cls()
        c.u = V3(bc, 0x328)[n]
        c.L = F(bc, 0x334)[n]
        c.y1 = np.array([F(bc, 0x2b8)[n], F(bc, 0x2c0)[n], F(bc, 0x2c8)[n]])
        c.y2 = np.array([F(bc, 0x2bc)[n], F(bc, 0x2c4)[n], F(bc, 0x2cc)[n]])
        c.D = np.array([F(bc, 0x2d0)[n], F(bc, 0x2d8)[n], F(bc, 0x2e0)[n]])
        c.Dp = np.array([F(bc, 0x2d4)[n], F(bc, 0x2dc)[n], F(bc, 0x2e4)[n]])
        c.E = F(bc, 0x344)[n] * V3(bc, 0x338)[n]
        c.snap = False
        return c


def spring(c, x, h, rate, viewer=False):
    """FUN_004df3e0(x, h, rate, 1e6) on the spring at +0x2b8.
    viewer=True: the port's Smoothed (difference term one call later)."""
    dt = min(max(h, DT_MIN), DT_MAX)
    p = E1 ** (POLE * rate * dt)
    th = 4.0 * rate * dt
    k = 1.0 - 2.0 * p * math.cos(th) + p * p
    d = c.Dp if viewer else c.D
    out = k * d + (1.0 + p * p) * c.y1 - p * p * c.y2
    c.Dp = c.D.copy()
    c.D = x - c.y1
    c.y2 = c.y1.copy()
    c.y1 = out
    return out


def want_offset(c, inp, h, right, scale, w6814, tube_on=True, cmode=0):
    """FUN_004e2770 for camera mode +0x2a0 = 0 or 4 and +0x318 = 0 (the recordings).
    Mode 4 differs from 0 only in the curl test (0x4e28fb: mode 4 and tubeish takes
    the curl without the `past` test); modes 1..3 (0x4e2bc7) are not modelled."""
    if cmode in (1, 2, 3):
        raise NotImplementedError('camera modes 1..3 (0x4e2bc7) are not in any recording')
    hand = -1.0 if right else 1.0
    m = inp['m']
    mid = (m[M_MID_A][0] + m[M_MID_B][0]) * 0.5
    x = inp['rider'][0]
    past = x > mid if right else x < mid
    behind = inp['n2z'] > m[M_TUBE_Z][2]          # FUN_004da5c0
    tube = tube_on and inp['zone'] == 9 and behind and (past or cmode == 4)
    if tube:
        v = inp['e00'].copy()
        w = np.array(w6814, dtype=np.float64)
        if right:
            w = -w
        if np.dot(c.E, w) >= -0.5:
            v[2] = -abs(v[2])
        if not c.snap:
            k = h * TUBE_RATE
            v = k * v + (1.0 - k) * c.u
        off = TUBE_DIST * v
        if off[2] > TUBE_ZMAX:
            off[2] = TUBE_ZMAX
        return off, 'tube'
    yaw = hand * YAW
    hi = (CLAMP_HAND * (1.0 if right else 0.0) + CLAMP_BASE)
    lo = -(CLAMP_BASE + CLAMP_HAND * (0.0 if right else 1.0))
    yaw = min(max(yaw, lo), hi)
    a = math.radians(yaw)
    w = np.array([-math.sin(a), 0.0, -math.cos(a)])
    if not c.snap:
        k = h * DIR_RATE
        v = k * w + (1.0 - k) * c.u
    else:
        v = w
    return np.array([BACK * v[0] * scale, HEIGHT * scale, BACK * v[2] * scale]), 'default'


def viewer_offset(c, h, right, scale):
    """crates/ksps-viewer/src/chase_cam.rs: beach_cam_dir, ease_dir (2-D,
    renormalised), beach_cam_offset; no length ease, no curl branch."""
    a = math.radians(YAW * (-1.0 if right else 1.0))
    want = np.array([-math.sin(a), 0.0, -math.cos(a)])
    if c.vdir @ c.vdir < 0.1 or c.snap:
        c.vdir = want
    else:
        k = min(DIR_RATE * h, 1.0)
        v = c.vdir * (1.0 - k) + want * k
        n = np.linalg.norm(v)
        c.vdir = v / n if n > 0 else want
    return np.array([c.vdir[0] * BACK * scale, HEIGHT * scale, c.vdir[2] * BACK * scale])


def update(c, inp, h, right, scale, rate, w6814, viewer=False, tube=True, ease2d=False, cmode=0,
           curl_mode=None):
    """FUN_004e1620 for the branches the recordings reach (P+0x34 modes 2 and 4).
    cmode = BEACH_CAM +0x2a0 (FUN_004e1440, run at the top of the update): in the
    riding branch a non-zero mode sets the rate to 1.0 (0x4e2641) instead of the
    beach's col17 rate. curl_mode (default cmode) feeds only the curl test, for the
    controls that separate the two effects. Returns (target, eye, branch)."""
    rider = inp['rider']
    if ease2d and inp['mode'] != 4:
        off = viewer_offset(c, h, right, scale)
        c.L = float(np.linalg.norm(off))
        c.u = off / c.L
        r, branch = rate, 'default'
    elif inp['mode'] == 4:
        off = PRONE_V * inp['e00'] - PRONE_W * np.array(W91E0)
        off[1] = HEIGHT
        L = float(np.linalg.norm(off))
        c.u = off / L
        c.L = L
        r, branch = PRONE_RATE, 'prone'
    else:
        off, branch = want_offset(c, inp, h, right, scale, w6814, tube_on=tube,
                                  cmode=cmode if curl_mode is None else curl_mode)
        L = float(np.linalg.norm(off))
        c.u = off / L if L > 1e-5 else off
        c.L = L if c.snap else L * h * DIR_RATE + (1.0 - h * DIR_RATE) * c.L
        r = rate if cmode == 0 else 1.0
    target = rider + c.L * c.u
    if c.snap:
        c.y1 = target.copy()
        c.y2 = target.copy()
        c.D = np.zeros(3)
        c.Dp = np.zeros(3)
        eye = target.copy()
    else:
        eye = spring(c, target, h, r, viewer)
    c.E = eye - rider
    c.snap = False
    return target, eye, branch


def reset(c, inp, right, scale, rate, w6814, cmode=0):
    """FUN_004e0f60: height := 1, mode := 0, snap := 1, update(0). The update sets the
    mode again at its top (FUN_004e1440), so the mode := 0 does not survive it."""
    c.snap = True
    update(c, inp, 0.0, right, scale, rate, w6814, cmode=cmode)


def cam_mode(active, btype, stage, k):
    """FUN_004e1440 (BEACH_CAM +0x2a0) from the break-script state FUN_005c23e0 copies:
    +0x2a4 active (rw_stage != 0), +0x2a8 type (*(*0x938748)), +0x2b0 stage, +0x2b4
    progress k. DAT_006ecf44 (mode 0 when non-zero) has no writer (its only reference
    is the read at 0x4e1442), so it is 0. Constants f32: 0x62e2b0 0, 0x62e2a8 1,
    0x62fc18 0.3, 0x62e3b4 0.5, 0x62e47c 0.2."""
    if not active:
        return 0
    k = f32(k)
    if btype in (4, 5):
        if stage == 1:
            return 1 if k > 0.5 else 0
        if stage == 2:
            return 1
        if stage == 3:
            return 1 if k <= 0.5 else 2           # 0x4e1563: C0|C3 -> 1 (k = 0.5 -> 1)
        if stage == 4:
            return 2
        if stage == 5:
            return 2 if k < f32(0.2) else 0
        return 0
    if btype in (2, 3):
        if stage == 1:
            return 3 if k > f32(0.3) else 0
        if stage in (2, 3):
            return 3
        if stage == 5:
            return 3 if k < 0.5 else 0
        return 0
    if btype in (0, 1):
        if stage == 1:
            return 4 if k > 0.0 else 0
        if stage in (2, 3):
            return 4
        if stage == 5:
            return 4 if k < 1.0 else 0
        return 0
    return 0


# --------------------------------------------------------------------------

def bearing(d):
    return math.degrees(math.atan2(d[2], d[0]))


def wrap(a):
    return (a + 180.0) % 360.0 - 180.0


def pct(v, q):
    return float(np.percentile(np.asarray(v), q)) if len(v) else float('nan')


def main():
    cap = dataroot.captures()
    rec = os.path.join(cap, REC)
    csv_path = os.path.join(rec, 'camera.csv')
    if not os.path.exists(csv_path):
        dataroot.skip('no ' + csv_path)
        return 0
    game = dataroot.game()
    cols = beachdata_row(game, 'SEBASTIAN')
    right = cols[7] == '1'
    scale = f32(float(cols[16]) * 0.97)
    rate = float(cols[17]) * RATE_K
    d = load_csv(csv_path)
    n = len(d['rec'])
    hdr, bc = load_cams(os.path.join(rec, 'cams.bin'), n)
    s = load_snap(os.path.join(rec, 'plan8_camera_seb.snap'))
    os.makedirs(LANE, exist_ok=True)
    log = open(os.path.join(LANE, 'camera.txt'), 'w')
    out = []

    def say(line):
        out.append(line)
        log.write(line + '\n')

    rider = np.stack([d['rx'], d['ry'], d['rz']], 1)
    view_eye = np.stack([d['ex'], d['ey'], d['ez']], 1)
    bc_eye = V3(bc, 0x3c)
    y1 = np.stack([F(bc, 0x2b8), F(bc, 0x2c0), F(bc, 0x2c8)], 1)
    target_rec = (np.stack([F(bc, 0x2d0), F(bc, 0x2d8), F(bc, 0x2e0)], 1)
                  + np.stack([F(bc, 0x2bc), F(bc, 0x2c4), F(bc, 0x2cc)], 1))
    updated = np.r_[False, np.any(y1[1:] != y1[:-1], axis=1)]
    say(f"Sebastian: right={right} scale={scale:.4f} rate={rate:.4f}; {n} records, "
        f"BEACH_CAM updated on {int(updated.sum())}")

    def inp(i):
        return {'rider': rider[i], 'm': s['m'][i], 'n2z': s['n2z'][i], 'zone': s['zone'][i],
                'e00': s['e00'][i], 'mode': s['mode'][i]}

    # ---- step: camera state from N-1 (recorded), inputs from N ----------------
    best = None
    cands = {'(1,0,0) static 0x4a9e10': W6814,
             'control (0,0,+1)': (0.0, 0.0, 1.0), 'control (0,0,-1)': (0.0, 0.0, -1.0),
             'control -P+0xe00': tuple(-s['e00'][0])}
    passing = []
    for cname, sign in cands.items():
        res = {}
        for i in range(1, n):
            if not updated[i] or s['mode'][i] == 3:
                continue
            c = Cam.from_record(bc, i - 1)
            respawn = s['mode'][i - 1] == 3
            if respawn:
                reset(c, inp(i), right, scale, rate, sign)
            tgt, eye, br = update(c, inp(i), float(s['dt'][i]), right, scale, rate, sign)
            if respawn:
                br += '+respawn'
            et = float(np.linalg.norm(tgt - target_rec[i]))
            ee = float(np.linalg.norm(eye - bc_eye[i]))
            res.setdefault(br, []).append((et, ee, i))
        worst = max(r[0] for r in res.get('tube', [(0.0,)]))
        nbad = sum(r[0] > 1e-3 for r in res.get('tube', []))
        say(f"step: DAT_006e6814 = {cname}: {nbad} of {len(res.get('tube', []))} tube records off")
        if nbad == 0:
            passing.append(cname)
        if best is None:
            best = (worst, sign, res, cname)       # the static value, first
    worst, sign, res, cname = best
    say(f"step (state N-1 from cams.bin, inputs N), DAT_006e6814 = {cname}; values that "
        f"reproduce every curl record: {passing}")
    step_ok = True
    for br, v in sorted(res.items()):
        et = [r[0] for r in v]
        ee = [r[1] for r in v]
        imax = max(v, key=lambda r: r[1])[2]
        say(f"  {br:15s} n={len(v):5d}  target err max {max(et):.2e} p99 {pct(et, 99):.2e}  "
            f"eye err max {max(ee):.2e}  (worst eye rec {imax})")
        # A respawn record runs the reset (update(0), snap) and then the normal
        # update in the same frame; the reset saw the rider before its last
        # placement of that frame, which no record holds. Its eye is that
        # unrecorded target: allowed 0.1 (measured 0.05 at most), reported.
        step_ok &= max(et) < 1e-3 and max(ee) < (0.1 if 'respawn' in br else 1e-3)

    # ---- wipe-out ---------------------------------------------------------
    m3 = s['mode'] == 3
    seg_start = np.where(m3 & ~np.r_[False, m3[:-1]])[0]
    frozen_ok = True
    departs = []
    for a in seg_start:
        b = a
        while b + 1 < n and m3[b + 1]:
            b += 1
        upd_in = [i for i in range(a + 1, b + 1) if updated[i]]
        frozen_ok &= not upd_in
        mis = [i for i in range(a, b + 1) if np.linalg.norm(view_eye[i] - bc_eye[i]) > 1e-3]
        held = view_eye[a]
        mxz = [i for i in range(a, b + 1)
               if math.hypot(view_eye[i][0] - held[0], view_eye[i][2] - held[2]) > 1e-3]
        ph = [i for i in range(a, b + 1) if s['phase'][i] in (4, 5)]
        if a > 0:
            departs.append((a, b, mis[0] if mis else None, mxz[0] if mxz else None,
                            ph[0] if ph else None))
    say(f"wipe: BEACH_CAM not updated on mode-3 records after the first: {frozen_ok}")
    dep_ok = True
    for a, b, m0, mx, p0 in departs:
        say(f"  wipe-out {a}..{b}: view != BEACH_CAM eye from {m0}; view x/z leaves the "
            f"crash eye at {mx}; wipe_phase 4/5 from {p0}")
        dep_ok &= mx is not None and p0 is not None and 0 <= mx - p0 <= 1

    # ---- chain: own state from the first respawn, inputs from N -----------------
    def chain(viewer, tube=True, ease2d=False):
        c = Cam()
        rows = []
        started = False
        for i in range(n):
            if s['mode'][i] == 3:
                continue          # WIPEOUT_CAM_2 runs instead; BEACH_CAM holds
            if not started or s['mode'][i - 1] == 3:
                reset(c, inp(i), right, scale, rate, sign)
                started = True
            tgt, eye, br = update(c, inp(i), float(s['dt'][i]), right, scale, rate, sign, viewer, tube, ease2d)
            rows.append((i, br, eye))
        return rows

    def score(rows, label):
        cls = {}
        allb = []
        for i, br, eye in rows:
            o, e = eye - rider[i], view_eye[i] - rider[i]
            eb = abs(wrap(bearing(o) - bearing(e)))
            ed = abs(math.hypot(o[0], o[2]) - math.hypot(e[0], e[2]))
            allb.append(eb)
            st = int(d['state'][i])
            vx = d['vx'][i]
            keys = [br]
            if st in RIDING and d['air'][i] == 0:
                keys.append('riding')
                if vx > 18:
                    keys.append('riding vx>18')
                if d['ry'][i] > 1.5:
                    keys.append('riding ry>1.5')
            for k in keys:
                cls.setdefault(k, []).append((eb, ed, bearing(o), bearing(e), abs(o[1] - e[1])))
        say(f"chain ({label}): per-record |bearing error| 50/90/99/max "
            f"{pct(allb, 50):.3f} {pct(allb, 90):.3f} {pct(allb, 99):.3f} {max(allb):.3f} deg")
        for k in sorted(cls):
            v = cls[k]
            say(f"  {k:13s} n={len(v):5d} bearing err p50 {pct([x[0] for x in v], 50):.3f} "
                f"p99 {pct([x[0] for x in v], 99):.3f} max {max(x[0] for x in v):.3f}  "
                f"dist_h/dy err max {max(x[1] for x in v):.3f}/{max(x[4] for x in v):.3f}  bearing ours/real p10 "
                f"{pct([x[2] for x in v], 10):.1f}/{pct([x[3] for x in v], 10):.1f}")
        return max(allb), cls

    rows = chain(False)
    worst_b, cls = score(rows, 'this account')
    vworst, vcls = score(chain(True, False, True), "viewer's chase_cam model: 2-D ease_dir, "
                         "no length ease, no curl branch, late difference term")
    score(chain(True, False), "game's ease, no curl branch, late difference term")
    score(chain(False, False), "no tube branch only")
    score(chain(True, True), "late difference term only")
    tail = cls.get('riding vx>18', [])

    print(f"camera: step {'OK' if step_ok else 'FAIL'} (max target err "
          f"{max(max(r[0] for r in v) for v in res.values()):.1e}), wipe frozen "
          f"{'OK' if frozen_ok else 'FAIL'}, phase-4/5 departure {'OK' if dep_ok else 'FAIL'}")
    print(f"camera: chain bearing err max {worst_b:.3f} deg (vx>18 riding max "
          f"{max(x[0] for x in tail) if tail else float('nan'):.3f}); viewer's model max "
          f"{vworst:.2f} deg (vx>18 max "
          f"{max(x[0] for x in vcls.get('riding vx>18', [(float('nan'),)])):.2f})")
    for line in out[:30]:
        print(line)
    log.close()
    print(f"detail: {os.path.join(LANE, 'camera.txt')}")
    return 0 if step_ok and frozen_ok else 1


if __name__ == '__main__':
    sys.exit(main())
