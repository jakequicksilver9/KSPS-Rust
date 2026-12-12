"""Check the underwater view after a wipe-out (UNDERWATER.md) on the camera recordings.

Builds and runs probe/ (a detached Cargo crate on ksps-formats). For every record it
evaluates the camera's underwater test FUN_005b6230 from record N alone:

  depth = eye.y - water(eye)       eye: the view region's eye of record N; water: the
                                   ported surface query at that eye (cold, 0 off the box)
  flag  = depth < 0.2 (DAT_0068402c) and not P+0x1910 (pelvis still in the air)

What it reports, per wipe-out (a run of mode-3 records):

  timing  records from the crash to: P+0x1910 clearing, wipe_phase 4, the first record
          with the flag on; records with the flag off after it; the flag on the first
          record after the run (the respawn). Inputs from N only.
  depth   the eye's depth under the water at the first flag record and its minimum.
  clamp   cross-check of the water the probe asks for: on records M where WIPEOUT_CAM_2's
          lowest-y field +0x2e0 (camera.csv w2e0, recorded) drops in phases 4/5, it equals
          water(eye M-1) - 0.8 (WIPEBODY.md 5). |w2e0[M] + 0.8 - probe water at eye M-1|.
          Inputs: eye of M-1 (probe), +0x2e0 of M (recorded). Not a prediction of the flag;
          it shows the stand-in query is the camera's own.
  look    the angle between the view's look (column 2) and the recorded pelvis
          (camera.csv pelvis_*) minus the eye, in phases 4/5 and in 0..3. Inputs from N.
  fov     the recorded projection m00, m11 over wiped and riding records.
  shots   the predicted flag at each screenshot frame (shots/f<frame>.png); UNDERWATER.md
          section 6 lists what each shot shows.

usage: python check_underwater.py   (prints at most 40 lines; per-record detail
       .superpowers/lane/underwater/<name>.csv, full output .superpowers/lane/underwater.txt)
"""
import csv
import math
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))  # tools/compare (dataroot)
import dataroot  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
LANE = os.path.join(REPO, '.superpowers', 'lane')
DETAIL = os.path.join(LANE, 'underwater')
OUT = os.path.join(LANE, 'underwater.txt')
UNDER = 0.2  # DAT_0068402c


def recordings():
    live = os.path.join(dataroot.captures(), 'live')
    out = []
    for sub, snap in (('wipe-goofy/sebastian', 'wipe_goofy_seb.snap'),
                      ('camera/sebastian', 'plan8_camera_seb.snap'),
                      ('camera-left/teahupoo', 'camera_left_tea.snap')):
        d = os.path.join(live, sub)
        if os.path.exists(os.path.join(d, snap)):
            out.append((d, snap))
    return out


def probe(snap_path, detail):
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(LANE, 'target'),
               KSPS_GAME=dataroot.game_root())
    cmd = ['cargo', 'run', '-q', '--release', '--', snap_path]
    p = subprocess.run(cmd, cwd=os.path.join(HERE, 'probe'), env=env,
                       capture_output=True, text=True)
    with open(detail, 'w') as f:
        f.write(p.stdout)
    if p.returncode != 0:
        raise RuntimeError('probe failed: ' + p.stderr.strip()[-300:])
    rows = {}
    for ln in p.stdout.splitlines():
        if ln.startswith('#') or not ln.strip():
            continue
        f = ln.split(',')
        rows[int(f[0])] = dict(frame=int(f[1]), mode=int(f[2]), phase=int(f[3]), air=int(f[4]),
                              eye=[float(x) for x in f[5:8]], look=[float(x) for x in f[8:11]],
                              water=float(f[11]), depth=float(f[12]), flag=int(f[13]),
                              m00=float(f[14]), m11=float(f[15]))
    return rows


def pct(v, q):
    v = sorted(v)
    return v[min(len(v) - 1, int(q * (len(v) - 1) + 0.5))] if v else float('nan')


def angle(a, b):
    na = math.sqrt(sum(x * x for x in a))
    nb = math.sqrt(sum(x * x for x in b))
    c = sum(x * y for x, y in zip(a, b)) / (na * nb)
    return math.degrees(math.acos(max(-1.0, min(1.0, c))))


