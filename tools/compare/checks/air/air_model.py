"""AIR.md as executable Python: the mode-6 handler FUN_004d48d0's prologue and
its arms 0x25 (0x4d528e), 0x12 (0x4d4e4f) and 0x11 (0x4d540f), the launch
FUN_004af8d0 their first pass runs, the air turn FUN_004cdb30 ->
FUN_004aefb0 (maneuver 0x12 branch), the rotation driver FUN_004c7e90 on
P+0x184c, and the board update FUN_004b2480 as these states see it.

Frame order (FUN_004cc400, 0x4cc4e3..0x4cc50b): the state machine
FUN_004d6f30(h); the rotation driver FUN_004c7e90(P+0x184c, h); the body's
RK4 FUN_004eff90 (pos += h mom / m); the board update FUN_004d78b0.

Everything a prediction reads comes from record N, the step's own inputs
(stick_x, buttons, h: recorded in N+1's header) and, for the clip tests,
either record N's animation controller (the `timers` region) or the
controller rebuilt from the run's own records <= N (HISTORY: the clip was
set in the run's first pass, its time and blend clock advance by each
record's h; length from the install, AIR.md 10). The one ORACLE-FED input
is the general path's wave query in state 0x11 (limits_model.board_general,
as every checker feeds it).

It is a checker, not the port.
"""
import json
import math
import os
import subprocess
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, CHECKS)
sys.path.insert(0, os.path.join(CHECKS, "settle"))
sys.path.insert(0, os.path.join(CHECKS, "extra"))
import limits_model as lm  # noqa: E402
import settle_model as sm  # noqa: E402
from check_extra import m2q, q2m, slerp_game  # noqa: E402  EXTRA.md 1.6's slerp FUN_0049ef10

f32 = np.float32
REPO = os.path.dirname(os.path.dirname(os.path.dirname(CHECKS)))

# Constants of the image (AIR.md 3-8)
G_AIR = 20.0 * 0.72        # 0x66829c * 0.72 (0x4b26f4): gravity while airborne
AIR_FORCED = 1.05          # 0x4b2a3a: height in states 0x58, 0x12, 0x25 (no query)
AIR_T_GATE = f32(0.4)      # 0x669fec: the prologue's 0x19c8 test
STICK_CANCEL = 0.25        # 0x62e40c: 0x200 past this cancels the auto-rotation
PITCH_FLOOR = f32(-0.996)  # 0x633908: 0x12 pitch-up test on Z . body row 1
NOSE_UP = sm.NOSE_UP       # 0x633634 (0.174)
KICK_LAND = -4.5           # 0x633904: 0x11 clip-ended exit, momentum += -4.5 m (0,0,1)
TURN_K = 875.0             # 0x4af2c0 (0x12 branch of FUN_004aefb0)
TURN_HI = 30.0             # 0x4af2b0 (0x62f8c8)
SETTLE_TURN = 0.991445     # 0x63390c
DEG = 0.017453294          # f32 pi/180 as the game multiplies
DIST_F2 = 4.0              # 0x6682e0: FUN_004af8d0's M+0xf2 distance test
D6ECEE0 = 0.0              # .bss 0x6ecee0, no writer in the export (AIR.md 5, 13)
ZONES_B7 = (5, 0xc, 0xb, 3, 0)   # FUN_004af8d0's bVar7; 0x12's pitch zones
CLIP_BLEND = 0.1           # 0x3dcccccd pushed with every mode-6 clip here

BTN_F = sm.BTN_F


def clip_lengths(cache=None):
    """Clip id -> length from the install, through the air_clips example
    (tools/compare/checks/air/build.sh). Cached under .superpowers/lane/."""
    path = cache or os.path.join(REPO, ".superpowers", "lane", "air_clips.json")
    if os.path.exists(path):
        return {int(k): float(v) for k, v in json.load(open(path)).items()}
    exe = os.path.join(REPO, ".superpowers", "lane", "build", "target", "release", "examples",
                       "air_clips" + (".exe" if os.name == "nt" else ""))
    if not os.path.exists(exe):
        return None
    out = subprocess.run([exe, lm.GAME, "--json", "113", "10e", "13", "14", "10f"],
                         capture_output=True, text=True, check=True).stdout
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(out)
    return {int(k): float(v) for k, v in json.loads(out).items()}


