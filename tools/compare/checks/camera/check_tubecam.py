"""Check BEACH_CAM's tube branch (P+0x34 == 7) against the recorded view (CAMERA.md 11).

Recordings: free-surf snapshots (captures/compare/snap) whose tube records were
drawn by BEACH_CAM (P+0x1a08 = P+0x1a0c on every one) and whose view eye follows
it; the census below says which files are used and why the others are not:

  query_sebastian_1, query_trestles_1, query_wavehouse_1   wave2 present
  coverage_sebastian_1_lib, coverage_sebastian_3_lib       no wave2: the grid box
        and WAVEDATA slots 115..120 come from query_sebastian_1 (the same on
        every Sebastian file that has wave2 and on all three of its waves)

What it predicts, and from what:

  step   One update of the tube branch (0x4e1c47..0x4e1f9a, FUN_004e08f0) per
         record N whose record N-1 also ran a branch that pins the eye to its
         target (mode 7, or the duck-dive branch), so that BEACH_CAM's state
         after N-1 is (eye - rider) of N-1: u = C+0x328 = unit, |E| = C+0x344.
         Inputs from record N: the rider node (translation, row 0 x), h,
         the grid box x (wave2 0x190), WAVEDATA 115..120 (wave2 0x68dc), the
         hand (BEACHDATA col 7). Inputs from record N-1: its view eye and rider
         node. Nothing from N+1. Checked: the view eye of record N.
  look   The look-offset spring (C+0x2e8, rate 0.7) chained from rest 90
         records before the first duck/tube record, target (0, .3 E.y, .3 E.z)
         in mode 7 and the duck branch, else 0; E from the recorded view eye
         of record N. Checked: the view's column 2 against unit(R + K - eye).
  chain  The tube branch on its own state from the first scorable record of
         each run. Inputs from record N only.
  viewer chase_cam.rs as of this branch in mode 7: no tube branch, so the
         curl/default branch with the eye spring at the beach's rate (the same
         equations as check_camera.update), chained from the recorded state of
         the record before the run. Scored against the recorded view.
  fov    the projection's m00, m11 (view region +0x00, +0x14) in mode 7 and
         riding.

usage: python check_tubecam.py          (detail: .superpowers/lane/tubecam.txt)
"""
import math
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import check_camera as cc  # noqa: E402
from check_camera import dataroot, snapshot  # noqa: E402

LANE = cc.LANE

# Constants (kspsOLD.exe; CAMERA.md 11 gives the addresses).
RATE7 = 4.5            # 1 - 4.5h from DAT_00633620 (f32, 0x4e1707); 4.5h from the double at 0x635280 (0x4e173d)
FLIP = -0.5            # DAT_006322bc (0x4e1d7b)
LOOK_K = 0.3           # DAT_0066a134 (0x4e2083, 0x4e2091)
LOOK_RATE = 0.7        # 0x3f333333 pushed at 0x4e2697
DUCK_MIN = 0.75        # DAT_0062e408 (0x4e18ef), P+0x1848

FILES = [  # (snapshot, beach stem, constants from)
    ('query_sebastian_1', 'SEBASTIAN', None),
    ('query_trestles_1', 'TRESTLES', None),
    ('query_wavehouse_1', 'INDOOR', None),
    ('coverage_sebastian_1_lib', 'SEBASTIAN', 'query_sebastian_1'),
    ('coverage_sebastian_3_lib', 'SEBASTIAN', 'query_sebastian_1'),
]
EXCLUDED = ['coverage_sebastian_1', 'coverage_wavehouse_1', 'coverage_wavehouse_1_lib']
CAM_SLOTS = {0x1a0c: 'BEACH_CAM', 0x1a3c: 'FOLLOW_CLOSE_CAM', 0x1a48: 'FPS_CAM',
             0x1a38: 'FOLLOW_CAM', 0x1a24: 'SHOULDER_CAM', 0x1a18: 'KSDEBUG_CAM'}


def u32(b, o):
    return struct.unpack_from('<I', b, o)[0]


def vec(b, o):
    return np.array(struct.unpack_from('<3f', b, o), dtype=np.float64)


def eye_look(view):
    """view region: projection at +0, view matrix (row vectors) at +0x40;
    eye = -t R^T, look = column 2."""
    m = lambda i, j: struct.unpack_from('<f', view, 0x40 + 4 * (4 * i + j))[0]
    t = [m(3, 0), m(3, 1), m(3, 2)]
    eye = np.array([-(t[0] * m(j, 0) + t[1] * m(j, 1) + t[2] * m(j, 2)) for j in range(3)])
    return eye, np.array([m(0, 2), m(1, 2), m(2, 2)])


