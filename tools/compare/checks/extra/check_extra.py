"""Check EXTRA.md (states 0x07, 0x56, 0x2c and the mirror 0x2b) on recordings.

What each row predicts, and from what:

0x07 entry (prone G branch, FUN_004cdd00 0x4cdf62..0x4cdfc4 / 0x4ce3d5..)
    For every pair whose record N is state 5 or 6 (mode 4) with F not held:
    next state is 7 iff G (bit 2) is held, marker 0x2b's z is below the body
    z and the board's flat forward z (node2 row 2) is above 0.707.
    Inputs from N: body z, node2 rows. From N+1: buttons (the step's own
    input) and marker 0x2b (wave globals tick first). The session gate is
    taken as open (single player). Not ORACLE-FED.

0x07 handler (arm 0x4ce5c7)
    For every pair whose record N is state 7: next state, clip id (P+0x210)
    and timer (P+0x195c). Inputs from N: state, base state, clip id, timer,
    the animation controller (timers region; TAKEOFF.md 1: the handler sees
    record N's controller). From N+1: h. Not ORACLE-FED. The clip-end exit
    (0xf9 ended) chains into state 5's pass (F -> 2, G branch -> 7,
    stick_y -> 6, else 5). The wave call (0xf9 past 0.6 of its length)
    restarts the wave, whose player hook respawns the rider: predicted state
    5, clip 0xff, and the respawn point (LIMITS.md 4.1,
    limits_model.respawn_point of record N+1's wave; x/z only).

0x07 motion (board update FUN_004b2480 in state 7, EXTRA.md 1.5, 1.6)
    For every pair whose board update runs in state 7 (N in 7 not leaving,
    or N in 5/6 entering 7):
    - momentum: mom_N + 4 h f, the part along f capped at 4, f =
      forward_local (P+0x464) of N; no force integration, no projection.
      From N only.
    - position: x/z = pos_N + h mom_N / m (from N only); y the same
      ("N only") or min(that, solved_y(N+1) - offset_y) ("solved N+1",
      ORACLE-FED: record N+1's solved point 0xcfc stands in for the z-only
      query; offset = (0,0,0.2) through record N+1's rows).
    - body rows: the settle FUN_004d5bc0(1, h, 1) with the game's slerp
      (dead zone, acos table), from N's rows, settle clock and time; the
      entry frame (N in 5/6) does not settle.

0x56 entry (state 2's clip-end exit, 0x4cffb9..0x4cfff3)
    For every pair whose record N is state 2 and whose clip has ended
    (record N's controller): next state 0x56 iff takeoff_late (P+0x16c) and
    trunc(3 ratio) >= 5, ratio = max(0, sp.z - node.z) / (sp.z - m11.z)
    from record N (surface point 0xdf4, node2 translation, marker 0x11).
    Else 0x4a. Not ORACLE-FED. Level 6 doubles the divisor (not in the
    snapshot; no recorded beach is level 6).

0x56 handler (arm 0x4d0059)
    Next state: 0x56 until clip 0x151 ends (record N's controller), then the
    crash 0xc (state 0x54). Motion: limits_model's mode-2 general board path
    with no push and no turn (ORACLE-FED query outputs from N+1, as in
    LIMITS.md's checkers); crash frames are LIMITS.md's and not scored here.

0x2c / 0x2b handler (arms 0x4d15b0 / 0x4d16cb)
    Next state from N plus N+1's buttons and stick: J -> 0x3e / 0x1d (mode 5);
    turned_abs > 4.6 pi -> crash 0x13/0x14; steer bucket of record N's
    steer_cached <= 0 (0x2c) / >= 0 (0x2b) -> 0x32; else classify (class
    changed -> 0x32); then the board's crash test (ORACLE-FED query outputs
    from N+1). "fields": turned_abs, steer_cached and the award latch
    0x1a05 from N plus the stick. Motion: limits_model.turn(4 / 5) then the
    mode-2 general board path (ORACLE-FED query outputs from N+1).

Usage: python check_extra.py [snap files or stems ...] [--cache DIR]
       (default: every plan5_*.snap in the snap directory)
Prints at most 40 lines; detail goes to .superpowers/lane/check_extra.md.
"""
import collections
import glob
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))  # tools/compare/checks
import limits_model as lm  # noqa: E402