class Air(sm.Settle):
    """sm.Settle plus the words the mode-6 arms, the launch and the rotation
    driver read and write (AIR.md 12)."""

    def __init__(s, rec, k):
        super().__init__(rec, k)
        P = rec.P[k]
        for o in (0x45c, 0x45d, 0x45e, 0x462, 0x1878, 0x19c8, 0x1574, 0x474):
            s.bytes_[o] = int(P[o])
        s.f1960 = s.f(0x1960); s.f1964 = s.f(0x1964)
        s.f1e0 = s.f(0x1e0); s.f1e4 = s.f(0x1e4); s.f200 = s.f(0x200)
        s.air_t = s.f(0xd6c); s.air_T = s.f(0xd70); s.spin = s.f(0xdbc)
        s.i181c = s.i(0x181c); s.i1814 = s.i(0x1814); s.i1818 = s.i(0x1818)
        s.ifc = s.i(0xfc); s.i100 = s.i(0x100); s.d9c = s.i(0xd9c)
        # the rotation driver's object P+0x184c (FUN_004c8070 / FUN_004c7e90)
        s.rc = s.i(0x184c); s.rt = s.f(0x1850); s.r2 = s.f(0x1854); s.rtype = s.i(0x1858)
        s.rrate = s.f(0x185c); s.rsign = s.f(0x187c)
        s.rtab = [s.f(0x1860 + 4 * j) for j in range(6)]   # o[5..10]: per-type durations
        s.raxis = s.f(0x1880, 3)
        s.stats = [s.f(0x19f4 + 4 * j) for j in range(4)]
        s.wave_w = s.f(0xd54, 3); s.sp = s.f(0xdf4, 3)
        s.e = s.f(0xe0c, 3)
        s.done = False
        s.chain = None


def stat(s, i):
    """FUN_004c8d20(i): P+0x19f4 + 4 i, plus (1 - k_i) 0.1 when the byte
    P+0x1574 is set (FUN_004f6e00 on P+0x1568). The .bss bonus flags of
    i = 0 and 3 (0x6e28b7..0x6e28bd) are taken as clear (AIR.md 5, 13)."""
    v = f32(s.stats[i])
    if s.bytes_[0x1574]:
        k = {0: 0.5, 1: 0.85, 2: 0.39}.get(i)
        v = f32(v + f32((1.0 - k) * 0.1)) if k is not None else f32(v + f32(0.1))
    return float(v)


def rot(axis, rad):
    """FUN_0059a5d0(axis, angle) as stored (row-major), with fsin/fcos."""
    a = np.asarray(axis, float); a = a / math.sqrt(float(a @ a))
    x, y, z = a; c = math.cos(rad); sn = math.sin(rad); t = 1.0 - c
    return np.array([[x * x * t + c, x * y * t - z * sn, y * sn + x * z * t],
                     [z * sn + x * y * t, y * y * t + c, y * z * t - x * sn],
                     [x * z * t - y * sn, x * sn + y * z * t, z * z * t + c]])


def turn_rows(s, axis, rad):
    """FUN_00599f50(rot, body): the body rows := rot @ rows (lm.turn's yaw
    is the case axis = up)."""
    s.Rm = (f32(rot(axis, rad)) @ f32(s.Rm)).astype(np.float64)


def spin_add(s, rad):
    """FUN_004aeed0(rad, 0) on M: the air spin M+0xa50 (P+0xdbc), wrapped by
    pi (each wrap scores through FUN_004f4790)."""
    v = float(f32(f32(rad) + f32(s.spin)))
    if v > math.pi:
        v = v - math.pi
    elif v < -math.pi:
        v = v + math.pi
    s.spin = float(f32(v))


def turn12(s, d, amount, h):
    """FUN_004aefb0(d, amount, h, 4.5) with maneuver 0x12 (0x4af280..)."""
    if s.wiped:
        return
    s.amount = 0.0 if s.air else amount
    s.lrate = 4.5
    if s.sm != d:
        s.turned = 0.0; s.turned_abs = 0.0
    if amount == 0.0:
        s.sm = 0; s.rate = 0.0
        return
    a = -amount if d == 4 else amount
    st = stat(s, 2)
    hi = float(f32(st * s.e0 * TURN_HI))
    rate = float(f32(st * a * h * TURN_K + s.rate))
    if hi < rate:
        rate = hi
    if rate < -hi:
        rate = -hi
    s.rate = rate
    rad = float(f32(f32(h) * f32(rate))) * DEG
    turn_rows(s, (0.0, 1.0, 0.0), rad)
    s.sm = d
    spin_add(s, rad)


