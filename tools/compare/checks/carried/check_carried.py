"""Check CARRIED.md (plan 6, lane C: plan 5's carried engine items) on the
recordings. Every row says what comes from record N and what from N+1.

1. The settle FUN_004d5bc0 with the binary's slerp (carried_model.py) against
   limits.rs's plain slerp, on the body rows record N+1 holds:
   - "flight settle": pairs with steer_mode 8 in N and N+1 (the wipe-out
     flight, FUN_004b58f0 0x4b5d27: up 0, which 1). From N: body rows,
     settle clock/time 0x1960/0x1964, normal 0xd60 (the flight does not
     write it), 0x1838. From N+1: h. Not ORACLE-FED.
   - "flight node": the same pairs, board node rows (node2) of N+1 against
     the body rows turned by N+1's lean (limits_model.node_from_body), taken
     before the settle (record N's rows) or after it (record N+1's): the
     node is set at 0x4b5cfe, before the settle call at 0x4b5d27. From N:
     rows; from N+1: lean (the lean relax is checked in LIMITS.md 3.2).
   - "launch frame": pairs with steer_mode != 8 in N and 8 in N+1: the rows
     are held (no settle in FUN_004b2480). From N: body rows. Not ORACLE-FED.
   - "0xe jump settle": pairs with state 0xe in N and N+1 (FUN_004cf580
     0x4d0ce0: up 1, which 1|4), entry pairs (base != 0xe) with clock 0,
     time 1. From N: rows, clock, time; from N+1: h. Not ORACLE-FED.
   - "0x07 duck settle": pairs with state 7 in N and N+1 (FUN_004cdd00
     0x4ce7cf: up 1, which 1); entry pairs with clock 0, time 0.5. Same
     inputs. Not ORACLE-FED.
2. "0x1824": every live pair: how often trick_event_new is 1 in N and 0 in
   N+1 (the driver's per-frame clear, 0x4d6f5d). Recording facts only.
3. "0x07 wave-call respawn" (state 7 in N, 5 in N+1, frames consecutive):
   - rows: N+1's against the settle of N's rows (up 1, u = 1: the respawn
     keeps the rows when base_state is 7, 0x4b01e4) and against Ry(pi)
     (what the engine's respawn writes). From N: rows. Not ORACLE-FED.
   - momentum: one mode-4 force step from zero (TAKEOFF.md 3.5's formula:
     keel 7.2 x 5 on the part of -w across the heading, drag 0.25 x 5 on -w,
     times h x 0.6045), heading = row 2 of the settled rows. From N: rows.
     From N+1: h and the water velocity 0xd54 (ORACLE-FED: the query at the
     respawn point on the restarted wave).
4. "pick clips": pairs entering 0x29/0x2a/0x2b/0x2c from a state outside
   them (through the picks 0x30/0x31 in the same frame). Predicted clip
   0x210 and clip2 0x216 from N+1's state and N's clip_alt 0x190c (0x30:
   0x10a + alt / 0x10b - alt, clip2 0x66 + alt / 0x67 - alt, once; 0x31:
   0xd - alt / 0xc + alt, clip2 0, looped; blend 0.175). Checked: clip,
   clip2, and on files with timers the controller's blend and loop bit.
   From N: alt. From N+1: the state (the pick's own output, chosen by N+1's
   stick bucket; the pick is ride.rs's and already matches).

Usage: python check_carried.py [--cache DIR] [files ...]
Prints at most 40 lines; detail goes to .superpowers/lane/check_carried.md.
"""
import math
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import carried_data as cd  # noqa: E402
import carried_model as cm  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
OUT = os.path.join(REPO, ".superpowers", "lane", "check_carried.md")
CACHE = os.path.join(REPO, ".superpowers", "lane", "cache")

FLIGHT = ["query_sebastian_1", "query_wavehouse_1", "takeoff_sebastian_1"]
JUMP = ["query_sebastian_1", "query_wavehouse_1", "takeoff_sebastian_1", "takeoff_sebastian_2",
        "takeoff_wavehouse_1", "takeoff_trestles_1"]
DUCK = ["plan5_duck_sebastian_1"]
PICK = ["plan5_spin_sebastian_1", "takeoff_sebastian_1", "takeoff_sebastian_2", "takeoff_wavehouse_1",
        "takeoff_trestles_1"]
RY_PI = np.array([[-1.0, 0, 0], [0, 1.0, 0], [0, 0, -1.0]])
F_TURN = (0x29, 0x2A, 0x2B, 0x2C)


def stats(v):
    v = np.asarray(v, float)
    if not len(v):
        return "n 0"
    return "n %d p50 %.2e p95 %.2e max %.2e" % (len(v), np.median(v), np.percentile(v, 95), v.max())


def within(v, tol):
    v = np.asarray(v, float)
    return "%d/%d within %g" % (int((v <= tol).sum()), len(v), tol)


