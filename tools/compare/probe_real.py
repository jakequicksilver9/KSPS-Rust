#!/usr/bin/env python3
"""Scripted probes of the real rider, for the physics fit (PROBES.md).

Runs *inside WSL* as root, with the game already in a free surf
(`drive_real.py --to-freesurf`) and `tap_real.py` recording beside it
(`record_probe.sh` starts both). Python 3 standard library only; the key
injection, window grab and memory reads are drive_real.py's.

    python3 probe_real.py coast  --rides 8              --log K.csv --marks M.csv
    python3 probe_real.py turn   --reps 6               --log K.csv --marks M.csv [--snaps DIR]
    python3 probe_real.py launch --reps 2               --log K.csv --marks M.csv
    python3 probe_real.py limits --reps 3               --log K.csv --marks M.csv

Every key event goes to --log (`wall,frame,event,key`, as drive_real's ride),
and every probe event to --marks (`wall,frame,clock,event,detail`): trial
starts and ends with what was asked for, so the tap's CSV can be cut into
trials by frame or by game clock. Read-only with respect to the game.

Trial timing is in **game** seconds (the clock at 0x71c074), not wall time:
under Wine the game runs slower than real time.
"""

import argparse
import concurrent.futures as cf
import math
import os
import random
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive_real as dr  # noqa: E402

PRONE = {0x04, 0x05, 0x06}
DOWN = {0x54, 0x53}                   # wiped out / bogged (0x53 leads to 0x54)
AIR_STATES = {0x01, 0x0B, 0x12, 0x57}


def wrap(a):
    return (a + math.pi) % (2 * math.pi) - math.pi


class S:
    """One read of the rider."""
    __slots__ = ("frame", "clock", "st", "air", "zone", "x", "y", "z", "yaw", "vx", "vy", "vz",
                 "speed")


