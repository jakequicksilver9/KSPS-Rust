"""Check the wave render grid's static inputs against the recordings (WAVEMESH.md).

What it predicts, from the first record of each file that has a `wave2` region:

  rows   the 30 recorded render-row parameters (`0x950e38`, wave2 `+0xd4`):
         FUN_005bf930 sampling the row distribution {knots 0..n-1, widths,
         masses at 0x684178} into 30 equal-mass parts (FUN_005bf230 row half,
         0x6842dc clear).
  tint   slot plane 0 `+0x0/+0x4/+0x8` of every grid point: the .WAVE file's
         6th, 7th, 8th integers (FUN_005bb1e0). This checks the load only; the
         bilinear vertex colour built from it is checked by `probe vertices`
         against the live buffer (below).
  alpha  slot plane 0 `+0xc` (the vertex colour's alpha byte, the
         translucency mask): FUN_005bbf80, 0x684538 for interior grid points
         whose row index is below marker 30's row, 0x684534 elsewhere.
         0x684538 is 0 when the beach's stash holds both CUBEENV and WTCNORMAL
         (the store at 0x5bc314), else its image value 216 (0x5bc322).
  foam   slot plane 0 `+0x10` (the vertex foam byte): FUN_005bbf80 with the
         beach's foam mode (BEACHDATA column 35); mode 1 = 255 inside the
         marker-41..42 index box where the region is 1 or 9, else 0.
         The recordings cover modes 1 and 3 only; mode 0 is not exercised.
         As a control, the mode-1 files are also scored against the mode-0
         prediction, which must differ (it does on the 30 foam points).

Inputs: record N's wave2 (slot planes, region plane, row knots, marker
records, rows count), the shipped .WAVE and BEACHDATA.DAT, and constants read
from kspsOLD.exe. Nothing is read from record N+1; nothing is fitted.

Then, when the live dump `captures/live/wavemesh/<beach>/` exists (0x90e718
and its tables, read at the frame of its one-record wavemesh.snap), it builds
and runs `probe vertices` on it: the whole vertex buffer predicted from that
record (positions, normals, packed colour, foam byte, uv) against the dump.

usage: python check_wavemesh.py [snap ...]     (default: every query_* and
       takeoff_* recording). Detail goes to .superpowers/lane/wavemesh.txt
       and .superpowers/lane/vertices_<beach>.txt.
"""
import glob
import os
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))        # tools/compare
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))  # tools (st2.py)
sys.path.insert(0, HERE)

import dataroot  # noqa: E402
import pe  # noqa: E402
import snapshot  # noqa: E402
import st2  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
DETAIL = os.path.join(REPO, '.superpowers', 'lane', 'wavemesh.txt')

# wave2 offsets (SNAPSHOT.md "The wave2 region")
W2_ROWS = 0xd4          # 0x950e38, 30 f32
W2_ROWS_N = 0x14c       # 0x6840c8
W2_SLOT = 0x1a4         # the wave slot, 0x2808 bytes
W2_ROW_KNOTS = 0x29ec   # 0x951b78, 16 f32
W2_MARKERS = 0x4d74     # 0x952268, 58 records of 32 bytes: column, row, point


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def ftol(x):
    return int(x)  # __ftol truncates toward zero


def sample(knots, masses, m):
    """FUN_005bf930: m+1 positions splitting the distribution into m equal masses."""
    n = len(knots)
    widths = [f32(knots[i + 1] - knots[i]) for i in range(n - 1)]
    tot = 0.0
    for v in masses[:n - 1]:
        tot = f32(tot + v)
    out = [knots[0]]
    dens, rem, a = 1.0, 0.0, 1.0
    cx = knots[0]
    x = knots[0]
    i = 0
    for _ in range(m - 1):
        if rem < a:
            while True:
                a = f32(a - rem)
                rem = widths[i]
                nx = knots[i + 1]
                a = f32(a / dens)
                dens = f32(f32(rem * tot) / f32(m * masses[i]))
                a = f32(a * dens)
                x = f32(cx + a)
                cx = nx
                i += 1
                if not rem < a:
                    break
        out.append(x)
        x = f32(x + dens)
        a = f32(a + dens)
    out.append(knots[n - 1])
    return out


def stash_text(path, suffix):
    out = {}
    with st2.Stash(path) as s:
        for e in s.entries:
            try:
                name = e.name
            except Exception:
                continue
            if name.upper().endswith(suffix):
                out[name] = s.read(e).decode('latin-1')
    return out


