"""Board spray strength (VISUALS.md 2.2) and the shadow projector (VISUALS.md 6): static
constants from kspsOLD.exe, then the strength series computed from gameplay recordings.

usage: python spray.py [SNAP ..]       (default: fm_ride.snap)
       detail: .superpowers/lane/spray.txt

Static part (binary only): the spray constants and the shadow projector's constants,
each checked against the value the account states. A mismatch prints FAIL.

Recording part. The game keeps no spray value in the recorded regions (the spray object
is *(P+0x28), not recorded), so nothing here is compared with a recorded spray value. What
is checked is how the strength the code would compute behaves on recorded gameplay:

  v(N)   = body momentum (body+0x6c, mass 1) - water velocity (P+0xd54), record N
  v(N-1) = the same from record N-1 (the spray object stores it at trail+0xcb0 at the end
           of every ground update, FUN_005ad4e0 0x5ae03d..; not while airborne)
  w      = 1 - dot(hz(v(N)), hz(v(N-1))) if that dot > 0 else 0   (hz: y := 0, normalise)
  gate   = side . unit(v(N-1)) > 0, per rail; side = the board's lateral axis (body row 0,
           -row 0 for the other rail) projected into the surface plane (normal P+0xd60)
  raw    = 0.025 * 200000 * w / dt   (dt = record N's G_DT), clamped to [2, 20];
           0 (unclamped) while wiped (P+0xd74)
  rate   = previous value +- 2 per update (FUN_005b4db0), then only the stronger rail
           keeps its value when both exceed 2
  gates  = mode (P+0x34) 4 or 1, or state (P+0x2c) 2: both rails 0, nothing emitted;
           airborne (P+0x454): FUN_005ad4e0 does not run (values held, nothing emitted)

Inputs all come from records N-1 and N; nothing from N+1. The trick multipliers (x5, x5,
x25, which also need an input channel) and the boost (+10 decaying 10/s) are not modelled;
the records where a multiplier's maneuver is set are counted.

The recorder runs the rider with a step h (body+0x80) 1.14..1.42x G_DT (FIELD_MAP.md), so
the heading change per record is larger than it would be at h = G_DT. Both are printed:
'as recorded' (the code's value on these records) and 'h = dt' (the heading change
rescaled by dt/h, the real-time equivalent; inference that live play has h = G_DT).
"""
import math
import os
import struct
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
sys.path.insert(0, os.path.join(HERE, '..', 'wavemesh'))
import dataroot  # noqa: E402
import snapshot  # noqa: E402
from pe import PE, exe_path  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
LANE = os.path.join(REPO, '.superpowers', 'lane')

OUT = []


def say(s, show=True):
    OUT.append(s)
    if show:
        print(s)


def imm_store(pe, va):
    """Decode 'mov dword ptr [abs], imm32' (C7 05 abs imm) at va -> (abs, imm as f32)."""
    b = pe.read(va, 10)
    assert b[0] == 0xC7 and b[1] == 0x05, 'not a mov [abs], imm32 at %x' % va
    a, v = struct.unpack('<II', b[2:10])
    return a, struct.unpack('<f', struct.pack('<I', v))[0]


