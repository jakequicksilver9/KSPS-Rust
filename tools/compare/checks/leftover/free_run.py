"""Free-run the over-the-back launches (0x57 -> 0x12) from their starts,
recorded inputs only (LEFTOVER.md 5).

Each 0x57 run on the recordings is run by leftover_model.step from one
seed record, carrying the model's own state from frame to frame; nothing
the model computes is taken from the recording again. The seed is the
run's first record, or, for a run entered by the prologue gate from a
mode-2 state, the record before it (the entry frame, first pass included).
Per frame from the recording: the step's own inputs (stick, buttons, h),
the static markers and grid box, and, inside the general board update, the
wave query's outputs (ORACLE-FED: solved point, normal, water velocity,
zone, surface point, s2, tube_refused, break flags). The exit test reads
the normal and zone the previous frame's board update stored, so in this
run they are the recording's query outputs at the model's frame, not a
query at the model's own position: the exit frame is ORACLE-FED through
them. The frame after the exit runs air_model's 0x12 first pass on the
carried state (its clip length is not needed on that frame: the clip set
there is still blending).

Scores: exit frame (model vs record), state/mode at the record's exit
record and one frame later, position / speed / rows error over the run, at
the exit record and after the 0x12 first pass.

Usage: python free_run.py [files...] [--cache DIR]
Prints at most 40 lines; detail to .superpowers/lane/free_run.txt.
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import leftover_model as lo  # noqa: E402
import check_leftover as cl  # noqa: E402
import census_leftover as cen  # noqa: E402

lm, am, sm = lo.lm, lo.am, lo.sm


def err(s, o):
    vr = np.linalg.norm(o.mom / o.mass)
    return (float(np.linalg.norm(s.pos - o.pos)),
            abs(np.linalg.norm(s.mom / s.mass) - vr) / max(vr, 1e-6),
            float(np.abs(s.Rm - o.Rm).max()))


def main():
    files, cache = cen.args(sys.argv[1:])
    if not sys.argv[1:] or all(a.startswith("--") for a in sys.argv[1:]):
        files = cl.DEFAULT
    det = open(os.path.join(cl.LANE, "free_run.txt"), "w")
    C = collections.Counter()
    E = collections.defaultdict(list)
    for name in files:
        path = cen.snap_path(name)
        if not os.path.exists(path):
            continue
        rec = lm.load(path, cache)
        if rec.H.ndim < 2 or len(rec.H) < 2:
            continue
        sm.borrow_wave(rec, cache)
        beach = lm.beach_constants(rec.beach)
        for a, b in cen.runs(rec, (0x57,)):
            # The record after the run must exist; a run to 0x12 also needs
            # the one after that (the 0x12 first pass is scored on it).
            if b + 1 >= len(rec.st) or not rec.frame_ok(b):
                C["run cut at its end (not run)"] += 1
                continue
            last = b + 2 if int(rec.st[b + 1]) == 0x12 else b + 1
            if last >= len(rec.st) or not rec.frame_ok(last - 1):
                C["run cut at its end (not run)"] += 1
                continue
            nxt = int(rec.st[b + 1])
            seed = a
            if a > 0 and rec.frame_ok(a - 1) and int(rec.md[a - 1]) == 2 and int(rec.st[a - 1]) != 0x57:
                seed = a - 1
            kind = "entry %#x" % rec.st[seed] if seed < a else "mid-run seed"
            s = lo.Lo(rec, seed)
            k = seed
            ex = None
            run_err = []
            status = None
            while True:
                s, o, p, status = lo.step(rec, k, beach, s=s)
                if status in ("unmodelled", "chain", "no-clip"):
                    break
                run_err.append(err(s, o))
                if s.state != 0x57:
                    ex = k + 1
                    break
                k += 1
                if k > b + 3 or not rec.frame_ok(k):
                    break
            key = "-> %#x" % nxt
            C["runs " + key] += 1
            if status in ("unmodelled", "chain", "no-clip"):
                C["stopped: %s" % status] += 1
                print("%s %d..%d %s stopped %s at %d %s" % (name, a, b, kind, status, k, p), file=det)
                continue
            same = ex == b + 1 and (int(s.state), int(s.mode)) == (nxt, int(rec.md[b + 1]))
            C["exit frame and state as recorded (%s)" % key] += same
            e_exit = run_err[-1] if run_err else (np.nan,) * 3
            E[key + " run"].extend(run_err)
            E[key + " exit"].append(e_exit)
            line = "%s %d..%d %s: model exit %s %#x/%d, record exit %d %#x/%d, exit err pos %.2g speed %.2g rows %.2g" % (
                name, a, b, kind, ex, s.state, s.mode, b + 1, nxt, rec.md[b + 1], *e_exit)
            if same and s.state == 0x12:
                # one more frame: air_model's 0x12 first pass on the carried state
                s2 = am.Air.__new__(am.Air)
                s2.__dict__.update(s.__dict__)
                s2, o2, p2, st2 = am.step(rec, b + 1, {0x10e: 1.0}, beach, s=s2)
                o2.f1848 = s2.f1848 = 0.0
                ok2 = (int(s2.state), int(s2.mode)) == (int(o2.state), int(o2.mode))
                C["0x12 first pass next state as recorded"] += ok2
                C["0x12 first pass scored"] += 1
                E["0x12 first pass"].append(err(s2, o2))
                line += "; 0x12 first pass %s %s err %.2g/%.2g/%.2g" % (st2, "ok" if ok2 else "STATE",
                                                                         *err(s2, o2))
                for lab, attr, ty in cl.F:
                    if lab in ("0x1848", "clip 0x210") or (isinstance(attr, str) and not hasattr(o2, attr)):
                        continue
                    if not cl.same(cl.get(s2, attr), cl.get(o2, attr), ty):
                        C["0x12 first pass field off: " + lab] += 1
            print(line, file=det)
    for k_, v in sorted(C.items()):
        print("  %s: %d" % (k_, v))
    for k_, v in sorted(E.items()):
        a = np.array(v)
        if len(a):
            print("  %-22s n %5d  pos p95/max %.2g/%.2g  speed %.2g/%.2g  rows %.2g/%.2g" % (
                k_, len(a), np.nanpercentile(a[:, 0], 95), np.nanmax(a[:, 0]), np.nanpercentile(a[:, 1], 95),
                np.nanmax(a[:, 1]), np.nanpercentile(a[:, 2], 95), np.nanmax(a[:, 2])))
    print("detail: .superpowers/lane/free_run.txt")


if __name__ == "__main__":
    main()