class Rig:
    def __init__(self, a):
        self.a = a
        self.disp = dr.Display()
        self.inj = dr.Injector(self.disp, "sendevent")
        pid = dr.find_pid()
        if not pid:
            sys.exit("ksps.exe is not running")
        self.m = dr.Mem(pid)
        self.held = set()
        self.log = open(a.log, "w", buffering=1) if a.log else None
        if self.log:
            self.log.write("wall,frame,event,key\n")
        self.marks = open(a.marks, "w", buffering=1) if a.marks else None
        if self.marks:
            self.marks.write("wall,frame,clock,event,detail\n")
        self.snapdir = a.snaps
        if self.snapdir:
            os.makedirs(self.snapdir, exist_ok=True)
        self.pool = cf.ThreadPoolExecutor(max_workers=2)
        self.desk = self.disp.find(dr.DESKTOP)
        self.last_clock, self.clock_since = None, time.time()
        self.s = None

    # -- reading -------------------------------------------------------------
    def read(self):
        m = self.m
        s = S()
        s.frame = m.u32(dr.G_FRAME)
        s.clock = m.f32(dr.G_CLOCK)
        game = m.u32(dr.G_GAME)
        pl = m.u32(game + 0x140) if game else 0
        if not pl:
            s.st = None
            return s
        s.st = m.u32(pl + 0x2C)
        s.air = m.read_u8(pl + 0x454)
        s.zone = m.u32(pl + 0xDB4)
        mat = m.floats(m.u32(pl + 0x08) + 0x0C, 16)
        s.x, s.y, s.z = mat[12:15]
        s.yaw = math.atan2(-mat[2], -mat[0])
        body = m.u32(pl + 0x374)
        mass = m.f32(body) or 1.0
        s.vx, s.vy, s.vz = (v / mass for v in m.floats(body + 0x6C, 3))
        s.speed = math.hypot(s.vx, s.vz)
        return s

    def tick(self, dt=0.02):
        """Sleep a little, unpause the game if it paused itself, read."""
        time.sleep(dt)
        while True:
            try:
                s = self.read()
            except OSError:
                time.sleep(0.05)
                continue
            now = time.time()
            if s.clock != self.last_clock:
                self.last_clock, self.clock_since = s.clock, now
                self.pauses = 0
                break
            if now - self.clock_since > 1.5:
                # Let go of everything first and do not put it back: an arrow
                # held into the pause menu moves its cursor, and J then picks
                # whatever it landed on (it once took the session to the
                # trick book). The caller's next step re-presses what it needs.
                self.hold_only(set())
                self.mark("paused", "")
                time.sleep(0.3)
                self.ev("down", "j")
                time.sleep(0.4)
                self.ev("up", "j")
                time.sleep(0.8)
                self.clock_since = time.time()
                self.pauses = getattr(self, "pauses", 0) + 1
                if self.pauses > 8 and s.clock == self.last_clock:
                    raise SystemExit("game stays paused; stopping (check the screen)")
                continue
            break
        self.s = s
        return s

    # -- input ---------------------------------------------------------------
    def ev(self, kind, k):
        (self.inj.down if kind == "down" else self.inj.up)(k)
        if kind == "down":
            self.held.add(k)
        else:
            self.held.discard(k)
        if self.log:
            self.log.write("%.4f,%d,%s,%s\n" % (time.time(), self.m.u32(dr.G_FRAME), kind, k))

    def hold_only(self, keys):
        for k in list(self.held):
            if k not in keys:
                self.ev("up", k)
        for k in keys:
            if k not in self.held:
                self.ev("down", k)

    def tap(self, k, hold=0.08):
        self.ev("down", k)
        time.sleep(hold)
        self.ev("up", k)

    # -- records -------------------------------------------------------------
    def mark(self, event, detail="", **kw):
        s = self.s
        if kw:
            detail = (detail + " " if detail else "") + " ".join(
                "%s=%s" % (k, ("%.3f" % v) if isinstance(v, float) else v) for k, v in kw.items())
        line = "%.4f,%d,%.5f,%s,%s" % (time.time(), s.frame if s else -1, s.clock if s else -1,
                                       event, detail.replace(",", ";"))
        if self.marks:
            self.marks.write(line + "\n")
        print(line, flush=True)

    def snap(self, label):
        """Grab the game window now (main thread: Xlib), encode on a worker."""
        if not self.snapdir:
            return None
        rgb, w, h = self.disp.grab_rgb(self.desk)
        s = self.read()
        name = "%07d_%s.png" % (s.frame, label)
        if rgb:
            self.pool.submit(dr.write_png, os.path.join(self.snapdir, name), rgb, w, h)
        self.mark("snap", name, x=s.x, z=s.z, yaw=s.yaw, st="%x" % s.st)
        return name

    def close(self):
        self.hold_only(set())
        self.pool.shutdown()
        for f in (self.log, self.marks):
            if f:
                f.close()

    # -- building blocks -----------------------------------------------------
    def wait_clock(self, seconds, keys=None):
        """Hold `keys` (if given) for `seconds` of game time; return the reads."""
        if keys is not None:
            self.hold_only(keys)
        c0 = self.tick().clock
        out = []
        while True:
            s = self.tick()
            out.append(s)
            if s.clock - c0 >= seconds or s.clock < c0:
                return out

    def standing(self, s=None):
        s = s or self.s
        return s.st is not None and s.st not in PRONE and s.st not in DOWN and s.st != 0x02 \
            and not s.air and s.st not in AIR_STATES

    def to_rider(self, paddle=True, timeout=120.0):
        """Wait out a wipe-out, then get the rider standing. Prone: hold Up
        (if paddle) and tap F every 0.4 s. Returns True once standing."""
        t_end = time.time() + timeout
        next_f = 0.0
        while time.time() < t_end:
            s = self.tick()
            if s.st is None:
                continue
            if s.st in PRONE:
                self.hold_only({"Up"} if paddle else set())
                if time.time() >= next_f:
                    self.tap("f")
                    next_f = time.time() + 0.4
            elif s.st == 0x02 or s.st in DOWN or s.air or s.st in AIR_STATES:
                self.hold_only(set())
            else:
                self.hold_only(set())
                return True
        return False

    def steer(self, want, deadband=0.12, avoid_up=True):
        """One step of the heading controller (Left raises yaw)."""
        s = self.s
        err = wrap(want - s.yaw)
        if avoid_up:
            up = wrap(math.pi / 2 - s.yaw)
            if abs(up) > 0.3 and (0 < up < err or err < up < 0):
                err -= math.copysign(2 * math.pi, err)
        if err > deadband:
            self.hold_only({"Left"})
        elif err < -deadband:
            self.hold_only({"Right"})
        else:
            self.hold_only(set())
        return err

    def cruise_want(self, direction, z_target=5.8, gain=0.5, max_tilt=0.7):
        s = self.s
        if s.zone == 0x0E and s.z < z_target - 2:
            tilt = max_tilt
        elif s.zone == 0x05:
            tilt = -max_tilt
        else:
            tilt = max(-max_tilt, min(max_tilt, gain * (z_target - s.z)))
        return math.atan2(math.sin(tilt), direction * math.cos(tilt))

    def setup(self, direction, x_lo=1.0, x_hi=18.0, z_target=5.8, settle=0.3, timeout=60.0,
              tol=0.15, extra=0.0, paddle=True):
        """Ride (standing up first if need be) until the rider is on the water
        heading along the crest in `direction` (+1 = +x), inside x_lo..x_hi,
        at the face height the cruise holds, steady for `settle` game s and
        then `extra` more. Returns the read, or None if it did not get there
        (wipe-out, timeout)."""
        t_end = time.time() + timeout
        if not self.standing(self.tick()):
            if not self.to_rider(paddle):
                return None
        steady = None
        dir_now = direction
        while time.time() < t_end:
            s = self.tick()
            if not self.standing(s):
                if s.st in PRONE or s.st in DOWN:
                    if not self.to_rider(paddle):
                        return None
                    steady = None
                else:
                    self.hold_only(set())
                continue
            # Cruise between the rideable face's ends (x_min..x_max, turning
            # back at each); a trial may start once going the asked way with
            # at least `room` units of face ahead.
            if dir_now > 0 and s.x > self.a.x_max:
                dir_now = -1
            elif dir_now < 0 and s.x < self.a.x_min:
                dir_now = 1
            want = self.cruise_want(dir_now, z_target)
            err = self.steer(want)
            ahead = (self.a.x_max - s.x) if direction > 0 else (s.x - self.a.x_min)
            ok = (dir_now == direction and abs(err) < tol and ahead > self.a.room
                  and abs(s.z - z_target) < 1.5 and math.cos(s.yaw) * direction > 0.75)
            if ok:
                if steady is None:
                    steady = s.clock
                if s.clock - steady >= settle + extra:
                    return s
            else:
                steady = None
        return None