f32 = np.float32
BTN_F, BTN_J, BTN_G, BTN_C = 1, 2, 4, 8
OUT = os.path.join(lm.REPO, ".superpowers", "lane", "check_extra.md")

# Constants read from kspsOLD.exe (EXTRA.md gives the addresses).
T_DUCK = f32(1.0)            # 0x669f1c: the 0xf8 hold
UP_FRAC = 0.6                # 0x62e478: the wave call's clip fraction
PUSH7 = 4.0                  # 0x6682bc: state-7 push per second
CAP7 = 4.0                   # 0x6682b8: state-7 cap along f
COS45 = 0.707                # 0x633658 (read at 0x4cdf9d and in state 6)
LATE = 5                     # 0x669fa0
SPIN_CRASH = float(f32(f32(math.pi) * f32(4.6)))   # 0x6330e4 * 0x6338f4
SPIN_SCORE = float(f32(f32(math.pi) * f32(0.33333)))  # 0x6330e4 * 0x6338f0


def bucket(x):
    """FUN_004cd180."""
    a = abs(x)
    b = 0 if a == 0 else (1 if a < 0.25 else (2 if a < 0.75 else 3))
    return -b if x < 0 else b


def btn(rec, k, bit):
    return int(rec.H[k, 6]) & bit != 0


class Pair:
    """Record N = k, N+1 = k+1, with the step's own inputs."""

    def __init__(self, rec, k):
        self.rec, self.k = rec, k
        self.h = float(rec.H[k + 1, 2])
        self.sx = float(rec.H[k + 1, 4]); self.sy = float(rec.H[k + 1, 5])
        self.held = lambda b: btn(rec, k + 1, b)
        self.prev = lambda b: btn(rec, k, b)
        self.s = lm.State(rec, k)
        self.o = lm.State(rec, k + 1)


# ---------------------------------------------------------------------------
# 0x07

def g_branch(pr):
    """FUN_004cdd00's G branch in states 5 and 6 (0x4ce0a5.., 0x4ce3d5..)."""
    s, rec, k = pr.s, pr.rec, pr.k
    bl = rec.marker(0x2b, k + 1)[2] < s.pos[2]
    fwd = s.node_rows[2].copy(); fwd[1] = 0.0
    l2 = fwd[0] ** 2 + fwd[2] ** 2
    if l2 > 1e-10:
        fwd = fwd / math.sqrt(l2)
    return (not pr.held(BTN_F)) and pr.held(BTN_G) and bl and fwd[2] > COS45


def prone5_outcome(pr):
    """State 5's pass (TAKEOFF.md 2) as far as the next state goes."""
    if pr.held(BTN_F):
        return 2
    if g_branch(pr):
        return 7
    return 6 if pr.sy != 0.0 else 5