def unit(v):
    n2 = float(v @ v)
    return v / math.sqrt(n2) if n2 > 1e-10 else v


def lerp(a, b, t):
    """FUN_004df250(a, b, t) = (1 - t) a + t b."""
    return (1.0 - t) * a + t * b


def tube_point(R, row0x, box, wd, right, abl=()):
    """The point FUN_004e08f0 aims at: x a slot-120 step from the rider along
    the sign of the rider node's row 0 x (FUN_0059a160 of (1,0,0)), y/z
    interpolated along the grid's x from (115, 116) to (118, 119)."""
    xlo, xhi = box
    s115, s116, s118, s119, s120 = wd[0], wd[1], wd[3], wd[4], wd[5]
    ahead = R[0] <= R[0] + row0x
    if 'facing' in abl:
        ahead = not ahead
    x = R[0] + s120 if ahead else R[0] - s120
    if 'nolerp' in abl:
        return np.array([x, s118, s119])
    if right:
        if x <= xlo:
            return np.array([xlo, s115, s116])
        t = min((x - xlo) / (xhi - xlo), 1.0)
        return np.array([x, lerp(s115, s118, t), lerp(s116, s119, t)])
    if not x < xhi:
        return np.array([xhi, s118, s119])
    t = min((xhi - x) / (xhi - xlo), 1.0)
    return np.array([x, lerp(s118, s115, t), lerp(s119, s116, t)])


def tube_step(R, row0x, box, wd, right, h, u_prev, E_prev, snap=False, abl=()):
    """0x4e1c47..0x4e1f9a: returns (eye, u, L, flipped). The eye spring is
    reset to the target (FUN_004df3a0 at 0x4e1f9a), so eye = target."""
    v = -unit(R - tube_point(R, row0x, box, wd, right, abl))
    w = np.array([-1.0, 0.0, 0.0]) if right else np.array([1.0, 0.0, 0.0])
    flipped = False
    if ('noflip' not in abl and float(E_prev @ w) >= FLIP) or 'flipall' in abl:
        v[2] = -abs(v[2])
        flipped = True
    k = RATE7 * h
    S = wd[5]
    off = S * v if snap else S * (k * v + (1.0 - k) * u_prev)
    n = float(np.linalg.norm(off))
    u = off / n
    L = n if snap else k * n + (1.0 - k) * float(np.linalg.norm(E_prev))
    return R + L * u, u, L, flipped


class KSpring:
    def __init__(self):
        self.y1 = np.zeros(3); self.y2 = np.zeros(3); self.D = np.zeros(3); self.Dp = np.zeros(3)


def bearing(d):
    return math.degrees(math.atan2(d[2], d[0]))


def wrap(a):
    return (a + 180.0) % 360.0 - 180.0


def angle(a, b):
    return math.degrees(math.acos(max(-1.0, min(1.0, float(unit(a) @ unit(b))))))


def load(name):
    _, it = snapshot.read(os.path.join(dataroot.snap_dir(), name + '.snap'))
    return list(it)


def consts_of(recs):
    for r in recs:
        g = r.regions
        if g and g.get('wave2') and u32(g['player'], 0x34) == 7:
            w = g['wave2']
            return (struct.unpack_from('<2f', w, 0x190), struct.unpack_from('<6f', w, 0x68dc + 115 * 4),
                    [struct.unpack_from('<3f', w, 0x4d74 + 8 + 32 * k) for k in range(58)])
    return None


def pins_eye(g):
    """Record ran a BEACH_CAM branch that resets the eye spring to the target:
    mode 7, or state 0x47/0x48 with P+0x1848 > 0.75 (duck dive)."""
    p = g['player']
    st = u32(p, 0x2c)
    return u32(p, 0x34) == 7 or (st in (0x47, 0x48) and struct.unpack_from('<f', p, 0x1848)[0] > DUCK_MIN)


