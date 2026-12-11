"""Check BEACH_CAM's break-script modes and the left-hand camera (CAMERA.md 4.3, 8, 6).

Recordings (main checkout, captures/live; README in each):
  long   camera-long/sebastian/camera_long_seb_p1.snap: a right, one ride long
         enough for rw_stage (0x90e3d4) to go 0 -> 1 .. 5; BEACH_CAM +0x2a0 = 4.
  left   camera-left/teahupoo/run2/camera_left_tea_2.snap: a left (BEACHDATA col7
         = 0), a curl approach in zone 9 and one wipe-out (rec 1729).

What it predicts, and from what (CAMERA.md 9 has the table):

  mode   FUN_004e1440 (cam_mode in check_camera.py) from record N's player
         P+0x474..0x484 (the board update's copy of the break-script state,
         FUN_005c23e0 at 0x4b253a; the camera makes the same copy later in the
         same frame). Checked: cams.bin BEACH_CAM +0x2a0 of record N, and the
         camera's own copy +0x2a8/+0x2b0/+0x2b4 against the player's.
  step   One update (FUN_004e1620 / FUN_004e2770 / FUN_004df3e0) per record N with
         the modelled mode: camera state from record N-1 (cams.bin), inputs from
         record N. Checked: the spring target (D + y2 of record N) and the eye.
  chain  The model on its own state from the first respawn (snap there and at each
         later respawn, held in mode 3), mode from record N's player fields.
         Inputs from record N only; scored on bearing / horizontal distance / dy
         of the view eye (camera.csv). Beside it the same chain with the mode
         forced to 0 (what the account modelled before), to size the effect.
  wipe   (left) BEACH_CAM frozen through mode 3; the view leaving the crash eye one
         record after wipe_phase 4/5; WIPEOUT_CAM_2's direction +0x2f4 against the
         recorded pelvis and the previous view eye (WIPEBODY.md 5); and, through
         checks/wipebody/probe (WIPEBODY's own checker, run on this file), the
         posed bone against the recorded pelvis (camera.csv pelvis_x..z) plus the
         probe's look / target / chained-eye lines.

Nothing reads record N+1 except the spring-target recovery in the probe (the checked
value, as WIPEBODY.md 6 says).

usage: python check_cammodes.py [--no-probe]   (detail: .superpowers/lane/cammodes.txt)
"""
import math
import os
import subprocess
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import check_camera as cc  # noqa: E402
from check_camera import dataroot  # noqa: E402

LANE = cc.LANE
RIDES = {
    'long': (os.path.join('live', 'camera-long', 'sebastian'), 'camera_long_seb_p1.snap', 'SEBASTIAN'),
    'left': (os.path.join('live', 'camera-left', 'teahupoo', 'run2'), 'camera_left_tea_2.snap', 'TEAHUPOO'),
}


def pct(v, q):
    return cc.pct(v, q)


def stats(v):
    if not len(v):
        return 'n=0'
    return f"n={len(v):5d} p50 {pct(v, 50):.2e} p99 {pct(v, 99):.2e} max {max(v):.2e}"


def load(key):
    sub, snap, stem = RIDES[key]
    rec = os.path.join(dataroot.captures(), sub)
    csv_path = os.path.join(rec, 'camera.csv')
    if not os.path.exists(csv_path):
        return None
    import csv as _csv
    with open(csv_path) as f:
        rows = list(_csv.DictReader(f))
    names = [r['mgr_name'] for r in rows] if 'mgr_name' in rows[0] else None
    def num(v):
        return float(int(v, 16)) if v.startswith('0x') else float(v)
    skip = ('active_ptr', 'active_slot', 'active_name', 'active_vt', 'mgr_ptr', 'mgr_name')
    d = {k: np.array([num(r[k]) for r in rows]) for k in rows[0] if k not in skip}
    n = len(d['rec'])
    hdr, bc = cc.load_cams(os.path.join(rec, 'cams.bin'), n)
    s = cc.load_snap(os.path.join(rec, snap))
    cols = cc.beachdata_row(dataroot.game(), stem)
    return dict(key=key, d=d, n=n, bc=bc, bci=bc.view(np.int32), s=s, mgr=names,
                right=cols[7] == '1', scale=cc.f32(float(cols[16]) * 0.97),
                rate=float(cols[17]) * cc.RATE_K, stem=stem, rec=rec, snap=os.path.join(rec, snap))


