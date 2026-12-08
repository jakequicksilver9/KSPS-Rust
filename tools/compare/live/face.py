"""Face and lip tricks (plan 7, task 14, L2): face-button taps, doubles, pairs and
direction + button from riding starts near the lip and away from it.

Phase 1 (not recorded): ride with the feedback steer for up to --hunt frames and
keep grounded mode-2 riding stops (0x4a/0x1c/0x3d/0x32, speed > --vmin) that stay
riding for the next 15 stops. A stop is "lip" when its zone is 5 or 0xb, "away"
otherwise (starts where FUN_004cf440's zone/height test fails are preferred, then
the lowest body z; --z-target low steers lower). --starts of each, at least 60 frames and 2 m (max axis) apart.

Phase 2 (recorded, plan7_face_<out>.snap): for each start and each input: no keys
4 frames, the start written back (WRITTEN record), --lead stops with no keys, the
key plan, then no keys to --frames stops. Keys (TRICK.md 2.1): c SQUARE, f
TRIANGLE, g CIRCLE, j CROSS. A tap is --tap frames down; a double is tap, gap,
tap, with the gap (frames up) taken from --gaps by start index.

The log has, per trial: the start (zone, body z = f32[body+0x28], marker 0x2b z
= f32[0x9527d8] read live, FUN_004cf440's lip test), each key-down record, the
run-length state sequence, and every change of 0x181c, 0x1827, 0x1814, 0x15d8,
0x1913 and T+0x1cc (0xff8, the id queued last) with its record.

python3 face.py --out seb_1 [--starts 3] [--inputs c,cc,...,row:N]
(row:N = trick row N's keys, taken from the install at run time)
"""
import argparse
import math
import os
import random
import struct
import sys

import common
import coverage_real

LIP_ZONES = {3, 5, 6, 9, 0xA, 0xB, 0xC, 0xD, 0xE}      # FUN_004cf440
MARKER_Z = 0x9527D8                                     # FUN_005c2470(0x2b) + 8
INPUTS = {
    # name: list of steps; a step is a key set held for --tap frames, None = gap
    "c": [["c"]], "f": [["f"]], "g": [["g"]], "j": [["j"]],
    "cc": [["c"], None, ["c"]], "ff": [["f"], None, ["f"]],
    "gg": [["g"], None, ["g"]], "jj": [["j"], None, ["j"]],
    "f_c": [["f"], None, ["c"]], "c_f": [["c"], None, ["f"]], "cf": [["c", "f"]],
    "Up+c": [["Up", "c"]], "Down+c": [["Down", "c"]], "Left+c": [["Left", "c"]],
    "Right+c": [["Right", "c"]], "Up+f": [["Up", "f"]], "Down+f": [["Down", "f"]],
    "Up+g": [["Up", "g"]], "Down+g": [["Down", "g"]],
    "D_D": [["Down"], None, ["Down"]],
    "cc_L": [["c"], None, ["c", "Left"]], "cc_R": [["c"], None, ["c", "Right"]],
}
# PAD_* key code (TRICK.md 2.0) -> the keys that press it
PAD_KEYS = {1: ["Up"], 2: ["Down"], 3: ["Left"], 4: ["Right"], 5: ["Up", "Left"], 6: ["Up", "Right"],
            7: ["Down", "Left"], 8: ["Down", "Right"], 9: ["g"], 10: ["j"], 11: ["f"], 12: ["c"]}


PAD_NAMES = {"PAD_U": 1, "PAD_D": 2, "PAD_L": 3, "PAD_R": 4, "PAD_UL": 5, "PAD_UR": 6,
             "PAD_DL": 7, "PAD_DR": 8, "PAD_CIRCLE": 9, "PAD_CROSS": 10, "PAD_TRIANGLE": 11,
             "PAD_SQUARE": 12}                                       # FUN_00502680