def beachdata_foam_modes(game):
    text = list(stash_text(os.path.join(game, 'Data', 'SYSTEM.ST2'), 'BEACHDATA.DAT').values())[0]
    modes = {}
    for line in text.split('\n'):
        f = [x.strip() for x in line.split(',')]
        if len(f) >= 88 and not f[0].startswith('//'):
            modes[f[2].upper()] = int(f[35])  # record dword 28 = 0x6e9980 - 0x6e9910
    return modes


def parse_wave(text):
    lines = [ln for ln in text.split('\n') if ln.strip()]
    nz, nx = [int(v) for v in lines[1].split(',')]
    pts = []
    for ln in lines[2:2 + nz * nx]:
        v = [p.strip() for p in ln.split(',')]
        tint = [int(t) for t in v[5:9]] if len(v) >= 9 else [128] * 4
        pts.append((float(v[0]), float(v[2]), tint))
    return nz, nx, pts


def slot_f(slot, off):
    return struct.unpack_from('<f', slot, off)[0]


def slot_i(slot, off):
    return struct.unpack_from('<i', slot, off)[0]


def check_file(path, game, modes, consts, log):
    header, recs = snapshot.read(path)
    rec = None
    for r in recs:
        if 'wave2' in r.regions and len(r.regions['wave2']) > W2_MARKERS + 58 * 32:
            rec = r
            break
    if rec is None:
        log.append('%s: no wave2 region' % os.path.basename(path))
        return None
    w2 = rec.regions['wave2']
    slot = w2[W2_SLOT:W2_SLOT + 0x2808]
    nrows, ncols = slot_i(slot, 0x2800), slot_i(slot, 0x2804)
    beach = header.get('beach', '?').upper()
    res = {'file': os.path.basename(path), 'beach': beach, 'frame': rec.frame}

    # rows
    knots = list(struct.unpack_from('<%df' % nrows, w2, W2_ROW_KNOTS))
    m = struct.unpack_from('<I', w2, W2_ROWS_N)[0]
    rec_rows = list(struct.unpack_from('<30f', w2, W2_ROWS))
    pred = sample(knots, consts['row_masses'], m)
    d = max(abs(a - b) for a, b in zip(pred[:30], rec_rows))
    res['rows'] = (m, d)
    log.append('%s %s frame %d: rows n=%d m=%d max|pred-rec| %.2e' % (res['file'], beach, rec.frame, nrows, m, d))
    log.append('  pred ' + ' '.join('%.4f' % v for v in pred))
    log.append('  rec  ' + ' '.join('%.4f' % v for v in rec_rows))

    # find the .WAVE whose x/z planes are the slot's
    st2path = None
    for p in glob.glob(os.path.join(game, 'Data', 'BEACHES', '*.ST2')):
        if os.path.basename(p).upper().startswith(beach[:8]):
            st2path = p
    best = None
    if st2path:
        for name, text in stash_text(st2path, '.WAVE').items():
            nz, nx, pts = parse_wave(text)
            if (nz, nx) != (nrows, ncols):
                continue
            err = 0.0
            for c in range(nx):
                for r in range(nz):
                    x, z, _ = pts[c * nz + r]
                    err = max(err, abs(x - slot_f(slot, 0x1400 + 4 * c + 0x40 * r)),
                              abs(z - slot_f(slot, 0x1c00 + 4 * c + 0x40 * r)))
            if best is None or err < best[0]:
                best = (err, name, pts)
    if best is None:
        res['tint'] = None
    else:
        bad = 0
        for c in range(ncols):
            for r in range(nrows):
                t = best[2][c * nrows + r][2]
                base = 0x140 * c + 0x14 * r
                got = [slot_f(slot, base + k) for k in (0, 4, 8, 0xc)]
                if [float(t[0]), float(t[1]), float(t[2])] != got[:3]:
                    bad += 1
        res['tint'] = (best[1], best[0], bad, ncols * nrows)
        log.append('  tint vs %s (xz max err %.1e): %d/%d grid points differ'
                   % (best[1], best[0], bad, ncols * nrows))

    # alpha (+0xc) and foam (+0x10), FUN_005bbf80
    mk = [struct.unpack_from('<2f', w2, W2_MARKERS + 32 * i) for i in range(58)]
    row_limit = mk[30][1]                          # 0x95262c
    c_lo, r_lo = ftol(mk[41][0]), ftol(mk[41][1])  # 0x952788, 0x95278c
    c_hi, r_hi = ftol(mk[42][0]), ftol(mk[42][1])  # 0x9527a8, 0x9527ac
    mode = modes.get(beach[:8], modes.get(beach))
    have = set()
    if st2path:
        with st2.Stash(st2path) as s:
            for e in s.entries:
                try:
                    nm = e.name.upper()
                except Exception:
                    continue
                for t in ('CUBEENV', 'WTCNORMAL'):
                    if nm.startswith(t + '.'):
                        have.add(t)
    alpha_inner = 0.0 if len(have) == 2 else consts['alpha_216']
    bad_a = bad_f = control = 0
    foam_pts = 0
    for r in range(nrows):
        for c in range(ncols):
            base = 0x140 * c + 0x14 * r
            region = slot_i(slot, 0x2000 + 4 * c + 0x40 * r)
            inner = r < row_limit and r != 0 and c != 0 and c != ncols - 1
            want_a = alpha_inner if inner else consts['alpha_outer']
            if mode == 1:
                inbox = r_lo <= r <= r_hi and c_lo <= c <= c_hi and region in (1, 9)
                want_f = 255.0 if inbox else 0.0
            elif mode in (0, 3):
                want_f = 0.0
            else:
                want_f = None  # mode 2 needs 0x92bcb4, not recorded
            got_a, got_f = slot_f(slot, base + 0xc), slot_f(slot, base + 0x10)
            bad_a += got_a != want_a
            if want_f is not None:
                bad_f += got_f != want_f
            control += got_f != 0.0  # mode-0 prediction
            foam_pts += got_f > 0
    res['alpha'] = (bad_a, ncols * nrows)
    res['foam'] = (mode, bad_f, ncols * nrows, foam_pts)
    res['control'] = control
    log.append('  textures %s -> 0x684538 = %g; mode-0 control differs on %d points'
               % (sorted(have), alpha_inner, control))
    log.append('  markers 30 %s 41 %s 42 %s, foam mode %s' % (mk[30], mk[41], mk[42], mode))
    log.append('  alpha: %d/%d differ; foam: %d/%d differ (%d points carry foam)'
               % (bad_a, ncols * nrows, bad_f, ncols * nrows, foam_pts))
    return res


