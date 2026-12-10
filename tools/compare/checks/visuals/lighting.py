"""Rider lighting per beach as the game's vertex/pixel shaders combine it.

usage: python lighting.py [--out FILE] [BEACH ...]   (default: every Data/BEACHES/*.ST2)
Prints at most 40 lines (one per beach); --out writes the same table to FILE.

Model (VISUALS.md section 7; every step has an address there):
  A  = clamp(TER ambient + BEACHDATA col84/256, 0, 1)            FUN_0055cc20, FUN_00545a40
       tint = A * entity colour (0x1cc, taken as white here)    FUN_00420ef0
  S  = sum of SCN type-2 light colours * BEACHDATA col86          FUN_0051cda0
  VS : r11 = v1*tint + sum S*max(N.-L, 0);  oD0 = 0.5*r11          vsf_light_*, FUN_006003d0
       oD0 clamped to [0,1] by the D3D8 colour interpolator
  PS : r0 = 2 * tex * oD0  ("tex t0 / mul_x2 r0.rgb, t0, v0")      0x69c7ac
  so lit(ndl) = min(A + S*ndl, 2) * tex   (then the [0,1] framebuffer clamp)
Columns: A (shadow side, ndl=0), lit = min(A+S, 2) at ndl=1, and ratio A/lit per channel,
and the ndl at which the first channel reaches the 2.0 ceiling.
Vertex colour v1 is taken as 1. Night beaches use the same path.
"""
import glob
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
import st2  # noqa: E402
import dataroot  # noqa: E402
from skytable import toks, scn_entities  # noqa: E402
from beachcols import rows  # noqa: E402


def beach(path, c84, c86):
    amb, sun = None, [0.0, 0.0, 0.0]
    with st2.Stash(path) as st:
        names = {e.name for e in st.entries}
        ter = [n for n in names if n.endswith('.TER')]
        scn = [n for n in names if n.endswith('.SCN')]
        if ter:
            tk = toks(st.read(st.find(ter[0])).decode('latin-1'))
            for k, w in enumerate(tk):
                if w == 'ambient' and amb is None:
                    amb = [float(x) for x in tk[k + 1:k + 4]]
        if scn:
            for _n, _k, _m, light, _s in scn_entities(st.read(st.find(scn[0])).decode('latin-1')):
                if light is not None and str(light.get('type')) == '2':
                    for i, c in enumerate(light.get('color', [])[:3]):
                        sun[i] += float(c) * c86
    if amb is None:
        return None
    a = [min(max(x + c84 / 256.0, 0.0), 1.0) for x in amb]
    lit = [min(x + s, 2.0) for x, s in zip(a, sun)]
    ratio = [x / l if l > 0 else 0.0 for x, l in zip(a, lit)]
    sat = [((2.0 - x) / s) if s > 0 and x + s > 2.0 else None for x, s in zip(a, sun)]
    sat = [x for x in sat if x is not None]
    return a, sun, lit, ratio, (min(sat) if sat else None)


def main(argv):
    out = None
    if argv[:1] == ['--out']:
        out, argv = argv[1], argv[2:]
    bd = {f[2][:8].upper(): f for f in rows()}
    if argv:
        paths = [os.path.join(dataroot.game(), 'Data', 'BEACHES', a.upper() + '.ST2') for a in argv]
    else:
        paths = sorted(glob.glob(os.path.join(dataroot.game(), 'Data', 'BEACHES', '*.ST2')))
    lines = ['%-9s %-17s %-17s %-17s %-17s %s' % ('beach', 'A (ndl=0)', 'S (sun*c86)', 'lit (ndl=1)',
                                                   'ratio A/lit', 'ndl@2.0')]
    for p in paths:
        b = os.path.basename(p)[:-4].upper()
        f = bd.get(b[:8])
        c84 = float(f[84]) if f else 10.0
        c86 = float(f[86]) if f else 0.75
        r = beach(p, c84, c86)
        if r is None:
            continue
        a, s, lit, ratio, sat = r
        fm = lambda v: ' '.join('%5.2f' % x for x in v)  # noqa: E731
        lines.append('%-9s %-17s %-17s %-17s %-17s %s' % (b[:9], fm(a), fm(s), fm(lit), fm(ratio),
                                                          '%.2f' % sat if sat is not None else '-'))
    if out:
        open(out, 'w').write('\n'.join(lines) + '\n')
    for ln in lines[:40]:
        print(ln)


if __name__ == '__main__':
    main(sys.argv[1:])
