"""Launches while sliding (plan 7, L1): the F-release jump state 0xe (steer_mode 2,
axis A = P+0x1934 set on entry, TAKEOFF.md 5.3/5.4), then J (0xe -> 0x23, mode 5),
then the J release: 0x23's exit sees steer_mode 1/2, sets 0x460/0x45f and the
launch FUN_004af8d0 takes its slide branch (ref 0xdc8 := A).

Hunt: ride with the feedback steer and tap F (--tap frames down every --every
frames) until the rider enters 0xe; the first 0xe stop is the start S. Nothing
of the hunt is recorded unless --record-hunt (then every hunt frame is).

Trials, each from S written back (coverage_real.place; a WRITTEN record), one
record per frame: wait d frames (--waits), J held jf frames (--jf), released,
then an arrow (Left/Right alternating) held h frames (--holds), then no keys,
until 40 frames after the first touchdown / wipe-out (or --max). Plus one
trial per wait with no J at all (0xe -> 0xf / 0x32 as the game goes).

The log lists per trial the state path (state/mode changes with record numbers),
the J release (state, sm, 0x45f/0x460/0x461, A, ref 0xdc8, heading 0x378), and
each touchdown as land.py does (flags, grade 0xd9c, code 0xda0, vectors).

python3 slide.py --out seb_1 [--hunt-frames 20000]
"""
import argparse
import os
import struct

import common
import coverage_real
import snapshot

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True, help="captures/compare/plan7_slide_<out>.snap")
ap.add_argument("--hunt-frames", type=int, default=20000)
ap.add_argument("--tap", type=int, default=3)
ap.add_argument("--every", type=int, default=14)
ap.add_argument("--record-hunt", action="store_true")
ap.add_argument("--waits", default="0,4")
ap.add_argument("--jf", default="8,16,24")
ap.add_argument("--holds", default="0,20,40")
ap.add_argument("--max", type=int, default=400)
ap.add_argument("--noj-only", action="store_true", help="only the no-J trials (0xe -> 0xf)")
ap.add_argument("--noj-arrows", default="",
                help="extra no-J trials holding these arrows (comma list) from S, e.g. Left,Right")
ap.add_argument("--z-target", type=float, default=5.8)
ap.add_argument("--x-min", type=float, default=-1.0)
ap.add_argument("--x-max", type=float, default=20.0)
ap.add_argument("--entries", type=int, default=1,
                help="hunt this many 0xe entries; trials run from each (S1, S2, ...)")
a = ap.parse_args()

J_BIT, F_BIT = 2, 1
log = lambda *x: print(*x, flush=True)


def b(s, o):
    return s.regions[0][o]


def i32(s, o):
    return struct.unpack_from("<i", s.regions[0], o)[0]


def f32(s, o):
    return struct.unpack_from("<f", s.regions[0], o)[0]


def v3(s, o):
    return "(%.4f %.4f %.4f)" % struct.unpack_from("<3f", s.regions[0], o)


def row1y(s):
    body = coverage_real.regions_of(s.regions)["body"]
    return struct.unpack_from("<f", body, coverage_real.B_ORIENT + 16 + 4)[0]


path = os.path.join(common.CAPTURES, "plan7_slide_%s.snap" % a.out)
if os.path.exists(path):
    raise SystemExit("exists: " + path)
lv = common.Live()


def hunt():
    steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
    k = 0
    for i in range(a.hunt_frames):
        st = common.fld(lv.s, "state") if lv.s.regions else None
        keys = steer.keys(lv.s)
        if st in coverage_real.RIDING and not common.airborne(lv.s):
            k += 1
            if k % a.every < a.tap:
                keys = [x for x in keys if x not in ("j", "g")] + ["f"]
        prev = lv.s
        s = lv.step(keys, record=a.record_hunt)
        if (s.regions is not None and common.fld(s, "state") == 0xE and prev.regions is not None
                and common.fld(prev, "state") != 0xE):
            log("hunt: 0xe entry at hunt frame %d from %#x: %s sm %d A %s" % (
                i, common.fld(prev, "state"), common.desc(s), i32(s, 0xd14), v3(s, 0x1934)))
            return s
    raise SystemExit("no 0xe in %d frames" % a.hunt_frames)


def plans():
    waits = [int(x) for x in a.waits.split(",")]
    for d in waits:
        yield ("d%d_noJ" % d, [[]] * (d + 80))
        for arr in [x for x in a.noj_arrows.split(",") if x]:
            yield ("d%d_noJ_%s" % (d, arr), [[]] * d + [arr.split("+")] * 80)
        if a.noj_only:
            continue
        k = 0
        for jf in [int(x) for x in a.jf.split(",")]:
            for h in [int(x) for x in a.holds.split(",")]:
                arrow = "Left" if k % 2 == 0 else "Right"
                k += 1
                yield ("d%d_jf%d_%s%d" % (d, jf, arrow if h else "none", h),
                       [[]] * d + [["j"]] * jf + [[]] + [[arrow]] * h)