def static(pe):
    ok = True

    def chk(name, got, want, where):
        nonlocal ok
        good = abs(got - want) <= 1e-6 * max(1.0, abs(want))
        ok &= good
        say('%-4s %-34s %-12.6g (want %g)  %s' % ('ok' if good else 'FAIL', name, got, want, where),
            show=not good)

    f = lambda va: pe.f32(va)[0]  # noqa: E731
    chk('spray base factor', f(0x683f10), 0.025, '0x683f10')
    chk('decel factor (disabled)', f(0x683f14), 0.0, '0x683f14')
    chk('vertical added to side', f(0x683f18), 1.0, '0x683f18 (0x5ad4e0 tail)')
    chk('boost decay /s', f(0x683efc), 10.0, '0x683efc')
    chk('boost value', f(0x683f00), 10.0, '0x683f00 (FUN_005aea70/5aeaa0)')
    chk('flat-sheet |vel|^2 limit', f(0x683f38), 12.0, '0x683f38')
    chk('sheet life', f(0x683f3c), 0.65, '0x683f3c')
    chk('trick mult 0xd1', f(0x683fa8), 5.0, '0x683fa8')
    chk('trick mult 0xce', f(0x683fac), 5.0, '0x683fac')
    chk('trick mult 0xd0', f(0x683fb0), 25.0, '0x683fb0')
    for va, want, name in ((0x5b2002, 0.7, 'base lerp 0x948f54'), (0x5b2016, 2.0, 'rate limit 0x948f5c'),
                           (0x5b2020, 2.0, 'min 0x948f60'), (0x5b202a, 20.0, 'max 0x948f64'),
                           (0x5b2034, 200000.0, 'k 0x948f68'), (0x5b2048, 0.3, 'burst vel 0x948f70')):
        a, v = imm_store(pe, va)
        chk(name, v, want, 'store at %x' % va)
    # Shadow projector: static initializers listed in the CRT table at 0x6590a0.
    for va, want, name in ((0x5c3730, 0.0, 'light eye offset x 0x930d88'),
                           (0x5c373a, -1000.0, 'light eye offset y 0x930d8c'),
                           (0x5c3744, 0.0, 'light eye offset z 0x930d90'),
                           (0x5c3760, 0.0, 'light up x 0x92bc74'),
                           (0x5c376a, 0.0, 'light up y 0x92bc78'),
                           (0x5c3774, -1.0, 'light up z 0x92bc7c')):
        a, v = imm_store(pe, va)
        chk(name, v, want, 'store at %x' % va)
    chk('ortho width = height 0x6846c0', f(0x6846c0), 3.0, '0x6846c0 (FUN_005facc0 -> 0x5c906c ortho)')
    chk('far 0x6846c4', f(0x6846c4), 100000.0, '0x6846c4')
    tbl = struct.unpack('<I', pe.read(0x6590a0, 4))[0]
    good = tbl == 0x5c3720
    ok &= good
    say('%-4s initializer table 0x6590a0 -> %x (want 5c3720, the eye offset init)' %
        ('ok' if good else 'FAIL', tbl), show=not good)
    return ok


def unit(v):
    n = np.linalg.norm(v, axis=-1, keepdims=True)
    return np.where(n > 1e-5, v / np.maximum(n, 1e-30), v)


def load(path):
    hdr, it = snapshot.read(path)
    cols = {k: [] for k in ('dt', 'sx', 'mom', 'wv', 'nrm', 'row0', 'row2', 'h', 'state', 'mode',
                            'air', 'wiped', 'man', 'pos')}
    for r in it:
        if r.flags & snapshot.NO_RIDER or 'body' not in r.regions:
            continue
        p, b = r.regions['player'], r.regions['body']
        cols['dt'].append(r.dt)
        cols['sx'].append(r.stick_x)
        cols['mom'].append(struct.unpack_from('<3f', b, 0x6c))
        cols['h'].append(struct.unpack_from('<f', b, 0x80)[0])
        cols['row0'].append(struct.unpack_from('<3f', b, 0x2c))
        cols['row2'].append(struct.unpack_from('<3f', b, 0x4c))
        cols['pos'].append(struct.unpack_from('<3f', b, 0x20))
        cols['wv'].append(struct.unpack_from('<3f', p, 0xd54))
        cols['nrm'].append(struct.unpack_from('<3f', p, 0xd60))
        cols['state'].append(struct.unpack_from('<I', p, 0x2c)[0])
        cols['mode'].append(struct.unpack_from('<I', p, 0x34)[0])
        cols['air'].append(p[0x454])
        cols['wiped'].append(p[0xd74])
        cols['man'].append(struct.unpack_from('<I', p, 0xdd4)[0])
    return {k: np.array(v, dtype=np.float64) for k, v in cols.items()}


