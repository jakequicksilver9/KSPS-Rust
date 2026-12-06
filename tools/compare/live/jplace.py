"""J from placed starts in chosen zones (plan 5 carried: lane B's J-turn
releases in zones 0, 0xc, 7, 0x10, 8, 2, 0xf; lane C's J held along +z in
zones 0/5/0xc).

Starts: riding, grounded records of THIS game session (coverage_real.place
refuses another) whose zone is in --zones. Each trial writes one back
(recorded, WRITTEN), then either (jturn) holds a random arrow + J for 4-30
frames and releases, or (jup) holds J while steering the nose to +z (yaw
pi/2) for 4-30 frames and releases; then --after more records.

python3 jplace.py --src F.snap... --out NAME --zones 0,7,8 --trials 100 [--kind jturn|jup|both]
"""
import argparse
import math
import os
import random
import struct

import common
import coverage_real
import snapshot

ap = argparse.ArgumentParser()
ap.add_argument("--src", nargs="*", default=[])
ap.add_argument("--live-starts", type=int, default=0,
                help="also collect this many starts live, riding with the feedback steer")
ap.add_argument("--x-min", type=float, default=-1.0)
ap.add_argument("--x-max", type=float, default=20.0)
ap.add_argument("--z-target", type=float, default=5.8)
ap.add_argument("--max-ride", type=int, default=40000)
ap.add_argument("--out", required=True)
ap.add_argument("--zones", required=True)
ap.add_argument("--trials", type=int, default=100)
ap.add_argument("--kind", default="both")
ap.add_argument("--after", type=int, default=20)
ap.add_argument("--seed", type=int, default=1)
a = ap.parse_args()
zones = {int(z, 0) for z in a.zones.split(",")}
rng = random.Random(a.seed)

starts = []
for src in a.src:
    _, recs = snapshot.read(os.path.join(common.CAPTURES, src))
    for r in recs:
        if r.flags & snapshot.NO_RIDER:
            continue
        p = coverage_real.regions_of(r.regions)["player"]
        if (coverage_real.state_of(r.regions) in coverage_real.RIDING and not p[0x454]
                and struct.unpack_from("<I", p, 0xDB4)[0] in zones):
            starts.append(r)
path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
lv = common.Live(path, "plan6 J from placed starts (jplace.py, zones %s): each run starts "
                 "with a record written back (WRITTEN)." % a.zones)
log = lambda *x: print(*x, flush=True)
try:
    if a.live_starts:
        steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
        last, got = -999, 0
        for i in range(a.max_ride):
            s = lv.s
            if (s.regions is not None and common.fld(s, "state") in coverage_real.RIDING
                    and not common.airborne(s) and common.fld(s, "zone") in zones
                    and i - last >= 20):
                starts.append(s)
                last, got = i, got + 1
                log("live start %d: %s" % (got, common.desc(s)))
                if got >= a.live_starts:
                    break
            lv.step(steer.keys(s))
    log("starts", len(starts))
    if not starts:
        raise SystemExit("no start")
    for t in range(a.trials):
        r0 = rng.choice(starts)
        kind = a.kind if a.kind != "both" else rng.choice(["jturn", "jup"])
        arrow = rng.choice(["Left", "Right"])
        n = rng.randint(4, 30)
        for _ in range(4):
            lv.step([])
        coverage_real.place(lv.rig.g, lv.rig.p, r0.regions)
        lv.written = True
        lv.s = lv.rig.stop()
        lv.record()
        z0 = common.fld(lv.s, "zone")
        trace = []
        for i in range(n):
            s = lv.s
            if kind == "jturn":
                keys = [arrow, "j"]
            else:
                err = (math.pi / 2 - common.yaw(s) + math.pi) % (2 * math.pi) - math.pi
                keys = ["j"] + (["Left"] if err > 0.1 else ["Right"] if err < -0.1 else [])
            s = lv.step(keys, record=True)
            trace.append((common.fld(s, "mode"), common.fld(s, "state"), common.fld(s, "zone")))
        last = trace[-1]
        for i in range(a.after):
            s = lv.step([], record=True)
            trace.append((common.fld(s, "mode"), common.fld(s, "state"), common.fld(s, "zone")))
        nxt = trace[n] if len(trace) > n else None
        log("trial %d: zone0 %#x %s %d frames; at release %d/%#x zone %#x -> %d/%#x; states %s" % (
            t, z0, kind, n, last[0], last[1], last[2], nxt[0], nxt[1],
            [hex(x[1]) for x in dict.fromkeys(trace)][:12]))
finally:
    lv.close()
    log("records", lv.rec.n)