def air_turn(s, sx, h):
    """FUN_004cdb30(h): maneuver 0x12, the mode-6 lean set, then the turn
    on the stick (FUN_004cd8a0 classifies it into 0x15c8/0x15cc)."""
    s.man = 0x12; s.lmax = s.M[0xc4]; s.e0 = s.M[0xc8]
    if sx == 0.0:
        turn12(s, 4, 0.0, h)
        return
    s.sc = max(-1.0, min(1.0, sx)); s.sa = abs(s.sc)
    turn12(s, 4 if s.sc > 0.0 else 5, s.sa, h)


def nrm(v):
    return sm.nrm(np.asarray(v, float))


def flight_time(s):
    """FUN_004b5e80 on M: 2 x this is M+0xa04 / P+0x1e0. mom_y / (0.72 * 20)
    for mass m: (-1 / (20 (1/m) -0.72)) (1/m) mom_y."""
    m = s.mass
    k = 20.0 * (1.0 / m) * -0.72
    return 0.0 if k == 0.0 else float(f32((-1.0 / k) * (1.0 / m) * s.mom[1]))


def tube_test(s, mk):
    """FUN_004b2250 on M: markers 0x17, 0x1c, 0x14, the board node's
    translation and the axis P+0xe00 (M+0xa94)."""
    a, b, c = mk[0x17], mk[0x1c], mk[0x14]
    q = a + (b - a) * 1.0                     # DAT_00668304 = 1.0
    t = s.node_t; A = s.A
    if float((t - q) @ A) < 0.0:
        return float((t - c) @ A) > 0.0
    return False


def launch(s, mk, path):
    """FUN_004af8d0(0) on M (0x4af8d0..0x4b0101): the jump's momentum."""
    for o in (0x462, 0x45e, 0x45f, 0x45c, 0x45d):
        s.bytes_[o] = 0                       # M+0xf6, f2, f3, f0, f1
    v = s.node_rows[2]                        # (0,0,1) through the board node's world matrix
    nose = nrm([v[0], v[1], 0.0])[1] > NOSE_UP
    if not nose and s.zone in (0, 5, 0xc):
        nose = float(nrm([v[0], 0.0, v[2]]) @ s.e) > NOSE_UP
    b7 = s.zone in ZONES_B7
    mom = s.mom.copy(); m = s.mass
    generic = True
    if s.state == 0x58:
        path.append("launch: state 0x58 (lane B)")
        generic = False
    elif s.state == 0x12:
        tube = s.normal[1] > 0.93 and tube_test(s, mk)
        if tube or not (s.sm in (1, 2) or s.bytes_[0x461]):
            generic = False
            up = 25.0 if tube else 20.0
            mom[0] = mom[0] - 0.28 * s.wave_w[0]          # 0x669f44
            mom[2] = 0.0
            mom[1] = mom[1] + up
            mom[1] = float(f32(stat(s, 0) * mom[1] * 0.59))
            mom[0] = mom[0] * 0.85
            y = mom[1]; mom[1] = 0.0
            speed = math.sqrt(float(mom @ mom))
            p = float(mom @ s.e)
            perp = mom - p * s.e
            q = float(perp @ perp)
            if q > 9.9999994e-11:
                perp = perp / math.sqrt(q)
            mom = perp * speed; mom[1] = y
            if tube:
                mom[2] = -4.5
                if s.bytes_[0x474] and s.i(0x478) in (4, 5):
                    mom[2] = 0.0
                s.bytes_[0x45c] = 1
                path.append("launch: 0x12 tube (+25)")
            else:
                s.bytes_[0x45c] = 1; s.bytes_[0x45d] = 1
                path.append("launch: 0x12 (+20)")
            d = s.sp - s.pos
            if float(d @ d) < DIST_F2:
                s.bytes_[0x45e] = 1
    if generic:
        if s.sm in (1, 2) or s.bytes_[0x460]:
            mom[1] += 12.0; mom[2] -= 4.5; s.sm = 0; mom[1] *= 0.8
            path.append("launch: prone (+12)")
        elif not s.bytes_[0x461]:
            if (b7 and not nose) or s.zone in (3, 6, 0xd):
                mom = mom + 7.5 * s.Rm[1]
                path.append("launch: 7.5 body up")
            else:
                mom[1] = 9.5; mom[2] = -1.4
                path.append("launch: fixed (9.5, -1.4)")
            if mom[2] > 0.0:
                mom[2] = 0.0
            mom[1] *= 0.75
        else:
            mom[2] *= 0.65; mom[1] += D6ECEE0; mom[2] += -2.5
            if mom[2] > 0.0:
                mom[2] = 0.0
            clamped = not (0.9 <= mom[1] <= 5.0)
            if mom[1] < 0.9:
                mom[1] = 0.9
            elif mom[1] > 5.0:
                mom[1] = 5.0
            mom[0] *= 0.6
            path.append("launch: over the back (0x461)%s" % (", y clamped" if clamped else ", y free"))
    s.mom = f32(mom).astype(np.float64)
    s.air_t = 0.0
    s.air_T = float(f32(2.0 * flight_time(s)))
    s.sm = 0
    s.spin = 0.0


