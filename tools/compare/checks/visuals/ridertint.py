"""Rider sun term in game mode: which model fits a measured rider skin mean (VISUALS.md 7.4).

usage: python ridertint.py BEACH SURFER R G B
  BEACH  stem under Data/BEACHES (e.g. SEBASTIA); A and S come from lighting.py's model
  SURFER stem under Data/SURFERS (e.g. KELLYSLA); skin texel mean from its *_T_*, *HAND* DDS
  R G B  measured mean skin colour of the rider in the real game (0..255)

Both models are linear in ndl below the 2.0 ceiling, so the mean colour over the visible
skin is  tex * f(nbar)  with nbar the mean of max(N.-L, 0). Per channel the script solves
for the nbar that reproduces the measured mean:
  old (7.1):  f = min(A + S*nbar, 2)
  new (7.4):  f = A * (1 + S*nbar)          (S scaled by the player's ambient, 0x5272b2)
A model that is right gives one nbar for all three channels. Prints at most 8 lines.
"""
import io
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..'))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
import st2  # noqa: E402
import dataroot  # noqa: E402
from beachcols import rows  # noqa: E402
from lighting import beach  # noqa: E402


def skin_mean(surfer):
    from PIL import Image
    p = os.path.join(dataroot.game(), 'Data', 'SURFERS', surfer.upper() + '.ST2')
    acc, n = [0, 0, 0], 0
    with st2.Stash(p) as st:
        for e in st.entries:
            u = e.name.upper()
            if not u.endswith('.DDS') or not ('_T_' in u or 'HAND' in u):
                continue
            im = Image.open(io.BytesIO(st.read(st.find(e.name)))).convert('RGB')
            for q in im.getdata():
                if q[0] > q[1] > q[2] and q[0] - q[2] > 40:   # skin-like texels only
                    acc = [a + c for a, c in zip(acc, q)]
                    n += 1
    return [a / n / 255.0 for a in acc]


def main(argv):
    if len(argv) != 5:
        print(__doc__)
        return
    b, s = argv[0].upper(), argv[1]
    real = [float(x) / 255.0 for x in argv[2:5]]
    f = {r[2][:8].upper(): r for r in rows()}.get(b[:8])
    c84 = float(f[84]) if f else 10.0
    c86 = float(f[86]) if f else 0.75
    a, sun, _lit, _r, _s = beach(os.path.join(dataroot.game(), 'Data', 'BEACHES', b + '.ST2'), c84, c86)
    t = skin_mean(s)
    need = [r / x for r, x in zip(real, t)]           # mean lighting factor per channel
    old = [(k - ai) / si for k, ai, si in zip(need, a, sun)]
    new = [(k / ai - 1.0) / si for k, ai, si in zip(need, a, sun)]
    fm = lambda v, p='%.3f': ' '.join(p % x for x in v)  # noqa: E731
    print('A %s   S %s   skin texel %s' % (fm(a), fm(sun), fm([x * 255 for x in t], '%.0f')))
    print('mean factor needed      %s' % fm(need))
    print('old 7.1 nbar per channel %s   spread %.3f' % (fm(old), max(old) - min(old)))
    print('new 7.4 nbar per channel %s   spread %.3f' % (fm(new), max(new) - min(new)))
    nb = sum(new) / 3.0
    pred = [255 * x * ai * (1 + si * nb) for x, ai, si in zip(t, a, sun)]
    print('new 7.4 at nbar %.3f (FITTED): %s  vs real %s' % (nb, fm(pred, '%.0f'), ' '.join(argv[2:5])))
    nbo = sum(old) / 3.0
    pred = [255 * x * min(ai + si * nbo, 2.0) for x, ai, si in zip(t, a, sun)]
    print('old 7.1 at nbar %.3f (FITTED): %s' % (nbo, fm(pred, '%.0f')))


if __name__ == '__main__':
    main(sys.argv[1:])