def hz_angle(a, b):
    """Angle (rad) between the horizontal directions of a and b, and the code's dot."""
    ah = a.copy()
    ah[:, 1] = 0
    bh = b.copy()
    bh[:, 1] = 0
    d = np.sum(unit(ah) * unit(bh), axis=1)
    return np.arccos(np.clip(d, -1, 1)), d


def series(c, rescale):
    v = c['mom'] - c['wv']
    n = len(v)
    ang, dot = hz_angle(v[1:], v[:-1])
    dt = c['dt'][1:]
    h = c['h'][1:]
    if rescale:
        ang = ang * np.where(h > 0, dt / np.maximum(h, 1e-9), 1.0)
        dot = np.cos(ang)
    w = np.where(dot > 0, 1 - dot, 0.0)
    nrm = c['nrm'][1:]
    sides = []
    for sgn in (-1.0, 1.0):
        lat = sgn * c['row0'][1:]
        e = np.cross(nrm, lat)
        s = np.cross(e, nrm)
        if sgn < 0:   # the first rail's cross product is normalised (FUN_00406ba0 at 0x5adb70)
            s = np.cross(unit(e), nrm)
        sides.append(s)
    vprev = unit(v[:-1])
    raw = []
    for s in sides:
        g = np.sum(s * vprev, axis=1) > 0
        r = np.where(g & (dt > 0), 0.025 * 200000.0 * w / np.where(dt > 0, dt, 1), 0.0)
        r = np.clip(r, 2.0, 20.0)
        raw.append(r)
    wiped = c['wiped'][1:] != 0
    off = (c['mode'][1:] == 4) | (c['mode'][1:] == 1) | (c['state'][1:] == 2)
    air = c['air'][1:] != 0
    out = np.zeros((n - 1, 2))
    vis = np.zeros((n - 1, 2), dtype=bool)
    prev = [0.0, 0.0]
    for i in range(n - 1):
        if air[i]:
            out[i] = prev
            continue
        if off[i]:
            prev = [0.0, 0.0]
            out[i] = prev
            continue
        cur = []
        for k in range(2):
            x = 0.0 if wiped[i] else raw[k][i]
            d = x - prev[k]
            if abs(d) > 2.0:
                x = prev[k] + (2.0 if d > 0 else -2.0)
            cur.append(x)
        if cur[0] > 2 and cur[1] > 2:
            if cur[0] <= cur[1]:
                cur[0] = 0.0
            else:
                cur[1] = 0.0
        prev = cur
        out[i] = cur
        for k in range(2):
            vel = cur[k] * (sides[k][i] + np.array([0.0, 1.0, 0.0]))
            vis[i, k] = cur[k] != 0 and float(vel @ vel) > 12.0
    rate_v = np.degrees(ang) / np.where(dt > 0, dt, np.inf)   # heading rate the code sees, deg per G_DT second
    # The board's own heading (body row 2), the viewer's current driver.
    bang, _ = hz_angle(c['row2'][1:], c['row2'][:-1])
    if rescale:
        bang = bang * np.where(h > 0, dt / np.maximum(h, 1e-9), 1.0)
    rate_b = np.degrees(bang) / np.where(dt > 0, dt, np.inf)
    return dict(s=out, vis=vis, rate_v=rate_v, rate_b=rate_b, air=air, off=off, wiped=wiped,
                mode=c['mode'][1:], state=c['state'][1:], sx=c['sx'][1:], man=c['man'][1:],
                dt=dt, raw=np.max(np.stack(raw), axis=0))