SLERPS = {"plain (limits.rs)": cm.slerp_plain, "game, f32 dot": cm.slerp_game,
          "game, f64 dot": lambda a, b, u: cm.slerp_game(a, b, u, True),
          "game, plain acos": lambda a, b, u: cm.slerp_game(a, b, u, plain_acos=True)}


def settle_rows(recs, sel, up, entry_state=None, entry_time=None):
    """Per slerp: max |rows - rows(N+1)| over the selected pairs; plus hold."""
    out = {k: [] for k in ["hold"] + list(SLERPS)}
    detail = []
    for r in recs:
        for k in range(len(r.hdr) - 1):
            if not cd.pair_ok(r, k) or not sel(r, k):
                continue
            h = r.hdr[k + 1, 2]
            entry = entry_state is not None and r.base[k] != entry_state
            clk = 0.0 if entry else r.sclock[k]
            tm = entry_time if entry else r.stime[k]
            out["hold"].append(np.abs(r.R[k] - r.R[k + 1]).max())
            for name, sl in SLERPS.items():
                o, _ = cm.settle(r.R[k], clk, tm, h, up, r.normal[k], r.p1838[k], sl)
                e = np.abs(o - r.R[k + 1]).max()
                out[name].append(e)
                if name == "game, f32 dot" and e > 1e-6:
                    detail.append("%s %d game f32 miss %.2e" % (r.name, int(r.hdr[k, 0]), e))
    return out, detail


def row1(lines, md, title, out, tol=1e-6):
    lines.append(title)
    md.append("### " + title + "\n")
    for k, v in out.items():
        s = "  %-18s %s; %s" % (k, stats(v), within(v, tol))
        lines.append(s)
        md.append("- " + s.strip())
    md.append("")


def event_clear(recs, lines, md):
    ones = cleared = kept = 0
    for r in recs:
        for k in range(len(r.hdr) - 1):
            if not cd.pair_ok(r, k):
                continue
            if r.e1824[k] == 1:
                ones += 1
                if r.e1824[k + 1] == 0:
                    cleared += 1
                else:
                    kept += 1
    s = "0x1824: %d records with 1; next record 0 in %d, 1 in %d" % (ones, cleared, kept)
    lines.append(s)
    md.append("### 0x1824\n\n- " + s + "\n")
    return ones, cleared, kept


def duck_call(recs, lines, md):
    n = 0
    for r in recs:
        for k in range(len(r.hdr) - 1):
            if not (r.state[k] == 7 and r.state[k + 1] == 5 and r.hdr[k + 1, 0] == r.hdr[k, 0] + 1):
                continue
            n += 1
            h = float(r.hdr[k + 1, 2])
            S, _ = cm.settle(r.R[k], r.sclock[k], r.stime[k], h, True)
            e_kept = np.abs(S - r.R[k + 1]).max()
            e_ry = np.abs(RY_PI - r.R[k + 1]).max()
            w = r.water[k + 1].astype(float)
            c = S[2]
            vr = -w
            perp = vr - c * (vr @ c)
            F = -7.2 * 5 * perp + (-0.25 * 5) * vr
            mom = h * 0.6045 * F
            mom[1] = 0.0                        # projected on the (flat) surface
            m1 = r.mom[k + 1].astype(float)
            c_ry = RY_PI[2]
            perp_ry = vr - c_ry * (vr @ c_ry)
            mom_ry = h * 0.6045 * (-7.2 * 5 * perp_ry - 1.25 * vr)
            mom_ry[1] = 0.0
            s = ["0x07 wave call %s frame %d -> %d:" % (r.name, int(r.hdr[k, 0]), int(r.hdr[k + 1, 0])),
                 "  rows(N+1) vs settle(rows N, u=1): %.2e; vs Ry(pi): %.2e" % (e_kept, e_ry),
                 "  momentum(N+1) %s; model (kept rows) %s, |d| %.2e; with Ry(pi) %s" % (
                     np.round(m1, 5), np.round(mom, 5), np.abs(mom - m1).max(), np.round(mom_ry, 4)),
                 "  pos.y(N+1) - solved.y(N+1) = %.2e" % (r.pos[k + 1][1] - r.solved[k + 1][1])]
            lines.extend(s)
            md.append("### " + s[0] + "\n")
            md.extend("- " + x.strip() for x in s[1:])
            md.append("")
    return n