def c8f10(s):
    """FUN_004c8f10: 0x15d8, 0x1827 := 0; 0x181c, 0x1814, 0x1818 := -1."""
    s.bytes_[0x15d8] = 0; s.bytes_[0x1827] = 0
    s.i181c = s.i1814 = s.i1818 = -1


def autorot_setup(s, T):
    """FUN_004c8070(P+0x184c, 4, T) (0x4c817f..0x4c83e7): the auto-yaw over
    the flight time T. Returns False when the board's nose points back
    (Z . fwd < 0: nothing is set)."""
    v = s.node_rows[2]; u = s.node_rows[1]
    if float(v[2]) < 0.0:
        return False
    d = float(f32(v[0] * v[0] - v[1] * v[1] - v[2] * v[2]))
    d = max(-1.0, min(1.0, d))
    i = int(f32(f32(d) + f32(1.0)) * f32(8192.0))
    th = math.acos(i / 8192.0 - 1.0)          # the acos table 0x6d21c8 (EXTRA.md 1.6)
    w = np.array([v[0], -v[1], -v[2]])
    c = np.cross(v, w)
    s.rsign = -1.0 if float(c @ u) > 0.0 else 1.0
    s.rtab[4] = T; s.rtype = 4
    s.rrate = 0.0 if T == 0.0 else float(f32(f32(th) / f32(T) * f32(180.0 / math.pi)))
    s.raxis = s.rsign * u
    s.rc = 0; s.rt = 0.0; s.bytes_[0x1878] = 1; s.r2 = 0.0
    return True


def autorot_step(s, h, buttons):
    """FUN_004c7e90(h) on the rotation object P+0x184c (0x4c7e90..0x4c8064),
    after the state machine, before the body's RK4. Its controls 0xbf and
    0xbc are not among the recorded buttons: taken as 0 (AIR.md 13)."""
    if not s.bytes_[0x1878]:
        return None
    bf = bc = 0.0
    typ = s.rtype
    h_ = h

    def off():
        s.bytes_[0x1878] = 0; s.rc = 0
    if typ < 4 and bf == 0.0 and bc == 0.0 and 0.2 < s.r2:
        off(); return "rotation %d ended (no button)" % typ
    if bf != 0.0 or bc != 0.0:
        s.r2 = float(f32(f32(h) + f32(s.r2)))
    elif typ >= 4 or bf == 0.0:
        s.r2 = 0.0
    dur = s.rtab[typ] if 0 <= typ <= 5 else 0.0
    rate = s.rrate
    if typ < 4:
        st = stat(s, 2)
        if st > 0.0:
            dur = float(f32(dur / st)); rate = float(f32(st * rate))
    if dur < s.rt:
        c = s.rc - 1; s.rc = c
        if c == 0:
            if typ > 3 or (bf == 0.0 and bc == 0.0):
                off(); return "rotation %d ended" % typ
            s.rc = 1
        elif typ > 3:
            off(); return "rotation %d ended" % typ
        s.rt = 0.0
    v = float(f32(f32(h) + f32(s.rt))); s.rt = v
    if dur < v and typ < 4 and s.rc > 1:
        h_ = float(f32(dur - f32(v - h)))
    deg = float(f32(f32(rate) * f32(s.rsign) * f32(h_)))
    if typ < 5:
        spin_add(s, float(f32(f32(math.pi) * f32(1 / 180.0) * f32(deg))))
    if not s.wiped:                           # FUN_004af740 returns at once when M+0xa08 is set
        turn_rows(s, (0.0, 1.0, 0.0), float(f32(f32(math.pi) * f32(1 / 180.0) * f32(deg))))
    return "rotation %d %.3f deg" % (typ, deg)