def duck_handler(pr):
    """Arm 0x4ce5c7. Returns dict(state, base, clip, timer, events)."""
    s, rec, k = pr.s, pr.rec, pr.k
    ev = []
    timer = f32(s.f(0x195c)); clip = s.clip; state = 7
    if s.base != 7:
        timer = f32(0.0); clip = 0xf7; ev.append("entry")
        return dict(state=7, base=7, clip=clip, timer=timer, ev=ev, board7=True)
    tr = rec.track(k)
    ended = lm.clip_finished(tr)
    if ended:
        if clip == 0xf7:
            clip = 0xf8; ev.append("f7 ended -> f8")
        elif clip == 0xf9:
            ev.append("f9 ended -> 5 (chain)")
            pr.s.base = 5
            nxt = prone5_outcome(pr)
            clip = 0xff
            if nxt in (5, 6) and pr.sx != 0.0:
                # State 5's stick clips (TAKEOFF.md 2), clip_alt P+0x190c swaps them.
                alt = s.i(0x190c) != 0
                clip = (0x102 if alt else 0x103) if pr.sx > 0 else (0x103 if alt else 0x102)
            return dict(state=nxt, base=5, clip=clip, timer=timer, ev=ev, board7=(nxt == 7))
    else:
        if timer >= T_DUCK and clip == 0xf8:
            clip = 0xf9; ev.append("timer -> f9")
        elif clip == 0xf8:
            timer = f32(timer + f32(pr.h))
        elif clip == 0xf9 and tr is not None:
            frac = 1.0 if tr["end"] == 0 else min(1.0, float(tr["time"]) / float(tr["end"]))
            if frac > UP_FRAC:
                # FUN_004e76b0 -> FUN_005bdfd0(1): the next wave starts and its
                # player hook (FUN_004ae080) respawns the rider (FUN_004b0110:
                # state 5, mode 4, base 0; then the h = 0 update runs state 5's
                # entry: clip 0xff, base 5). Assumed: the camera byte +0x2a0 is
                # clear and the session clock allows a restart (neither is in
                # the snapshot).
                ev.append("wave call -> respawn")
                return dict(state=5, base=5, clip=0xff, timer=timer, ev=ev, board7=False, respawn=True)
    return dict(state=state, base=7, clip=clip, timer=timer, ev=ev, board7=True)


def duck_motion(pr):
    """The state-7 board update (FUN_004b2480): the momentum path
    0x4b332e..0x4b3477, then the force integration, the projection, the
    placement and the orientation rebuild are all skipped (0x4b40d9 and the
    `state != 7` test after it); the body keeps its RK4 position except that
    y may not rise above the solved point's (the `local_c0` rule, 0x4b4bxx).
    Returns (momentum, position from N only, position with N+1's solved y)."""
    s, o, h = pr.s, pr.o, pr.h
    fl = np.array(s.f(0x464, 3), dtype=np.float32)
    mom = s.mom.astype(np.float32) + f32(PUSH7) * f32(h) * fl
    d = float(mom @ fl)
    if d > CAP7:
        mom = mom - f32(d) * fl + f32(CAP7) * fl
    req = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    off = np.array([0.0, 0.0, 0.2]) @ o.Rm     # R after the settle = record N+1's (no rebuild)
    placed = req.copy()
    placed[1] = min(req[1], o.f(0xcfc + 4) - off[1])
    return mom.astype(np.float64), req, placed


def m2q(m):
    """Rotation matrix (column convention) to quaternion (w, x, y, z)."""
    t = np.trace(m)
    if t > 0:
        r = math.sqrt(t + 1) * 2
        return np.array([0.25 * r, (m[2, 1] - m[1, 2]) / r, (m[0, 2] - m[2, 0]) / r, (m[1, 0] - m[0, 1]) / r])
    i = int(np.argmax(np.diag(m)))
    j, k = (i + 1) % 3, (i + 2) % 3
    r = math.sqrt(1 + m[i, i] - m[j, j] - m[k, k]) * 2
    q = np.zeros(4)
    q[0] = (m[k, j] - m[j, k]) / r; q[1 + i] = 0.25 * r
    q[1 + j] = (m[j, i] + m[i, j]) / r; q[1 + k] = (m[k, i] + m[i, k]) / r
    return q


