"""The pier queries' points (LEVEL_BRANCHES.md 6.5, plan 11 B6).

Reads the live pier logs (captures/compare/live/b4-pier/{a1,p1,f1}.csv) with
their recordings (plan11_b4_pier_{a1,p1,f1}.snap, same record numbers) and
fits the model's world translation m (*(P+0xe1c)+0x4c -> +0x30, CSV m_x..m_z)
against the P+8 node (the recording's `node` region: rows at 0, translation at
48): m - P8 in the node's rows, and m - body in the body's rows. Then, over the
first 60 recordings with a `node2` region, checks the two port rules for the
model's translation against the recorded `node2` translation on every
not-wiped record: the body rule (ride.rs body_node_t) and the rider-node rule
(ride.rs model_t: P8 less RIDER_NODE_UP along node row 1).

Usage: py node_fit.py      (prints at most 40 lines; exit 1 if a check fails)
"""
import collections
import csv
import glob
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))
import snapshot  # noqa: E402

CAP = os.environ.get('KSPS_CAPTURES') or 'C:/Projs/KSPS/captures'
COMPARE = os.path.join(CAP, 'compare')
RIDER_NODE_UP = 0.61922
RIDING = ('4a', '1c', '32', '3d', '24', '2', '4', '5', '6')


def f3(b, o):
    return struct.unpack_from('<3f', b, o)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


ok = True
up, fwd, side, body_up, body_fwd = [], [], [], [], []
for tag in ('a1', 'p1', 'f1'):
    _, recs = snapshot.read(os.path.join(COMPARE, 'plan11_b4_pier_%s.snap' % tag))
    recs = list(recs)
    rows = list(csv.reader(l for l in open(os.path.join(COMPARE, 'live', 'b4-pier', tag + '.csv')) if not l.startswith('#')))
    ix = {k: i for i, k in enumerate(rows[0])}
    for r in rows[1:]:
        rec = recs[int(r[ix['rec']])]
        if rec.frame != int(r[ix['frame']]):
            print('FAIL %s rec %s: frame mismatch' % (tag, r[ix['rec']]))
            ok = False
            continue
        if r[ix['state']] not in RIDING:
            continue
        node, body = rec.regions['node'], rec.regions['body']
        rot = [f3(node, 16 * i) for i in range(3)]
        p8 = f3(node, 48)
        m = [float(r[ix[k]]) for k in ('m_x', 'm_y', 'm_z')]
        d = [m[i] - p8[i] for i in range(3)]
        side.append(dot(d, rot[0]))
        up.append(dot(d, rot[1]))
        fwd.append(dot(d, rot[2]))
        bp, br = f3(body, 32), [f3(body, 44 + 16 * i) for i in range(3)]
        db = [m[i] - bp[i] for i in range(3)]
        body_up.append(dot(db, br[1]))
        body_fwd.append(dot(db, br[2]))


def span(name, v, want, tol):
    global ok
    mu = sum(v) / len(v)
    good = all(abs(x - want) <= tol for x in v)
    ok &= good
    print('%s %s: n %d mean %.5f range %.4f..%.4f (want %.5f +- %.4f)'
          % ('ok  ' if good else 'FAIL', name, len(v), mu, min(v), max(v), want, tol))


# The CSV prints 3 decimals: 0.0005 per coordinate, about 0.0009 in a row.
span('m - P8 along node row 1 (FITTED -RIDER_NODE_UP)', up, -RIDER_NODE_UP, 0.001)
span('m - P8 along node row 0', side, 0.0, 0.001)
span('m - P8 along node row 2', fwd, 0.0, 0.001)
span('m - body along body row 1 (NODE_UP)', body_up, 0.1, 0.001)
span('m - body along body row 2 (NODE_FORWARD)', body_fwd, 0.2, 0.001)

agg = collections.defaultdict(lambda: [0, 0.0, 0.0])
files = sorted(glob.glob(os.path.join(COMPARE, '*.snap')))[:60]
for fn in files:
    try:
        h, recs = snapshot.read(fn)
    except Exception:
        continue
    if 'node2' not in [r['name'] for r in h['regions']]:
        continue
    for rec in recs:
        g = rec.regions
        if not g or g['player'][0xd74] != 0:
            continue
        pl = g['player']
        air, steer = pl[0x454], struct.unpack_from('<I', pl, 0xd14)[0]
        node = g['node']
        rot = [f3(node, 16 * i) for i in range(3)]
        p8, n2 = f3(node, 48), f3(g['node2'], 48)
        a = [p8[i] - RIDER_NODE_UP * rot[1][i] for i in range(3)]
        bp, br = f3(g['body'], 32), [f3(g['body'], 44 + 16 * i) for i in range(3)]
        b = list(bp) if steer == 8 or (steer == 2 and not air) else [bp[i] + 0.1 * br[1][i] + 0.2 * br[2][i] for i in range(3)]
        s = agg[air]
        s[0] += 1
        s[1] = max(s[1], max(abs(a[i] - n2[i]) for i in range(3)))
        s[2] = max(s[2], max(abs(b[i] - n2[i]) for i in range(3)))
for air, (n, ea, eb) in sorted(agg.items()):
    good_b = eb < 1e-3
    good_a = ea < 1e-3 if air else True
    ok &= good_a and good_b
    print('%s %s records %d: max |model_t - node2| %.4f, max |board_node_t - node2| %.4f'
          % ('ok  ' if good_a and good_b else 'FAIL', 'airborne' if air else 'grounded', n, ea, eb))
print('all checks hold' if ok else 'a check failed')
sys.exit(0 if ok else 1)