# --- probes ------------------------------------------------------------------

def probe_coast(rig, a):
    """Stand up, then no input at all until the ride ends."""
    for n in range(a.rides):
        # Get back to a prone rider first (the previous ride's end).
        t_end = time.time() + 120
        while time.time() < t_end:
            s = rig.tick()
            if s.st in PRONE:
                break
            rig.hold_only(set())
        rig.mark("coast_prone", "ride=%d" % n)
        # Stand up with F alone: no paddling, no stick.
        next_f = 0.0
        t_end = time.time() + 120
        while time.time() < t_end:
            s = rig.tick()
            if s.st in PRONE:
                if time.time() >= next_f:
                    rig.tap("f")
                    next_f = time.time() + 0.4
            elif s.st == 0x02:
                pass
            else:
                break
        rig.hold_only(set())
        s = rig.s
        rig.mark("coast_start", "ride=%d" % n, st="%x" % s.st, x=s.x, z=s.z, yaw=s.yaw,
                 speed=s.speed, zone="%x" % s.zone)
        c0 = s.clock
        zmin = zmax = s.z
        states = []
        while True:
            s = rig.tick()
            zmin, zmax = min(zmin, s.z), max(zmax, s.z)
            if not states or states[-1] != s.st:
                states.append(s.st)
            if s.st in PRONE and s.clock - c0 > 2:
                break
            if s.clock - c0 > a.max_ride:
                break
        rig.mark("coast_end", "ride=%d" % n, dur=s.clock - c0,
                 states="-".join("%x" % v for v in states[:30]), zmin=zmin, zmax=zmax)


