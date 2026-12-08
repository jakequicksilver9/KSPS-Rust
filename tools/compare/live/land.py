"""Landings for the landing test (plan 6, L2; LANDING.md's LIVE_REQUEST).

Stand the rider up, ride with the feedback steer, wait for a standing start S
(0x4a, grounded, speed > --min-speed), or take S from record 0 of --start
(a file of THIS game session). Each trial: release keys 4 steps, write S
back (coverage_real.place), record S (WRITTEN), then follow the trial's key
plan one frame per entry, then no keys, until 40 frames after the first
touchdown / wipe-out entry (or --max frames). Every frame is recorded; one
file per part.

Parts (--part):
  jumps  J held --jf frames (5 values), released, then the stick (Left/Right
         alternating) held 0, 15, 30, 48 frames (0, 0.25, 0.5, 0.8 s at 1/60).
  steer  J alone 4 frames, then J + arrow M frames, then the arrow alone 20
         frames after the release (0x23 exit with steer_mode 1/2 -> 0x460).
  trick  J --tjf frames, released, wait D frames (--delays), then trick key(s)
         --tkey held --thold frames.
  spin   J --tjf frames, released, wait 4, then N or M held / tapped; prints
         the spin controller (0x184c count, 0x1858 type, 0x1878 active) per frame.

The log (stdout, tee it to the .log) lists for every trial the J-release
record (first record whose buttons have J up after J down) and frame, and
each touchdown pair N -> N+1 (N mode 6 and airborne, N+1 grounded or 0x54):
state, flags 0x45f/0x460/0x461/0x462/0x15d8/0x1828, F, 0x1924, zone(N+1),
body row1.y (N+1), grade 0xd9c and code 0xda0 at N and N+1, and "GRADED"
when the gate of FUN_004b19e0 / FUN_004b11f0 would not stop the test.

python3 land.py --part jumps --out seb_jumps [--start F.snap]
"""
import argparse
import os
import struct

import common
import coverage_real
import snapshot

ap = argparse.ArgumentParser()
ap.add_argument("--part", required=True, choices=["jumps", "steer", "trick", "spin"])
ap.add_argument("--out", required=True)
ap.add_argument("--start", default=None, help="take S from record 0 of this file")
ap.add_argument("--settle", type=int, default=90)
ap.add_argument("--min-speed", type=float, default=6.0)
ap.add_argument("--max", type=int, default=420)
ap.add_argument("--jf", default="12,16,20,24,28")
ap.add_argument("--holds", default="0,15,30,48")
ap.add_argument("--steer-m", default="6,10,14,20,28,8,12,18")
ap.add_argument("--tjf", type=int, default=20)
ap.add_argument("--delays", default="0,4,8,12,16,20,24,28,32,36")
ap.add_argument("--tkey", default="g")
ap.add_argument("--thold", type=int, default=10)
ap.add_argument("--hunt12", type=int, default=0,
                help="find S by trying up to N J presses from 0x4a after a climb toward the "
                     "face: S is the stop before a press whose release went to 0x12")
ap.add_argument("--hunt-from", default=None, help="the file whose record 0 the hunt starts from")
ap.add_argument("--force-sm", type=int, default=None,
                help="write steer_mode P+0xd14 := V at the stop where the plan first lets J go")
ap.add_argument("--force-460", action="store_true",
                help="write the byte P+0x460 (M+0xf4) := 1 at that same stop")
ap.add_argument("--prefix", default="plan6", help="file name prefix: <prefix>_land_<out>.snap")
ap.add_argument("--vec", action="store_true",
                help="log P+0x1934 (axis A), landing_ref_dir 0xdc8 and heading 0x378 at the "
                     "J release and at each touchdown (N and N+1)")
a = ap.parse_args()

J_BIT = 2
F_BIT = 1


def b(s, o):
    return s.regions[0][o]


def i32(s, o):
    return struct.unpack_from("<i", s.regions[0], o)[0]


def f32(s, o):
    return struct.unpack_from("<f", s.regions[0], o)[0]


def row1y(s):
    body = coverage_real.regions_of(s.regions)["body"]
    return struct.unpack_from("<f", body, coverage_real.B_ORIENT + 16 + 4)[0]


def v3(s, o):
    return "(%.4f %.4f %.4f)" % struct.unpack_from("<3f", s.regions[0], o)


