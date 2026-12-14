#!/usr/bin/env python3
"""Every action key in every situation on the real game, recorded; and placing the rider.

    python3 tools/compare/coverage_real.py --prove [--trials 5]
    python3 tools/compare/coverage_real.py --beach sebastian \\
        --out captures/compare/snap/coverage_sebastian_1.snap [--trials 5]
    python3 tools/compare/coverage_real.py --query --beach sebastian \\
        --out captures/compare/snap/query_sebastian_1.snap [--no-paddle]
    python3 tools/compare/coverage_real.py --takeoff --beach sebastian --max-mb 300 \\
        --out captures/compare/snap/takeoff_sebastian_1.snap [--min-cycles 24]
    python3 tools/compare/coverage_real.py --summary FILE.snap ...

Root inside WSL; the game must be running in a free surf. Attaches with
gamectl (fixed step on) and pins the rider's step h (below). Writes only to
the game's memory (every write is undone by a restart of the game).

The step pin. The body's RK4 step h (body+0x80) is the frame's wall-clock
elapsed time clamped to 0.1 s (0x5100e4..0x510112), passed by argument into
the session update; 0x4a3390 also copies it to 0x6e222c. Fixed step governs
G_DT only. Writing 0x6e222c at a stop does nothing: 0x4a3390 rewrites it
before the rider runs (measured, PROBES.md "Census"). HPin instead patches the
clamp in memory: both clamp constants' loads (0x5100ec, 0x5100fb) read
0x62f94c (= 1/60) and the `jne` at 0x51010c that keeps an elapsed below the
clamp is NOPed, so every frame's elapsed is exactly 1/60. Restored on detach, also
when a signal or atexit detaches (a gamectl detach hook); a pin a killed run
left is restored by `gamectl.py --recover`, `--unpin`, or the next HPin.

Placement (place()): writes a saved state back into the live game at a stop:
the player object (0x1a54 bytes), the body (0xc0 bytes: position,
orientation, velocity, momentum, step, ...), both node matrices and the wave
globals of snap_real.REGIONS, all from one snapshot record of this session.
A record from another session (the demos) can only give the body's
position/orientation/velocity/momentum and the node matrices (place_motion()).

The query tap (snap_real.QueryTap) is on whenever a Rig is: every record's
wave2 region carries the request of the frame's main surface query.

--query records the wave-query corpus (query_ride(): random arrows, every
frame from a respawn through whole wave lives, nothing placed); --summary
prints per file the records, rider records per state, wave lives, phases and
stages, and how the tap's request agrees with the recorded query.
"""

import argparse
import json
import math
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gamectl      # noqa: E402
import snap_real    # noqa: E402
import snapshot     # noqa: E402
import tap_real     # noqa: E402

PLAYER_SIZE = 0x1A54
BODY_SIZE = 0xC0
P_IDLE = gamectl.P_IDLE

# h pin: address -> (original bytes, patched bytes)
H_PATCH = {
    0x5100EC: ("44e36200", "4cf96200"),   # fld [0x62e344] (0.1)   -> fld [0x62f94c] (1/60)
    0x5100FB: ("48f96200", "4cf96200"),   # fld [0x62f948] (1/30)  -> fld [0x62f94c]
    0x51010C: ("7506", "9090"),           # jne keep-elapsed      -> always the clamp
}
ONE_60 = 0x62F94C