def probe_turn(rig, a):
    rng = random.Random(a.seed)
    trials = [(k, d, sgn) for k in ("Left", "Right") for d in (0.25, 0.5, 1.0, 2.0)
              for sgn in (1, -1)] * a.reps
    rng.shuffle(trials)
    nsnap = 0
    for i, (key, dur, direction) in enumerate(trials):
        extra = rng.choice([0.0, 0.0, 0.3, 0.6])
        zt = rng.choice([4.8, 5.8, 5.8, 6.4])
        s = rig.setup(direction, z_target=zt, extra=extra)
        if s is None:
            rig.mark("turn_skip", "trial=%d" % i)
            continue
        # Straight: let go for a moment.
        rig.wait_clock(0.25, set())
        s = rig.s
        if not rig.standing(s):
            rig.mark("turn_abort", "trial=%d lost before the hold" % i)
            continue
        snap = a.snaps and nsnap < a.snap_trials
        rig.mark("turn_start", "trial=%d key=%s hold=%.2f dir=%+d" % (i, key, dur, direction),
                 x=s.x, z=s.z, yaw=s.yaw, speed=s.speed, zone="%x" % s.zone, st="%x" % s.st)
        if snap:
            nsnap += 1
            rig.snap("t%03d_%s_d%+d_0pre" % (i, key, direction))
        rig.hold_only({key})
        c0 = rig.tick().clock
        shots = [0.1, 0.25, 0.5, 1.0, 2.0] if snap else []
        while True:
            s = rig.tick()
            el = s.clock - c0
            while shots and el >= shots[0]:
                rig.snap("t%03d_%s_d%+d_h%.2f" % (i, key, direction, shots.pop(0)))
            if el >= dur:
                break
        rig.hold_only(set())
        rig.mark("turn_release", "trial=%d" % i, x=s.x, z=s.z, yaw=s.yaw, speed=s.speed,
                 st="%x" % s.st, air=s.air)
        rig.wait_clock(a.after, set())
        s = rig.s
        rig.mark("turn_end", "trial=%d" % i, x=s.x, z=s.z, yaw=s.yaw, speed=s.speed,
                 st="%x" % s.st, air=s.air)