class Clip:
    """The rider node's animation channel 0 as these arms test it."""

    def __init__(s, time, end, blend, elapsed, flags):
        s.time, s.end, s.blend, s.elapsed, s.flags = time, end, blend, elapsed, flags

    @staticmethod
    def from_track(tr):
        return None if tr is None else Clip(tr["time"], tr["end"], tr["blend"], tr["elapsed"], tr["flags"])

    def ended(s):
        """FUN_004cd070 (clip not looped here)."""
        if s.time < s.end:
            return False
        return not (s.flags & 0x800 and s.elapsed < s.blend)

    def blending(s):
        """not FUN_004cd150: flag 0x800 and blend > elapsed."""
        return bool(s.flags & 0x800) and s.blend > s.elapsed


def new_clip(lengths, clip_id):
    """The clip a first pass sets: time = elapsed = 0, blend 0.1, the
    length from the install (the untracked cache); None without it."""
    if not lengths or clip_id not in lengths:
        return None
    return Clip(0.0, lengths[clip_id], CLIP_BLEND, 0.0, 0x1a11)


def history_clip(rec, k, lengths):
    """The controller rebuilt from the run's records <= k: the run's first
    pass is the frame into record r0 (the first record of the run whose
    base_state equals its state); the clip set there (its id in record k's
    0x210) has time = blend clock = sum of the h of records r0..k (f32), a
    blend of 0.1 and its length from the install. None when the run's start
    is not recorded."""
    st = int(rec.st[k]); base = rec.i(0x30)
    j = k
    while True:
        if base[j] != st or int(rec.st[j]) != st:
            return None
        if j == 0 or not rec.frame_ok(j - 1):
            return None
        if int(rec.st[j - 1]) != st or base[j - 1] != st:
            break
        j -= 1
    clip = int(rec.h16(0x210)[k])
    if lengths is None or clip not in lengths:
        return None
    t = f32(0.0)
    for r in range(j, k + 1):
        t = f32(t + f32(rec.H[r, 2]))
    return Clip(float(t), lengths[clip], CLIP_BLEND, float(t), 0x1a11)


def board_air(s, h, beach, path):
    """FUN_004b2480 in states 0x58, 0x12, 0x25 (and any airborne state the
    general path keeps airborne): no wave query, height forced to 1.05, so
    airborne := 1; F = gravity (14.4 m while airborne on entry, else the
    beach's) plus the 0x462 push; momentum += h F; the lean decays toward
    0; the air clock M+0xa00 += h; the board node from the body."""
    m = s.mass
    air0 = s.air
    g = G_AIR if air0 else beach["grav"]
    F = np.array([0.0, -g * m, 0.0])
    if s.bytes_[0x462] and air0:
        k = 1.0
        if s.air_T > 0.0:
            k = s.air_t / (s.air_T * s.air_T)
            if k > 1.0:
                k = 0.0
        k *= 15.0
        F = np.array([0.0, F[1] * 0.8, k])
        path.append("board: 0x462 push %.3f" % k)
    s.air = 1
    s.mom = (f32(s.mom) + f32(f32(h) * f32(F))).astype(np.float64)
    tgt = {5: -(s.amount * s.lmax) * lm.DEG, 4: s.amount * s.lmax * lm.DEG}.get(s.sm, 0.0)
    s.lean = float(f32((tgt - s.lean) * s.lrate * h + s.lean))
    s.air_t = float(f32(f32(s.air_t) + f32(h)))
    s.airp = s.air
    lm.node_from_body(s)


def settle(s, up, h):
    """FUN_004d5bc0(up, h, 1): the body rows toward [t x f', t, f'] by the
    game's slerp at clock / time (AIR.md 9; CARRIED.md 1)."""
    clk = float(f32(f32(h) + f32(s.f1960)))
    tm = s.f1964
    if clk >= tm:
        clk = tm
    t = np.array([0.0, 1.0, 0.0]) if up else s.normal / np.linalg.norm(s.normal)
    R = s.Rm
    f = R[2]; fp = f - t * float(f @ t)
    q = float(fp @ fp)
    if q > 1e-10:
        fp = fp / math.sqrt(q)
    if not up:
        d = float(t @ s.f(0x1838, 3))
        if d <= 1.0 and (d < -1.0 or d < SETTLE_TURN):
            clk = h
    s.f1960 = clk
    T = np.stack([np.cross(t, fp), t, fp])
    qq = slerp_game(m2q(R.T), m2q(T.T), clk / tm if tm > 0 else 1.0)
    s.Rm = q2m(qq).T


