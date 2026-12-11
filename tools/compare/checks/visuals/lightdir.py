"""Where each SCN directional light comes from, as the game computes it (VISUALS.md 7.5).

usage: python lightdir.py [BEACH..]      (default: every beach stash)

The SCN `po` record's 12 floats f[0..11] fill a D3D row-vector matrix column by
column: M[r][c] = f[4c + r] (FUN_0051cda0 0x51d6aa..0x51d708), so row r is
(f[r], f[4+r], f[8+r]). FUN_00526c90 queues a directional light with direction
-(row 1) of the light's world matrix (0x527496..0x5274d9), and the shader lights a
normal n by max(n . row1, 0). So the unit vector toward the light is

    T = (f[1], f[5], f[9])        travel direction D = -T

The viewer's guess was D' = (-c.x, c.y, -c.z) with c = (f[2], f[6], f[10]),
i.e. toward-light T' = (c.x, -c.y, c.z). This prints, per type-2 light, the
elevation of T and of T' (degrees above the horizon, y up) and the angle between
them, and any SCN that uses `lookat`. Static data only. At most 30 lines; full table in --out FILE.
"""
import glob
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
import st2  # noqa: E402
import dataroot  # noqa: E402
from skytable import scn_entities, toks  # noqa: E402


def unit(v):
    n = math.sqrt(sum(x * x for x in v)) or 1.0
    return [x / n for x in v]


def elev(v):
    return math.degrees(math.asin(max(-1.0, min(1.0, unit(v)[1]))))


def lights(path):
    out = []
    with st2.Stash(path) as st:
        scn = [e.name for e in st.entries if e.name.endswith('.SCN')]
        if not scn:
            return out
        text = st.read(st.find(scn[0])).decode('latin-1')
        if 'lookat' in toks(text):
            out.append(('lookat', None, None, None))
        for name, _k, m, light, _s in scn_entities(text):
            if light is None or str(light.get('type')) != '2' or m is None:
                continue
            t = unit([m[1], m[5], m[9]])                 # game: toward the light
            g = unit([m[2], -m[6], m[10]])               # the viewer's guess, toward the light
            ang = math.degrees(math.acos(max(-1.0, min(1.0, sum(a * b for a, b in zip(t, g))))))
            out.append((name, t, g, ang))
    return out


def main(argv):
    out = None
    if argv[:1] == ['--out']:
        out, argv = argv[1], argv[2:]
    root = os.path.join(dataroot.game(), 'Data', 'BEACHES')
    paths = ([os.path.join(root, a.upper() + '.ST2') for a in argv] if argv
             else sorted(glob.glob(os.path.join(root, '*.ST2'))))
    lines = ['%-9s %-10s %-8s %-8s %s' % ('beach', 'light', 'elev T', "elev T'", "angle T,T'")]
    below, far, lookat = [], [], []
    for p in paths:
        b = os.path.basename(p)[:-4].upper()
        for name, t, g, ang in lights(p):
            if t is None:
                lookat.append(b)
                continue
            lines.append('%-9s %-10s %7.1f  %7.1f  %7.1f' % (b, name[:10], elev(t), elev(g), ang))
            if t[1] < 0:
                below.append(b)
            if ang > 30:
                far.append(b)
    lines.append('T below horizon: %s' % (' '.join(below) or 'none'))
    lines.append('SCN with a lookat record: %s' % (' '.join(lookat) or 'none'))
    lines.append("guess off by >30 deg: %s" % (' '.join(far) or 'none'))
    if out:
        with open(out, 'w') as f:
            f.write('\n'.join(lines) + '\n')
    for ln in lines[:29] + lines[-3:] if len(lines) > 32 else lines:
        print(ln)


if __name__ == '__main__':
    main(sys.argv[1:])