def report(name, c, first):
    say('')
    say('== %s: %d rider records' % (name, len(c['dt'])))
    for rescale in (False, True):
        tag = 'h = dt' if rescale else 'as recorded'
        r = series(c, rescale)
        ride = (~r['air']) & (~r['off']) & (~r['wiped']) & (r['mode'] == 2) & (r['dt'] > 0)
        smax = r['s'].max(axis=1)
        anyvis = r['vis'].any(axis=1)
        sh = first or not rescale
        say('-- %s: %d ground riding records (mode 2, not airborne, not wiped)' % (tag, ride.sum()), show=sh)
        bins = [0, 5, 12.5, 20, 30, 40, 60, 90, 1e9]
        sb = first and not rescale
        say('   board heading rate deg/s | n     | mean strength | visible sheet | at cap 20', show=sb)
        for lo, hi in zip(bins[:-1], bins[1:]):
            m = ride & (r['rate_b'] >= lo) & (r['rate_b'] < hi)
            if m.sum() == 0:
                continue
            say('   %6.1f .. %-8.1f        | %5d | %13.2f | %12.1f%% | %8.1f%%' % (
                lo, hi if hi < 1e8 else float('inf'), m.sum(), smax[m].mean(),
                100 * anyvis[m].mean(), 100 * (smax[m] >= 19.999).mean()), show=sb)
        st = ride & (r['sx'] == 0) & (r['rate_b'] < 5)
        tu = ride & (np.abs(r['sx']) > 0.5)
        say('   straight (stick 0, board < 5 deg/s): n %d, visible %.1f%%, mean %.2f' % (
            st.sum(), 100 * anyvis[st].mean() if st.sum() else 0, smax[st].mean() if st.sum() else 0), show=sh)
        say('   stick held (|stick_x| > 0.5): n %d, visible %.1f%%, mean %.2f, at cap %.1f%%' % (
            tu.sum(), 100 * anyvis[tu].mean() if tu.sum() else 0, smax[tu].mean() if tu.sum() else 0,
            100 * (smax[tu] >= 19.999).mean() if tu.sum() else 0), show=sh)
        rv, rb = r['rate_v'][ride], r['rate_b'][ride]
        cc = np.corrcoef(rv, rb)[0, 1] if ride.sum() > 2 else float('nan')
        say('   velocity heading vs board heading rate: corr %.3f, median |diff| %.1f deg/s, '
            'p90 %.1f' % (cc, np.median(np.abs(rv - rb)), np.percentile(np.abs(rv - rb), 90)), show=not rescale)
        q = np.percentile(r['rate_v'][ride], [10, 50, 90, 99])
        say('   velocity heading rate deciles 10/50/90/99: %.1f %.1f %.1f %.1f deg/s' % tuple(q), show=not rescale)
        gate_prone = r['off'] & (r['mode'] == 4)
        say('   mode 4 (prone, incl. the climb back on after a respawn): %d records, max strength %.1f, '
            'visible %d' % (gate_prone.sum(), smax[gate_prone].max() if gate_prone.sum() else 0,
                            anyvis[gate_prone].sum()), show=not rescale)
        wm = r['wiped'] & ~r['air']
        say('   wiped (P+0xd74 set): %d records, visible %d (the history only takes an entry on a '
            'new wake record)' % (wm.sum(), anyvis[wm].sum()), show=False)
        say('   airborne: %d records (no history entries; held values)' % r['air'].sum(), show=False)
        trick = np.isin(r['man'], (15, 4, 5, 7)) & ride
        say('   records whose maneuver could take a trick multiplier (15, 4, 5, 7): %d' % trick.sum(), show=False)


def main(argv):
    pe = PE(exe_path())
    ok = static(pe)
    say('static constants: %s' % ('all match' if ok else 'MISMATCH'))
    snaps = argv or ['fm_ride.snap']
    for j, s in enumerate(snaps):
        p = s if os.path.isabs(s) else os.path.join(dataroot.snap_dir(), s)
        if not os.path.exists(p):
            dataroot.skip('recording %s not found' % p)
            continue
        report(os.path.basename(p), load(p), j == 0)
    os.makedirs(LANE, exist_ok=True)
    with open(os.path.join(LANE, 'spray.txt'), 'w') as f:
        f.write('\n'.join(OUT) + '\n')
    print('detail: %s' % os.path.join(LANE, 'spray.txt'))
    if not ok:
        sys.exit(1)


if __name__ == '__main__':
    main(sys.argv[1:])
