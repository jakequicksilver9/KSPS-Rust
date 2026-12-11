"""Check TUBE.md on the recordings: the tube (mode 7, states 0x4c, 0x4e, 0x4f).

Groups (pairs N -> N+1, consecutive and live, neither record written):
  entry    record N in 0x47 (mode 2), files with wave2: the 0x47 arm's tube
           test predicts whether N+1 is in mode 7 (all 0x47 records, so the
           test is scored on refusals too).
  init     the frame that enters: the balance object's init plus one tube pass.
  timer    the out-of-tube clock P+0x19b0 (files with wave2: predicted from
           zone, node and marker 0x28; files without: only its form).
  balance  the balance object P+0x10..0x1c and its copy P+0x197c.
  crash    mode 7 -> 0x54: which test fired and the code P+0xda0.
  state    next (state, mode) of every mode-7 pair.
  clip     the clip id P+0x210 the 0x4c and 0x4e arms request.
  thrust   P+0x384 (the push the arm stored) and the speed |v(N+1)| for
           0x4c/0x4f, and 0x4e on the ground where d > 0 (ratio 0).

Prediction inputs. From record N: state, mode, the balance object, P+0x1974,
P+0x1990, P+0x19a0, P+0x19b0, P+0x19b4, zone, normal y (P+0xd64), stance
(P+0x1dc), node2, body momentum and mass, heading P+0x378, axis P+0xe00,
push_scale P+0x370. The step's own inputs from N+1's header: h, stick_x,
stick_y, buttons. Wave globals from N+1 (or N; --markers picks) when the file
has wave2. Shipped: BEACHDATA columns 7/40/41/87, WAVEDATA slots 121..123,
constants in kspsOLD.exe.
ORACLE-FED (from N+1, counted in the output): the tube depth d (recovered from
the sound filter P+0x19c0, see TUBE.md 4), the first frame's random sign of the
balance, a trick started by the trick matcher (P+0x1990 of N+1), the 0x4f
exits (FUN_004f1370's input ring and clip ends), the solved point and box for
the 0x4e speed.

Usage: python check_tube.py [files...] [--cache DIR] [--detail FILE] [--markers N|N1] [--ablate NAME]
       python check_tube.py --census [--cache DIR]
--ablate swaps one piece for a wrong alternative, to show the recordings tell
them apart: entry_le (the entry's z test reversed, as engine/limits.rs has
it), soft (Wave House's softer balance pair), no_double (no period change),
no_push2 (no second push in the 0x4f arm for tricks 0x51/0x52).
Default files: every recording with a tube record, plus two wave2 files with
none (TUBE.md 9).
Prints at most 40 lines; per-pair detail to --detail (default
<worktree>/.superpowers/lane/tube_detail.txt).
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402
import tube_model as tm  # noqa: E402

WT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
LANE = os.path.join(WT, ".superpowers", "lane")
DEFAULT = ["query_sebastian_1", "query_trestles_1", "query_wavehouse_1", "coverage_sebastian_1",
           "coverage_sebastian_1_lib", "coverage_sebastian_3_lib", "coverage_wavehouse_1",
           "coverage_wavehouse_1_lib", "query_sebastian_long_1", "query_wavehouse_2"]
WRITTEN = 8
TOL = 2e-5


class Score:
    def __init__(s):
        s.c = collections.Counter(); s.err = collections.defaultdict(list)

    def ok(s, key, good):
        s.c[key + (":ok" if good else ":bad")] += 1

    def rate(s, key):
        g, b = s.c[key + ":ok"], s.c[key + ":bad"]
        return g, g + b


def pairs(rec):
    fl = rec.H[:, 3].astype(int)
    for k in range(len(rec.H) - 1):
        if rec.frame_ok(k) and not fl[k] & WRITTEN and not fl[k + 1] & WRITTEN:
            yield k


def has_wave2(rec, k):
    return bool(rec.W2[k].any())


def tube_pass(rec, k, beach, T, d, sc_, det, init=None):
    """One pass of FUN_004da5f0 from record k (or the init state) for pair k ->
    k+1. Returns a dict of predictions."""
    c = tm.consts()
    h = float(rec.H[k + 1, 2]); sx = float(rec.H[k + 1, 4]); sy = float(rec.H[k + 1, 5])
    btn = int(rec.H[k + 1, 6])
    st = tm.pi(rec, k, 0x2c) if init is None else init["state"]
    B = tm.balance_obj(rec, k) if init is None else init["B"]
    b19a0 = tm.pb(rec, k, 0x19a0) if init is None else 0
    t1974 = tm.pi(rec, k, 0x1974); t1990 = tm.pi(rec, k, 0x1990) if init is None else -1
    stance = tm.pb(rec, k, 0x1dc)
    sc = max(-1.0, min(1.0, sx)); syc = max(-1.0, min(1.0, sy))
    out = dict(state=st, mode=7)
    # Balance.
    dirn, b19a0 = tm.balance_dir(sc, syc, btn, b19a0)
    rnd = None
    if B[0] == 0.0:
        rnd = -1 if tm.pf(rec, k + 1, 0x10) < 0 else 1       # ORACLE-FED: the LCG sign
        sc_.c["oracle:balance sign"] += 1
    pose_prev = int(c.pose_k * (tm.pf(rec, k, 0x197c) if init is None else 0.0))
    pose = -pose_prev if stance else pose_prev
    B2 = tm.balance_step(B, dirn, h, beach, rnd)
    out["B"] = B2
    ny = tm.pf(rec, k, 0xd64)
    code = tm.crash_after(B2[0], st, ny, beach, stance)
    if code is not None:
        out.update(state=0x54, mode=3, code=code)
    # The push block.
    fac, zero_x, d6, l25 = tm.thrust_choice(syc, btn, b19a0, t1974, t1990, d, T)
    l25 = l25 and not beach["col40"]
    out.update(fac=fac, zero_x=zero_x, d6=d6)
    doubled = tm.pb(rec, k, 0x1984) if init is None else 0

    def period(l25):
        # 0x4db2de: a change of local_25 doubles or halves the period.
        if bool(l25) != bool(doubled) and tm.ABLATE != "no_double":
            out["B"][3] = float(np.float32(out["B"][3]) * np.float32(2.0 if l25 else 0.5))
        return out
    if code is not None:
        return period(l25)
    T1, T2, T3 = T
    g = btn & tm.BTN_G
    if st == 0x4c:
        out["clip"] = pose + (0x20 if d6 == 1 else 0x19)
        if g or d > T2:
            out["state"] = 0x4e
        elif btn & tm.BTN_N and t1974 == -1 and t1990 == -1:
            out["req"] = 0x51
        elif btn & tm.BTN_M and t1974 == -1 and t1990 == -1:
            out["req"] = 0x52
        elif t1974 >= 0:
            out["state"] = 0x4f; out["trick"] = t1974
    elif st == 0x4e:
        br = beach["breaks"]
        out["clip"] = pose + (0x74 if (br and not stance) or (not br and stance) else 0x6d)
        if not beach["col40"]:
            l25 = True
        if d <= T2 - c.hyst and not g and not beach["col40"]:
            out["state"] = 0x4c
        if T2 - c.hyst < d and not beach["col40"] and not g:
            l25 = False
    elif st == 0x4f:
        clock = float(np.float32(np.float32(tm.pf(rec, k, 0x19b4)) + np.float32(h)))
        out["trick_clock"] = clock
        fl = c.trick_flags(t1990) if t1990 >= 0 else 0
        if t1974 == 0x4d or t1990 == 0x4d:
            pass                          # trick 0x4d never ends here
        elif fl & 0x20:
            out["exit_oracle"] = "clip end (FUN_004cd070; no timers region)"
        elif clock >= c.trick_hold:
            out["exit_oracle"] = "FUN_004f1370 (trick-input ring)"
        if t1990 in (0x51, 0x52) and tm.ABLATE != "no_push2":
            out["fac2"] = -0.09          # FUN_004b5fd0(-0.09) in the 0x4f arm (0x4dacda / 0x4dad1c)
    return period(l25)


def speed_pred(rec, k, out, beach, det):
    """|v(N+1)| after the push block and the board update's mode-7 momentum
    (0x4b3f9e..0x4b4078), the projection keeping the speed."""
    m = float(rec.bf(0)[k])
    mom = rec.bf(0x6c, 3)[k].astype(np.float64).copy()
    head_n = tm.np.frombuffer(rec.P[k, 0x378:0x384].tobytes(), np.float32).astype(np.float64)
    push = tm.pf(rec, k, 0x370)
    thrust = 0.0
    if out["fac"] is not None:
        thrust = float(np.float32(out["fac"]) * np.float32(push))
        ax = abs(tm.pf(rec, k, 0xe00))
        mom = np.array([ax * mom[0], 0.0, 0.0]) + thrust * head_n
    elif out["zero_x"]:
        mom[0] = 0.0
    if out.get("fac2") is not None:
        thrust = float(np.float32(out["fac2"]) * np.float32(push))
        ax = abs(tm.pf(rec, k, 0xe00))
        mom = np.array([ax * mom[0], 0.0, 0.0]) + thrust * head_n
    rows, _ = tm.node(rec, k)
    zx = rows[2][0]
    h = float(rec.H[k + 1, 2])
    vx = mom[0] / m
    if zx > 0.25:
        vx -= 12.0 * h
    elif zx < -0.25:
        vx += 12.0 * h
    vx = min(max(vx, -10.0), 10.0)
    head = tm.np.frombuffer(rec.P[k + 1, 0x378:0x384].tobytes(), np.float32).astype(np.float64)
    fin = np.array([vx * m, 0.0, 0.0]) + thrust * head
    return thrust, float(np.linalg.norm(fin) / m)


def speed_4e(rec, k, out, beach, d):
    """0x4e on the ground: limits_model.duck_momentum with ratio 0 (d > 0 puts
    the node inside a break segment, where FUN_004d9ad0 returns <= 0)."""
    if not (d > 0 and has_wave2(rec, k + 1)) or tm.pb(rec, k, 0x454):
        return None
    s = lm.State(rec, k); o = lm.State(rec, k + 1)
    if out["fac"] is not None:
        thrust = float(np.float32(out["fac"]) * np.float32(tm.pf(rec, k, 0x370)))
        head_n = tm.np.frombuffer(rec.P[k, 0x378:0x384].tobytes(), np.float32).astype(np.float64)
        s.mom = np.array([abs(tm.pf(rec, k, 0xe00)) * s.mom[0], 0.0, 0.0]) + thrust * head_n
    elif out["zero_x"]:
        s.mom[0] = 0.0
    off = np.array([0, 0, 0.2]) @ s.Rm
    local = o.f(0xcfc, 3) - off                                      # ORACLE-FED: solved point
    bx = rec.box(k + 1)
    ctx = dict(ratio=0.0, wd=(rec.wd(0x1d0, k + 1), rec.wd(0x1dc, k + 1)), xr=(bx[0], bx[1]))
    mo = lm.duck_momentum(s, float(rec.H[k + 1, 2]), local, lm.markers(rec, k), ctx, lm.beach_constants(rec.beach))
    return float(np.linalg.norm(mo) / s.mass)


def check_file(name, rec, sc, det, mk_n1):
    beach = tm.beach_row(rec.beach)
    lbc = lm.beach_constants(rec.beach)
    for k in pairs(rec):
        st, md = int(rec.st[k]), int(rec.md[k])
        st1, md1 = int(rec.st[k + 1]), int(rec.md[k + 1])
        T, tsrc = tm.thresholds(rec, k + 1)
        mkk = k + 1 if mk_n1 else k
        if md == 2 and (st == 0x47 or md1 == 7):
            if st == 0x47 and has_wave2(rec, k):
                pred, why = tm.entry_test(rec, k, mkk)
                sc.ok("entry", pred == (md1 == 7))
                if not pred:
                    sc.c["entry refused by " + why] += 1
                if pred != (md1 == 7):
                    det.append("%s %d entry pred %s (%s) rec %#x/%d" % (name, k, pred, why, st1, md1))
                if pred:
                    sc.c["entry:in"] += 1
            if md1 == 7:
                sc.c["entry:natural from %#x" % st] += 1
                first = 0x4e if beach["col40"] else 0x4c
                # FUN_004da400 resets the filter, so the entry pass sees S0 = 0.
                d = tm.pf(rec, k + 1, 0x19c0) * T[2]; sc.c["oracle:d"] += 1
                period = c_period(rec, k)
                B0 = [0.0, 0.0, period / 2, period]
                out = tube_pass(rec, k, beach, T, d, sc, det, init=dict(state=first, B=B0))
                Brec = tm.balance_obj(rec, k + 1)
                good = all(abs(a - b) < TOL for a, b in zip(out["B"], Brec))
                sc.ok("init", good and out["state"] == st1 and out["mode"] == md1)
                det.append("%s %d entry -> %#x (pred %#x) B pred %s rec %s" % (
                    name, k, st1, out["state"], ["%.5f" % x for x in out["B"]], ["%.5f" % x for x in Brec]))
            continue
        if md != 7:
            continue
        sc.c["pairs:%#x" % st] += 1
        h = float(rec.H[k + 1, 2])
        # The clock outside the tube.
        t0, t1 = tm.pf(rec, k, 0x19b0), tm.pf(rec, k + 1, 0x19b0)
        if has_wave2(rec, k + 1) and has_wave2(rec, k):
            stay = tm.stay_test(rec, k, mkk)
            pt = 0.0 if stay else float(np.float32(np.float32(t0) + np.float32(h)))
            if md1 == 7 or st1 == 0x54:
                sc.ok("timer", abs(pt - t1) < TOL)
                if abs(pt - t1) >= TOL:
                    det.append("%s %d timer pred %.4f rec %.4f stay %s" % (name, k, pt, t1, stay))
        else:
            sc.ok("timer form", abs(t1) < TOL or abs(t1 - (t0 + h)) < TOL)
        if t1 > 0.5:
            sc.c["exit by timer"] += 1
        d = tm.depth(rec, k, T[2]); sc.c["oracle:d"] += 1
        out = tube_pass(rec, k, beach, T, d, sc, det)
        # Balance.
        Brec = tm.balance_obj(rec, k + 1)
        for j, nm in enumerate(("value", "rate", "clock", "period")):
            e = abs(out["B"][j] - Brec[j]); sc.err["balance " + nm].append(e)
            sc.ok("balance " + nm, e < TOL)
        sc.ok("0x197c copy", abs(tm.pf(rec, k + 1, 0x197c) - Brec[0]) < 1e-7 or md1 != 7)
        # Crash.
        if st1 == 0x54 or out.get("code") is not None:
            code1 = tm.pi(rec, k + 1, 0xda0)
            pc = out.get("code")
            good = st1 == 0x54 and (pc == code1 or pc == "b1830")
            sc.ok("crash", good)
            det.append("%s %d crash %#x -> %#x pred %s rec code %#x bal %.4f ny %.3f" % (
                name, k, st, st1, pc, code1, Brec[0], tm.pf(rec, k, 0xd64)))
        # Next state.
        if out.get("exit_oracle") and out["state"] == 0x4f:
            sc.c["oracle:0x4f exit, " + out["exit_oracle"]] += 1
            pst = st1 if st1 in (0x4c, 0x4f) else out["state"]
            sc.c["state oracle-fed"] += 1
        else:
            pst = out["state"]
        if out.get("req") is not None:
            sc.c["trick requested by N/M"] += 1
        if st == 0x4c and st1 == 0x4f and pst != 0x4f:
            sc.c["oracle:trick from matcher"] += 1; pst = 0x4f; sc.c["state oracle-fed"] += 1
        if "trick_clock" in out and md1 == 7 and st1 == 0x4f:
            sc.ok("trick clock", abs(out["trick_clock"] - tm.pf(rec, k + 1, 0x19b4)) < TOL)
        if t1 > 0.5 and md1 == 2:
            pst = st1; sc.c["exit to mode 2 (chain not modelled)"] += 1
        good = pst == st1 and (out["mode"] == md1 or t1 > 0.5)
        sc.ok("state", good); sc.ok("state %#x" % st, good)
        if not good:
            det.append("%s %d state %#x -> pred %#x rec %#x/%d d %.3f T %s btn %#x" % (
                name, k, st, pst, st1, md1, d, T, int(rec.H[k + 1, 6])))
        # Clip.
        if "clip" in out and md1 == 7 and st1 == st:
            c1 = int(rec.h16(0x210)[k + 1])
            sc.ok("clip", c1 == out["clip"])
            if c1 != out["clip"]:
                det.append("%s %d clip pred %d rec %d" % (name, k, out["clip"], c1))
        # Push and speed.
        if md1 == 7 and st1 == st:
            thr = tm.pf(rec, k + 1, 0x384)
            m = float(rec.bf(0)[k + 1]); v1 = float(np.linalg.norm(rec.bf(0x6c, 3)[k + 1]) / m)
            if st in (0x4c, 0x4f) or tm.pb(rec, k, 0x454):
                pthr, ps = speed_pred(rec, k, out, beach, det)
                sc.ok("thrust", abs(pthr - thr) < 1e-4)
                e = abs(ps - v1) / max(v1, 1e-6); sc.err["speed 0x4c/0x4f"].append(e)
                sc.ok("speed 0x4c/0x4f", e < 0.02)
                if e >= 0.02:
                    det.append("%s %d speed %#x pred %.4f rec %.4f" % (name, k, st, ps, v1))
            else:
                ps = speed_4e(rec, k, out, beach, d)
                if ps is None:
                    sc.c["0x4e speed not scored (d <= 0, airborne or no wave2)"] += 1
                else:
                    e = abs(ps - v1) / max(v1, 1e-6); sc.err["speed 0x4e"].append(e)
                    sc.ok("speed 0x4e", e < 0.02)
                    if e >= 0.02:
                        det.append("%s %d speed 0x4e pred %.4f rec %.4f d %.3f" % (name, k, ps, v1, d))


def c_period(rec, k):
    """FUN_004db5d0's period: k * p3 * stat3 + p3, stat3 = P+0x1a00
    (FUN_004c8d20(3) without its bonus terms)."""
    c = tm.consts()
    p3 = np.float32(c.period_base)
    return float(np.float32(np.float32(c.period_k) * p3 * np.float32(tm.pf(rec, k, 0x1a00)) + p3))


def census(files, cache):
    lines = []
    for name in files:
        rec = lm.load(os.path.join(lm.SNAPS, name + ".snap"), cache)
        fl = rec.H[:, 3].astype(int)
        runs = []; k = 0; n = len(rec.st)
        while k < n:
            if rec.md[k] == 7:
                j = k
                while j + 1 < n and rec.md[j + 1] == 7:
                    j += 1
                before = "%#x/%d" % (rec.st[k - 1], rec.md[k - 1]) if k else "-"
                after = "%#x/%d" % (rec.st[j + 1], rec.md[j + 1]) if j + 1 < n else "-"
                nat = not (fl[k] & WRITTEN) and not (j + 1 < n and fl[j + 1] & WRITTEN)
                sts = sorted(set("%#x" % s for s in rec.st[k:j + 1]))
                runs.append((k, j - k + 1, before, after, nat, ",".join(sts), tm.pi(rec, j + 1, 0xda0) if j + 1 < n else -1))
                k = j + 1
            else:
                k += 1
        nat = [r for r in runs if r[4]]
        lines.append("%s %s: %d runs (%d natural), wave2 %s, timers %s" % (
            name, rec.beach, len(runs), len(nat), bool(rec.W2.any()), rec.T is not None))
        for r in nat:
            lines.append("  k=%d len %d %s -> [%s] -> %s code %#x" % (r[0], r[1], r[2], r[5], r[3], r[6]))
    return lines


def main(argv):
    files, cache, detail, mk_n1, do_census = [], os.path.join(LANE, "cache"), os.path.join(LANE, "tube_detail.txt"), True, False
    it = iter(argv)
    for a in it:
        if a == "--cache": cache = next(it)
        elif a == "--detail": detail = next(it)
        elif a == "--markers": mk_n1 = next(it).upper() == "N1"
        elif a == "--census": do_census = True
        elif a == "--ablate": tm.ABLATE = next(it)
        else: files.append(a)
    files = files or DEFAULT
    os.makedirs(LANE, exist_ok=True)
    if do_census:
        lines = census(files, cache)
        with open(detail.replace(".txt", "_census.txt"), "w") as f:
            f.write("\n".join(lines) + "\n")
        print("\n".join(lines[:40]))
        return
    sc = Score(); det = []
    for name in files:
        rec = lm.load(os.path.join(lm.SNAPS, name + ".snap"), cache)
        check_file(name, rec, sc, det, mk_n1)
    with open(detail, "w") as f:
        f.write("\n".join(det) + "\n")
    out = ["check_tube: %d files, markers from %s%s" % (len(files), "N+1" if mk_n1 else "N",
                                                     ", ABLATED " + tm.ABLATE if tm.ABLATE else "")]
    keys = ["entry", "init", "timer", "timer form", "balance value", "balance rate", "balance clock",
            "balance period", "0x197c copy", "crash", "state", "state 0x4c", "state 0x4e", "state 0x4f",
            "trick clock", "clip", "thrust", "speed 0x4c/0x4f", "speed 0x4e"]
    for key in keys:
        g, n = sc.rate(key)
        if n:
            extra = ""
            if key in sc.err:
                a = np.array(sc.err[key]); extra = "  err p50 %.2e p95 %.2e max %.2e" % tuple(np.percentile(a, [50, 95, 100]))
            out.append("  %-16s %6d / %6d  %6.2f %%%s" % (key, g, n, 100.0 * g / n, extra))
    for key in sorted(k for k in sc.c if not k.endswith(":ok") and not k.endswith(":bad")):
        out.append("  %s: %d" % (key, sc.c[key]))
    out.append("detail: %s" % detail)
    print("\n".join(out[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
