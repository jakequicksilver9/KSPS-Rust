"""Check SETTLE.md on the recordings: one frame N -> N+1 from a record in
the settle state 0x23 (mode 5), plus the entries into it.

Groups (pairs N -> N+1, consecutive and live, inputs recorded):
  0x23    record N in 0x23, mode 5: the account's arm and its chains.
  0x2f    record N in 0x2f, mode 5: the re-pick (stick released -> 0x23).
  entry   record N in 0x4a (mode 2), J held in N+1, stick_y <= 0.85 (the
          0x4a arm's 0x47 test cannot fire): the 0x4a arm's J test and the
          mode-5 chain in the same frame.

Prediction inputs. From record N: the state, mode, mode_copy, steer_mode,
zone, node2 rows (the board node), the jump axis 0xe0c, timers 0x1930 and
0x1950, the class words 0x15b8..0x15d4, break_active/break_mode, body
position, momentum, orientation, lean, the turn's words, markers 0xd/0xe.
The step's own inputs, recorded in N+1's header: J, stick_x, stick_y, h,
buttons (and N's buttons, the previous poll, for classify's edges).
ORACLE-FED, only inside the board update (limits_model.board_general,
RIDER_STEP.md section 3): record N+1's query outputs (solved point,
normal, water velocity, zone, surface point, s2, break flags).
The next state, the mode and the handler fields use no record-N+1 value
other than the step's inputs: they are predictions.

Scores per group: next state (state and mode) agreement; handler fields
exact (base 0x30, maneuver 0xdd4, lean_max 0x448, turn_scale 0x44c, push
M+0x18 = 0x384, steer_mode 0xd14, turn_rate 0xdd8, 0x15b0, 0x1950); and,
where the board update takes the general path, position |dp| and speed
|d|v|| / |v| (p50, p95, max).

Usage: python check_settle.py [files...] [--cache DIR] [--detail FILE] [--ablate NAME]
       python check_settle.py --census [--cache DIR]
--census: every recording in the snap directory: 0x23 records, run lengths,
the state before a run and after it (all records, inputs or not).
--ablate replaces one piece of the account with a wrong alternative, to show
the recordings can tell them apart (SETTLE.md section 7): push0 (0x23 stays
with M+0x18 = 0), push_const (0x23 stays with 0.55 M+4, no row2.z term),
no_up (no stick_y <= -0.95 test), no_nose (no nose-up 0x12 test), sym1d
(0x1d's class change -> 0x32 mode 2 like 0x3e's, instead of 0x2f).
Default files: coverage_sebastian_1, coverage_trestles_1,
coverage_wavehouse_1 (the only recordings with 0x23 and recorded inputs).
Prints at most 40 lines; per-pair detail goes to --detail (default
.superpowers/lane/settle_detail.txt).
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import limits_model as lm  # noqa: E402
import settle_model as sm  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
DEFAULT = ["coverage_sebastian_1", "coverage_trestles_1", "coverage_wavehouse_1"]
FIELDS = [("base 0x30", "base", 0x30, "i"), ("man 0xdd4", "man", 0xdd4, "i"),
          ("lean_max 0x448", "lmax", 0x448, "f"), ("turn_scale 0x44c", "e0", 0x44c, "f"),
          ("push 0x384", "push", 0x384, "f"), ("steer_mode 0xd14", "sm", 0xd14, "i"),
          ("turn_rate 0xdd8", "rate", 0xdd8, "f"), ("0x15b0", "b15b0", 0x15b0, "b"),
          ("0x1950", "f1950", 0x1950, "f"), ("mode_copy 0x38", "mode_copy", 0x38, "i"),
          ("amount 0xd18", "amount", 0xd18, "f"), ("0xd1c", "lrate", 0xd1c, "f"),
          ("turned 0xdc4", "turned", 0xdc4, "f"), ("0xdc0", "turned_abs", 0xdc0, "f"),
          ("lean 0xd20", "lean", 0xd20, "f"), ("0x15c8", "sc", 0x15c8, "f"),
          ("0x15cc", "sa", 0x15cc, "f"), ("0x15c4", "lstep", 0x15c4, "i"),
          ("class 0x15b8", "cls", 0x15b8, "i"), ("0x15bc", "cls_prev", 0x15bc, "i"),
          ("0x15c0", "chg", 0x15c0, "i"), ("0x15d0", "z15d0", 0x15d0, "i"),
          ("0x15d4", "z15d4", 0x15d4, "i"), ("0x1924", "i1924", 0x1924, "i"),
          ("0x1920", "i1920", 0x1920, "i"), ("0x1930", "f1930", 0x1930, "f"),
          ("0x1960", "i1960", 0x1960, "i"), ("0x1964", "f1964", 0x1964, "f")]

# Written by the board update: compared only where it takes the general path.
BOARD = ("lean",)


def ablate(name):
    """Patch settle_model for --ablate (see the module doc)."""
    if name in ("push0", "push_const"):
        orig = sm.arm23

        def arm(s, inp, h, beach, mk, path):
            orig(s, inp, h, beach, mk, path)
            if s.state == 0x23 and s.done:
                s.push = 0.0 if name == "push0" else 0.55 * s.M[4]
        sm.arm23 = arm
    elif name == "no_up":
        sm.UP_HELD = -2.0
    elif name == "no_nose":
        sm.NOSE_UP = 2.0
    elif name == "sym1d":
        orig1 = sm.arm1d3e_j

        def arm1(s, inp, h, beach, path):
            st = s.state
            r = orig1(s, inp, h, beach, path)
            if st == 0x1d and s.state == 0x2f and s.chg:
                s.state = 0x32; s.mode = 2
            return r
        sm.arm1d3e_j = arm1
    else:
        raise SystemExit("unknown --ablate %s" % name)


def pct(a, q):
    return float(np.percentile(a, q)) if len(a) else float("nan")


def census(cache):
    """Run lengths of 0x23 and the states around the runs, every recording."""
    import glob
    per = []; from_e = []; runs = collections.Counter(); before = collections.Counter(); after = collections.Counter()
    for p in sorted(glob.glob(os.path.join(lm.SNAPS, "*.snap"))):
        try:
            rec = lm.load(p, cache)
        except Exception as e:  # noqa: BLE001 (a malformed or foreign file)
            print("skip %s: %s" % (os.path.basename(p), e)); continue
        st = rec.st; c = int((st == 0x23).sum())
        if not c:
            continue
        per.append("%s %d" % (os.path.splitext(os.path.basename(p))[0], c))
        k = 0
        while k < len(st):
            if st[k] != 0x23:
                k += 1; continue
            j = k
            while j + 1 < len(st) and st[j + 1] == 0x23 and rec.H[j + 1, 0] == rec.H[j, 0] + 1:
                j += 1
            runs[j - k + 1] += 1
            if k > 0:
                before["%#x" % st[k - 1]] += 1
                if st[k - 1] == 0xe:
                    from_e.append("%s frame %d steer_mode %d (0xe record %d), 0x1930 %s -> %s" % (
                        os.path.splitext(os.path.basename(p))[0], rec.H[k, 0], rec.i(0xd14)[k],
                        rec.i(0xd14)[k - 1], rec.f(0x1930)[k - 1], rec.f(0x1930)[k]))
            if j + 1 < len(st):
                after["%#x" % st[j + 1]] += 1
            k = j + 1
    print("0x23 records: " + ", ".join(per))
    print("run lengths (frames: runs): " + ", ".join("%d: %d" % kv for kv in sorted(runs.items())))
    print("state before a run: " + ", ".join("%s %d" % kv for kv in before.most_common()))
    print("state after a run: " + ", ".join("%s %d" % kv for kv in after.most_common()))
    print("runs entered from 0xe: " + "; ".join(from_e))


def main(argv):
    if "--census" in argv:
        it = iter(argv); cache = None
        for a in it:
            if a == "--cache":
                cache = next(it)
        return census(cache)
    detail = os.path.join(REPO, ".superpowers", "lane", "settle_detail.txt")
    cache = None; names = []
    it = iter(argv)
    for a in it:
        if a == "--detail":
            detail = next(it)
        elif a == "--cache":
            cache = next(it)
        elif a == "--ablate":
            ablate(next(it))
        else:
            names.append(a)
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    recs = lm.recordings((names or DEFAULT) + (["--cache", cache] if cache else []))
    n = collections.Counter(); agree = collections.Counter(); fld = collections.Counter()
    trans = collections.Counter(); miss = collections.Counter(); unm = collections.Counter()
    moved = collections.Counter()   # (group, field): agreeing pairs where N+1 differs from N
    dp = collections.defaultdict(list); dv = collections.defaultdict(list)
    dr = collections.defaultdict(list); branches = collections.Counter()
    out = open(detail, "w")
    borrowed = []
    for name, rec in recs:
        beach = lm.beach_constants(rec.beach)
        b = sm.borrow_wave(rec, cache)
        if b:
            borrowed.append("%s<-%s" % (name, b))
        for k in range(len(rec.st) - 1):
            if not rec.frame_ok(k):
                continue
            st, md = int(rec.st[k]), int(rec.md[k])
            if st == 0x23 and md == 5:
                g = "0x23"
            elif st == 0x2f and md == 5:
                g = "0x2f"
            elif st == 0x4a and md == 2 and int(rec.H[k + 1, 6]) & sm.BTN_J and rec.H[k + 1, 5] <= 0.85:
                g = "entry"
            else:
                continue
            s, o, path, ok = sm.step(rec, k, beach)
            n[g] += 1
            for t in path:
                if t.startswith("br:"):
                    bk = "%s: %s" % (g, t[3:])
                    branches[bk] += 1
                    if branches[bk] == 1:
                        r2 = rec.N2[k].copy().view(np.float32).reshape(4, 4)[2, :3]
                        out.write("example [%s] %s k=%d frame %d zone %d steer_mode %d node row2 %s "
                                  "buttons %d stick (%.3f, %.3f) h %.5f push pred %.7f rec %.7f "
                                  "-> pred %#x/%d rec %#x/%d\n"
                                  % (bk, name, k, rec.H[k, 0], rec.i(0xdb4)[k], rec.i(0xd14)[k],
                                     ["%.7f" % x for x in r2], rec.H[k + 1, 6], rec.H[k + 1, 4],
                                     rec.H[k + 1, 5], rec.H[k + 1, 2], s.push, o.f(0x384), s.state,
                                     s.mode, o.state, o.mode))
            if ok is False:
                n[(g, "unmodelled")] += 1
                unm[(g, "%#x" % o.state)] += 1
                out.write("%s k=%d %s UNMODELLED %s rec->%#x\n" % (name, k, g, path, o.state))
                continue
            good = (s.state, s.mode) == (o.state, o.mode)
            agree[g] += good
            trans[(g, "%#x->%#x" % (st, o.state), "ok" if good else "pred %#x/%d" % (s.state, s.mode))] += 1
            if not good:
                out.write("%s k=%d frame %d %s pred %#x/%d rec %#x/%d path %s\n"
                          % (name, k, rec.H[k, 0], g, s.state, s.mode, o.state, o.mode, path))
                continue
            for label, attr, off, ty in FIELDS:
                if attr in BOARD and ok is not True:
                    fld[(g, label)] += 1          # written by a board path not modelled here
                    continue
                r = {"i": o.i, "f": o.f}[ty](off) if ty != "b" else int(rec.P[k + 1][off])
                r0 = {"i": rec.i, "f": rec.f}[ty](off)[k] if ty != "b" else int(rec.P[k][off])
                moved[(g, label)] += bool(r0 != r)
                p = getattr(s, attr)
                same = abs(p - r) <= 1e-5 * max(1.0, abs(r)) if ty == "f" else p == r
                fld[(g, label)] += same
                if not same:
                    miss[(g, label)] += 1
                    if miss[(g, label)] <= 5:
                        out.write("%s k=%d %s field %s pred %r rec %r\n" % (name, k, g, label, p, r))
            if ok is True:
                e = float(np.linalg.norm(s.pos - o.pos))
                vp = np.linalg.norm(s.mom / s.mass); vr = np.linalg.norm(o.mom / o.mass)
                ev = abs(vp - vr) / max(vr, 1e-6)
                er = lm.vmax(s.Rm, o.Rm)
                key = (g, "%#x" % o.state)
                for kk in (key, (g, "all")):
                    dp[kk].append(e); dv[kk].append(ev); dr[kk].append(er)
                if e > 0.02 or ev > 0.02 or er > 1e-3:
                    out.write("%s k=%d frame %d %s->%#x |dp| %.4f dv %.4f zone %d path %s\n"
                              % (name, k, rec.H[k, 0], g, o.state, e, ev, o.zone, path))
            else:
                n[(g, "state-only")] += 1
    out.close()
    lines = []; per_target = []
    for g in ("0x23", "0x2f", "entry"):
        if not n[g]:
            continue
        sc = n[g] - n[(g, "unmodelled")]
        lines.append("%-5s pairs %d modelled %d next state+mode %d/%d (%.2f%%)"
                     % (g, n[g], sc, agree[g], sc, 100.0 * agree[g] / max(sc, 1)))
        for key in sorted(k for k in trans if k[0] == g):
            lines.append("   %s %s: %d" % (key[1], key[2], trans[key]))
        if any(k[0] == g for k in unm):
            lines.append("   not modelled, by recorded N+1 state: " + ", ".join(
                "%s %d" % (k[1], v) for k, v in sorted(unm.items()) if k[0] == g))
        lines.append("   M+0x18 (0x384) exact: %d/%d agreeing pairs (the push; position and speed "
                     "cannot catch it, SETTLE.md 8)" % (fld[(g, "push 0x384")], agree[g]))
        lines.append("   change N->N+1 here: " + ", ".join(
            lab.split()[-1] for lab, _, _, _ in FIELDS if moved[(g, lab)]))
        lines.append("   pass-through here (N+1 == N on every pair): " + ", ".join(
            lab.split()[-1] for lab, _, _, _ in FIELDS if not moved[(g, lab)]))
        bad = [lab for lab, _, _, _ in FIELDS if fld[(g, lab)] != agree[g]]
        lines.append("   fields exact on all %d agreeing pairs: %s" % (
            agree[g], "yes" if not bad else "no: " + ", ".join(
                "%s %d" % (b, agree[g] - fld[(g, b)]) for b in bad)))
        for key in sorted(k for k in dp if k[0] == g):
            a, b, c = np.array(dp[key]), np.array(dv[key]), np.array(dr[key])
            row = ("   ->%-4s n %4d |dp| p95 %.1e max %.1e  dv p95 %.1e max %.1e  R max %.1e"
                   % (key[1], len(a), pct(a, 95), a.max(), pct(b, 95), b.max(), c.max()))
            if key[1] == "all":
                lines.append(row)
            else:
                per_target.append("%-5s%s" % (g, row))
        if n[(g, "state-only")]:
            lines.append("   state-only (board path not general: 0x12/0x25 or steer_mode 2/6/8): %d"
                         % n[(g, "state-only")])
    lines.append("0x23 arm branches taken, by group: " + "; ".join("%s %d" % kv for kv in sorted(branches.items())))
    if borrowed:
        lines.append("markers/grid box borrowed (no wave2): " + ", ".join(borrowed))
    with open(detail, "a") as out:
        out.write("position/speed/orientation by recorded N+1 state:\n" + "\n".join(per_target) + "\n")
    lines.append("detail (also the per-target position lines): %s" % detail)
    print("\n".join(lines[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
