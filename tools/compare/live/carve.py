"""Turn vs carve from the same start (plan 6, owner's request).

Stand the rider up (Up + F taps), ride with the feedback steer for --settle
frames, then wait for a standing (0x4a/0x32, grounded) stop S. From S:
trial "turn" holds the arrow for --frames frames; S is written back
(coverage_real.place) and trial "carve" holds the arrow + C; S is written back
again and "turn2" repeats the turn (the placement's own noise). Each trial is
its own file: record 0 is S (WRITTEN after a placement), then one record per
frame. Prints maneuver, lean, turn rate, thrust per record.

python3 carve.py --tag tre_a --arrow Left [--frames 90]
"""
import argparse
import os
import sys

import common
import coverage_real

ap = argparse.ArgumentParser()
ap.add_argument("--tag", required=True)
ap.add_argument("--arrow", default="Left")
ap.add_argument("--frames", type=int, default=90)
ap.add_argument("--settle", type=int, default=90)
ap.add_argument("--trials", default="turn,carve,turn2")
a = ap.parse_args()

lv = common.Live()
log = lambda *x: print(*x, flush=True)
try:
    log("beach", lv.beach, common.desc(lv.s))
    steer = coverage_real.FeedbackSteer()
    ok = lambda s: (s.regions is not None and common.fld(s, "state") in (0x4A, 0x32)
                    and not common.airborne(s) and common.speed(s) > 4)
    for attempt in range(8):
        # 1. ride: prone -> standing
        for i in range(4000):
            st = common.fld(lv.s, "state") if lv.s.regions else None
            if st in coverage_real.RIDING and not common.airborne(lv.s):
                break
            lv.step(steer.keys(lv.s))
        else:
            raise SystemExit("never stood up")
        log("standing:", common.desc(lv.s))
        for i in range(a.settle):
            lv.step(steer.keys(lv.s))
        for i in range(300):
            lv.step([])
            if ok(lv.s):
                break
        if ok(lv.s):
            break
        log("no standing start (%s); again" % common.desc(lv.s))
    else:
        raise SystemExit("no standing start")
    S = lv.s
    log("start S:", common.desc(S))
    for k, trial in enumerate(a.trials.split(",")):
        keys = [a.arrow] + (["c"] if trial.startswith("carve") else [])
        path = os.path.join(common.CAPTURES, "plan6_carve_%s_%s.snap" % (a.tag, trial))
        if os.path.exists(path):
            raise SystemExit("exists: " + path)
        rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
            "plan6 turn-vs-carve: record 0 is the start S (frame %d), then %s held %d frames."
            % (S.frame, "+".join(keys), a.frames)))
        if k > 0:
            for _ in range(4):          # let the release reach the game first
                lv.step([])
            coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
            lv.written = True
            lv.s = lv.rig.stop()
            d = coverage_real.compare(S.regions, lv.s.regions)
            log("  placed S: node %.3g body %.3g player words differ %d" % (
                d["node_pos"], d["body_pos"], len(d["player"])))
        lv.rec = rec
        lv.record()
        log("trial %s keys %s -> %s" % (trial, keys, path))
        log("  i  st  man  lean  turn_rate  thrust  lean_max turn_scale  speed yaw  x z")
        for i in range(1, a.frames + 1):
            s = lv.step(keys, record=True)
            if s.regions is None:
                log("  no rider"); continue
            x, y, z = common.pos(s)
            log("  %3d %#04x %#04x %8.4f %9.3f %7.3f %6.2f %6.2f %6.2f %6.3f %6.2f %6.2f" % (
                i, common.fld(s, "state"), common.fld(s, "maneuver"), common.fld(s, "lean"),
                common.fld(s, "turn_rate"), common.fld(s, "thrust"), common.fld(s, "lean_max"),
                common.fld(s, "turn_scale"), common.speed(s), common.yaw(s), x, z))
        rec.close()
        lv.rec = None
        log("  %d records" % rec.n)
finally:
    lv.close()