def analyse(R, say):
    d, n, bc, bci, s = R['d'], R['n'], R['bc'], R['bci'], R['s']
    right, scale, rate = R['right'], R['scale'], R['rate']
    rider = np.stack([d['rx'], d['ry'], d['rz']], 1)
    view_eye = np.stack([d['ex'], d['ey'], d['ez']], 1)
    bc_eye = cc.V3(bc, 0x3c)
    y1 = np.stack([cc.F(bc, 0x2b8), cc.F(bc, 0x2c0), cc.F(bc, 0x2c8)], 1)
    target_rec = (np.stack([cc.F(bc, 0x2d0), cc.F(bc, 0x2d8), cc.F(bc, 0x2e0)], 1)
                  + np.stack([cc.F(bc, 0x2bc), cc.F(bc, 0x2c4), cc.F(bc, 0x2cc)], 1))
    updated = np.r_[False, np.any(y1[1:] != y1[:-1], axis=1)]
    ok = True
    say(f"[{R['key']}] {R['stem']}: right={right} scale={scale:.4f} rate={rate:.4f}; {n} records, "
        f"BEACH_CAM updated on {int(updated.sum())}; P+0xe00 = ({s['e00'][0][0]:.5f}, {s['e00'][0][1]:.5f}, {s['e00'][0][2]:.5f})")

    # ---- mode ----------------------------------------------------------------
    cm = np.array([cc.cam_mode(s['bact'][i], s['btype'][i], s['bstage'][i], s['bk'][i])
                   for i in range(n)])
    rec_mode = bci[:, 0x2a0 // 4]
    upd = np.where(updated & (s['mode'] != 3))[0]
    mis = [i for i in upd if cm[i] != rec_mode[i]]
    copy_bad = [i for i in upd if (bci[i, 0x2a8 // 4] != s['btype'][i] or bci[i, 0x2b0 // 4] != s['bstage'][i]
                                   or bc[i, 0x2b4 // 4] != np.float32(s['bk'][i])
                                   or (bci[i, 0x2a4 // 4] & 0xff) != s['bact'][i])]
    vals, cnt = np.unique(rec_mode[upd], return_counts=True)
    say(f"  mode: recorded +0x2a0 on updated records {dict(zip(vals.tolist(), cnt.tolist()))}; "
        f"FUN_004e1440 from record N's P+0x474..0x484 differs on {len(mis)}; camera copy != "
        f"player copy on {len(copy_bad)}")
    trans = [i for i in upd[1:] if rec_mode[i] != rec_mode[i - 1] or s['bstage'][i] != s['bstage'][i - 1]]
    for i in trans[:8]:
        say(f"    rec {i}: stage {s['bstage'][i]} type {s['btype'][i]} k {s['bk'][i]:.5f} -> "
            f"mode {cm[i]} (recorded {rec_mode[i]})", False)
    ok &= not mis and not copy_bad

    def inp(i):
        return {'rider': rider[i], 'm': s['m'][i], 'n2z': s['n2z'][i], 'zone': s['zone'][i],
                'e00': s['e00'][i], 'mode': s['mode'][i]}

    # ---- step ----------------------------------------------------------------
    res = {}
    for i in range(1, n):
        if not updated[i] or s['mode'][i] == 3:
            continue
        c = cc.Cam.from_record(bc, i - 1)
        respawn = s['mode'][i - 1] == 3
        if respawn:
            cc.reset(c, inp(i), right, scale, rate, cc.W6814, cmode=int(cm[i]))
        tgt, eye, br = cc.update(c, inp(i), float(s['dt'][i]), right, scale, rate, cc.W6814,
                                 cmode=int(cm[i]))
        key = f"{br}{'+respawn' if respawn else ''} m{cm[i]}"
        res.setdefault(key, []).append((float(np.linalg.norm(tgt - target_rec[i])),
                                        float(np.linalg.norm(eye - bc_eye[i])), i))
    say("  step (state N-1 from cams.bin, inputs N, mode from N's player fields):", False)
    for k, v in sorted(res.items()):
        et, ee = [r[0] for r in v], [r[1] for r in v]
        say(f"    {k:18s} target {stats(et)}  eye max {max(ee):.2e}", False)
        ok &= max(et) < 1e-3 and max(ee) < (0.1 if 'respawn' in k else 1e-3)
    step_max = max(max(r[0] for r in v) for v in res.values())

    # ---- chain ---------------------------------------------------------------
    m3 = s['mode'] == 3
    first = next(i for i in range(1, n) if m3[i - 1] and not m3[i])

    def chain(rate_mode=True, curl_mode=True):
        """rate_mode / curl_mode False: the mode forced to 0 in that use only (controls)."""
        c = cc.Cam()
        rows = []
        for i in range(first, n):
            if m3[i]:
                continue
            mo = int(cm[i]) if rate_mode else 0
            mc = int(cm[i]) if curl_mode else 0
            if i == first or m3[i - 1]:
                cc.reset(c, inp(i), right, scale, rate, cc.W6814, cmode=mo)
            tgt, eye, br = cc.update(c, inp(i), float(s['dt'][i]), right, scale, rate, cc.W6814,
                                     cmode=mo, curl_mode=mc)
            rows.append((i, f"{br} m{cm[i]}", eye))
        return rows

    def score(rows, label, show=True):
        cls = {}
        for i, br, eye in rows:
            o, e = eye - rider[i], view_eye[i] - rider[i]
            if R['mgr'] is not None and R['mgr'][i] != 'BEACH_CAM':
                continue
            eb = abs(cc.wrap(cc.bearing(o) - cc.bearing(e)))
            ed = abs(math.hypot(o[0], o[2]) - math.hypot(e[0], e[2]))
            dy = abs(o[1] - e[1])
            keys = ['all', br]
            if int(d['state'][i]) in cc.RIDING and d['air'][i] == 0 and s['mode'][i] == 2:
                keys.append('riding')
            for k in keys:
                cls.setdefault(k, []).append((eb, ed, dy, cc.bearing(e)))
        if show:
            say(f"  chain ({label}), from rec {first}: |bearing err| deg, dist_h / dy err")
            for k in sorted(cls):
                v = cls[k]
                b = [x[0] for x in v]
                say(f"    {k:14s} n={len(v):5d} bearing p50 {pct(b, 50):.3f} p99 {pct(b, 99):.3f} "
                    f"max {max(b):.3f}  dist_h {max(x[1] for x in v):.3f} dy {max(x[2] for x in v):.3f}"
                    f"  real bearing p10/50/90 {pct([x[3] for x in v], 10):.1f}/"
                    f"{pct([x[3] for x in v], 50):.1f}/{pct([x[3] for x in v], 90):.1f}")
        return cls

    cls = score(chain(), 'modelled mode')
    if any(cm[first:] != 0):
        for label, rm, cu in (('mode forced 0', False, False), ('mode in rate', True, False),
                              ('mode in curl', False, True)):
            cls0 = score(chain(rm, cu), label, show=False)
            for k in sorted(cls0):
                if k.endswith('m4'):
                    b = [x[0] for x in cls0[k]]
                    say(f"    control, {label:13s}: {k:10s} n={len(b):5d} bearing max {max(b):.3f} "
                        f"dist_h max {max(x[1] for x in cls0[k]):.3f}")

    # ---- the rate the camera stored (+0x348) and the curl's W' sign ------------
    rate_rec = cc.F(bc, 0x348)
    riding_upd = [i for i in upd if s['mode'][i] == 2]
    rbad = [i for i in riding_upd
            if abs(rate_rec[i] - (cc.f32(rate) if cm[i] == 0 else 1.0)) > 1e-5]
    say(f"  rate +0x348 on {len(riding_upd)} riding updates: col17*0.667*1.1 = {cc.f32(rate):.5f} "
        f"in mode 0, 1.0 otherwise; off on {len(rbad)}")
    ok &= not rbad
    cands = [('(1,0,0) static 0x4a9e10', cc.W6814), ('(-1,0,0)', (-1.0, 0.0, 0.0)),
             ('-P+0xe00', tuple(-s['e00'][0])), ('(0,0,1)', (0.0, 0.0, 1.0)),
             ('(0,0,-1)', (0.0, 0.0, -1.0))]
    miss = {k: 0 for k, _ in cands}
    ncurl = 0
    for i in range(1, n):
        if not updated[i] or s['mode'][i] != 2:
            continue
        outs = []
        for _, w in cands:
            c = cc.Cam.from_record(bc, i - 1)
            tgt, _, br = cc.update(c, inp(i), float(s['dt'][i]), right, scale, rate, w,
                                   cmode=int(cm[i]))
            outs.append((br, float(np.linalg.norm(tgt - target_rec[i]))))
        if outs[0][0] == 'tube':
            ncurl += 1
            for (k, _), o in zip(cands, outs):
                miss[k] += o[1] > 1e-3
    say(f"  curl, DAT_006e6814 candidates (negated only on a right, 0x4e2922): misses of {ncurl} "
        f"curl records: " + ', '.join(f"{k} {v}" for k, v in miss.items()))
    ok &= miss[cands[0][0]] == 0
    chain_max = max(x[0] for x in cls['all'])
    ok &= chain_max < 0.5
    return ok, step_max, chain_max, cls, updated


def wipe(R, updated, say):
    """Left run: the BEACH_CAM freeze, the departure rule, WIPEOUT_CAM_2's direction."""
    d, n, s = R['d'], R['n'], R['s']
    bc = R['bc']
    view_eye = np.stack([d['ex'], d['ey'], d['ez']], 1)
    pel = np.stack([d['pelvis_x'], d['pelvis_y'], d['pelvis_z']], 1)
    wdir = np.stack([d['w2f4'], d['w2f8'], d['w2fc']], 1)
    w2e0 = d['w2e0']
    m3 = s['mode'] == 3
    ok = True
    for a in np.where(m3 & ~np.r_[False, m3[:-1]])[0]:
        if a == 0:
            continue
        b = a
        while b + 1 < n and m3[b + 1]:
            b += 1
        frozen = not any(updated[i] for i in range(a + 1, b + 1))
        held = view_eye[a]
        mx = next((i for i in range(a, b + 1)
                   if math.hypot(view_eye[i][0] - held[0], view_eye[i][2] - held[2]) > 1e-3), None)
        p0 = next((i for i in range(a, b + 1) if s['phase'][i] in (4, 5)), None)
        # +0x2f4: flat(previous eye - pelvis) normalised while the phase is not 4/5,
        # then held (WIPEBODY.md 5). The pelvis of record N, the view eye of N-1.
        derr, held_err = [], []
        last = None
        for i in range(a + 1, b + 1):
            if s['phase'][i] not in (4, 5):
                v = view_eye[i - 1] - pel[i]
                v[1] = 0.0
                v /= np.linalg.norm(v)
                derr.append(float(np.linalg.norm(v - wdir[i])))
                last = wdir[i]
            elif last is not None:
                held_err.append(float(np.linalg.norm(wdir[i] - last)))
        # +0x2e0: the lowest target y so far; never rises.
        rises = int(np.sum(np.diff(w2e0[a:b + 1]) > 0))
        say(f"  wipe-out {a}..{b}: BEACH_CAM frozen {frozen}; view x/z leaves the crash eye at "
            f"{mx}, wipe_phase 4/5 from {p0}; +0x2f4 vs flat(eye N-1 - pelvis N) "
            f"{stats(derr)}; held in 4/5 max {max(held_err) if held_err else float('nan'):.1e}; "
            f"+0x2e0 rises {rises} times")
        ok &= frozen and mx is not None and p0 is not None and 0 <= mx - p0 <= 1
        ok &= bool(derr) and max(derr) < 1e-3 and rises == 0
    return ok


def probe(R, say):
    """Run WIPEBODY's probe on the left file; compare its posed bone with the recorded pelvis."""
    out = os.path.join(LANE, 'cammodes_wipebody.txt')
    p = subprocess.run([sys.executable, os.path.join(HERE, '..', 'wipebody', 'check_wipebody.py'), R['snap']],
                       capture_output=True, text=True)
    with open(out, 'w') as f:
        f.write(p.stdout + p.stderr)
    keep = ('T BIP01 PELVIS posed from N, 4/5', 'T BIP01 PELVIS posed from N, 0-3',
            'T y, ported query', 'T x/z, bone', 'T game model, query water', 'T rider node N')
    for line in p.stdout.splitlines():
        if any(k in line for k in keep):
            say('  probe ' + line.strip(), 'rider node' not in line)
    det = os.path.join(LANE, 'wipebody', os.path.splitext(os.path.basename(R['snap']))[0] + '.csv')
    if not os.path.exists(det):
        say('  probe: no detail csv')
        return False
    import csv as _csv
    with open(det) as f:
        rows = list(_csv.DictReader(l for l in f if not l.startswith('#')))
    d = R['d']
    errs = {}
    for r in rows:
        i = int(r['rec'])
        bone = np.array([float(r['bone_x']), float(r['bone_y']), float(r['bone_z'])])
        pel = np.array([d['pelvis_x'][i], d['pelvis_y'][i], d['pelvis_z'][i]])
        k = '4/5' if int(r['phase']) in (4, 5) else '0-3'
        errs.setdefault(k, []).append(float(np.linalg.norm(bone - pel)))
    for k in sorted(errs):
        say(f"  probe bone (posed from N) vs recorded pelvis, phase {k}: {stats(errs[k])}")
    return max(errs.get('4/5', [1.0])) < 1e-2


def main(argv):
    os.makedirs(LANE, exist_ok=True)
    out = []
    log = open(os.path.join(LANE, 'cammodes.txt'), 'w')

    def say(line, brief=True):
        if brief:
            out.append(line)
        log.write(line + '\n')

    status = []
    for key in ('long', 'left'):
        R = load(key)
        if R is None:
            dataroot.skip('no ' + RIDES[key][0])
            continue
        ok, smax, cmax, cls, updated = analyse(R, say)
        line = f"cammodes {key}: step max target err {smax:.1e}, chain bearing max {cmax:.3f} deg"
        if key == 'left':
            ok &= wipe(R, updated, say)
            if '--no-probe' not in argv:
                ok &= probe(R, say)
        status.append((ok, line))
    log.close()
    for ok, line in status:
        print(('OK   ' if ok else 'FAIL ') + line)
    for line in out[:40 - len(status) - 1]:
        print(line)
    print(f"detail: {os.path.join(LANE, 'cammodes.txt')}")
    return 0 if all(o for o, _ in status) else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