def probe_launch(rig, a):
    """Climb toward the lip at a chosen angle and see whether he leaves the
    water. angle = radians off the crest line toward +z (pi/2 = straight up
    the face)."""
    rng = random.Random(a.seed + 1)
    trials = [(ang, mode, appr, d) for ang in (25, 45, 65, 85)
              for mode in ("release", "hold", "up", "down")
              for appr in ("face", "low") for d in (1, -1)]
    trials = [t for t in trials if (t[2] == "face" or t[3] == 1 or t[1] in ("release", "hold"))]
    trials *= a.reps
    rng.shuffle(trials)
    for i, (ang, mode, appr, direction) in enumerate(trials):
        zt = 5.8 if appr == "face" else 3.6
        s = rig.setup(direction, z_target=zt, extra=rng.choice([0.0, 0.4]))
        if s is None:
            rig.mark("launch_skip", "trial=%d" % i)
            continue
        th = math.radians(ang)
        want = math.atan2(math.sin(th), direction * math.cos(th))
        rig.mark("launch_start", "trial=%d ang=%d mode=%s appr=%s dir=%+d" % (
            i, ang, mode, appr, direction), x=s.x, z=s.z, yaw=s.yaw, speed=s.speed,
            zone="%x" % s.zone)
        # Turn onto the climbing heading (the controller holds the arrows).
        c0 = s.clock
        while True:
            s = rig.tick()
            if not rig.standing(s):
                break
            err = rig.steer(want, deadband=0.08, avoid_up=False)
            if abs(err) < 0.1 or s.clock - c0 > 2.0:
                break
        rig.mark("launch_aimed", "trial=%d" % i, x=s.x, z=s.z, yaw=s.yaw, speed=s.speed,
                 zone="%x" % s.zone, st="%x" % s.st, air=s.air)
        keys = {"release": set(), "up": {"Up"}, "down": {"Down"}, "hold": None}[mode]
        if keys is not None:
            rig.hold_only(keys)
        c0 = s.clock
        zmax, zones, launched = s.z, [], False
        while True:
            s = rig.tick()
            if keys is None and rig.standing(s):
                rig.steer(want, deadband=0.08, avoid_up=False)
            zmax = max(zmax, s.z)
            if not zones or zones[-1] != s.zone:
                zones.append(s.zone)
            if s.air:
                launched = True
                rig.hold_only(set())
                rig.mark("launch_air", "trial=%d" % i, x=s.x, y=s.y, z=s.z, yaw=s.yaw,
                         speed=s.speed, vy=s.vy, st="%x" % s.st, zone="%x" % s.zone)
                break
            if s.st in DOWN or s.st in PRONE:
                break
            if s.clock - c0 > a.climb:
                break
        rig.hold_only(set())
        rig.mark("launch_end", "trial=%d launched=%d" % (i, launched), zmax=zmax,
                 zones="-".join("%x" % v for v in zones[:20]), st="%x" % s.st)
        # Let him come down, then carry on.
        rig.wait_clock(2.5 if launched else 0.5, set())


def probe_launch_lip(rig, a):
    """Climb to the top of the face (zone 5), then run along the top toward
    one end of the wave with a small upward tilt, holding the heading (or
    letting go), until he leaves the water, wipes out, or runs 7 game s.
    The one live launch seen in the turn probe (0x57 -> 0x12 -> 0x0b) came
    from running along the top into zone 7 near x 33."""
    rng = random.Random(a.seed + 2)
    trials = [(d, tilt, mode) for d in (1, -1) for tilt in (0.1, 0.3, 0.5)
              for mode in ("hold", "release")] * a.reps
    rng.shuffle(trials)
    for i, (direction, tilt, mode) in enumerate(trials):
        s = rig.setup(direction, z_target=5.8)
        if s is None:
            rig.mark("lip_skip", "trial=%d" % i)
            continue
        rig.mark("lip_start", "trial=%d dir=%+d tilt=%.2f mode=%s" % (i, direction, tilt, mode),
                 x=s.x, z=s.z, yaw=s.yaw, speed=s.speed, zone="%x" % s.zone)
        c0 = s.clock
        climb = math.atan2(math.sin(0.7), direction * math.cos(0.7))
        while True:                       # up to the top
            s = rig.tick()
            if not rig.standing(s) or s.zone == 0x05 or s.z > 7.2 or s.clock - c0 > 3:
                break
            rig.steer(climb, deadband=0.08, avoid_up=False)
        rig.mark("lip_top", "trial=%d" % i, x=s.x, y=s.y, z=s.z, yaw=s.yaw, speed=s.speed,
                 zone="%x" % s.zone, st="%x" % s.st)
        want = math.atan2(math.sin(tilt), direction * math.cos(tilt))
        c1 = s.clock
        zones, states, launched = [s.zone], [s.st], False
        while True:
            s = rig.tick()
            if mode == "hold" or s.clock - c1 < 0.4:
                if rig.standing(s):
                    rig.steer(want, deadband=0.08, avoid_up=False)
                else:
                    rig.hold_only(set())
            else:
                rig.hold_only(set())
            if zones[-1] != s.zone:
                zones.append(s.zone)
            if states[-1] != s.st:
                states.append(s.st)
            if s.air and not launched:
                launched = True
                rig.mark("lip_air", "trial=%d" % i, x=s.x, y=s.y, z=s.z, yaw=s.yaw,
                         speed=s.speed, vy=s.vy, st="%x" % s.st, zone="%x" % s.zone)
            if s.st in DOWN or s.st in PRONE or s.clock - c1 > 7 or (launched and not s.air):
                break
        rig.hold_only(set())
        rig.mark("lip_end", "trial=%d launched=%d" % (i, launched), x=s.x, z=s.z,
                 zones="-".join("%x" % v for v in zones[:30]),
                 states="-".join("%x" % v for v in states[:30]))
        rig.wait_clock(1.0, set())