def check(d, snap, out):
    name = os.path.splitext(snap)[0]
    rows = probe(os.path.join(d, snap), os.path.join(DETAIL, name + '.csv'))
    cam = {}
    cpath = os.path.join(d, 'camera.csv')
    if os.path.exists(cpath):
        with open(cpath) as f:
            for r in csv.DictReader(f):
                cam[int(r['rec'])] = r
    recs = sorted(rows)
    runs, cur = [], []
    for n in recs:
        if rows[n]['mode'] == 3 and (not cur or n == cur[-1] + 1):
            cur.append(n)
        elif rows[n]['mode'] == 3:
            runs.append(cur)
            cur = [n]
        elif cur:
            runs.append(cur)
            cur = []
    if cur:
        runs.append(cur)
    out.append('== %s: %d records, %d wipe-outs (mode-3 runs)' % (name, len(recs), len(runs)))
    fails = 0
    starts, gaps_all, after = [], 0, []
    for run in runs:
        a = run[0]
        air0 = next((n for n in run if rows[n]['air'] == 0), None)
        ph4 = next((n for n in run if rows[n]['phase'] in (4, 5)), None)
        on = [n for n in run if rows[n]['flag']]
        first = on[0] if on else None
        gaps = sum(1 for n in run if first is not None and n > first and not rows[n]['flag'])
        gaps_all += gaps
        nxt = run[-1] + 1
        nflag = rows[nxt]['flag'] if nxt in rows else None
        after.append(nflag)
        early = [n for n in run if rows[n]['flag'] and rows[n]['phase'] not in (4, 5)]
        if first is not None and ph4 is not None:
            starts.append(first - ph4)
        whole = a > recs[0]
        out.append('  crash rec %5d%s len %3d: air off +%s, phase 4 +%s, flag on +%s (%s after phase 4),'
                   ' off after %d, flag on before phase 4: %d, depth first %.2f min %.2f, next rec flag %s'
                   % (a, '' if whole else ' (recording starts inside)', len(run),
                      air0 - a if air0 is not None else '-', ph4 - a if ph4 is not None else '-',
                      first - a if first is not None else '-',
                      first - ph4 if first is not None and ph4 is not None else '-', gaps, len(early),
                      rows[first]['depth'] if first is not None else float('nan'),
                      min(rows[n]['depth'] for n in run), nflag))
        if gaps or early or nflag:
            fails += 1
    # clamp cross-check
    errs = []
    for n in recs:
        if (n - 1 in rows and n in cam and n - 1 in cam and 'w2e0' in cam[n]
                and rows[n]['mode'] == 3 and rows[n]['phase'] in (4, 5)
                and rows[n - 1]['phase'] in (4, 5)):
            w0, w1 = float(cam[n - 1]['w2e0']), float(cam[n]['w2e0'])
            if w1 < w0 - 1e-5:
                errs.append(abs(w1 + 0.8 - rows[n - 1]['water']))
    if errs:
        out.append('  clamp: water at eye M-1 = w2e0[M] + 0.8 on %d drops: p50 %.4f max %.4f'
                   % (len(errs), pct(errs, 0.5), max(errs)))
    # look through the recorded pelvis
    for label, phases in (('4/5', (4, 5)), ('0..3', (0, 1, 2, 3))):
        ang = []
        for n in recs:
            r = rows[n]
            if r['mode'] == 3 and r['phase'] in phases and n in cam and cam[n].get('pelvis_x'):
                p = [float(cam[n][k]) for k in ('pelvis_x', 'pelvis_y', 'pelvis_z')]
                ang.append(angle(r['look'], [p[i] - r['eye'][i] for i in range(3)]))
        if ang:
            out.append('  look vs (recorded pelvis - eye), phases %s: n %d p50 %.4f max %.4f deg'
                       % (label, len(ang), pct(ang, 0.5), max(ang)))
    # projection
    for label, m in (('wiped', lambda r: r['mode'] == 3), ('not wiped', lambda r: r['mode'] != 3)):
        sel = [rows[n] for n in recs if m(rows[n])]
        if sel:
            out.append('  projection %s: m00 %.4f..%.4f m11 %.4f..%.4f (n %d)'
                       % (label, min(r['m00'] for r in sel), max(r['m00'] for r in sel),
                          min(r['m11'] for r in sel), max(r['m11'] for r in sel), len(sel)))
    # shots
    sdir = os.path.join(d, 'shots')
    if os.path.isdir(sdir):
        frames = sorted(int(f[1:-4]) for f in os.listdir(sdir) if f.startswith('f') and f.endswith('.png'))
        byframe = {rows[n]['frame']: rows[n] for n in recs}
        sh = []
        for fr in frames:
            r = byframe.get(fr)
            if r and r['mode'] == 3:
                sh.append('%d:ph%d:%s' % (fr, r['phase'], 'UNDER' if r['flag'] else 'above'))
        if sh:
            out.append('  shots in wipe-outs: ' + ' '.join(sh))
    out.append('  %s: %d of %d wipe-outs break the rule (flag off after it came on, on before'
               ' phase 4, or on at the respawn)' % ('PASS' if not fails else 'FAIL', fails, len(runs)))
    if starts:
        out.append('  flag on after phase 4 starts: %d..%d records' % (min(starts), max(starts)))
    return fails


def main(argv):
    recs = recordings()
    if not recs or not os.path.isdir(dataroot.game()):
        dataroot.skip('no recordings or game install')
        return 0
    os.makedirs(DETAIL, exist_ok=True)
    out = []
    fails = 0
    for d, snap in recs:
        fails += check(d, snap, out)
    with open(OUT, 'w') as f:
        f.write('\n'.join(out) + '\n')
    for line in out[:39]:
        print(line)
    print('detail: %s' % OUT)
    return 1 if fails else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