def prologue6(s):
    """0x4d48d0..0x4d4958, on every pass in mode 6."""
    s.mode_copy = s.mode
    s.i100 = s.ifc; s.ifc = 1                 # FUN_004d6110(1)
    s.b15b0 = 1; s.bytes_[0x19c8] = 0
    if s.bytes_[0x1827] and s.i181c == 0x27:
        if (f32(s.air_t) < AIR_T_GATE and not s.bytes_[0x461] and s.bytes_[0x45d]
                and not s.bytes_[0x460]):
            s.bytes_[0x19c8] = 1
        s.bytes_[0x1827] = 0


def stick_counter(s, sx, h):
    """0x200 += h while the stick is off centre; past 0.25 the auto-rotation
    is cancelled (0x1878, 0x184c := 0); then the stick turn when no
    auto-rotation runs."""
    if sx != 0.0:
        s.f200 = float(f32(f32(h) + f32(s.f200)))
        if s.f200 > STICK_CANCEL:
            s.bytes_[0x1878] = 0; s.rc = 0
    if not s.bytes_[0x1878]:
        air_turn(s, sx, h)


def arm25(s, ctx):
    """0x4d528e..0x4d53ce."""
    h, sx, path = ctx["h"], ctx["sx"], ctx["path"]
    s.f1960 = 0.0; s.f1964 = 0.5
    s.man = 0x12; s.lmax = s.M[0xc4]; s.e0 = s.M[0xc8]
    first = s.base != s.state
    if first:
        c8f10(s)                              # then FUN_004f10a0(P+0xe2c): not modelled
        ctx["clip"] = new_clip(ctx["len"], 0x113)
        s.clip = 0x113
        launch(s, ctx["mk"], path)
        s.f200 = 0.0
        path.append("0x25 first pass")
    s.base = s.state
    clip = ctx["clip"]
    if clip is not None and clip.ended():
        s.f1e4 = 0.0; s.state = 0xc
        s.f1e0 = float(f32(2.0 * flight_time(s)))
        s.chain = "0xc"; path.append("0x25: clip 0x113 ended -> 0xc (lane B, same frame)")
    elif clip is None:
        path.append("0x25: no clip state"); ctx["clip_unknown"] = True
        s.done = True
    else:
        s.done = True
    stick_counter(s, sx, h)


def arm12(s, ctx):
    """0x4d4e4f..0x4d5289."""
    h, sx, path = ctx["h"], ctx["sx"], ctx["path"]
    s.f1960 = 0.0; s.f1964 = 1.0
    s.man = 0x12; s.lmax = s.M[0xc4]; s.e0 = s.M[0xc8]
    if s.bytes_[0x19c8]:
        s.bytes_[0x462] = 1; s.f1960 = 0.0
    first = s.base != s.state
    if first:
        ctx["clip"] = new_clip(ctx["len"], 0x10e)
        s.clip = 0x10e
        launch(s, ctx["mk"], path)
        s.f1e0 = s.air_T; s.f1e4 = 0.0; s.f200 = 0.0
        if not s.bytes_[0x460] and not s.bytes_[0x45f]:
            if autorot_setup(s, s.f1e0):
                path.append("0x12: auto-yaw set")
        c8f10(s)
        path.append("0x12 first pass")
    s.base = s.state
    clip = ctx["clip"]
    if clip is None:
        ctx["clip_unknown"] = True
    if clip is not None and not clip.blending():
        s.state = 0xb; s.done = False; s.chain = "0xb"
        path.append("0x12: blend done -> 0xb (lane B, same frame)")
        return
    if s.zone in ZONES_B7:
        r1 = s.Rm[1]
        if f32(float(f32(r1[2]))) > PITCH_FLOOR:
            axis = np.cross(r1, np.array([0.0, 0.0, 1.0]))
            ang = float(f32(f32(math.pi) * f32(1 / 180.0) * f32(f32(h) * f32(180.0))))
            if float(axis @ axis) > 0.0:
                turn_rows(s, axis, ang)
                path.append("0x12: pitch")
    stick_counter(s, sx, h)
    s.done = True