def main(argv):
    game = dataroot.game()
    snaps = argv or sorted(glob.glob(os.path.join(dataroot.snap_dir(), 'query_*.snap'))
                           + glob.glob(os.path.join(dataroot.snap_dir(), 'takeoff_*.snap')))
    if not snaps or not os.path.isdir(game):
        dataroot.skip('no recordings or game install')
        return 0
    exe = pe.PE(pe.exe_path())
    consts = {
        'row_masses': exe.f32(0x684178, 16),
        'alpha_outer': exe.f32(0x684534)[0],
        # 0x684538: 216 in the image (stored again at 0x5bc322 when a texture
        # is missing), 0 when CubeEnv and wtcnormal both load (0x5bc314).
        'alpha_216': exe.f32(0x684538)[0],
    }
    modes = beachdata_foam_modes(game)
    log, results = [], []
    for p in snaps:
        r = check_file(p, game, modes, consts, log)
        if r:
            results.append(r)
    os.makedirs(os.path.dirname(DETAIL), exist_ok=True)
    with open(DETAIL, 'w') as f:
        f.write('\n'.join(log) + '\n')
    ok = True
    print('file                         beach      rows(max diff)  tint differ  alpha differ  foam(mode, differ, carrying)  mode-0 control')
    for r in results:
        tint = '-' if r['tint'] is None else '%d/%d' % (r['tint'][2], r['tint'][3])
        print('%-28s %-10s %9.2e      %-12s %-13s %-29s %d' % (
            r['file'][:28], r['beach'][:10], r['rows'][1], tint,
            '%d/%d' % r['alpha'], '%s, %d/%d, %d' % r['foam'], r['control']))
        ok &= r['rows'][1] < 1e-4 and (r['tint'] is None or r['tint'][2] == 0) \
            and r['alpha'][0] == 0 and r['foam'][1] == 0
        if r['foam'][0] == 1:
            ok &= r['control'] > 0  # the foam check can fail
    live = os.path.join(dataroot.captures(), 'live', 'wavemesh')
    for d in sorted(glob.glob(os.path.join(live, '*'))):
        if not os.path.exists(os.path.join(d, '0x90e718.bin')):
            continue
        name = os.path.basename(d)
        env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(REPO, '.superpowers', 'lane', 'target'))
        cmd = ['cargo', 'run', '-q', '--release', '--', 'vertices', d,
               os.path.join(REPO, '.superpowers', 'lane', 'vertices_%s.txt' % name)]
        p = subprocess.run(cmd, cwd=os.path.join(HERE, 'probe'), env=env,
                           capture_output=True, text=True)
        print('live vertex buffer, %s:' % name)
        for line in p.stdout.strip().splitlines():
            print('  ' + line)
        if p.returncode != 0 and 'RESULT' not in p.stdout:
            print('  probe failed: ' + p.stderr.strip()[-300:])
        ok &= p.returncode == 0
    print('RESULT: %s (%d files; detail %s)' % ('PASS' if ok else 'FAIL', len(results), DETAIL))
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
