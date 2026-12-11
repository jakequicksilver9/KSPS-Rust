"""Check the duck dive's ratio from the break-segment table (DUCK.md).

For every recorded pair N -> N+1 with state 0x47 at both ends (grounded,
consecutive), predict momentum(N+1) with limits_model (LIMITS.md 2.3), the
ratio r = clamp(FUN_004d9ad0(0, 0, 1e6), 0, 0.8) computed from the table the
duck probe rebuilds (probe/, DUCK.md sections 3-5), and count the pairs within
1e-4 of the recorded momentum (the threshold of checks/check_duck.py).

The ratio (FUN_004d9ad0, 0x4d9ad0):
    list   = 2 if n2 != 0 else 1                  ([0x90ce5c] selects)
    S      = 2.1 * |marker(0xc).x - marker(0x16).x|  (0x66a020; FUN_005c2470)
    r      = 1; for each segment (a.x, b.x) of the list, in order:
               a.x <= x <= b.x  -> return a value <= 0 (r = 0 after the clamp)
               else r = min(r, |a.x - x| / S, |x - b.x| / S)
    x      = the rider node's world x (P+0xe18 matrix +0x4c, translation +0x30)

Timing hypotheses (which record each table input comes from):
    A  (account)  segment ends from record N (the draw after record N writes
                  them, FUN_005c07b0), segment count and list selector from
                  N+1 (the tick FUN_005bcfe0 runs before the rider), markers
                  from N+1, x from N (the node before this frame's board
                  update). Stale ends: an index past record N's count keeps the
                  last value drawn.
    L  (no wave2) what a port can rebuild when the record has no wave2: the
                  render columns as tick N+1 makes them (FUN_005bf230 from
                  record N's wave words and body x, here read from record
                  N+1's wave2), the segments from record N's wave globals at
                  those columns, the ends at those columns; count, selector
                  and markers as in A.
    P             A's segment indices with the ends read at record N+1's
                  columns (isolates the one-tick column lag of L).
    N1            every table input from record N+1.
    N0            every table input from record N.
    0.8           the old constant (check_duck.py's baseline).

Inputs from record N: rider state, node, segment ends (A). From record N+1:
stick, h, WAVEDATA, grid box, segment count/selector and markers (A); the
query outputs limits_model reads from N+1 (solved point, normal, zone) are
ORACLE-FED as in check_duck.py and are not what this check is about.
Nothing is fitted.

usage: python check_ratio.py [stems...]   (default: DEFAULT below, the
       recordings with wave2 and 0x47 pairs). A missing table is built first
       with the probe (cargo run --release --manifest-path probe/Cargo.toml --
       <lane>/duck <snaps>). Detail: .superpowers/lane/duck/ratio_detail.txt
"""
import collections
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402
import numpy as np  # noqa: E402

WT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
LANE = os.path.join(WT, ".superpowers", "lane", "duck")
SPAN = 2.0999999046325684   # [0x66a020]
CLAMP = 0.800000011920929   # the caller's clamp, f32 0.8
TOL = 1e-4
DEFAULT = ["query_sebastian_1", "query_trestles_1", "query_wavehouse_1", "query_wavehouse_2",
           "plan5_bog30_sebastian_1", "plan5_bog30_sebastian_2"]


def build_tables(stems):
    """Run the probe for the stems whose table is missing."""
    missing = [s for s in stems if not os.path.exists(os.path.join(LANE, s + ".tsv"))]
    if not missing:
        return
    snaps = [s if os.path.exists(s) else os.path.join(lm.SNAPS, s + ".snap") for s in missing]
    snaps = [s for s in snaps if os.path.exists(s)]
    if not snaps:
        return
    os.makedirs(LANE, exist_ok=True)
    man = os.path.join(HERE, "probe", "Cargo.toml")
    subprocess.run(["cargo", "run", "-q", "--release", "--manifest-path", man, "--", LANE] + snaps,
                   check=True)


def read_table(path):
    """k -> (n = [n0, n1, n2], ends = [[(a, b), ...] x3],
    idx = [[(start, end), ...] x3], cols = the 51 render columns,
    late = the ends from record k-1's wave globals and record k's columns)."""
    out = {}
    with open(path) as f:
        next(f)
        for line in f:
            p = line.rstrip("\n").split("\t")
            k = int(p[0])
            n = [int(p[3]), int(p[4]), int(p[5])]
            pairs = lambda col, ty: [] if col == "-" else [tuple(ty(v) for v in s.split(":"))
                                                            for s in col.split(",")]
            idx = [pairs(c, int) for c in p[6:9]]
            ends = [pairs(c, float) for c in p[9:12]]
            cols = [float(v) for v in p[15].split(",")]
            late = [pairs(c, float) for c in p[16:19]]
            out[k] = (n, ends, idx, cols, late)
    return out


def ratio(x, ends, n, S):
    """FUN_004d9ad0 with the caller's clamp."""
    inv = 1.0 / S
    r = 1.0
    for i in range(n):
        if i >= len(ends) or ends[i] is None:
            continue
        a, b = ends[i]
        if a <= x <= b:
            return 0.0
        r = min(r, abs(a - x) * inv, abs(x - b) * inv)
    return min(max(r, 0.0), CLAMP)


def speed_err(p, o):
    sp, so = float(np.linalg.norm(p)), float(np.linalg.norm(o))
    return abs(sp - so) / so if so > 0 else 0.0