def plans():
    jf = [int(x) for x in a.jf.split(",")]
    if a.part == "jumps":
        for h in [int(x) for x in a.holds.split(",")]:
            for k, n in enumerate(jf):
                arrow = "Left" if k % 2 == 0 else "Right"
                yield ("jf%d_%s%d" % (n, arrow if h else "none", h),
                       [["j"]] * n + [[]] + [[arrow]] * h)
    elif a.part == "steer":
        for k, m in enumerate(int(x) for x in a.steer_m.split(",")):
            arrow = "Left" if k % 2 == 0 else "Right"
            yield ("j4+%s%d" % (arrow, m), [["j"]] * 4 + [["j", arrow]] * m + [[arrow]] * 20)
    elif a.part == "trick":
        keys = a.tkey.split("+")
        for d in [int(x) for x in a.delays.split(",")]:
            yield ("jf%d_d%d_%s%d" % (a.tjf, d, a.tkey, a.thold),
                   [["j"]] * a.tjf + [[]] * (1 + d) + [keys] * a.thold)
    else:
        for key, hold in (("n", 40), ("m", 40), ("n", 6), ("m", 6), ("n+Left", 40), ("m+Right", 40)):
            yield ("jf%d_%s%d" % (a.tjf, key, hold),
                   [["j"]] * a.tjf + [[]] * 5 + [key.split("+")] * hold)


def gate(n, n1):
    """Would the landing test reach its heading grade? (LANDING.md 3, 4; the
    test's own inputs approximated by records N / N+1.)"""
    st = common.fld(n, "state")
    if st == 0x59 or b(n, 0x462) or b(n, 0x15d8) or st == 1:
        return False
    if b(n, 0x460) and not b(n, 0x45f):
        return True                      # FUN_004b11f0 grades without the tilt gate
    # the tilt gate reads the body rows at the test (record N's, before the touchdown
    # frame's placement levels them); N+1's row1y is post-placement
    if b(n, 0x461) or common.fld(n1, "zone") in (7, 8, 0) or abs(row1y(n)) > 0.9063:
        return False
    return True


def hunt12(S0):
    """From S0 (written back each try): hold an arrow k frames, let go until
    standing (0x4a, grounded, fast), then hold J 16 frames and release. The
    0x4a stop before the press is the candidate; return the first whose
    release went to 0x12. Nothing is recorded."""
    tries = 0
    for k in range(4, 64, 3):
        for arrow in ("Right", "Left"):
            for _ in range(4):
                lv.step([])
            coverage_real.place(lv.rig.g, lv.rig.p, S0.regions)
            lv.written = True
            lv.s = lv.rig.stop()
            for _ in range(k):
                lv.step([arrow])
            cand = None
            for _ in range(60):
                s = lv.step([])
                if (s.regions is not None and common.fld(s, "state") == 0x4A
                        and not common.airborne(s) and common.speed(s) > 4):
                    cand = s
                    break
            if cand is None:
                continue
            out = None
            for i in range(16 + 6):
                s = lv.step(["j"] if i < 16 else [])
                if s.regions is not None and common.fld(s, "mode") == 6:
                    out = common.fld(s, "state")
                    break
            tries += 1
            log("  try %d: %s %d: cand frame %d zone %#x heading.y %.3f yaw %.2f -> %s" % (
                tries, arrow, k, cand.frame, common.fld(cand, "zone"), f32(cand, 0x37c),
                common.yaw(cand), hex(out) if out is not None else None))
            if out == 0x12:
                return cand
            if tries >= a.hunt12:
                raise SystemExit("no 0x12 launch in %d tries" % tries)
    raise SystemExit("no 0x12 launch")