def probe_limits(rig, a):
    """Ride straight out of the rideable face: toward the shore (-z, the flat
    in front), over the back (+z), and off each end (+x, -x). Hold the
    heading until the game intervenes."""
    targets = [("front", -math.pi / 2), ("back", math.pi / 2), ("right", 0.0),
               ("left", math.pi)] * a.reps
    for i, (name, want) in enumerate(targets):
        direction = -1 if name == "left" else 1
        s = rig.setup(direction, x_lo=4.0, x_hi=16.0)
        if s is None:
            rig.mark("limits_skip", "trial=%d" % i)
            continue
        rig.mark("limits_start", "trial=%d target=%s" % (i, name), x=s.x, z=s.z, yaw=s.yaw,
                 speed=s.speed, zone="%x" % s.zone)
        c0 = s.clock
        ext = [s.x, s.x, s.z, s.z]
        states, zones = [s.st], [s.zone]
        while True:
            s = rig.tick()
            if rig.standing(s):
                rig.steer(want, deadband=0.1, avoid_up=False)
            else:
                rig.hold_only(set())
            ext = [min(ext[0], s.x), max(ext[1], s.x), min(ext[2], s.z), max(ext[3], s.z)]
            if states[-1] != s.st:
                states.append(s.st)
            if zones[-1] != s.zone:
                zones.append(s.zone)
            if s.st in PRONE and s.clock - c0 > 1:
                break
            if s.clock - c0 > a.limit_time:
                break
        rig.hold_only(set())
        rig.mark("limits_end", "trial=%d target=%s" % (i, name), dur=s.clock - c0,
                 xmin=ext[0], xmax=ext[1], zmin=ext[2], zmax=ext[3],
                 states="-".join("%x" % v for v in states[:40]),
                 zones="-".join("%x" % v for v in zones[:40]))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("probe", choices=["coast", "turn", "launch", "launch_lip", "limits"])
    ap.add_argument("--log")
    ap.add_argument("--marks")
    ap.add_argument("--snaps", default=None, help="directory for window grabs")
    ap.add_argument("--snap-trials", type=int, default=12, help="turn: trials to photograph")
    ap.add_argument("--rides", type=int, default=8, help="coast: rides")
    ap.add_argument("--max-ride", type=float, default=150.0, help="coast: give up after (game s)")
    ap.add_argument("--reps", type=int, default=6)
    ap.add_argument("--after", type=float, default=1.5, help="turn: game s watched after release")
    ap.add_argument("--climb", type=float, default=3.0, help="launch: game s to wait for air")
    ap.add_argument("--limit-time", type=float, default=25.0, help="limits: game s per trial")
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--x-min", type=float, default=-5.0, help="cruise: turn back toward +x here")
    ap.add_argument("--x-max", type=float, default=24.0, help="cruise: turn back toward -x here")
    ap.add_argument("--room", type=float, default=10.0,
                    help="setup: face (x units) left ahead before a trial may start")
    a = ap.parse_args()
    import lease
    lease.guard("probe_real")
    rig = Rig(a)
    try:
        {"coast": probe_coast, "turn": probe_turn, "launch": probe_launch,
         "launch_lip": probe_launch_lip, "limits": probe_limits}[a.probe](rig, a)
    finally:
        rig.close()


if __name__ == "__main__":
    main()