def main():
    if not os.path.isdir(dataroot.snap_dir()):
        dataroot.skip('no snapshot directory')
        return 0
    game = dataroot.game()
    os.makedirs(LANE, exist_ok=True)
    log = open(os.path.join(LANE, 'tubecam.txt'), 'w')
    out = []

    def say(line, detail_only=False):
        log.write(line + '\n')
        if not detail_only:
            out.append(line)

    cache = {}
    # ---- census of the excluded files ---------------------------------------
    for name in EXCLUDED:
        recs = load(name)
        cams = {}
        for r in recs:
            g = r.regions
            if g and u32(g['player'], 0x34) == 7:
                cur = u32(g['player'], 0x1a08)
                nm = next((v for k, v in CAM_SLOTS.items() if u32(g['player'], k) == cur), hex(cur))
                cams[nm] = cams.get(nm, 0) + 1
        cache[name] = recs
        say(f"excluded {name}: mode-7 records by P+0x1a08 {cams}")

    agg = {k: [] for k in ('step', 'noflip', 'flipall', 'nolerp', 'facing', 'chain', 'look',
                           'look_none', 'v_brg', 'v_dist', 'v_dy', 'v_pos', 'v_look', 'g_brg', 'g_dist')}
    counts = dict(rec7=0, scored=0, entry_duck=0, entry_ride=0, flipped=0, back=0)
    fov = {7: set(), 2: set()}
    rest = []
    vbranch = {}
    for name, stem, src in FILES:
        recs = load(name)
        cols = cc.beachdata_row(game, stem)
        right = cols[7] == '1'
        scale = cc.f32(float(cols[16]) * 0.97)
        rate = float(cols[17]) * cc.RATE_K
        c = consts_of(recs if src is None else load(src))
        box, wd, marks = c
        say(f"{name}: {stem} right={right} box x {box[0]:.2f}..{box[1]:.2f} WAVEDATA 115..120 "
            f"{tuple(round(x, 3) for x in wd)}" + (f" (from {src})" if src else ''), detail_only=True)
        n = len(recs)
        md = [u32(r.regions['player'], 0x34) if r.regions else -1 for r in recs]
        idx7 = [i for i in range(n) if md[i] == 7]
        counts['rec7'] += len(idx7)
        # ---- step ----------------------------------------------------------
        for i in idx7:
            r, p = recs[i], recs[i - 1]
            g, gp = r.regions, p.regions
            R = vec(g['node'], 0x30)
            row0x = vec(g['node'], 0)[0]
            eye, look = eye_look(g['view'])
            fov[7].add((round(struct.unpack_from('<f', g['view'], 0)[0], 4),
                        round(struct.unpack_from('<f', g['view'], 0x14)[0], 4)))
            if row0x < 0:
                counts['back'] += 1
            if not (gp and r.frame == p.frame + 1 and not ((r.flags | p.flags) & 8)):
                continue
            if not pins_eye(gp):
                counts['entry_ride'] += 1
                say(f"  {name} rec {i}: entry from state {u32(gp['player'], 0x2c):#x} (riding branch: "
                    f"its u is the spring's unrecorded target), not scored", detail_only=True)
                continue
            if md[i - 1] != 7:
                counts['entry_duck'] += 1
            ep, _ = eye_look(gp['view'])
            Ep = ep - vec(gp['node'], 0x30)
            pred, _, _, fl = tube_step(R, row0x, box, wd, right, r.dt, unit(Ep), Ep)
            counts['scored'] += 1
            counts['flipped'] += fl
            agg['step'].append(float(np.linalg.norm(pred - eye)))
            for ab in ('noflip', 'flipall', 'nolerp', 'facing'):
                q, _, _, _ = tube_step(R, row0x, box, wd, right, r.dt, unit(Ep), Ep, abl=(ab,))
                agg[ab].append(float(np.linalg.norm(q - eye)))
        # runs of consecutive mode-7 records
        runs = []
        for i in idx7:
            if runs and i == runs[-1][1] + 1:
                runs[-1][1] = i
            else:
                runs.append([i, i])
        for a, b in runs:
            # ---- look: K spring from rest -----------------------------------
            first = a
            while first > 0 and recs[first - 1].regions and pins_eye(recs[first - 1].regions):
                first -= 1
            ks = KSpring()
            for i in range(max(1, first - 90), b + 1):
                g = recs[i].regions
                if not g:
                    continue
                R = vec(g['node'], 0x30)
                eye, look = eye_look(g['view'])
                E = eye - R
                tgt = np.array([0.0, LOOK_K * E[1], LOOK_K * E[2]]) if pins_eye(g) else np.zeros(3)
                K = cc.spring(ks, tgt, recs[i].dt, LOOK_RATE)
                if a <= i <= b:
                    agg['look'].append(angle(R + K - eye, look))
                    agg['look_none'].append(angle(R - eye, look))
            # ---- chain: the tube branch on its own state ----------------------
            s0 = a if pins_eye(recs[a - 1].regions) else a + 1
            ep, _ = eye_look(recs[s0 - 1].regions['view'])
            E = ep - vec(recs[s0 - 1].regions['node'], 0x30)
            u = unit(E)
            for i in range(s0, b + 1):
                g = recs[i].regions
                R = vec(g['node'], 0x30)
                e, u, L, _ = tube_step(R, vec(g['node'], 0)[0], box, wd, right, recs[i].dt, u, E)
                E = e - R
                eye, _ = eye_look(g['view'])
                agg['chain'].append(float(np.linalg.norm(e - eye)))
                agg['g_brg'].append(abs(wrap(bearing(E) - bearing(eye - R))))
                agg['g_dist'].append(abs(np.linalg.norm(E) - np.linalg.norm(eye - R)))
            rest.append((name, eye - R))
            # ---- viewer: curl/default + spring in mode 7 ----------------------
            gp = recs[a - 1].regions
            ep, _ = eye_look(gp['view'])
            Rp = vec(gp['node'], 0x30)
            vc = cc.Cam()
            vc.E = ep - Rp; vc.u = unit(vc.E); vc.L = float(np.linalg.norm(vc.E))
            vc.y1 = ep.copy(); vc.y2 = ep.copy(); vc.snap = False
            for i in range(a, b + 1):
                g = recs[i].regions
                pl = g['player']
                inp = {'rider': vec(g['node'], 0x30), 'm': np.array(marks), 'zone': u32(pl, 0xdb4),
                       'n2z': struct.unpack_from('<f', g['node2'], 0x38)[0], 'e00': vec(pl, 0xe00),
                       'mode': 7}
                _, ve, vb = cc.update(vc, inp, recs[i].dt, right, scale, rate, cc.W6814)
                vbranch[vb] = vbranch.get(vb, 0) + 1
                R = inp['rider']
                eye, look = eye_look(g['view'])
                agg['v_brg'].append(abs(wrap(bearing(ve - R) - bearing(eye - R))))
                agg['v_dist'].append(abs(np.linalg.norm(ve - R) - np.linalg.norm(eye - R)))
                agg['v_dy'].append(abs((ve - R)[1] - (eye - R)[1]))
                agg['v_pos'].append(float(np.linalg.norm(ve - eye)))
                agg['v_look'].append(angle(R - ve, look))
        for i in range(n):
            g = recs[i].regions
            if g and md[i] == 2 and i % 50 == 0:
                fov[2].add((round(struct.unpack_from('<f', g['view'], 0)[0], 4),
                            round(struct.unpack_from('<f', g['view'], 0x14)[0], 4)))

    mx = lambda k: max(agg[k]) if agg[k] else float('nan')
    p50 = lambda k: float(np.median(agg[k])) if agg[k] else float('nan')
    say(f"mode-7 records {counts['rec7']} in {len(FILES)} files (all rights, col7 = 1); "
        f"row 0 x < 0 on {counts['back']}")
    say(f"step: scored {counts['scored']} (entries from the duck branch {counts['entry_duck']}; "
        f"from riding, not scorable {counts['entry_ride']}); z-flip taken on {counts['flipped']}")
    say(f"step eye error: p50 {p50('step'):.2e} max {mx('step'):.2e}  "
        f"(PASS if max < 1e-4: {'PASS' if mx('step') < 1e-4 else 'FAIL'})")
    for k, lab in (('noflip', 'no z-flip rule'), ('flipall', 'z-flip always'),
                   ('nolerp', 'tube point y/z = slots 118/119 (no lerp)'),
                   ('facing', 'tube point on the other side of the rider')):
        bad = sum(1 for e in agg[k] if e > 1e-4)
        say(f"  control {lab}: max {mx(k):.3e}, {bad} of {len(agg[k])} records off by > 1e-4")
    say(f"chain (own state, {len(agg['chain'])} records): eye max {mx('chain'):.2e}, "
        f"bearing max {mx('g_brg'):.3f} deg, |E| max {mx('g_dist'):.2e}")
    say(f"look: recorded column 2 vs unit(R + K - eye), K spring rate 0.7: max {mx('look'):.3f} deg; "
        f"vs the rider (no K): p50 {p50('look_none'):.1f} max {mx('look_none'):.1f} deg")
    say(f"fov (m00, m11) mode 7: {sorted(fov[7])}; riding: {sorted(fov[2])}")
    for nm, E in rest:
        say(f"  last tube record {nm}: E = eye - rider {tuple(round(float(x), 3) for x in E)}, "
            f"|E| {np.linalg.norm(E):.3f}, bearing {bearing(E):.1f}", detail_only=True)
    say(f"viewer (no tube branch) over {len(agg['v_brg'])} records: bearing p50 {p50('v_brg'):.1f} "
        f"max {mx('v_brg'):.1f} deg; |E| p50 {p50('v_dist'):.2f} max {mx('v_dist'):.2f}; "
        f"dy max {mx('v_dy'):.2f}; eye position max {mx('v_pos'):.2f}; look max {mx('v_look'):.1f} deg")
    say(f"viewer branches in mode 7 ('tube' = the curl branch of CAMERA.md 4.1): {vbranch}")
    log.close()
    for line in out[:40]:
        print(line)
    return 0 if mx('step') < 1e-4 and mx('chain') < 1e-3 else 1


if __name__ == '__main__':
    sys.exit(main())