try:
    log("beach", lv.beach, common.desc(lv.s))
    starts = []
    for e in range(a.entries):
        if a.record_hunt and lv.rec is None:
            lv.rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
                "plan7 L1 slide launches (slide.py): the hunt (feedback ride, F taps) is "
                "recorded, then trials from 0xe starts written back (WRITTEN records)."))
        S = hunt()
        starts.append(S)
        for _ in range(30):            # leave 0xe before hunting the next entry
            lv.step([])
    if lv.rec is None:
        lv.rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
            "plan7 L1 slide launches (slide.py): trials from 0xe starts S (frames %s) written "
            "back (a WRITTEN record), then one record per frame of the trial's key plan; "
            "trial names, state paths and touchdowns in the .log."
            % ",".join(str(x.frame) for x in starts)))
    tot = {"td": 0, "grades": {}, "codes": {}}
    for si, S in enumerate(starts):
        for name, plan in plans():
            for _ in range(4):
                lv.step([])
            coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
            lv.written = True
            lv.s = lv.rig.stop()
            first = lv.rec.n
            lv.record()
            log("trial S%d %s: record %d (frame %d) %s" % (si, name, first, lv.s.frame,
                                                           common.desc(lv.s)))
            prev, prevj, td_at, n = lv.s, False, None, 0
            path_ = [(first, common.fld(lv.s, "state"), common.fld(lv.s, "mode"))]
            while n < a.max:
                keys = plan[n] if n < len(plan) else []
                s = lv.step(keys, record=True)
                n += 1
                if s.regions is None or prev.regions is None:
                    prev = s
                    continue
                st, md = common.fld(s, "state"), common.fld(s, "mode")
                if (st, md) != path_[-1][1:]:
                    path_.append((lv.rec.n - 1, st, md))
                j = bool(s.inp[2] & J_BIT)
                if prevj and not j:
                    log("  J release: rec %d zone(N+1) %#x st %#x/%d sm %d air %d 45f %d 460 %d 461 %d A %s "
                        "ref %s heading %s mom %s" % (
                            lv.rec.n - 1, common.fld(s, "zone"), st, md, i32(s, 0xd14),
                            common.airborne(s),
                            b(s, 0x45f), b(s, 0x460), b(s, 0x461), v3(s, 0x1934),
                            v3(s, 0xdc8), v3(s, 0x378),
                            "(%.3f %.3f %.3f)" % struct.unpack_from(
                                "<3f", coverage_real.regions_of(s.regions)["body"],
                                coverage_real.B_MOM)))
                prevj = j
                ps, pm = common.fld(prev, "state"), common.fld(prev, "mode")
                if (pm == 6 and common.airborne(prev) and (not common.airborne(s) or st == 0x54)
                        and td_at is None):
                    tot["td"] += 1
                    gr, cd = i32(s, 0xd9c), i32(s, 0xda0)
                    key = "crash" if st == 0x54 else "clean"
                    tot["grades"][(key, gr if key == "clean" else None)] = \
                        tot["grades"].get((key, gr if key == "clean" else None), 0) + 1
                    if key == "crash":
                        tot["codes"][cd] = tot["codes"].get(cd, 0) + 1
                    log("  touchdown rec %d->%d %#x->%#x/%d %s 45f %d 460 %d 461 %d 462 %d "
                        "15d8 %d sm %d zone %#x row1y %.3f grade %d->%d code %d->%d 1878 %d" % (
                            lv.rec.n - 2, lv.rec.n - 1, ps, st, md, key.upper(),
                            b(prev, 0x45f), b(prev, 0x460), b(prev, 0x461), b(prev, 0x462),
                            b(prev, 0x15d8), i32(prev, 0xd14), common.fld(s, "zone"), row1y(s),
                            i32(prev, 0xd9c), gr, i32(prev, 0xda0), cd, b(prev, 0x1878)))
                    log("    N: heading %s ref %s A %s waveaxis e00 %s | N+1: heading %s ref %s"
                        % (v3(prev, 0x378), v3(prev, 0xdc8), v3(prev, 0x1934), v3(prev, 0xe00),
                           v3(s, 0x378), v3(s, 0xdc8)))
                    td_at = n
                if td_at is None and st == 0x54 and ps != 0x54:
                    log("  wipe-out entry rec %d from %#x" % (lv.rec.n - 1, ps))
                    td_at = n
                prev = s
                if td_at is not None and n - td_at >= 40 and n >= len(plan):
                    break
                if (td_at is None and n >= len(plan) + 20 and st in coverage_real.RIDING
                        and not common.airborne(s)):
                    break                   # back riding with no flight: done
            log("  path: " + " ".join("%d:%#x/%d" % x for x in path_))
            log("  end: %d records, %s" % (lv.rec.n - first, common.desc(lv.s)))
    log("SUMMARY %s: records %d touchdowns %d outcomes %s crash codes %s" % (
        path, lv.rec.n, tot["td"], tot["grades"], tot["codes"]))
finally:
    lv.close()
