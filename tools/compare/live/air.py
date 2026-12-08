"""Mode-6 coverage driver (plan 6): ride with the feedback steer; when grounded
and fast on the face, hold J for a random 8-40 frames and release (the jump,
0x23 -> 0x25/0x12); in the air, now and then press a trick key (G, C, F, N, M,
with or without an arrow) for a random 4-20 frames; also random hard turns
off the lip (the 0x58 entry seen in a carve trial: 0x3d -> 0x58 with
airborne). Records every stop in mode 6, the --before stops before (buffered)
and the --after stops after. Prints per-state step counts (mode 6) at the end.

python3 air.py --out NAME --frames 20000 [--seed 1]
"""
import argparse
import math
import collections
import os
import random
import struct

import common
import coverage_real

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--frames", type=int, default=20000)
ap.add_argument("--seed", type=int, default=1)
ap.add_argument("--before", type=int, default=30)
ap.add_argument("--after", type=int, default=20)
ap.add_argument("--trick", type=float, default=0.6, help="chance per air phase of a trick key")
ap.add_argument("--lip", type=float, default=0.0, help="chance per grounded zone-5 frame of a hard turn (+C)")
ap.add_argument("--climb", type=float, default=0.0, help="chance per fast grounded frame of a straight climb over the lip (yaw +pi/2, Up)")
ap.add_argument("--jturn", type=float, default=0.0, help="chance per fast grounded frame of a J-turn (arrow + J held 10-60 frames, released)")
ap.add_argument("--jup", type=float, default=0.0, help="chance per fast grounded frame of J held while steering to +z (yaw pi/2) for 10-60 frames")
ap.add_argument("--modes", default="6", help="modes whose stops are recorded (with before/after)")
ap.add_argument("--x-min", type=float, default=-1.0)
ap.add_argument("--x-max", type=float, default=20.0)
ap.add_argument("--ecsv", default=None, help="lane A: CSV of f32 0x6ecee0 on every stop in 0x57 or 0x12")
ap.add_argument("--z-target", type=float, default=5.8)
ap.add_argument("--jump", type=float, default=0.02, help="chance per eligible frame of a J hold")
a = ap.parse_args()

path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
rng = random.Random(a.seed)
lv = common.Live(path, "plan6 mode-6 coverage (air.py seed %d): records in mode 6 plus %d "
                 "before / %d after; frames have gaps." % (a.seed, a.before, a.after))
log = lambda *x: print(*x, flush=True)
steps = collections.Counter()
trans = collections.Counter()
plan = []
climb, climb_n = False, 0
jup_n = 0
releases = collections.Counter()
rec_modes = {int(x) for x in a.modes.split(',')}
prev_j = False
ecsv = open(a.ecsv, 'x') if a.ecsv else None
if ecsv:
    ecsv.write('frame,state,mode,b461,f6ecee0' + chr(10))