class HPin:
    """The step pin. On while entered; off() puts the clamp back. off() is also
    registered as a gamectl detach hook, so a signal (gamectl's handler
    detaches) or atexit restores the clamp while the game is still held."""

    def __init__(self, g):
        self.g = g
        self.on = False
        self.leftover = False

    def __enter__(self):
        g = self.g
        if not g.held:
            raise RuntimeError("the step pin is only written while the game is held")
        if struct.unpack("<f", g.read(ONE_60, 4))[0] != struct.unpack("<f", struct.pack(
                "<f", 1 / 60))[0]:
            raise RuntimeError("0x62f94c is not 1/60")
        got = {a: g.read(a, len(orig) // 2).hex() for a, (orig, new) in H_PATCH.items()}
        for a, (orig, new) in H_PATCH.items():
            if got[a] not in (orig, new):
                raise RuntimeError("code at %#x is %s, expected %s" % (a, got[a], orig))
        if any(got[a] == new for a, (orig, new) in H_PATCH.items()):
            # A killed run's pin: put the originals back before pinning again.
            self.leftover = True
            print("coverage_real: the step pin was left on by an earlier run; restored "
                  "(%s)" % ", ".join("%#x" % a for a, (o, n) in H_PATCH.items()
                                     if got[a] == n), file=sys.stderr)
            unpin_h(g)
        g.on_detach.append(self.off)
        self.on = True
        for a, (orig, new) in H_PATCH.items():
            g.write(a, bytes.fromhex(new))
        return self

    def __exit__(self, *exc):
        self.off()

    def off(self):
        """Restore the clamp. Once: a failed write is not retried. Only while
        the game is held: with the tracer gone (game running) it is left in
        (harmless; gamectl.py --recover or the next HPin removes it)."""
        if not self.on:
            return
        self.on = False
        if self.off in self.g.on_detach:
            self.g.on_detach.remove(self.off)
        if self.g.mem is None:
            raise RuntimeError("the step pin cannot be restored: detached without the hook")
        if not self.g.held:
            print("coverage_real: game not held; the step pin is left in "
                  "(gamectl.py --recover removes it)", file=sys.stderr)
            return
        for a, (orig, new) in H_PATCH.items():
            self.g.write(a, bytes.fromhex(orig))


def unpin_h(g):
    """Put the clamp back if a killed run left it patched. Returns how many of
    the three patches were undone."""
    n = 0
    for a, (orig, new) in H_PATCH.items():
        if g.read(a, len(new) // 2).hex() == new:
            g.write(a, bytes.fromhex(orig))
            n += 1
    return n


# --- reading and placing ------------------------------------------------------

def u32(b, o):
    return struct.unpack_from("<I", b, o)[0]


def targets(g, p):
    """The live addresses the regions come from: dict name -> address."""
    pl = tap_real.player_ptr(p, 0)
    node = p.u32(pl + tap_real.P_NODE)
    node2 = p.u32(pl + snap_real.P_NODE2)
    body = p.u32(pl + tap_real.P_BODY)
    return {"player": pl, "node": node + snap_real.NODE_MATRIX,
            "node2": node2 and node2 + snap_real.NODE_MATRIX, "body": body}


def regions_of(rec):
    """A snapshot Record's regions, or a snap_real.Stop's, as a dict."""
    if isinstance(rec, dict):
        return rec
    if hasattr(rec, "regions"):
        rec = rec.regions
        if isinstance(rec, dict):
            return rec
    return dict(zip([n for n, _ in snap_real.REGIONS], rec))


def place(g, p, rec, wave=True, skip=()):
    """Write a same-session record's state back. `skip`: player offsets (4-byte
    words) not to write."""
    r = regions_of(rec)
    t = targets(g, p)
    if u32(r["player"], tap_real.P_NODE) != p.u32(t["player"] + tap_real.P_NODE):
        raise RuntimeError("the record is from another session (node pointer differs)")
    pl = bytearray(r["player"][:PLAYER_SIZE])
    live = g.read(t["player"], PLAYER_SIZE)
    for o in skip:
        pl[o:o + 4] = live[o:o + 4]
    g.write(t["player"], bytes(pl))
    g.write(t["body"], r["body"][:BODY_SIZE])
    g.write(t["node"], r["node"])
    if t["node2"]:
        g.write(t["node2"], r["node2"])
    if wave:
        for i, a in enumerate(snap_real.WAVE_GLOBALS):
            g.write(a, r["wave"][4 * i:4 * i + 4])


B_POS, B_ORIENT, B_VEL, B_MOM = 0x20, 0x2C, 0x14, 0x6C


def place_motion(g, p, rec):
    """From a record of another session (a demo): body position, orientation
    (three rows, stride 16), velocity, momentum, and the node matrices."""
    r = regions_of(rec)
    t = targets(g, p)
    b = r["body"]
    g.write(t["body"] + B_POS, b[B_POS:B_POS + 12])
    for row in range(3):
        o = B_ORIENT + 16 * row
        g.write(t["body"] + o, b[o:o + 12])
    g.write(t["body"] + B_VEL, b[B_VEL:B_VEL + 12])
    g.write(t["body"] + B_MOM, b[B_MOM:B_MOM + 12])
    g.write(t["node"], r["node"])
    if t["node2"]:
        g.write(t["node2"], r["node2"])


def diff_words(a, b, size=None, tol=0.0):
    """[(offset, a_word, b_word)] for 4-byte words that differ (floats beyond tol)."""
    size = size or min(len(a), len(b))
    out = []
    for o in range(0, size - 3, 4):
        wa, wb = a[o:o + 4], b[o:o + 4]
        if wa == wb:
            continue
        if tol:
            fa, fb = struct.unpack("<f", wa)[0], struct.unpack("<f", wb)[0]
            if abs(fa - fb) <= tol:
                continue
        out.append((o, wa, wb))
    return out


def node_pos(r):
    return struct.unpack_from("<3f", regions_of(r)["node"], 0x30)


def body_pos(r):
    return struct.unpack_from("<3f", regions_of(r)["body"], B_POS)


def dist(a, b):
    return max(abs(x - y) for x, y in zip(a, b))


def state_of(r):
    return u32(regions_of(r)["player"], tap_real.P_STATE)


def compare(want, got):
    """What differs between two records' regions, for the placement report."""
    w, gt = regions_of(want), regions_of(got)
    rep = {"node_pos": dist(node_pos(w), node_pos(gt)),
           "body_pos": dist(body_pos(w), body_pos(gt)),
           "state": (state_of(w), state_of(gt))}
    for name, size in (("player", PLAYER_SIZE), ("body", BODY_SIZE), ("node", 0x40),
                       ("node2", 0x40), ("wave", 52)):
        rep[name] = diff_words(w[name], gt[name], size)
    return rep


def fmt_diff(rep, limit=40):
    out = ["node pos max|d| %.3g, body pos max|d| %.3g, state %x vs %x" % (
        rep["node_pos"], rep["body_pos"], rep["state"][0], rep["state"][1])]
    for name in ("player", "body", "node", "node2", "wave"):
        d = rep[name]
        if not d:
            continue
        out.append("  %s: %d words differ" % (name, len(d)))
        for o, a, b in d[:limit]:
            fa, fb = struct.unpack("<f", a)[0], struct.unpack("<f", b)[0]
            out.append("    +%#06x  want %s (%.6g)  got %s (%.6g)" % (o, a.hex(), fa, b.hex(), fb))
    return "\n".join(out)


# --- held stepping ---------------------------------------------------------------

class Rig:
    """An attached, held, h-pinned game with key injection."""

    def __init__(self):
        import drive_real
        self.g = gamectl.Game().attach()
        try:
            self.p = tap_real.Proc(self.g.pid)
            bad = gamectl.check_build(self.p)
            if bad:
                raise RuntimeError("not the analysed build (%s)" % bad)
            self.g.set_fixed_step(True)
            # Code is patched only while held: after the first step.
            snap_real.step(self.g)
            self.pin = HPin(self.g).__enter__()
            self.tap = snap_real.QueryTap(self.g).__enter__()
            self.inj = drive_real.Injector(drive_real.Display())
        except BaseException:
            snap_real.safe_detach(self.g)     # runs the pin's detach hook
            raise
        self.held = set()
        self.model = None

    def close(self):
        """Release keys, unpin, detach. Never raises: a dead game must not
        replace the exception the caller is unwinding with."""
        for k in list(self.held):
            try:
                self.inj.up(k)
            except Exception as e:
                print("coverage_real: key up %s: %s" % (k, e), file=sys.stderr)
        self.held.clear()
        for what, off in (("unpin", self.pin.off), ("query tap", self.tap.off)):
            try:
                off()
            except Exception as e:
                print("coverage_real: %s: %s" % (what, e), file=sys.stderr)
        snap_real.safe_detach(self.g)

    def key(self, name, down):
        (self.inj.down if down else self.inj.up)(name)
        (self.held.add if down else self.held.discard)(name)

    def keys(self, want):
        """Hold exactly the keys in `want`."""
        for k in list(self.held - set(want)):
            self.key(k, False)
        for k in set(want) - self.held:
            self.key(k, True)

    def stop(self):
        s = snap_real.Stop(self.g, self.p)
        if s.regions is not None:
            if self.model is None or self.model[0] != s.pl:
                key = u32(s.regions[0], tap_real.P_DEVICE_KEY)
                self.model = (s.pl, tap_real.InputModel(self.p, key))
            s.inp = self.model[1].read() or (0.0, 0.0, 0)
        else:
            s.inp = (0.0, 0.0, 0)
        return s

    def step(self):
        snap_real.step(self.g)

    def unpause(self, tries=6):
        """If the pause menu is up (the idle timer opens it at 180 s, also while
        nobody is attached), press J on its first item, CONTINUE."""
        for _ in range(tries):
            s = self.stop()
            if not s.flags & snapshot.PAUSED:
                return s
            self.keys(["j"])
            for _ in range(8):
                self.step()
            self.keys([])
            for _ in range(30):
                self.step()
        s = self.stop()
        if s.flags & snapshot.PAUSED:
            raise RuntimeError("the game stays paused")
        return s

    def unidle(self, s):
        """Keep the idle pause away; True if written."""
        if s.regions is not None and struct.unpack_from("<f", s.regions[0], P_IDLE)[0] > 100:
            self.g.write(s.pl + P_IDLE, b"\0\0\0\0")
            return True
        return False


RIDING_NOT = {4, 5, 6, 0x54}


def prove(trials=5, log=print):
    """Step 2: record a standing frame N and N+1, ride on, write N back, step,
    compare with N+1. Returns (passes, trials, reports)."""
    rig = Rig()
    reports = []
    try:
        rig.unpause()
        # stand up if prone
        for _ in range(600):
            s = rig.stop()
            rig.unidle(s)
            st = state_of(s.regions) if s.regions else None
            if st is not None and st not in RIDING_NOT and not s.regions[0][tap_real.P_AIRBORNE]:
                break
            rig.keys(["f"] if (s.frame // 20) % 2 == 0 else [])
            rig.step()
        rig.keys([])
        for t in range(trials):
            for _ in range(10 + 7 * t):
                rig.step()
            a = rig.stop()
            if a.regions is None or state_of(a.regions) in RIDING_NOT:
                log("trial %d: not riding (state %s); standing up again" % (
                    t, a.regions and hex(state_of(a.regions))))
                for _ in range(400):
                    rig.keys(["f"] if (_ // 20) % 2 == 0 else [])
                    rig.step()
                    a = rig.stop()
                    rig.unidle(a)
                    if a.regions and state_of(a.regions) not in RIDING_NOT:
                        break
                rig.keys([])
                for _ in range(30):
                    rig.step()
                a = rig.stop()
            rig.unidle(a)          # before the saved record: the write lands in it
            a = rig.stop()
            rig.step()
            b = rig.stop()
            for _ in range(45):
                rig.step()
            place(rig.g, rig.p, a.regions)
            rig.step()
            c = rig.stop()
            rep = compare(b.regions, c.regions)
            moved = dist(node_pos(a.regions), node_pos(b.regions))
            ok = (rep["node_pos"] <= 1e-3 and rep["body_pos"] <= 1e-3 and moved > 1e-3
                  and not (a.flags | b.flags | c.flags) & snapshot.PAUSED)
            rep["moved"] = moved
            reports.append((t, ok, rep, a.frame, c.frame))
            log("trial %d (saved frame %d, state %x, moved %.4g in the recorded frame): %s\n%s"
                % (t, a.frame, state_of(a.regions), moved, "PASS" if ok else "FAIL",
                   fmt_diff(rep, 12)))
    finally:
        rig.close()
    return sum(r[1] for r in reports), len(reports), reports


# --- the matrix ----------------------------------------------------------------

ACTION_KEYS = [("F", "f"), ("J", "j"), ("G", "g"), ("C", "c"), ("N", "n"), ("M", "m"),
               ("KP7", "KP_Home"), ("KP9", "KP_Prior")]      # default bindings (tap_real)
MODS = [None, "Left", "Right", "Up", "Down"]
SITUATIONS = ["lying", "paddling", "standing_slow", "standing_fast", "mid_turn", "climbing",
              "zone7_top", "air_rising", "air_falling", "tube"]
ALL_SITUATIONS = list(SITUATIONS)
KEY_HOLD = 15          # frames the action key is held
TRIAL_FRAMES = 30      # records after the press
LIB_GAP = 40           # frames between library frames of one situation


def motion(r):
    """(velocity xyz, speed, heading sign along x) from a record's body."""
    b = regions_of(r)["body"]
    mass = struct.unpack_from("<f", b, 0)[0]
    mom = struct.unpack_from("<3f", b, B_MOM)
    v = [m / mass for m in mom] if mass > 0 else [0.0, 0.0, 0.0]
    m = struct.unpack_from("<16f", regions_of(r)["node"], 0)
    nose_x = -m[0]                       # the nose is the node's local -X (tap_real)
    return v, (v[0] ** 2 + v[1] ** 2 + v[2] ** 2) ** 0.5, 1 if nose_x >= 0 else -1


def situations(r, held):
    """The situations a record is in. `held`: frames each arrow has been held
    (dict), for paddling and mid-turn. Measured definitions: lying/paddling are
    the prone states 4/5/6 (drive_real.PRONE): paddling is state 6 or Up held
    >= 20 frames, lying the rest (4 is the respawn, which F does not stand up
    from in 30 frames; 5 lying in the wave); standing = any other state but
    0x54 and 2 (the stand-up) with airborne 0; slow < 4 and fast > 10 units/s (body velocity); mid-turn = Left or Right held >= 18
    frames while standing; climbing = standing, velocity z > 2 (the face rises
    with +z) and node z > 2; zone7_top = zone 7 (live zone word); air = airborne
    byte 1 and a state other than 0x54, rising/falling by velocity y; tube =
    zone 1 while standing."""
    reg = regions_of(r)
    pl = reg["player"]
    st = u32(pl, tap_real.P_STATE)
    zone = u32(pl, tap_real.P_ZONE)
    air = pl[tap_real.P_AIRBORNE]
    v, speed, _ = motion(r)
    out = set()
    if st in (4, 5, 6):
        # census: 4 -> 6 and 5 -> 6 under Up; 6 is the paddling state
        out.add("paddling" if st == 6 or held.get("Up", 0) >= 20 else "lying")
        return out
    if st in (0x54, 2):
        # 2 is the stand-up (6 -> 2 -> 4a under F). Measured: written back
        # from the regions alone it goes to 4a on the next frame, where the
        # game kept 2 for ~70 frames; its timer lives outside the regions
        # (PROBES.md "The real game against itself"), so it is not a placement
        # start.
        return out
    if air:
        out.add("air_rising" if v[1] > 0 else "air_falling")
        return out
    if speed < 4:
        out.add("standing_slow")
    if speed > 10:
        out.add("standing_fast")
    if held.get("Left", 0) >= 18 or held.get("Right", 0) >= 18:
        out.add("mid_turn")
    if v[2] > 2 and node_pos(r)[2] > 2:
        out.add("climbing")
    if zone == 7:
        out.add("zone7_top")
    if zone == 1:
        out.add("tube")
    return out


class Recorder:
    """snapshot.Writer with snap_real's header, fed from Rig stops."""

    def __init__(self, path, beach, notes):
        header = {"pe_timestamp": tap_real.PE_TIMESTAMP, "beach": beach, "fixed_step": True,
                  "regions": [{"name": n, "size": s} for n, s in snap_real.REGIONS],
                  "notes": snap_real.NOTES + " " + notes}
        self.w = snapshot.Writer(path, header)
        self.n = 0

    def write(self, s, written=False):
        flags = s.flags | (snapshot.WRITTEN if written else 0)
        self.w.write(s.frame, s.clock, s.dt, flags, s.inp[0], s.inp[1], s.inp[2], s.regions)
        self.n += 1

    def close(self):
        self.w.close()


H_NOTE = ("The rider's step h is pinned to 1/60 for the whole recording by patching the "
          "elapsed-time clamp at 0x5100ec/0x5100fb/0x51010c in memory (coverage_real.HPin; "
          "body+0x80 reads 1/60). ")


def build_library(rig, rec, frames, rng, log):
    """Ride with random held arrows (F to stand, Up to paddle when prone), record
    every frame, and keep frames of each situation, LIB_GAP apart, per direction."""
    lib = {s: {1: [], -1: []} for s in ALL_SITUATIONS}
    last = {}
    held = {}
    plan, left = [], 0
    s = rig.unpause()
    for i in range(frames):
        s = rig.stop()
        w = rig.unidle(s)
        if w:
            s = rig.stop()
        rec.write(s, written=w)
        if s.flags & snapshot.PAUSED:
            rig.unpause()
            continue
        if s.regions is not None:
            st = state_of(s.regions)
            for sit in situations(s.regions, held):
                # LIB_GAP apart per (situation, state), so rare states get frames too
                if i - last.get((sit, st), -10 ** 9) >= LIB_GAP:
                    lib[sit][motion(s.regions)[2]].append(s.regions)
                    last[(sit, st)] = i
        else:
            st = None
        if left <= 0:
            if st in (4, 5, 6):
                # paddle 0-3 s, then stand
                plan = [["Up"]] * rng.choice([0, 60, 120, 180]) + [["f"]] * 12
            else:
                k = rng.choice([[], [], ["Left"], ["Right"], ["Left"], ["Right"], ["Up"],
                                ["Down"], ["Right", "Up"], ["Left", "Up"]])
                plan = [k] * rng.randint(8, 70)
            left = len(plan)
        want = plan[len(plan) - left]
        left -= 1
        for k in ("Left", "Right", "Up", "Down"):
            held[k] = held.get(k, 0) + 1 if k in want else 0
        rig.keys(want)
        rig.step()
    rig.keys([])
    log("library: " + ", ".join("%s %d/%d" % (k, len(v[1]), len(v[-1])) for k, v in lib.items()))
    return lib


RARE = ("zone7_top", "air_rising", "air_falling", "tube")


def yaw(r):
    m = struct.unpack_from("<16f", regions_of(r)["node"], 0)
    return math.atan2(-m[2], -m[0])          # tap_real's yaw: nose (-row 0) in x, z


def hunt(rig, rec, lib, attempts, frames, rng, log):
    """Look for the rare situations: from standing library frames heading +x,
    steer on yaw toward a random heading near +x (Left raises yaw, PROBES.md)
    for up to `frames` frames, and keep frames of the rare situations. The
    launches seen so far all came from riding into zone 7 at the +x end
    (PROBES.md)."""
    starts = [f for s in ("standing_fast", "standing_slow", "climbing", "mid_turn")
              for f in lib[s][1]]
    if not starts:
        log("hunt: no standing frame heading +x")
        return
    last = {s: -10 ** 9 for s in RARE}
    n = 0
    for a in range(attempts):
        rig.unpause()
        place(rig.g, rig.p, rng.choice(starts))
        target = rng.uniform(-0.3, 0.5)
        written = True
        for i in range(frames):
            rig.step()
            s = rig.stop()
            rec.write(s, written=written)
            written = False
            n += 1
            if s.regions is None or state_of(s.regions) == 0x54:
                break
            for sit in situations(s.regions, {}) & set(RARE):
                if n - last[sit] >= 10:
                    lib[sit][motion(s.regions)[2]].append(s.regions)
                    last[sit] = n
            err = (target - yaw(s.regions) + math.pi) % (2 * math.pi) - math.pi
            rig.keys(["Left"] if err > 0.12 else ["Right"] if err < -0.12 else [])
        rig.keys([])
    log("hunt (%d attempts, %d frames): " % (attempts, n) +
        ", ".join("%s %d/%d" % (k, len(lib[k][1]), len(lib[k][-1])) for k in RARE))


def spread(frames):
    """Library frames reordered round-robin over their state ids, so a cell's
    few trials see each state the situation was found in."""
    by = {}
    for f in frames:
        by.setdefault(state_of(f), []).append(f)
    out = []
    lists = list(by.values())
    for i in range(max(len(v) for v in lists)):
        out += [v[i] for v in lists if i < len(v)]
    return out


def run_matrix(rig, rec, lib, trials, log, rng, out):
    """For each situation with library frames, key and modifier: `trials`
    trials, alternating direction of travel, appended to `out`."""
    for sit in SITUATIONS:
        pool = {d: spread(lib[sit][d]) for d in (1, -1) if lib[sit][d]}
        if not pool:
            log("%s: no library frame; cells not reached" % sit)
            continue
        for name, ks in ACTION_KEYS:
            for mod in MODS:
                for t in range(trials):
                    d = (1, -1)[t % 2] if len(pool) == 2 else next(iter(pool))
                    k = t // 2 if len(pool) == 2 else t
                    frame = pool[d][k % len(pool[d])]
                    base = []
                    if sit == "paddling" and mod != "Down":
                        base = ["Up"]
                    if sit == "mid_turn":
                        base = [] if mod in ("Left", "Right") else [rng.choice(["Left", "Right"])]
                    hold = base + ([mod] if mod else [])
                    out.append(trial(rig, rec, frame, sit, name, ks, mod, hold, d))
        log("%s: %d trials so far" % (sit, len(out)))


def trial(rig, rec, frame, sit, name, ks, mod, hold, d):
    s = rig.unpause()
    if s.flags & snapshot.PAUSED:
        raise RuntimeError("paused")
    place(rig.g, rig.p, frame)
    rig.keys(hold)
    rig.step()                       # the placed frame, arrows already held
    s = rig.stop()
    rec.write(s, written=True)
    place_frame = s.frame
    reached = s.regions is not None and (
        sit in situations(s.regions, {"Up": 99 if "Up" in hold else 0,
                                      "Left": 99 if "Left" in hold else 0,
                                      "Right": 99 if "Right" in hold else 0}))
    start = state_of(s.regions) if s.regions else None
    rig.keys(hold + [ks])
    outcome = None
    for i in range(TRIAL_FRAMES):
        if i == KEY_HOLD:
            rig.keys(hold)
        rig.step()
        s = rig.stop()
        rec.write(s)
        if s.regions is not None and outcome is None and state_of(s.regions) != start:
            outcome = "%x->%x" % (start, state_of(s.regions))
    rig.keys([])
    return {"situation": sit, "key": name, "mod": mod, "dir": d, "place_frame": place_frame,
            "press_frame": place_frame + 1, "end_frame": s.frame, "reached": reached,
            "start_state": "%x" % start if start is not None else None,
            "outcome": outcome or "no change"}


def coverage(beach, out, trials, lib_frames, seed, hunt_n=0, log=print):
    rng = random.Random(seed)
    rig = Rig()
    try:
        name = tap_real.beach_name(rig.p) or ""
        if beach and beach.upper() not in name.upper():
            raise RuntimeError("the session is at %s, not %s" % (name, beach))
        lib_path = os.path.splitext(out)[0] + "_lib.snap"
        rec = Recorder(lib_path, name, H_NOTE + "coverage_real.py library ride: random "
                       "held arrows, F to stand, Up to paddle; then the hunt for the rare "
                       "situations (placed from standing frames, WRITTEN, steered on yaw).")
        try:
            lib = build_library(rig, rec, lib_frames, rng, log)
            if hunt_n and any(s in SITUATIONS for s in RARE):
                hunt(rig, rec, lib, hunt_n, 300, rng, log)
        finally:
            rec.close()
        rec = Recorder(out, name, H_NOTE + "coverage_real.py matrix: each trial places the "
                       "rider from a library frame of this session (place(): player, body, "
                       "nodes, wave globals; the record after it is WRITTEN), holds the "
                       "modifier, presses the key for %d frames, records %d frames. Trials: "
                       "<name>.cells.json." % (KEY_HOLD, TRIAL_FRAMES))
        cells = []
        try:
            run_matrix(rig, rec, lib, trials, log, rng, cells)
        finally:
            rec.close()
            with open(os.path.splitext(out)[0] + ".cells.json", "w") as f:
                json.dump({"beach": name, "trials": cells,
                           "library": {k: [len(v[1]), len(v[-1])] for k, v in lib.items()}}, f)
        log("%d trials, %d reached -> %s" % (len(cells), sum(c["reached"] for c in cells), out))
    finally:
        rig.close()


# --- the wave-query corpus ------------------------------------------------------

RIDING = (0x4A, 0x1C, 0x3D, 0x32)
W_PHASE, W_WAVE, W_STAGE, W_MODE = 1, 8, 9, 11      # words of the wave region


def wave_words(r):
    return struct.unpack("<13I", regions_of(r)["wave"])


def random_steer(rng, st, paddle=True, paddle_frames=None):
    """build_library's random-arrow plan for the next stretch: paddle 0-3 s
    (none without `paddle`; with `paddle_frames`: idle in state 4, then exactly
    that many from the first state-5/6 stop) and stand when
    prone, else hold a random arrow set for 8-70 frames."""
    if st in (4, 5, 6):
        if paddle_frames is not None:
            # A normal pause: no keys until the get-up clip (state 4) ends,
            # then paddle exactly `paddle_frames` from the first state-5/6 stop.
            if st == 4:
                return [[]]
            return [["Up"]] * paddle_frames + [["f"]] * 12
        return [["Up"]] * (rng.choice([0, 60, 120, 180]) if paddle else 0) + [["f"]] * 12
    k = rng.choice([[], [], ["Left"], ["Right"], ["Left"], ["Right"], ["Up"], ["Down"],
                    ["Right", "Up"], ["Left", "Up"]])
    return [k] * rng.randint(8, 70)


class FeedbackSteer:
    """drive_real.ride_feedback's heading controller (REAL_TAP.md, "A ride that
    lasts"), on the held stop's regions instead of live reads: prone, hold Up
    and tap F; standing, head along the crest (+-x) tilted toward z_target
    (climb in the flat zone 0xe, drop in zone 5), reverse past x_max / x_min
    and never turn through yaw +pi/2; air and wipe-out, let go. Defaults are
    drive_real's (Sebastian geometry)."""

    def __init__(self, z_target=5.8, gain=0.5, max_tilt=0.7, deadband=0.12,
                 x_min=-1.0, x_max=20.0):
        self.z_target, self.gain, self.max_tilt = z_target, gain, max_tilt
        self.deadband, self.x_min, self.x_max = deadband, x_min, x_max
        self.direction = None
        self.n = 0

    def keys(self, s):
        self.n += 1
        if s.regions is None:
            return []
        reg = regions_of(s.regions)
        st = state_of(reg)
        air = reg["player"][tap_real.P_AIRBORNE]
        zone = u32(reg["player"], tap_real.P_ZONE)
        x, _, z = node_pos(reg)
        wrap = lambda a: (a + math.pi) % (2 * math.pi) - math.pi
        if st in (4, 5, 6) or st == 0x54:
            self.direction = None
        if st in (4, 5, 6):
            return ["Up", "f"] if self.n % 24 < 5 else ["Up"]
        if air or st in (0x54, 0x0B, 0x57, 0x02):
            return []
        if self.direction is None:
            self.direction = -1 if x > (self.x_min + self.x_max) / 2 else 1
        if self.direction > 0 and x > self.x_max:
            self.direction = -1
        elif self.direction < 0 and x < self.x_min:
            self.direction = 1
        if zone == 0x0E and z < self.z_target - 2:
            tilt = self.max_tilt
        elif zone == 0x05:
            tilt = -self.max_tilt
        else:
            tilt = max(-self.max_tilt, min(self.max_tilt, self.gain * (self.z_target - z)))
        want = math.atan2(math.sin(tilt), self.direction * math.cos(tilt))
        y = yaw(reg)
        err = wrap(want - y)
        up = wrap(math.pi / 2 - y)
        if abs(up) > 0.3 and (0 < up < err or err < up < 0):
            err -= math.copysign(2 * math.pi, err)
        if err > self.deadband:
            return ["Left"]
        if err < -self.deadband:
            return ["Right"]
        return []


def query_ride(rig, rec, rng, log, min_lives=3, min_riding=6000, max_records=30000,
               max_wait=4000, paddle=True, steer_with=None, paddle_frames=None,
               want_slot=False, wait_random=False):
    """The wave-query corpus: random-arrow riding, every frame recorded, from
    the first respawn (a new wave starting, phase 0) until at least
    `min_lives` whole wave lives are in the file and `min_riding` rider
    records are in a riding state, ending at the next respawn. Nothing is
    placed: the only writes are the idle-timer reset and the pause menu's J.
    `paddle_frames`: every prone plan paddles exactly that many frames, then F.
    `want_slot`: also keep going until one whole life on a wave other than
    wave-table row 0 (rw_wave != 0) is in the file (still bounded by
    `max_records`).
    `wait_random`: with `steer_with`, steer at random (and wipe out) until the
    first respawn, and with `steer_with` only from the first record on."""
    plan, left = [], 0

    recording = False

    def steer(s):
        nonlocal plan, left
        if steer_with is not None and (recording or not wait_random):
            rig.keys(steer_with.keys(s))
            return
        st = state_of(s.regions) if s.regions is not None else None
        if left <= 0:
            plan = random_steer(rng, st, paddle, paddle_frames)
            left = len(plan)
        rig.keys(plan[len(plan) - left])
        left -= 1

    s = rig.unpause()
    prev = wave_words(s.regions)[W_PHASE] if s.regions else None
    for i in range(max_wait):               # to a respawn, not recorded
        rig.unidle(s)
        steer(s)
        rig.step()
        s = rig.stop()
        if s.flags & snapshot.PAUSED:
            s = rig.unpause()
        ph = wave_words(s.regions)[W_PHASE] if s.regions else None
        if ph == 0 and prev not in (0, None):
            break
        prev = ph
    else:
        raise RuntimeError("no new wave in %d frames" % max_wait)
    log("respawn at frame %d (wave %d)" % (s.frame, wave_words(s.regions)[W_WAVE]))
    recording = True
    if wait_random and steer_with is not None:
        rig.keys([])
    prev = 0
    lives = riding = n = 0
    written = False
    stages = set()
    slot_done = not want_slot
    life_wave = wave_words(s.regions)[W_WAVE] if s.regions else None
    while n < max_records:
        if s.regions is not None:
            w = wave_words(s.regions)
            if (w[W_PHASE], w[W_STAGE]) not in stages:
                stages.add((w[W_PHASE], w[W_STAGE]))
                log("  frame %d: phase %d stage %d (record %d)" % (
                    s.frame, w[W_PHASE], w[W_STAGE], n))
        rec.write(s, written=written)
        rec.w.flush()
        n += 1
        if s.regions is not None and state_of(s.regions) in RIDING:
            riding += 1
        written = rig.unidle(s)
        if s.flags & snapshot.PAUSED:
            rig.unpause()
            written = True
        steer(s)
        rig.step()
        s = rig.stop()
        ph = wave_words(s.regions)[W_PHASE] if s.regions else None
        if ph == 0 and prev not in (0, None):
            lives += 1
            log("  life %d done at frame %d: %d records, %d riding (wave %s)" % (
                lives, s.frame, n, riding, life_wave))
            if life_wave not in (0, None):
                slot_done = True
            life_wave = wave_words(s.regions)[W_WAVE] if s.regions else None
            if lives >= min_lives and riding >= min_riding and slot_done:
                rec.write(s, written=written)     # the respawn that ends it
                n += 1
                break
        prev = ph
    rig.keys([])
    return n, lives, riding


# --- the take-off corpus ----------------------------------------------------

TAKEOFF = (2, 3, 4, 5, 6, 7, 0x0E, 0x0F)     # prone, paddling, stand-up, F-release


class TakeoffSteer:
    """Keys for the take-off corpus (TAKEOFF.md): prone, a random plan of
    paddling (Up, now and then with Left/Right or Down, or nothing) and then F
    for 1-30 frames; in the stand-up, random arrows and now and then J or F;
    standing, `ride` frames of random arrows with F taps (an F release is the
    0xe jump), then Down with a random turn until the wipe-out; in 0x54
    nothing."""

    def __init__(self, rng, ride=(40, 120)):
        self.rng, self.ride = rng, ride
        self.plan, self.at, self.key = [], 0, None
        self.riding = 0

    def _prone_plan(self):
        r = self.rng
        out = []
        for _ in range(r.choice([1, 1, 2])):
            k = r.choice([[], ["Up"], ["Up"], ["Up"], ["Up", "Left"], ["Up", "Right"],
                          ["Left"], ["Right"], ["Down"]])
            out += [k] * r.choice([10, 30, 60, 90])
        return out + [["f"]] * r.choice([1, 3, 12, 30]) + [[]] * r.choice([0, 5, 20])

    def _ride_plan(self):
        r = self.rng
        if self.riding >= self.limit:
            return [["Down", r.choice(["Left", "Right"])]] * r.randint(20, 90)
        k = r.choice([[], ["Left"], ["Right"], ["f"], ["f", "Left"], ["f", "Right"],
                      ["Up"], ["Left", "Up"], ["Right", "Up"]])
        return [k] * r.randint(5, 40)

    def keys(self, s):
        if s.regions is None:
            return []
        st = state_of(s.regions)
        key = ("prone" if st in (3, 4, 5, 6, 7) else "stand" if st == 2 else
               "wiped" if st == 0x54 else "ride")
        if key != self.key:
            self.key, self.plan, self.at = key, [], 0
            if key == "ride":
                self.riding, self.limit = 0, self.rng.randint(*self.ride)
        if self.at >= len(self.plan):
            self.at = 0
            if key == "prone":
                self.plan = self._prone_plan()
            elif key == "stand":
                self.plan = [self.rng.choice([[], [], ["Left"], ["Right"], ["Up"], ["j"],
                                              ["f"]])] * self.rng.randint(5, 30)
            elif key == "ride":
                self.plan = self._ride_plan()
            else:
                self.plan = [[]]
        if key == "ride":
            self.riding += 1
        k = self.plan[self.at]
        self.at += 1
        return k


def takeoff_ride(rig, rec, rng, log, min_cycles=24, max_records=8000, after=20, before=30,
                 max_frames=400000):
    """The take-off corpus: TakeoffSteer drives the rider round respawn ->
    prone/paddling -> stand-up -> riding -> wipe-out. Recorded: every stop in
    a TAKEOFF state, the `after` stops that follow one, and the last `before`
    stops of each 0x54 (buffered, written when it ends); the rest of the
    riding and of the wipe-out is skipped, so `frame` has gaps. A cycle is a
    respawn (0x54 -> 4) that reaches the stand-up's exit (2 -> anything).
    Stops at `min_cycles` cycles or `max_records` records. Nothing is placed:
    the only writes are the idle-timer reset and the pause menu's J, and the
    next record written after one is WRITTEN."""
    steer = TakeoffSteer(rng)
    s = rig.unpause()
    n = cycles = 0
    respawned = False
    since = after + 1
    tail = []
    written = True                   # the fixed-step bit was set before
    prev_st = None
    for _ in range(max_frames):
        st = state_of(s.regions) if s.regions is not None else None
        if st is not None and prev_st is not None and st != prev_st:
            if prev_st == 0x54 and st == 4:
                respawned = True
            if prev_st == 2 and respawned:
                cycles += 1
                respawned = False
                log("  cycle %d at frame %d (%d records)" % (cycles, s.frame, n))
        if st in TAKEOFF:
            since = 0
        else:
            since += 1
        keep = st in TAKEOFF or since <= after
        if st == 0x54 and not keep:
            tail.append(s)
            del tail[:-before]
        else:
            if tail and st != 0x54:
                for t in tail:
                    rec.write(t, written=written)
                    written = False
                    n += 1
                tail = []
            if keep:
                rec.write(s, written=written)
                written = False
                n += 1
                rec.w.flush()
        if cycles >= min_cycles or n >= max_records:
            break
        prev_st = st
        if rig.unidle(s):
            written = True
        if s.flags & snapshot.PAUSED:
            rig.unpause()
            written = True
        rig.keys(steer.keys(s))
        rig.step()
        s = rig.stop()
    rig.keys([])
    return n, cycles


def query_summary(path):
    """Per file: records, rider records per state, wave lives, phases and
    stages seen, and the query tap's request against the recorded query."""
    import snap_real
    header, recs = snapshot.read(path)
    lay = snap_real.wave2_layout()
    ro = lay["request"][0]
    n = rider = 0
    states, phases, stages, waves, modes = {}, set(), set(), [], set()
    tap_ok = tap_new = tap_px = riding_q = 0
    pz = []
    prev_count = prev_ph = None
    for r in recs:
        n += 1
        if r.flags & snapshot.NO_RIDER:
            continue
        rider += 1
        st = state_of(r.regions)
        states[st] = states.get(st, 0) + 1
        w = wave_words(r.regions)
        phases.add(w[W_PHASE])
        stages.add((w[W_WAVE], w[W_STAGE]))
        modes.add(w[W_MODE])
        if w[W_PHASE] == 0 and prev_ph not in (0, None) or not waves:
            waves.append(w[W_WAVE])
        prev_ph = w[W_PHASE]
        req = r.regions["wave2"][ro:ro + 0x50]
        count = struct.unpack_from("<I", req, 0x4C)[0]
        if prev_count is not None and count == prev_count + 1:
            tap_new += 1
            if st in RIDING:
                riding_q += 1
                if req[0:4] == r.regions["player"][0x6A4:0x6A8]:
                    tap_px += 1
                P = struct.unpack_from("<3f", req, 0)
                body = r.regions["body"]
                pos = struct.unpack_from("<3f", body, B_POS)
                row2 = struct.unpack_from("<3f", body, B_ORIENT + 32)
                pz.append(max(abs(P[i] - (pos[i] + 0.2 * row2[i])) for i in range(3)))
        tap_ok += prev_count is not None and count >= prev_count
        prev_count = count
    riding = sum(states.get(s, 0) for s in RIDING)
    return {"file": os.path.basename(path), "beach": header["beach"], "records": n,
            "rider": rider, "riding": riding,
            "states": {"%x" % k: v for k, v in sorted(states.items())},
            "lives_from_respawn": max(len(waves) - 1, 0), "wave_order": waves,
            "phases": sorted(phases), "wave_stage": sorted(stages), "modes": sorted(modes),
            "tap": {"count_monotonic": tap_ok, "query_ran": tap_new,
                    "riding_with_query": riding_q, "P.x == query_x": tap_px,
                    "|P - (position + 0.2 row2)| max-component": snap_quantiles(pz)}}


def snap_quantiles(xs):
    xs = sorted(xs)
    if not xs:
        return None
    return {"n": len(xs), "median": xs[len(xs) // 2], "p90": xs[int(0.9 * len(xs))],
            "max": xs[-1], "<=1e-5": sum(x <= 1e-5 for x in xs)}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--lib-frames", type=int, default=10800,
                    help="frames of library ride before the matrix")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--hunt", type=int, default=60,
                    help="attempts at the rare situations (zone 7, air, tube) after the library")
    ap.add_argument("--only", nargs="+", choices=SITUATIONS, help="situations to run (default all)")
    ap.add_argument("--prove", action="store_true")
    ap.add_argument("--trials", type=int, default=5)
    ap.add_argument("--beach")
    ap.add_argument("--out")
    ap.add_argument("--unpin", action="store_true",
                    help="after a killed run: gamectl --recover (clamp, tap, breakpoint)")
    ap.add_argument("--query", action="store_true",
                    help="record the wave-query corpus (--beach, --out) instead of the matrix")
    ap.add_argument("--min-lives", type=int, default=3)
    ap.add_argument("--min-riding", type=int, default=6000)
    ap.add_argument("--feedback", action="store_true",
                    help="--query: steer with drive_real's feedback controller (long rides)")
    ap.add_argument("--max-mb", type=float, default=0,
                    help="--query: stop once the file would pass this many MB")
    ap.add_argument("--no-paddle", action="store_true",
                    help="--query: stand straight away when prone (more riding per record)")
    ap.add_argument("--paddle-frames", type=int, default=None,
                    help="--query: no keys in state 4, then paddle exactly this many frames, then F")
    ap.add_argument("--want-slot", action="store_true",
                    help="--query: also record until one whole life on wave row 1 or 2 ends")
    ap.add_argument("--fb-x-min", type=float, default=-1.0,
                    help="--feedback: FeedbackSteer x_min (default Sebastian's -1)")
    ap.add_argument("--fb-x-max", type=float, default=20.0,
                    help="--feedback: FeedbackSteer x_max (default 20)")
    ap.add_argument("--fb-z-target", type=float, default=5.8,
                    help="--feedback: FeedbackSteer z_target (default 5.8)")
    ap.add_argument("--wait-random", action="store_true",
                    help="--query --feedback: random arrows until the first respawn, then feedback")
    ap.add_argument("--takeoff", action="store_true",
                    help="record the take-off corpus (--beach, --out; --max-mb caps it)")
    ap.add_argument("--min-cycles", type=int, default=24,
                    help="--takeoff: respawn -> stand-up cycles to record")
    ap.add_argument("--summary", nargs="+", metavar="SNAP",
                    help="offline: the wave-query corpus summary of recorded files")
    a = ap.parse_args()
    if a.summary:
        for path in a.summary:
            print(json.dumps(query_summary(path)))
        return
    if a.unpin:
        import lease
        lease.warn_foreign_holder()
        gamectl.recover()           # stops every thread before it writes
        return
    if a.prove:
        ok, n, _ = prove(a.trials)
        print("placement: %d/%d PASS" % (ok, n))
        sys.exit(0 if ok == n else 1)
    if not a.out:
        ap.error("--out is required")
    import lease
    lease.guard("coverage_real")
    if a.query:
        rng = random.Random(a.seed)
        rig = Rig()
        try:
            name = tap_real.beach_name(rig.p) or ""
            if a.beach and a.beach.upper() not in name.upper():
                raise RuntimeError("the session is at %s, not %s" % (name, a.beach))
            rec = Recorder(a.out, name, H_NOTE + "coverage_real.py --query: random held "
                           "arrows (F to stand, Up to paddle when prone), every frame "
                           "recorded from a respawn (a new wave in phase 0) through at "
                           "least %d wave lives and %d riding records, ending at a "
                           "respawn; nothing placed (seed %d%s)." % (
                               a.min_lives, a.min_riding, a.seed,
                               ", no paddling" if a.no_paddle else "") +
                           (" Every take-off paddles %d frames, then F." % a.paddle_frames
                            if a.paddle_frames is not None else "") +
                           (" Continued until a life on wave row 1 or 2 ended."
                            if a.want_slot else "") +
                           (" Steered by FeedbackSteer (drive_real's feedback ride "
                            "controller), not random arrows; capped at %g MB." % a.max_mb
                            if a.feedback else "") +
                           (" Random arrows until the first respawn (not recorded)."
                            if a.feedback and a.wait_random else ""))
            try:
                size = sum(n for _, n in snap_real.REGIONS) + 28
                cap = int(a.max_mb * 1e6 // size) if a.max_mb else 30000
                n, lives, riding = query_ride(
                    rig, rec, rng, print, a.min_lives, a.min_riding, max_records=cap,
                    paddle=not a.no_paddle, paddle_frames=a.paddle_frames,
                    want_slot=a.want_slot, wait_random=a.wait_random,
                    steer_with=FeedbackSteer(z_target=a.fb_z_target, x_min=a.fb_x_min,
                                             x_max=a.fb_x_max) if a.feedback else None)
            finally:
                rec.close()
            print("%d records, %d lives, %d riding -> %s" % (n, lives, riding, a.out))
        finally:
            rig.close()
        print(json.dumps(query_summary(a.out)))
        return
    if a.takeoff:
        rng = random.Random(a.seed)
        rig = Rig()
        try:
            name = tap_real.beach_name(rig.p) or ""
            if a.beach and a.beach.upper() not in name.upper():
                raise RuntimeError("the session is at %s, not %s" % (name, a.beach))
            rec = Recorder(a.out, name, H_NOTE + "coverage_real.py --takeoff: TakeoffSteer "
                           "(random paddling and F when prone, random arrows and F taps "
                           "standing, then Down to the wipe-out); recorded only in the "
                           "take-off states %s, the 20 stops after them and the last 30 "
                           "stops of each 0x54, so frames have gaps; nothing placed "
                           "(seed %d, %d cycles asked, capped at %g MB)." % (
                               ", ".join("%x" % x for x in TAKEOFF), a.seed, a.min_cycles,
                               a.max_mb))
            try:
                size = sum(n for _, n in snap_real.REGIONS) + 28
                cap = int(a.max_mb * 1e6 // size) if a.max_mb else 8000
                n, cycles = takeoff_ride(rig, rec, rng, print, a.min_cycles, cap)
            finally:
                rec.close()
            print("%d records, %d cycles -> %s" % (n, cycles, a.out))
        finally:
            rig.close()
        return
    if a.only:
        SITUATIONS[:] = a.only
    coverage(a.beach, a.out, a.trials, a.lib_frames, a.seed, a.hunt)


if __name__ == "__main__":
    main()