def arm11(s, ctx):
    """0x4d540f..0x4d57de."""
    h, path, mk = ctx["h"], ctx["path"], ctx["mk"]
    turn12_mode2 = s.man  # noqa: F841  (FUN_004aefb0(4, 0, h, 4.5): amount 0, any maneuver)
    s.amount = 0.0; s.lrate = 4.5
    if s.sm != 4:
        s.turned = 0.0; s.turned_abs = 0.0
    s.sm = 0; s.rate = 0.0
    s.b15b0 = 1
    if s.base != s.state:
        path.append("0x11 first pass (not modelled: entered from lane B's arms)")
        ctx["unmodelled"] = True
        return
    s.base = s.state
    if s.bytes_[0x1827]:
        r = cf440(s, mk)
        if r:
            s.bytes_[0x1827] = 1; s.state = 0x4a; s.mode = 2
            s.bytes_[0x1878] = 0; s.rc = 0; s.i1924 = s.i1920 = -1; s.bytes_[0x45f] = 0
            s.chain = "0x4a"; path.append("0x11: trick request -> 0x4a")
            return
    clip = ctx["clip"]
    if clip is None:
        ctx["clip_unknown"] = True
    if clip is not None and clip.ended():
        s.i1924 = s.i1920 = -1; s.bytes_[0x45f] = 0
        s.mode = 2; s.state = 0x4a; s.base = 0x4a
        s.bytes_[0x1878] = 0; s.rc = 0
        s.mom = s.mom.copy(); s.mom[2] += KICK_LAND * s.mass
        s.chain = "0x4a"; path.append("0x11: clip ended -> 0x4a/2, momentum -4.5 m Z")
        return
    s.done = True
    btn, prev = ctx["btn"], ctx["prev"]
    tube = False
    if s.bytes_[0x474] and s.i(0x478) in (4, 5):
        f_released = bool((btn ^ prev) & BTN_F) and not btn & BTN_F   # FUN_004c8ca0 / FUN_004c8c80(0xcf)
        if f_released and tube_test(s, mk) and (s.bytes_[0x45f] or near_sp(s)):
            path.append("0x11: tube entry (F released; FUN_004cd4a0, not modelled)")
            ctx["unmodelled"] = True
            return
        tube = bool(s.bytes_[0x45e])
        path.append("0x11: break 4/5, no tube entry")
    if not tube and s.zone in (7, 0):
        s.bytes_[0x1878] = 0; s.rc = 0
        s.state = 0x57; s.mode = 2; s.done = False
        s.chain = "0x57"; path.append("0x11: zone %d -> 0x57/2" % s.zone)
    if s.zone == 7:
        settle(s, True, h)
        path.append("0x11: settle (zone 7)")


def near_sp(s):
    """FUN_004b5f60 on M: the board node within sqrt(0.4) of the surface
    point M+0xa88 (P+0xdf4), y ignored when M+0xf2 (P+0x45e) is set."""
    d = s.node_t - s.sp
    if s.bytes_[0x45e]:
        d = np.array([d[0], 0.0, d[2]])
    return float(d @ d) < 0.4


def cf440(s, mk):
    """FUN_004cf440 (trick requests); only called with 0x1827 set."""
    z2b = mk.get(0x2b)
    ok = (z2b is not None and not (s.pos[2] <= z2b[2])
          and s.zone in (3, 5, 0xc, 0xb, 6, 9, 0xe, 10, 0xd))
    st = s.state
    if st in (0x56, 2):
        ok = False
    c = s.i181c
    if c in (3, 4, 6, 7, 8) and st != 2:
        s.bytes_[0x1827] = 0
        if ok:
            s.b1913 = 1; s.state = 0x2e
            return True
        s.bytes_[0x15d8] = 0
        return False
    if 9 <= c <= 0x10:
        s.bytes_[0x1827] = 0; s.state = 0x5f
        return True
    return False


ARMS = {0x25: arm25, 0x12: arm12, 0x11: arm11}


def markers(rec, k):
    mk = sm.markers(rec, k)
    for i in (0x14, 0x17, 0x1c, 0x2b):
        mk[i] = rec.marker(i, k)
    return mk