lv = common.Live()
log = lambda *x: print(*x, flush=True)
try:
    log("beach", lv.beach, common.desc(lv.s), "part", a.part)
    if a.start:
        _, it = snapshot.read(a.start)
        r0 = next(it)
        S = type("S", (), {})()
        S.regions = [r0.regions[n] for n, _ in __import__("snap_real").REGIONS]
        S.frame = r0.frame
        log("S from", a.start, "frame", r0.frame)
    elif a.hunt12:
        _, it = snapshot.read(a.hunt_from)
        S0 = type("S", (), {})()
        S0.regions = next(it).regions
        S = hunt12(S0)
        log("start S:", common.desc(S), "heading.y %.3f" % f32(S, 0x37c))
    else:
        steer = coverage_real.FeedbackSteer()
        ok = lambda s: (s.regions is not None and common.fld(s, "state") == 0x4A
                        and not common.airborne(s) and common.speed(s) > a.min_speed)
        for attempt in range(10):
            for i in range(4000):
                st = common.fld(lv.s, "state") if lv.s.regions else None
                if st in coverage_real.RIDING and not common.airborne(lv.s):
                    break
                lv.step(steer.keys(lv.s))
            else:
                raise SystemExit("never stood up")
            for i in range(a.settle):
                lv.step(steer.keys(lv.s))
            for i in range(300):
                if ok(lv.s):
                    break
                lv.step(steer.keys(lv.s))
            if ok(lv.s):
                break
            log("no start (%s); again" % common.desc(lv.s))
        else:
            raise SystemExit("no standing start")
        S = lv.s
        log("start S:", common.desc(S))
    path = os.path.join(common.CAPTURES, "%s_land_%s.snap" % (a.prefix, a.out))
    if os.path.exists(path):
        raise SystemExit("exists: " + path)
    lv.rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
        "%s landings, part %s (land.py): each trial starts with the start S (frame %d) "
        "written back (a WRITTEN record), then one record per frame of the trial's key plan; "
        "trial names and J releases in the .log.%s" % (
            a.prefix, a.part, S.frame,
            (" steer_mode := %d" % a.force_sm if a.force_sm is not None else "")
            + (" 0x460 := 1" if a.force_460 else "")
            + (" written at the stop before the J release." if a.force_sm is not None
               or a.force_460 else ""))))
    tot = {"td": 0, "graded": 0, "grades": {}}
    for name, plan in plans():
        for _ in range(4):
            lv.step([])
        coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
        lv.written = True
        lv.s = lv.rig.stop()
        first = lv.rec.n
        lv.record()
        log("trial %s: record %d (frame %d)" % (name, first, lv.s.frame))
        prev, prevj, td_at, n = lv.s, False, None, 0
        while n < a.max:
            keys = plan[n] if n < len(plan) else []
            if ((a.force_sm is not None or a.force_460) and 0 < n <= len(plan)
                    and "j" in plan[n - 1] and "j" not in keys):
                if a.force_sm is not None:
                    lv.write(lv.s.pl + 0xD14, struct.pack("<i", a.force_sm))
                if a.force_460:
                    lv.write(lv.s.pl + 0x460, b"\x01")
                log("  wrote%s%s at record %d (state %#x sm %d 460 %d)" % (
                    " steer_mode := %d" % a.force_sm if a.force_sm is not None else "",
                    " 0x460 := 1" if a.force_460 else "",
                    lv.rec.n - 1, common.fld(lv.s, "state"), i32(lv.s, 0xd14), b(lv.s, 0x460)))
            s = lv.step(keys, record=True)
            n += 1
            if s.regions is None or prev.regions is None:
                prev = s; continue
            j = bool(s.inp[2] & J_BIT)
            if prevj and not j:
                log("  J release: record %d frame %d state %#x mode %d sm %d air %d 45f %d 460 %d" % (
                    lv.rec.n - 1, s.frame, common.fld(s, "state"), common.fld(s, "mode"),
                    i32(s, 0xd14), common.airborne(s), b(s, 0x45f), b(s, 0x460)))
                if a.vec:
                    log("    A 1934 %s ref dc8 %s heading 378 %s 461 %d mom.y? air_time %.3f" % (
                        v3(s, 0x1934), v3(s, 0xdc8), v3(s, 0x378), b(s, 0x461), f32(s, 0xd70)))
            prevj = j
            if a.part == "spin" and common.fld(s, "mode") == 6:
                log("    rec %d st %#x btn %#x cnt %d type %d act %d bclk %.3f air_spin %.3f" % (
                    lv.rec.n - 1, common.fld(s, "state"), s.inp[2], i32(s, 0x184c), i32(s, 0x1858),
                    b(s, 0x1878), f32(s, 0x1854), f32(s, 0xdbc)))
            ps, pm = common.fld(prev, "state"), common.fld(prev, "mode")
            st = common.fld(s, "state")
            if (pm == 6 and common.airborne(prev) and (not common.airborne(s) or st == 0x54)
                    and td_at is None):
                g = gate(prev, s)
                tot["td"] += 1
                if g:
                    tot["graded"] += 1
                gr = i32(s, 0xd9c)
                tot["grades"][gr] = tot["grades"].get(gr, 0) + 1
                log("  touchdown rec %d->%d %#x->%#x/%d  45f %d 460 %d 461 %d 462 %d 15d8 %d sm %d "
                    "F %d 1924 %d zone %#x row1y(N) %.3f row1y(N+1) %.3f grade %d->%d code %d->%d 1878 %d%s" % (
                        lv.rec.n - 2, lv.rec.n - 1, ps, st, common.fld(s, "mode"),
                        b(prev, 0x45f), b(prev, 0x460), b(prev, 0x461), b(prev, 0x462),
                        b(prev, 0x15d8), i32(prev, 0xd14), bool(s.inp[2] & F_BIT),
                        i32(prev, 0x1924), common.fld(s, "zone"), row1y(prev), row1y(s), i32(prev, 0xd9c), gr,
                        i32(prev, 0xda0), i32(s, 0xda0), b(prev, 0x1878),
                        "  GRADED" if g else ""))
                if a.vec:
                    log("    N: heading %s ref %s A %s | N+1: heading %s ref %s" % (
                        v3(prev, 0x378), v3(prev, 0xdc8), v3(prev, 0x1934),
                        v3(s, 0x378), v3(s, 0xdc8)))
                td_at = n
            if td_at is None and st == 0x54 and ps != 0x54:
                log("  wipe-out entry rec %d from %#x" % (lv.rec.n - 1, ps))
                td_at = n
            prev = s
            if td_at is not None and n - td_at >= 40 and n >= len(plan):
                break
        log("  end: %d records, %s" % (lv.rec.n - first, common.desc(lv.s)))
    log("SUMMARY %s: records %d touchdowns %d graded %d grades(N+1) %s" % (
        path, lv.rec.n, tot["td"], tot["graded"], tot["grades"]))
finally:
    lv.close()
