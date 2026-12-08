"""Hunt a state by fixed key plans from a written-back start (plan 7, L1), then
replay the plans that reached it with recording on (a placement reproduces a
trial exactly, LIVE_NOTES "Learned in plan 6").

Each plan: S written back (record 0 of --start, a file of THIS game session),
J held --jf frames (0: none), released, then no keys until the rider is grounded
in mode 2 (or --after-air 0: at once), then the plan's keys (an arrow or two,
optionally + Up/Down/C) for k frames, then no keys up to --max frames.
Phase 1 steps every plan without recording and notes those whose path enters
one of --want; phase 2 replays up to --keep of them, recording every frame.

python3 hunt57.py --start F.snap --want 0x57 --out seb_57
"""
import argparse
import itertools
import os

import common
import coverage_real
import snapshot

ap = argparse.ArgumentParser()
ap.add_argument("--start", required=True)
ap.add_argument("--want", default="0x57")
ap.add_argument("--out", required=True, help="captures/compare/plan7_hunt_<out>.snap")
ap.add_argument("--jf", default="16")
ap.add_argument("--keys", default="Left,Right,Left+Up,Right+Up,Left+Down,Right+Down,Up,Down")
ap.add_argument("--k", default="10,25,45,70")
ap.add_argument("--after-air", type=int, default=1)
ap.add_argument("--max", type=int, default=320)
ap.add_argument("--keep", type=int, default=6)
a = ap.parse_args()
want = {int(x, 0) for x in a.want.split(",")}
log = lambda *x: print(*x, flush=True)
path = os.path.join(common.CAPTURES, "plan7_hunt_%s.snap" % a.out)
if os.path.exists(path):
    raise SystemExit("exists: " + path)
_, it = snapshot.read(a.start)
r0 = next(it)
S = type("S", (), {})()
S.regions = [r0.regions[n] for n, _ in __import__("snap_real").REGIONS]
lv = common.Live()


def run(jf, key, k, record):
    for _ in range(4):
        lv.step([])
    coverage_real.place(lv.rig.g, lv.rig.p, S.regions)
    lv.written = True
    lv.s = lv.rig.stop()
    if record:
        lv.record()
    path_, hit, n, go = [], False, 0, None
    while n < a.max:
        s = lv.s
        if n < jf:
            keys = ["j"]
        elif go is None:
            ok = s.regions is not None and (not a.after_air or (
                common.fld(s, "mode") == 2 and not common.airborne(s)))
            if ok and n > jf:
                go = n
            keys = []
        if go is not None:
            keys = key.split("+") if n < go + k else []
        s = lv.step(keys, record=record)
        n += 1
        if s.regions is None:
            continue
        st, md = common.fld(s, "state"), common.fld(s, "mode")
        if not path_ or path_[-1][1:] != (st, md, common.fld(s, "zone")):
            path_.append((n, st, md, common.fld(s, "zone")))
        if st in want and not hit:
            hit = True
            log("    hit %#x at n %d: %s" % (st, n, common.desc(s)))
        if (hit and go is not None and n > go + k + 40 and md == 2
                and not common.airborne(s) and st not in want):
            break
    return hit, path_


try:
    log("beach", lv.beach, "S from", a.start, "frame", r0.frame, "want", sorted(want))
    hits = []
    for jf, key, k in itertools.product([int(x) for x in a.jf.split(",")], a.keys.split(","),
                                        [int(x) for x in a.k.split(",")]):
        hit, p = run(jf, key, k, False)
        log("plan jf%d %s k%d: %s  path %s" % (jf, key, k, "HIT" if hit else "-",
                                              " ".join("%d:%#x/%d z%#x" % x for x in p)))
        if hit:
            hits.append((jf, key, k))
    log("phase 1: %d hits" % len(hits))
    if hits:
        lv.rec = coverage_real.Recorder(path, lv.beach, coverage_real.H_NOTE + (
            "plan7 L1 hunt57.py: replays of key plans from S (record 0 of %s, frame %d) "
            "written back, that reached %s; one record per frame; plans in the .log."
            % (os.path.basename(a.start), r0.frame, a.want)))
        for jf, key, k in hits[:a.keep]:
            first = lv.rec.n
            hit, p = run(jf, key, k, True)
            log("replay jf%d %s k%d: record %d..%d %s  path %s" % (
                jf, key, k, first, lv.rec.n - 1, "HIT" if hit else "MISSED",
                " ".join("%d:%#x/%d z%#x" % x for x in p)))
        log("SUMMARY %s: records %d" % (path, lv.rec.n))
finally:
    lv.close()