air_plan_done = False
buf = collections.deque(maxlen=a.before)
since = a.after + 1
prev = None
try:
    log("beach", lv.beach, common.desc(lv.s))
    steer = coverage_real.FeedbackSteer(z_target=a.z_target, x_min=a.x_min, x_max=a.x_max)
    for i in range(a.frames):
        s = lv.s
        if s.regions is None:
            lv.step([]); continue
        st, mode, air = common.fld(s, "state"), common.fld(s, "mode"), common.airborne(s)
        if ecsv and st in (0x57, 0x12):
            ecsv.write("%d,%d,%d,%d,%.9g" % (s.frame, st, mode, s.regions[0][0x461],
                       struct.unpack("<f", lv.rig.g.read(0x6ECEE0, 4))[0]) + chr(10))
            ecsv.flush()
        key = (mode, st)
        if prev is not None and key != prev:
            trans[(prev, key)] += 1
            if mode == 6 or prev[0] == 6:
                log("  %d: %d/%#x -> %d/%#x  zone %#x air %d 1827 %d 181c %#x" % (
                    s.frame, prev[0], prev[1], mode, st, common.fld(s, "zone"), air,
                    s.regions[0][0x1827], int.from_bytes(s.regions[0][0x181c:0x1820], "little")))
        prev = key
        # recording
        if mode == 6:
            steps[st] += 1
        if mode in rec_modes:
            for b in buf:
                lv.record(b)
            buf.clear()
            lv.record(s)
            since = 0
        else:
            since += 1
            if since <= a.after:
                lv.record(s)
            else:
                buf.append(s)
        # policy
        jdown = bool(s.inp[2] & 2)
        if prev_j and not jdown:
            releases[(mode, st, common.fld(s, "zone"))] += 1
        prev_j = jdown
        if jup_n > 0 and mode in (2, 5):
            jup_n -= 1
            err = (math.pi / 2 - common.yaw(s) + math.pi) % (2 * math.pi) - math.pi
            keys = ["j"] + (["Left"] if err > 0.1 else ["Right"] if err < -0.1 else [])
            if jup_n == 0:
                plan = [[]] * 3
            lv.step(keys)
            continue
        jup_n = 0
        if climb and (mode != 2 or climb_n <= 0):
            climb = False
        if climb:
            climb_n -= 1
            err = (math.pi / 2 - common.yaw(s) + math.pi) % (2 * math.pi) - math.pi
            keys = ["Up"] + (["Left"] if err > 0.1 else ["Right"] if err < -0.1 else [])
        elif plan:
            keys = plan.pop(0)
        elif mode == 6:
            if not air_plan_done and rng.random() < a.trick:
                k = [rng.choice(["g", "c", "f", "n", "m"])]
                if rng.random() < 0.5:
                    k.append(rng.choice(["Left", "Right", "Up", "Down"]))
                plan = [[]] * rng.randint(0, 15) + [k] * rng.randint(4, 20)
                keys = plan.pop(0)
            else:
                keys = []
            air_plan_done = True
        else:
            air_plan_done = False
            keys = steer.keys(s)
            if (st in (0x4A, 0x1C, 0x3D, 0x32) and not air and common.speed(s) > 7
                    and rng.random() < a.jump):
                n = rng.randint(8, 40)
                plan = [["j"]] * n + [[]] * 3
                keys = plan.pop(0)
            elif (st in (0x4A, 0x1C, 0x3D, 0x32) and not air and common.speed(s) > 6
                    and rng.random() < a.jturn):
                k = [rng.choice(["Left", "Right"]), "j"]
                plan = [k] * rng.randint(10, 60) + [[]] * 3
                keys = plan.pop(0)
            elif (st in (0x4A, 0x1C, 0x3D, 0x32) and not air and common.speed(s) > 6
                    and rng.random() < a.jup):
                jup_n = rng.randint(10, 60)
                keys = ["j"]
            elif (st in (0x4A, 0x1C, 0x3D, 0x32) and not air and common.speed(s) > 8
                    and rng.random() < a.climb):
                climb, climb_n = True, 90
                keys = ["Up"]
            elif (st in (0x4A, 0x1C, 0x3D, 0x32) and not air and common.fld(s, "zone") in (5, 0xB)
                    and rng.random() < a.lip):
                k = [rng.choice(["Left", "Right"])] + (["c"] if rng.random() < 0.7 else [])
                plan = [k] * rng.randint(15, 45)
                keys = plan.pop(0)
        lv.step(keys)
        if i % 2000 == 0:
            log("frame %d records %d mode6 %s" % (i, lv.rec.n, dict((hex(k), v) for k, v in steps.items())))
finally:
    lv.close()
    log("records", lv.rec.n if lv.rec else None)
    log("mode-6 steps:", ", ".join("%#x %d" % kv for kv in sorted(steps.items())))
    log("J releases (record where J is first up: mode/state/zone):")
    for (m, q, z), n in sorted(releases.items()):
        log("  %d/%#x zone %#x  %d" % (m, q, z, n))
    log("transitions:")
    for (p, q), n in sorted(trans.items(), key=lambda x: -x[1]):
        log("  %d/%#x -> %d/%#x  %d" % (p[0], p[1], q[0], q[1], n))
