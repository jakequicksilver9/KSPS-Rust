"""Check the duck dive's momentum (state 0x47, LIMITS.md section 2.3).

For every recorded pair N -> N+1 with state 0x47 at both ends (consecutive,
not airborne), limits_model.step predicts momentum(N+1) with no free
parameter:
    vx: momentum(N).x -+ 12h by the node's world z-axis x (record N's node2),
        clamped to +-10;
    vy: kept;
    vz: 3 dz (1 - r) or 6 dz by the side of marker 0x11 and the break flag,
        dz = min(lerp(WAVEDATA +0x1d0, +0x1dc) - local.z, 1.9);
    then projected onto record N+1's normal at constant speed.
r = clamp(FUN_004d9ad0(), 0, 0.8) needs the break-segment table 0x90cd2c,
which is built at run time and is not in the snapshot; it is taken as 0.8,
its value whenever the rider is at least 0.8 of the normalising span from
every segment end (LIMITS.md section 2.3). Pairs that miss are listed; so
are all pairs on the 6 dz side ("ahead").

Oracle-fed: record N+1's solved point (the placement), normal, zone.

Usage: python check_duck.py [files...] [--cache DIR]
"""
import collections
import sys

import limits_model as lm


def implied_ratio(rec, k, beach, o):
    """The r that would make the step agree (a diagnostic, not a prediction)."""
    best = (1e9, None)
    for i in range(-100, 1001):
        r = i / 1000.0
        s = lm.State(rec, k)
        lm.handler(s, float(rec.H[k + 1, 4]), float(rec.H[k + 1, 5]), float(rec.H[k + 1, 2]), beach, [])
        h = float(rec.H[k + 1, 2])
        s.pos = s.pos + h * s.mom / s.mass
        bx = rec.box(k + 1)
        ctx = dict(ratio=r, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
        lm.board_general(s, o, h, beach, lm.markers(rec, k), rec.box(k), [], ctx)
        e = lm.vmax(s.mom, o.mom)
        if e < best[0]:
            best = (e, r)
    return best[1], best[0]


def main(argv):
    tot = collections.Counter(); worst = collections.defaultdict(float); rs = []
    for name, rec in lm.recordings(argv):
        beach = lm.beach_constants(rec.beach)
        for k in range(len(rec.st) - 1):
            if not (rec.st[k] == 0x47 and rec.st[k + 1] == 0x47 and rec.frame_ok(k)):
                continue
            s0 = lm.State(rec, k)
            if s0.air:
                continue
            notes = []
            p, o, ev = lm.step(rec, k, notes=notes, beach=beach)
            if o.air:
                tot["airborne N+1"] += 1; continue
            # which side: recompute from record N (the model stores it in ctx only)
            m11 = rec.marker(0x11, k)[0]; x = s0.node_t[0]; flag = beach["breaks"]
            side = "3(1-r)" if ((x < m11 and flag) or (x > m11 and not flag)) else "6 (ahead)"
            e = lm.vmax(p.mom, o.mom)
            tot[(name, side)] += 1; worst[(name, side)] = max(worst[(name, side)], e)
            if e >= 1e-4:
                tot[(name, side, "miss")] += 1
            r_fit = ""
            if e >= 1e-4:
                r_fit = " implied r %.4f (err %.1e)" % implied_ratio(rec, k, beach, o)
                rs.append(float(r_fit.split()[2]))
            if e >= 1e-4 or side.startswith("6"):
                print("%s k=%d frame %d side %s node x %.3f marker11 x %.3f predicted %s recorded %s err %.1e%s"
                      % (name, k, rec.H[k, 0], side, x, m11, p.mom.round(6), o.mom.round(6), e, r_fit))
    if rs:
        print("implied r on the misses: min %.3f median %.3f max %.3f (n %d)"
              % (min(rs), sorted(rs)[len(rs) // 2], max(rs), len(rs)))
    for key in sorted(tot, key=str):
        print(key, tot[key], "max err %.1e" % worst[key] if key in worst else "")


if __name__ == "__main__":
    main(sys.argv[1:])