def momentum(rec, k, beach, r):
    s = lm.State(rec, k)
    o = lm.State(rec, k + 1)
    h = float(rec.H[k + 1, 2])
    lm.handler(s, float(rec.H[k + 1, 4]), float(rec.H[k + 1, 5]), h, beach, [])
    s.pos = s.pos + h * s.mom / s.mass
    bx = rec.box(k + 1)
    ctx = dict(ratio=r, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
    lm.board_general(s, o, h, beach, lm.markers(rec, k), rec.box(k), [], ctx)
    return lm.vmax(s.mom, o.mom), speed_err(s.mom, o.mom), ctx.get("side")


def main(argv):
    stems = argv or DEFAULT
    build_tables(stems)
    tot = collections.Counter()
    sperr = {}
    detail = []
    for name, rec in lm.recordings(stems):
        tpath = os.path.join(LANE, name + ".tsv")
        if not os.path.exists(tpath):
            continue
        tab = read_table(tpath)
        beach = lm.beach_constants(rec.beach)
        drawn = [[None, None], [None, None], [None, None]]   # ends as last drawn
        drawn_p = [[None, None], [None, None], [None, None]]  # the same with cols of k+1
        for k in range(len(rec.st) - 1):
            # The draw after record k (the ends the step k -> k+1 reads).
            if k in tab:
                n, ends, idx = tab[k][:3]
                nxt = tab.get(k + 1)
                for c in range(3):
                    for i in range(min(n[c], 2)):
                        drawn[c][i] = ends[c][i]
                        if nxt is not None:
                            st, en = idx[c][i]
                            cl = nxt[3]
                            drawn_p[c][i] = (cl[st] if 0 <= st <= 50 else float("nan"),
                                             cl[en] if 0 <= en <= 50 else float("nan"))
            if not (rec.st[k] == 0x47 and rec.st[k + 1] == 0x47 and rec.frame_ok(k)):
                continue
            if k not in tab or (k + 1) not in tab:
                tot[(name, "no table")] += 1
                continue
            s0 = lm.State(rec, k)
            if s0.air or lm.State(rec, k + 1).air:
                continue
            x = float(s0.node_t[0])
            x1 = float(lm.State(rec, k + 1).node_t[0])
            n_n, e_n = tab[k][:2]
            n_1, e_1 = tab[k + 1][:2]
            S1 = SPAN * abs(rec.marker(0xc, k + 1)[0] - rec.marker(0x16, k + 1)[0])
            S0 = SPAN * abs(rec.marker(0xc, k)[0] - rec.marker(0x16, k)[0])
            c1 = 2 if n_1[2] else 1
            c0 = 2 if n_n[2] else 1
            hyp = {
                "A": ratio(x, drawn[c1], n_1[c1], S1),
                "N1": ratio(x1, e_1[c1], n_1[c1], S1),
                "N0": ratio(x, e_n[c0], n_n[c0], S0),
                "P": ratio(x, drawn_p[c1], n_1[c1], S1),
                "L": ratio(x, tab[k + 1][4][c1], n_1[c1], S1),
                "0.8": CLAMP,
            }
            side = None
            row = []
            for key, r in hyp.items():
                e, se, side = momentum(rec, k, beach, r)
                for nm in (name, "all"):
                    tot[(nm, key, "pairs")] += 1
                    tot[(nm, key, "ok")] += e < TOL
                    sperr.setdefault((nm, key), []).append(se)
                row.append("%s r %.4f err %.1e" % (key, r, e))
            tot[(name, "count changed")] += n_n[c1] != n_1[c1] or c0 != c1
            tot[(name, "side", side)] += 1
            detail.append("%s k=%d frame %d x %.3f list %d n %d S %.3f | %s"
                          % (name, k, rec.H[k, 0], x, c1, n_1[c1], S1, " | ".join(row)))
    os.makedirs(LANE, exist_ok=True)
    with open(os.path.join(LANE, "ratio_detail.txt"), "w") as f:
        f.write("\n".join(detail) + "\n")
    names = sorted({k[0] for k in tot if len(k) == 3 and k[2] == "pairs"}, key=lambda s: (s == "all", s))
    keys = ["A", "N0", "L", "P", "N1", "0.8"]
    print("0x47 -> 0x47 pairs within %.0e of the recorded momentum, by ratio source" % TOL)
    print("%-24s %6s" % ("file", "pairs") + "".join("%8s" % k for k in keys) + "  table count changed")
    for nm in names:
        p = tot[(nm, "A", "pairs")]
        print("%-24s %6d" % (nm, p) + "".join("%8d" % tot[(nm, k, "ok")] for k in keys)
              + "  %d" % tot[(nm, "count changed")])
    print("speed p95 (relative), all files: " + "  ".join(
        "%s %.2e" % (k, float(np.percentile(sperr[("all", k)], 95))) for k in keys if ("all", k) in sperr))
    sides = collections.Counter()
    for key, v in tot.items():
        if len(key) == 3 and key[1] == "side":
            sides[key[2]] += v
    print("sides (3(1-r) behind marker 0x11, 6 ahead):", dict(sides))
    nt = sum(v for k, v in tot.items() if len(k) == 2 and k[1] == "no table")
    if nt:
        print("pairs without a table (no wave2):", nt)
    print("detail:", os.path.join(LANE, "ratio_detail.txt"))


if __name__ == "__main__":
    main(sys.argv[1:])