def row_plan(rid):
    """Input "row:N": the key sequence of trick row N, read at run time from the
    installed game's TRICKDATA.DAT (SYSTEM.ST2, TRICK.md 3); nothing of it is in this
    file. Keys are pressed in the row's column order, one tap each, gaps between."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
    import gamectl
    import st2
    with st2.Stash(os.path.join(gamectl.GAME_DIR, "Data", "SYSTEM.ST2")) as st:
        line = st.read(st.find("TRICKDATA.DAT")).decode("latin1").splitlines()[rid]
    plan = []
    for f in line.split(",")[:3]:
        k = PAD_NAMES.get(f.strip())
        if k:
            plan += [None] if plan else []
            plan.append(PAD_KEYS[k])
    return plan


def plan_of(name):
    """NAME or NAME@KEY: with @KEY, KEY is held from the first stop of the lead to the
    last key stop of the plan (gaps included), so its press comes before the taps."""
    base = name.split("@")[0]
    return row_plan(int(base[4:], 0)) if base.startswith("row:") else INPUTS[base]


ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True, help="captures/compare/plan7_face_<out>.snap")
ap.add_argument("--hunt", type=int, default=8000)
ap.add_argument("--starts", type=int, default=3)
ap.add_argument("--inputs", default=",".join(INPUTS))
ap.add_argument("--tap", type=int, default=3)
ap.add_argument("--gaps", default="4,8,12")
ap.add_argument("--lead", type=int, default=2)
ap.add_argument("--frames", type=int, default=80)
ap.add_argument("--away-fail", action="store_true",
                help="away starts only where FUN_004cf440's zone/height test fails")
ap.add_argument("--marker-z", type=float, default=None,
                help="live write f32 0x9527d8 (marker 0x2b z) := this after the hunt, so "
                     "FUN_004cf440's height test fails; restored at the end (a restart also undoes it)")
ap.add_argument("--kinds", default="lip,away",
                help="which start kinds to record: lip, away, up (zone 5/0xb/0xc, nose z = "
                     "sin(yaw) > --up-min, riding the next 12 stops)")
ap.add_argument("--up-min", type=float, default=0.34)
ap.add_argument("--climb", type=float, default=0.0,
                help="hunt: chance per fast riding frame of steering toward yaw pi/2 +- 0.7 "
                     "(up the face) for up to 45 frames, arrows only")
ap.add_argument("--pbyte", default=None,
                help="OFF=V: live write byte P+OFF := V after every placement and before every "
                     "step of a trial (e.g. 0x1574=1: the game rewrites it each frame); the live "
                     "byte is written back at the end")
ap.add_argument("--seed", type=int, default=1)
ap.add_argument("--vmin", type=float, default=5.0)
ap.add_argument("--z-target", type=float, default=5.8)
ap.add_argument("--x-min", type=float, default=-1.0)
ap.add_argument("--x-max", type=float, default=20.0)
a = ap.parse_args()
gaps = [int(x) for x in a.gaps.split(",")]
log = lambda *x: print(*x, flush=True)

path = os.path.join(common.CAPTURES, "plan7_face_%s.snap" % a.out)
if os.path.exists(path):
    raise SystemExit("exists: " + path)


def P(s):
    return s.regions[0]


def i32(s, o):
    return struct.unpack_from("<i", P(s), o)[0]


def bz(s):
    return struct.unpack_from("<f", s.regions[3], 0x28)[0]


def words(s):
    return (("181c", i32(s, 0x181C)), ("1827", P(s)[0x1827]), ("1814", i32(s, 0x1814)),
            ("15d8", P(s)[0x15D8]), ("1913", P(s)[0x1913]), ("T1cc", i32(s, 0xFF8)))


def riding(s):
    return (s.regions is not None and common.fld(s, "mode") == 2
            and common.fld(s, "state") in coverage_real.RIDING and not common.airborne(s))


lv = common.Live()
try:
    mz = lambda: struct.unpack("<f", lv.rig.g.read(MARKER_Z, 4))[0]
    log("beach", lv.beach, common.desc(lv.s), "marker 0x2b z %.3f" % mz())
    steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
    hist = []
    zones = {}
    rng = random.Random(a.seed)
    climb_n, climb_yaw = 0, 0.0
    for i in range(a.hunt):
        s = lv.s
        hist.append(s)
        fast = riding(s) and common.speed(s) > a.vmin
        if fast:
            z = common.fld(s, "zone")
            zones[z] = zones.get(z, 0) + 1
        if climb_n and not riding(s):
            climb_n = 0
        if not climb_n and fast and rng.random() < a.climb:
            climb_n, climb_yaw = 45, math.pi / 2 + rng.uniform(-0.7, 0.7)
        if climb_n:
            climb_n -= 1
            err = (climb_yaw - common.yaw(s) + math.pi) % (2 * math.pi) - math.pi
            keys = ["Left"] if err > 0.1 else ["Right"] if err < -0.1 else []
        else:
            keys = steer.keys(s)
        lv.step(keys)
    hist.append(lv.s)
    log("hunt: riding stops by zone", {hex(k): v for k, v in sorted(zones.items())})
    cand = {"lip": [], "away": [], "up": []}
    for k in range(len(hist) - 16):
        s = hist[k]
        if (riding(s) and common.speed(s) > a.vmin and common.fld(s, "zone") in (5, 0xB, 0xC)
                and math.sin(common.yaw(s)) > a.up_min and all(riding(t) for t in hist[k + 1:k + 13])):
            cand["up"].append(s)
        if not (riding(s) and common.speed(s) > a.vmin and all(riding(t) for t in hist[k + 1:k + 16])):
            continue
        z = common.fld(s, "zone")
        cand["lip" if z in (5, 0xB) else "away"].append(s)
    starts = {}
    for kind, lst in cand.items():
        if kind == "away":
            m = mz()
            lst.sort(key=lambda s: (common.fld(s, "zone") in LIP_ZONES and bz(s) > m, bz(s)))
            if a.away_fail:
                lst = [s for s in lst if not (common.fld(s, "zone") in LIP_ZONES and bz(s) > m)]
        elif kind == "up":
            lst.sort(key=lambda s: -math.sin(common.yaw(s)))
        else:
            lst.sort(key=lambda s: -bz(s))
        pick = []
        for s in lst:
            if all(abs(s.frame - t.frame) >= 60 and coverage_real.dist(common.pos(s), common.pos(t)) > 2
                   for t in pick):
                pick.append(s)
            if len(pick) == a.starts:
                break
        starts[kind] = pick
        log("%s starts: %d of %d" % (kind, len(pick), len(lst)))
        for s in pick:
            log("   ", common.desc(s), "body z %.3f nose z %.3f" % (bz(s), math.sin(common.yaw(s))))
    marker0 = struct.pack("<f", mz())
    if a.marker_z is not None:
        lv.write(MARKER_Z, struct.pack("<f", a.marker_z))
        log("marker 0x2b z written: %.3f (was %.3f)" % (mz(), struct.unpack("<f", marker0)[0]))
    pb = None
    if a.pbyte:
        o, v = (int(x, 0) for x in a.pbyte.split("="))
        pb = (o, v, lv.rig.g.read(lv.s.pl + o, 1))
        log("pbyte: P+%#x := %d after every placement and before every step (live %d)" % (o, v, pb[2][0]))
    lv.rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
        "plan7 L2 face/lip tricks (face.py): each trial = a riding start of this session "
        "written back (WRITTEN record), %d stops no keys, then the input (c SQUARE, f TRIANGLE, "
        "g CIRCLE, j CROSS; tap %d frames, gaps %s), then no keys to %d stops. Trial names, "
        "starts, key-down records, states and request words in the .log.%s"
        % (a.lead, a.tap, a.gaps, a.frames, "" if a.marker_z is None else
           " LIVE WRITE: f32 0x9527d8 (marker 0x2b z) := %g for the whole file." % a.marker_z)
        + ("" if pb is None else " LIVE WRITE: byte P+%#x := %d after each placement and "
           "before each step of a trial (records hold the value the frame left)." % (pb[0], pb[1]))))
    for kind in a.kinds.split(","):
        for si, S in enumerate(starts[kind]):
            gap = gaps[si % len(gaps)]
            for name in a.inputs.split(","):
                plan = []
                for stp in plan_of(name):
                    plan += [[]] * gap if stp is None else [stp] * a.tap
                plan = [[]] * a.lead + plan
                if "@" in name:
                    hk = name.split("@")[1]
                    plan = [k + [hk] for k in plan]
                for _ in range(4):
                    lv.step([])
                coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
                if pb:
                    lv.write(lv.s.pl + pb[0], bytes([pb[1]]))
                lv.written = True
                lv.s = lv.rig.stop()
                first = lv.rec.n
                lv.record()
                s0 = lv.s
                z0, m0 = common.fld(s0, "zone"), mz()
                lip = z0 in LIP_ZONES and bz(s0) > m0
                log("trial %s %s s%d gap %d: rec %d start frame %d zone %#x st %#x body z %.3f "
                    "marker %.3f lip-test %d yaw %.3f nose z %.3f%s" % (
                        kind, name, si, gap, first, S.frame, z0, common.fld(s0, "state"), bz(s0), m0,
                        lip, common.yaw(s0), math.sin(common.yaw(s0)),
                        "" if not pb else " P+%#x=%d" % (pb[0], P(s0)[pb[0]])))
                seq, prev_w, prev_btn, prev_stk = [], dict(words(s0)), 0, (0, 0)
                downs = []
                for n in range(a.frames):
                    keys = plan[n] if n < len(plan) else []
                    if pb:
                        lv.write(lv.s.pl + pb[0], bytes([pb[1]]))
                    s = lv.step(keys, record=True)
                    r = lv.rec.n - 1
                    if s.regions is None:
                        seq.append("none")
                        continue
                    st, md = common.fld(s, "state"), common.fld(s, "mode")
                    tag = "%#x/%d" % (st, md)
                    if not seq or seq[-1][0] != tag:
                        seq.append([tag, r, 1])
                    else:
                        seq[-1][2] += 1
                    btn = s.inp[2]
                    stk = (s.inp[0] < -0.4 and "L" or s.inp[0] > 0.4 and "R" or "",
                           s.inp[1] < -0.4 and "U" or s.inp[1] > 0.4 and "D" or "")
                    new = btn & ~prev_btn
                    if new or (stk != prev_stk and any(stk)):
                        downs.append("rec %d btn %#x stick %s zone %#x z %.2f yaw %.3f st %#x" % (
                            r, btn, "".join(stk) or "-", common.fld(s, "zone"), bz(s),
                            common.yaw(s), common.fld(s, "state")))
                    prev_btn, prev_stk = btn, stk
                    w = dict(words(s))
                    ch = ["%s %s->%s" % (k, hex(prev_w[k]) if isinstance(prev_w[k], int) else prev_w[k],
                                         hex(v)) for k, v in w.items() if v != prev_w[k]]
                    if ch:
                        log("    rec %d st %s zone %#x: %s" % (r, tag, common.fld(s, "zone"), ", ".join(ch)))
                    prev_w = w
                for d in downs:
                    log("    down", d)
                log("  RESULT %s %s s%d: %s" % (kind, name, si, " ".join(
                    x if isinstance(x, str) else "%s@%d x%d" % tuple(x) for x in seq)))
    log("SUMMARY %s: records %d" % (path, lv.rec.n))
finally:
    if a.marker_z is not None and "marker0" in globals():
        lv.rig.g.write(MARKER_Z, marker0)
        print("marker 0x2b z restored: %.3f" % struct.unpack("<f", lv.rig.g.read(MARKER_Z, 4))[0], flush=True)
    if a.pbyte and "pb" in globals() and pb:
        lv.rig.g.write(lv.rig.stop().pl + pb[0], pb[2])
        print("pbyte restored: P+%#x = %d" % (pb[0], lv.rig.g.read(lv.rig.stop().pl + pb[0], 1)[0]), flush=True)
    lv.close()
