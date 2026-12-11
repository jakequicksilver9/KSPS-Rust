"""The rider node against the board node, record by record: live play keeps
node = board_t + board_row1 * 0.61922 (ride.rs RIDER_NODE_UP). For each 0x57/0x59
pair in the probe's list (small_tests::probe_0x57_0x59_pos lines '<file>
<frame N+1> <state> <pos_err>'), the deviation of records N and N+1 from that rule,
split by whether the step's position error exceeds 0.02."""
import collections, os, sys
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(os.path.dirname(HERE)))
import dataroot, snapshot  # noqa

rows = [l.split() for l in open(sys.argv[1])]
want = collections.defaultdict(dict)
for f, fr, st, e in rows:
    want[f][int(fr)] = float(e)
TH = 0.02
for f, frames in sorted(want.items()):
    header, recs = snapshot.read(os.path.join(dataroot.snap_dir(), f))
    c = collections.Counter()
    dev_of = {}
    for r in recs:
        if (r.frame not in frames and r.frame + 1 not in frames) or not r.regions:
            continue
        g = r.regions
        node = np.frombuffer(g["node"], "<f4", 16)
        b = np.frombuffer(g["node2"], "<f4", 16)
        rule = b[12:15] + b[4:7] * np.float32(0.61922)
        dev_of[r.frame] = float(np.linalg.norm(node[12:15] - rule))
    for fr, e in frames.items():
        dn, dn1 = dev_of.get(fr - 1, 0.0), dev_of.get(fr, 0.0)
        c[("bad" if e > TH else "ok", "N off" if dn > TH else "N on", "N+1 off" if dn1 > TH else "N+1 on")] += 1
    print(f, dict(c), flush=True)