def jturn_release(s, sx, sy, h, beach, path):
    """JTURN.md 1-2, the J-release branch of 0x1d / 0x3e (item 3), as that
    account reads it: settle_model stops there. The target tests are
    0x23's (SETTLE.md 2.3) without its prone condition; the stick turn runs
    after, then mode 6 in the same frame. Returns False on 0x32."""
    st = s.state
    target = 0x25
    if s.zone in sm.E_ZONES_A:
        v = s.node_rows[2]
        if nrm([v[0], v[1], 0.0])[1] > NOSE_UP:
            target = 0x12
        elif s.zone in sm.E_ZONES_B and float(nrm([v[0], 0.0, v[2]]) @ s.e) > NOSE_UP:
            target = 0x12
    if target == 0x25 and sy <= sm.UP_HELD:
        path.append("JTURN release -> 0x32/2 (not this lane)")
        return False
    s.push = 0.0
    s.sc = max(-1.0, min(1.0, sx)); s.sa = abs(s.sc)
    lm.turn(s, 5 if st == 0x1d else 4, s.sa, h, beach, sm.RATE_K)
    s.state = target; s.mode = 6; s.done = False
    path.append("JTURN release -> %#x" % target)
    return True


def step(rec, k, lengths, beach=None, s=None):
    """Predict record k+1 from record k: a mode-6 record in 0x25, 0x12 or
    0x11, or a mode-5 record whose frame enters 0x25/0x12 (SETTLE.md's arms,
    then this file's first pass). Returns (s, o, path, status): status
    'full' (state, fields, position, momentum, rows), 'board-oracle' (0x11:
    the general path, ORACLE-FED query), 'chain' (the frame goes on in an
    arm this file does not model), or 'unmodelled'."""
    beach = beach or lm.beach_constants(rec.beach)
    s = Air(rec, k) if s is None else s
    o = Air(rec, k + 1)
    H1 = rec.H[k + 1]
    h = float(H1[2]); sx = float(H1[4]); sy = float(H1[5])
    inp = (int(H1[6]), int(rec.H[k, 6]), sx, sy)
    s.sy = sy
    mk = markers(rec, k)
    path = []
    ctx = dict(h=h, sx=sx, path=path, mk=mk, len=lengths, clip=None, btn=inp[0], prev=inp[1])
    if rec.T is not None:
        ctx["clip"] = Clip.from_track(rec.track(k)); ctx["clip_src"] = "timers"
    else:
        ctx["clip"] = history_clip(rec, k, lengths); ctx["clip_src"] = "history"

    def mode6():
        prologue6(s)
        arm = ARMS.get(s.state)
        if arm is None:
            path.append("mode 6 state %#x (not this lane)" % s.state)
            return False
        arm(s, ctx)
        return True

    if s.mode == 5:
        orig = sm.arm6

        def arm6(ss, pth):
            mode6(); ss.done = True if ss.chain is None else ss.done
        sm.arm6 = arm6
        try:
            ok = sm.handler(s, inp, h, beach, mk, path)
        finally:
            sm.arm6 = orig
        if not ok:
            if not any("with J released" in t for t in path):
                return s, o, path, "unmodelled"
            if not jturn_release(s, sx, sy, h, beach, path):
                return s, o, path, "unmodelled"
            mode6()
            if s.chain is None:
                s.done = True
    elif s.mode == 6:
        if not mode6():
            return s, o, path, "unmodelled"
    else:
        return s, o, path, "unmodelled"
    if ctx.get("unmodelled"):
        return s, o, path, "unmodelled"
    if ctx.get("clip_unknown"):
        return s, o, path, "no-clip"
    if s.chain is not None:
        return s, o, path, "chain"
    note = autorot_step(s, h, inp[0])
    if note:
        path.append(note)
    s.pos = (f32(s.pos) + f32(f32(h) * (f32(s.mom) / f32(s.mass)))).astype(np.float64)
    s.break_45 = o.break_45
    if s.state in (0x58, 0x12, 0x25):
        board_air(s, h, beach, path)
        return s, o, path, "full"
    bx = rec.box(k + 1)
    bctx = dict(ratio=0.8, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
    lm.board_general(s, o, h, beach, mk, rec.box(k), path, bctx)
    if "crash" in bctx:
        path.append("crash:board %#x" % bctx["crash"])
        if s.state == 0x54 and s.mode == 3:
            # FUN_004b0520's own writes that limits_model.crash leaves out:
            # FUN_004c8f10 (0x4b05f9), then FUN_004d8db0 (0x4b060b):
            # settle clock 0x1960 := 0, settle time 0x1964 := 0.3 (LIMITS.md 3).
            c8f10(s)
            s.f1960 = 0.0; s.f1964 = 0.3
    return s, o, path, "board-oracle"