def pick_clips(recs, lines, md):
    tot = ok_clip = ok_clip2 = ok_ctl = n_ctl = 0
    miss = []
    for r in recs:
        for k in range(len(r.hdr) - 1):
            if not cd.pair_ok(r, k):
                continue
            s0, s1 = int(r.state[k]), int(r.state[k + 1])
            if s1 not in F_TURN or s0 in F_TURN or r.mode[k + 1] != 2:
                continue
            alt = int(r.alt[k])
            want = {0x29: (0x10A + alt, 0x66 + alt, False), 0x2A: (0x10B - alt, 0x67 - alt, False),
                    0x2B: (0xD - alt, 0, True), 0x2C: (0xC + alt, 0, True)}[s1]
            tot += 1
            a = int(r.clip[k + 1]) == want[0]
            b = int(r.clip2[k + 1]) == want[1]
            ok_clip += a
            ok_clip2 += b
            if r.has_timers and r.t_ptr[k + 1]:
                n_ctl += 1
                c = abs(float(r.t_blend[k + 1]) - 0.175) < 1e-6 and bool(int(r.t_flags[k + 1]) & 4) == want[2]
                ok_ctl += c
            if not (a and b):
                miss.append("%s %d %#x->%#x clip %#x clip2 %#x want %#x %#x" % (
                    r.name, int(r.hdr[k, 0]), s0, s1, int(r.clip[k + 1]), int(r.clip2[k + 1]), want[0], want[1]))
    s = "pick clips: %d entries; clip %d/%d, clip2 %d/%d, controller (blend 0.175, loop bit) %d/%d" % (
        tot, ok_clip, tot, ok_clip2, tot, ok_ctl, n_ctl)
    lines.append(s)
    md.append("### pick clips\n\n- " + s)
    md.extend("- miss: " + m for m in miss[:50])
    md.append("")
    return tot, ok_clip, ok_clip2, ok_ctl, n_ctl


def main(argv):
    cache = CACHE
    files = []
    it = iter(argv)
    for a in it:
        if a == "--cache":
            cache = next(it)
        else:
            files.append(a)
    want = files or sorted(set(FLIGHT + JUMP + DUCK + PICK))
    recs = {}
    for n in want:
        r = cd.load(n, cache)
        if r is not None:
            recs[n] = r
    pick = lambda names: [recs[n] for n in (names if not files else want) if n in recs]
    lines, md = [], ["# check_carried.py\n"]

    o, d = settle_rows(pick(FLIGHT), lambda r, k: r.sm[k] == 8 and r.sm[k + 1] == 8 and r.wiped[k], False)
    row1(lines, md, "1a flight settle (0x4b5d27), body rows vs N+1", o)
    md.extend("- " + x for x in d[:50])
    o = {"node2 from pre-settle rows": [], "node2 from post-settle rows": []}
    for r in pick(FLIGHT):
        for k in range(len(r.hdr) - 1):
            if not (cd.pair_ok(r, k) and r.sm[k] == 8 and r.sm[k + 1] == 8 and r.wiped[k]):
                continue
            n2 = r.node2[k + 1].reshape(4, 4)[:3, :3].astype(float)
            ln = float(r.lean[k + 1])
            cs, sn = math.cos(ln), math.sin(ln)
            turn = lambda R: np.stack([R[0] * cs - R[1] * sn, R[0] * sn + R[1] * cs, R[2]])
            a, b = np.abs(n2 - turn(r.R[k])).max(), np.abs(n2 - turn(r.R[k + 1])).max()
            if abs(a - b) > 1e-6:       # only the frames where the settle moved the rows
                o["node2 from pre-settle rows"].append(a)
                o["node2 from post-settle rows"].append(b)
    row1(lines, md, "1b flight node (0x4b5cfe before 0x4b5d27), frames the settle moves", o)
    o = {"hold": []}
    held_not = []
    for r in pick(FLIGHT):
        for k in range(len(r.hdr) - 1):
            if cd.pair_ok(r, k) and r.sm[k] != 8 and r.sm[k + 1] == 8:
                e = np.abs(r.R[k] - r.R[k + 1]).max()
                o["hold"].append(e)
                if e > 1e-6:
                    s, _ = cm.settle(r.R[k], 0.0, 0.3, r.hdr[k + 1, 2], False, r.normal[k], r.p1838[k])
                    held_not.append("%s %d: state %#x -> %#x, wiped %d, rows moved %.2e; the flight settle "
                                    "from clock 0 gives %.2e" % (r.name, int(r.hdr[k, 0]), r.state[k],
                                                                 r.state[k + 1], r.wiped[k], e,
                                                                 np.abs(s - r.R[k + 1]).max()))
    row1(lines, md, "1c launch frame, rows held", o)
    md.extend("- not held: " + x for x in held_not)
    md.append("")
    o, d = settle_rows(pick(JUMP), lambda r, k: r.state[k] == 0xE and r.state[k + 1] == 0xE, True, 0xE, 1.0)
    row1(lines, md, "1d 0xe jump settle (0x4d0ce0), body rows vs N+1", o)
    md.extend("- " + x for x in d[:50])
    o, d = settle_rows(pick(DUCK), lambda r, k: r.state[k] == 7 and r.state[k + 1] == 7, True, 7, 0.5)
    row1(lines, md, "1e 0x07 duck settle (0x4ce7cf), body rows vs N+1", o)
    md.extend("- " + x for x in d[:50])
    event_clear(pick(PICK + JUMP), lines, md)
    duck_call(pick(DUCK), lines, md)
    pick_clips(pick(PICK), lines, md)

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w") as fo:
        fo.write("\n".join(md) + "\n")
    for s in lines[:39]:
        print(s)
    print("detail: %s" % OUT)


if __name__ == "__main__":
    main(sys.argv[1:])