def q2m(q):
    w, x, y, z = q / np.linalg.norm(q)
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                     [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                     [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


def slerp_game(a, b, u):
    """FUN_0049ef10: start unchanged when the dot exceeds 0.999999 (0x632f84);
    the angle from the acos table 0x6d21c8 (FUN_004a35a0: acos(i/8192 - 1),
    i = 0..0x4000) at i = trunc((|d| + 1) * 8192); unchanged again when that
    angle is below 1e-7 (0x632f80); the result renormalised (FUN_004d6000)."""
    a = a.astype(np.float32); b = b.astype(np.float32)
    # The game sums the dot on the x87 stack and compares it before storing
    # (0x49efb2..0x49efcc): f64 here, not f32.
    d = float(np.dot(a.astype(np.float64), b.astype(np.float64)))
    if d > 0.99999899:
        return a.astype(np.float64)
    if d < 0:
        b = -b; d = -d
    d = min(d, 1.0)
    i = int((f32(d) + f32(1.0)) * f32(8192.0))
    th = math.acos(i / 8192.0 - 1.0)
    if abs(th) < 1e-7:
        return a.astype(np.float64)
    sn = math.sin(th)
    r = (math.sin((1 - u) * th) / sn) * a.astype(np.float64) + (math.sin(u * th) / sn) * b.astype(np.float64)
    return r / np.linalg.norm(r)


def duck_settle(pr):
    """FUN_004d5bc0(1, h, 1) at the end of arm 0x4ce5c7: the body rows turn
    toward [t x f', t, f'] (t world up, f' = row 2 less its up part) by
    slerp_game at clock / time; on entry clock := 0, time := 0.5. From N
    only: R_N, settle clock and time of N, h of N+1."""
    s, h = pr.s, pr.h
    entry = s.base != 7
    clk = 0.0 if entry else s.f(0x1960)
    tm = 0.5 if entry else s.f(0x1964)
    clk = min(float(f32(f32(clk) + f32(h))), tm)
    R = s.Rm
    t = np.array([0.0, 1.0, 0.0]); f = R[2]
    fp = f - t * (f @ t); fp = fp / np.linalg.norm(fp)
    T = np.stack([np.cross(t, fp), t, fp])
    q = slerp_game(m2q(R.T), m2q(T.T), clk / tm if tm > 0 else 1.0)
    return q2m(q).T, clk


# ---------------------------------------------------------------------------
# 0x56

def takeoff_class(pr):
    s, rec, k = pr.s, pr.rec, pr.k
    sz = f32(s.f(0xdf4 + 8))
    v = f32(sz - f32(rec.marker(0x11, k + 1)[2]))
    d = f32(sz - f32(s.node_t[2]))
    d = max(f32(0.0), d)
    return int(float(f32(d / v)) * 3.0)


def late_handler(pr):
    s, rec, k = pr.s, pr.rec, pr.k
    if s.base != 0x56:
        return 0x56, ["entry"]
    if lm.clip_finished(rec.track(k)):
        return 0x54, ["0x151 ended: crash 0xc"]
    return 0x56, []


# ---------------------------------------------------------------------------
# 0x2c / 0x2b

def classify(pr):
    """FUN_004cd8c0 (RIDER_STEP.md 2, Helpers). Returns (changed, class)."""
    s = pr.s
    z_prev = s.i(0x15d4); prev_class = s.i(0x15b8)
    stick = pr.sx != 0.0
    edge = lambda b: pr.held(b) != pr.prev(b)
    if pr.held(BTN_G) and (edge(BTN_F) or (stick and pr.held(BTN_F))):
        c = 5
    elif pr.held(BTN_G):
        c = 2
    elif edge(BTN_J) or (stick and pr.held(BTN_J)):
        c = 0xe
    elif edge(BTN_C) or (stick and pr.held(BTN_C)):
        c = 0xf
    elif edge(BTN_F) or (stick and pr.held(BTN_F)):
        c = 4
    elif stick:
        c = 1
    else:
        c = prev_class
    left = (z_prev == 0xe and s.zone != 0xe and not (7 <= s.man <= 0xd) and c not in (4, 5))
    changed = not (c == prev_class and not left)
    return changed, c


def grab_handler(pr, side):
    """Arms 0x4d15b0 (side 4, state 0x2c) and 0x4d16cb (side 5, state 0x2b).
    Returns (next state, events, crashed, turn dir)."""
    s = pr.s; me = s.state; ev = []
    s.b1a05 = int(pr.rec.P[pr.k, 0x1a05])
    if s.base != me:
        s.turned = 0.0; s.turned_abs = 0.0; s.b1a05 = 0; ev.append("entry")
    a = s.turned_abs
    nxt = me
    if pr.held(BTN_J):
        nxt = 0x3e if side == 4 else 0x1d; s.mode = 5
    else:
        if s.turned_abs > SPIN_CRASH:
            st = 1 if s.stance else 0
            code = (0x13 + st) if side == 4 else (0x14 - st)
            ev.append("crash %#x" % code)
            return 0x54, ev, True
        b = bucket(s.sc)
        stay = b > 0 if side == 4 else b < 0
        if not stay:
            nxt = 0x32
        else:
            changed, c = classify(pr)
            if changed:
                nxt = 0x32
                s.man = 0; s.lmax, s.e0 = s.M[0x34], s.M[0x38]
    if a > SPIN_SCORE:
        ev.append("award (0x1a05 set)" if s.b1a05 else "first award (0x1a05 := 1)")
        s.b1a05 = 1
    s.sc = max(-1.0, min(1.0, pr.sx)); s.sa = abs(s.sc)
    return nxt, ev, False


# ---------------------------------------------------------------------------

class Row:
    def __init__(self):
        self.n = 0; self.ok = 0; self.pos = []; self.spd = []; self.extra = collections.Counter()

    def add(self, ok):
        self.n += 1; self.ok += int(ok)

    def pct(self):
        return 100.0 * self.ok / self.n if self.n else float("nan")


def p95(xs):
    return float(np.percentile(xs, 95)) if xs else float("nan")


def speed_err(a, b, m):
    va = np.linalg.norm(a / m); vb = np.linalg.norm(b / m)
    return abs(va - vb) / vb if vb > 1e-6 else abs(va - vb)


def run(recs, detail):
    rows = collections.defaultdict(Row)
    beachc = {}
    for name, rec in recs:
        beach = beachc.setdefault(rec.beach, lm.beach_constants(rec.beach))
        for k in range(len(rec.st) - 1):
            if not rec.frame_ok(k):
                continue
            st, nx = int(rec.st[k]), int(rec.st[k + 1])
            md = int(rec.md[k])
            if st in (5, 6) and md == 4:
                pr = Pair(rec, k)
                if pr.held(BTN_F):
                    continue
                p7 = g_branch(pr)
                r = rows["0x07 entry"]; r.add(p7 == (nx == 7))
                r.extra["pred 7"] += int(p7); r.extra["rec 7"] += int(nx == 7)
                if p7 != (nx == 7):
                    detail.append("%s k=%d frame %d: 0x07 entry predicted %s, recorded %#x"
                                  % (name, k, rec.H[k, 0], p7, nx))
                if p7 and nx == 7:
                    motion(rows["0x07 motion"], pr, detail, name)
            elif st == 7:
                pr = Pair(rec, k)
                if rec.T is None:
                    rows["0x07 handler"].extra["no timers region"] += 1
                    continue
                p = duck_handler(pr)
                o = pr.o
                tim_ok = abs(float(p["timer"]) - o.f(0x195c)) <= 1e-6
                ok = (p["state"] == nx and p["clip"] == o.clip and tim_ok)
                r = rows["0x07 handler"]; r.add(ok)
                for e in p["ev"]:
                    r.extra[e] += 1
                if not ok:
                    detail.append("%s k=%d frame %d: 0x07 predicted state %#x clip %#x timer %.6f; recorded %#x %#x %.6f %s"
                                  % (name, k, rec.H[k, 0], p["state"], p["clip"], p["timer"], nx, o.clip,
                                     o.f(0x195c), p["ev"]))
                if p["board7"] and nx == 7:
                    motion(rows["0x07 motion"], Pair(rec, k), detail, name)
                if p.get("respawn"):
                    q = lm.respawn_point(rec, k + 1, beach)
                    e = float(np.hypot(*(q - o.pos)[[0, 2]]))
                    rr = rows["0x07 wave-call respawn motion"]; rr.n += 1; rr.pos.append(e)
                    # Not modelled: momentum, y and the rows of the respawned
                    # body. Recorded here only as N+1 against N, to show the
                    # rows do change on this frame (EXTRA.md 1.4).
                    rr.extra.setdefault("rows N+1 vs N (not modelled)", []).append(
                        float(np.abs(o.Rm - lm.State(rec, k).Rm).max()))
            elif st == 2:
                if rec.T is None or not lm.clip_finished(rec.track(k)):
                    continue
                pr = Pair(rec, k)
                late = int(rec.P[k, 0x16c])
                cls = takeoff_class(pr)
                p56 = bool(late) and cls >= LATE
                r = rows["0x56 entry"]; r.add(p56 == (nx == 0x56))
                r.extra["pred 0x56"] += int(p56); r.extra["rec 0x56"] += int(nx == 0x56)
                if p56 != (nx == 0x56):
                    detail.append("%s k=%d frame %d: 0x56 entry predicted %s, recorded %#x (late %d class %d)"
                                  % (name, k, rec.H[k, 0], p56, nx, late, cls))
            elif st == 0x56:
                pr = Pair(rec, k)
                if rec.T is None:
                    rows["0x56 handler"].extra["no timers region"] += 1
                    continue
                p, ev = prologue(pr) or late_handler(pr)
                if p == 0x56:
                    code = general_motion(rows["0x56 motion"], pr, None, beach)
                    if code is not None:
                        p = 0x54; ev = ev + ["board crash %#x" % code]
                r = rows["0x56 handler"]; r.add(p == nx)
                for e in ev:
                    r.extra[e] += 1
                if p != nx:
                    detail.append("%s k=%d frame %d: 0x56 predicted %#x recorded %#x %s"
                                  % (name, k, rec.H[k, 0], p, nx, ev))
            elif st in (0x2c, 0x2b):
                pr = Pair(rec, k)
                side = 4 if st == 0x2c else 5
                pro = prologue(pr)
                if pro:
                    p, ev = pro
                else:
                    p, ev, crashed = grab_handler(pr, side)
                    if not crashed:
                        pr.s.state = p
                        code = general_motion(rows["%#x motion" % st], pr, side, beach)
                        o = pr.o
                        rows["%#x fields" % st].add(
                            pr.s.b1a05 == int(rec.P[k + 1, 0x1a05])
                            and abs(pr.s.turned_abs - o.turned_abs) <= 1e-5
                            and abs(pr.s.sc - o.sc) == 0)
                        if code is not None:
                            p = 0x54; ev = ev + ["board crash %#x" % code]
                key = "%#x handler" % st
                r = rows[key]; r.add(p == nx)
                for e in ev:
                    r.extra[e] += 1
                if p != nx:
                    detail.append("%s k=%d frame %d: %#x predicted %#x recorded %#x %s"
                                  % (name, k, rec.H[k, 0], st, p, nx, ev))
    return rows


def motion(r, pr, detail, name):
    if pr.s.state == 7:
        rows_, clk = duck_settle(pr)
    else:
        # The entry frame runs state 5's / 6's pass, which does not settle.
        rows_, clk = pr.s.Rm, pr.s.f(0x1960)
    mom, req, placed = duck_motion(pr)
    o, m = pr.o, pr.s.mass
    r.n += 1
    err = float(np.abs(rows_ - o.Rm).max())
    r.extra.setdefault("body rows (settle)", []).append(err)
    if err > 1e-5:
        r.extra["body rows > 1e-5"] += 1
    r.extra.setdefault("settle clock", []).append(abs(clk - o.f(0x1960)))
    r.extra.setdefault("momentum", []).append(lm.vmax(mom, o.mom))
    r.extra.setdefault("pos xz", []).append(float(np.hypot(*(req - o.pos)[[0, 2]])))
    r.extra.setdefault("pos y (N only)", []).append(abs(req[1] - o.pos[1]))
    r.extra.setdefault("pos y (solved N+1)", []).append(abs(placed[1] - o.pos[1]))
    r.pos.append(float(np.linalg.norm(req - o.pos)))
    r.spd.append(speed_err(mom, o.mom, m))


def prologue(pr):
    """The parts of FUN_004cf580's prologue (RIDER_STEP.md 2) that can end
    a 0x56 / 0x2c pass before its arm, as limits_model.step reads them:
    upside down in zones 1, 0xf, 9, 0x10 -> crash; 0x1a04 -> 0x24. Not
    modelled: the zone-0x57 entry, the jump test, the wave-end crash."""
    s = pr.s
    if s.node_rows[1][1] < 0 and s.normal[1] < 0 and s.zone in (1, 0xf, 9, 0x10):
        return 0x54, ["prologue crash"]
    if s.b1a04:
        return 0x24, ["prologue 0x1a04"]
    return None


def general_motion(r, pr, side, beach):
    """limits_model's mode-2 general path (ORACLE-FED query outputs from
    N+1). Returns the board crash code, or None; a crash frame is not scored
    here (it is LIMITS.md's)."""
    s, o, h = pr.s, pr.o, pr.h
    s.push = 0.0; s.sy = pr.sy; s.break_45 = o.break_45
    if side is not None:
        lm.turn(s, side, s.sa, h, beach)
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    ctx = dict(ratio=0.8, wd=(0, 0), xr=(0, 1))
    lm.board_general(s, o, h, beach, lm.markers(pr.rec, pr.k), pr.rec.box(pr.k), [], ctx)
    if "crash" in ctx:
        return ctx["crash"]
    r.n += 1
    r.pos.append(float(np.linalg.norm(s.pos - o.pos)))
    r.spd.append(speed_err(s.mom, o.mom, s.mass))
    return None


def main(argv):
    args = list(argv)
    cache = []
    if "--cache" in args:
        i = args.index("--cache"); cache = args[i:i + 2]; del args[i:i + 2]
    if not args:
        args = sorted(glob.glob(os.path.join(lm.SNAPS, "plan5_*.snap")))
    good = []
    for a in args:
        try:
            for name, rec in lm.recordings([a] + cache):
                if len(rec.st):
                    good.append((name, rec))
                else:
                    print("%s: no records (yet)" % name)
        except ValueError as e:
            print("%s: unreadable (%s)" % (os.path.basename(a), e))
    detail = []
    rows = run(good, detail)
    lines = ["# check_extra.py", "", "files: " + ", ".join("%s (%d records)" % (n, len(r.st)) for n, r in good), ""]
    lines.append("| row | pairs | agree % | pos p95 | speed p95 | notes |")
    lines.append("|---|---|---|---|---|---|")
    for key in sorted(rows):
        r = rows[key]
        notes = []
        for kk, v in sorted(r.extra.items()):
            if isinstance(v, list):
                notes.append("%s p95 %.2e max %.2e" % (kk, p95(v), max(v)))
            else:
                notes.append("%s %d" % (kk, v))
        if key.endswith("motion"):
            if r.pos:
                notes.insert(0, "pos max %.2e speed max %.2e" % (max(r.pos), max(r.spd) if r.spd else float("nan")))
            lines.append("| %s | %d | - | %.4f | %.4f | %s |" % (key, r.n, p95(r.pos), p95(r.spd), "; ".join(notes)))
        else:
            lines.append("| %s | %d | %.1f | - | - | %s |" % (key, r.n, r.pct(), "; ".join(notes)))
    for want in ("0x07 handler", "0x56 handler", "0x2c handler"):
        if want not in rows or rows[want].n == 0:
            lines.append("%s: no pairs in these recordings" % want)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w") as fh:
        fh.write("\n".join(lines + ["", "## Misses", ""] + detail) + "\n")
    for ln in lines[2:][:30]:
        print(ln)
    print("misses: %d (listed in %s)" % (len(detail), OUT))


if __name__ == "__main__":
    main(sys.argv[1:])
