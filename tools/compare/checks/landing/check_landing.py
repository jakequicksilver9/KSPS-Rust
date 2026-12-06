"""Check LANDING.md on the recordings: every recorded touchdown of an
airborne flip state, landing (clean) or crash, predicted from record N.

A touchdown is a pair N -> N+1 (consecutive, both live) with record N in
mode 6, state 0xb, 0xc, 0x59 or 1, airborne (0x454) set, and record N+1
either not airborne or crashed (state 0x54, mode 3). The model runs the arm
and the free flight with flip_model.step (FLIP.md), then the landing branch
with landing_model.landing (LANDING.md).

Inputs to the landing test, by source:
  record N        state (through the arm), flags 0x15d8, 0x45e, 0x45f, 0x460,
                  0x461, 0x462 (or the arm's 0x19c8 -> 0x462), 0x1924, stance
                  0x1dc, landing_ref_dir 0xdc8, A 0xe00, momentum (the arm
                  leaves it), board node2 rows and translation (the node is
                  mirrored after the test), body rows (turned by the arm's
                  steering, flip_model).
  step's inputs   h, stick_x, buttons (F = control 0xcf) from record N+1's header.
  shipped data    the beach's break flag (SYSTEM.ST2).
  record N+1      ORACLE-FED: the contact test (solved point 0xcfc), the zone
                  0xdb4 and surface point 0xdf4 of this frame's wave query, and
                  water_velocity.x 0xd54 (FUN_004b1520's drift term). Where the
                  arm's rows are not modelled (FUN_004d5bc0 or the spin
                  controller turn them, AIR.md), the heading 0x378 and row 1 at
                  the test are taken from record N+1 too (--rows says how
                  many); 0x378 is the board update's own copy of row 2, taken
                  before the test, so it is exact; row 1 of record N+1 is
                  after the grounded path's turn (an approximation; its margin
                  to 0.9063 is printed).

Scored against record N+1: outcome (clean / crash: state 0x54 mode 3),
grade 0xd9c, landing_ref_dir 0xdc8 (bit-equal), crash code 0xda0 on a
crash, 0x19d0..0x19ec zero when the test zeroes them, steer_mode 0xd14 = 8
and airborne still 1 on a crash with the launch (the early return at
0x4b2fb6).

Usage: python check_landing.py [files...] [--cache DIR] [--detail FILE] [--from-n] [--ablate G]...
       python check_landing.py --examples [--cache DIR]   (LANDING.md section 10)
       python check_landing.py --refs   (references to DAT_006ecfdc in the image)
--all adds every recording over 1 MB in the snap directory to the files.
--from-n takes the query outputs (zone, surface point, water velocity) from
record N and every row the model does not turn from record N: the landing
outcome as a prediction from record N alone (the contact test still decides
which pairs are touchdowns: the pairs are the recorded ones).
--ablate G drops one gate of FUN_004b19e0 (G = 0x59, 0x461, zone, tilt) or
inverts the tilt test (G = "tilt reversed"): the outcome count then shows
what the recordings say about that gate.
Default files: the recordings with flip states (check_flip.DEFAULT).
Prints at most 40 lines; per-touchdown detail to --detail (default
.superpowers/lane/landing_detail.txt).
"""
import collections
import glob
import os
import struct
import sys
import types

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, CHECKS)
sys.path.insert(0, os.path.join(CHECKS, "flip"))
import limits_model as lm  # noqa: E402
import flip_model as fm  # noqa: E402
import landing_model as ld  # noqa: E402
from check_flip import DEFAULT  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
BTN_F = 1


def bits(v):
    return tuple(int(x) for x in np.asarray(v, np.float64).astype(np.float32).view(np.int32))


def args(argv):
    cache = os.path.join(REPO, ".superpowers", "lane", "cache")
    detail = os.path.join(REPO, ".superpowers", "lane", "landing_detail.txt")
    names = []
    it = iter(argv)
    for a in it:
        if a == "--ablate":
            ld.ABLATE.add(next(it))
        elif a == "--all":
            names += sorted(os.path.splitext(os.path.basename(p))[0]
                            for p in glob.glob(os.path.join(lm.SNAPS, "*.snap"))
                            if os.path.getsize(p) > 1 << 20)
        elif a == "--from-n":
            global FROM_N
            FROM_N = True
        elif a == "--cache":
            cache = next(it)
        elif a == "--detail":
            detail = next(it)
        else:
            names.append(a)
    return names or DEFAULT, cache, detail


FROM_N = False   # --from-n: no record-N+1 value (zone, surface point, water, rows from record N)


def inputs(rec, k, s0, s, o, beach):
    """The namespace landing_model reads; also returns which rows were used.
    With FROM_N, the query outputs come from record N (the previous frame's
    query) and unmodelled rows are record N's: a prediction from record N."""
    runs_5bc0 = (not s0.b[0x45e]) or s.b[0x462]     # FLIP.md 3.3 step 8
    rows_model = s.state == 0x59 or not (runs_5bc0 or s.b[0x1878] or s0.b[0x1878])
    hd_rec = o.f(0x378, 3)
    q = s0 if FROM_N else o
    if rows_model:
        row1, heading = s.Rm[1], s.Rm[2]
    elif FROM_N:
        row1, heading = s.Rm[1], s.Rm[2]       # the arm's steering only (FUN_004d5bc0, spin not modelled)
    else:
        row1, heading = o.Rm[1], hd_rec                                   # ORACLE-FED
    t = types.SimpleNamespace(
        state=s.state, air=s0.air, vel_y=s.mom[1] / s.mass,
        b1828=1 if s.state == 1 else 0,              # only state 1 sets it in mode 6 (0x4d6647)
        b15d8=s.b[0x15d8], b45e=s.b[0x45e], b45f=s.b[0x45f], b460=s.b[0x460],
        b461=s.b[0x461], b462=s.b[0x462], ecfdc=0, player2=False,
        i1924=s0.i(0x1924), f_held=bool(int(rec.H[k + 1, 6]) & BTN_F),
        node_t=s0.node_t, node_rows=s0.node_rows,
        surface_point=q.f(0xdf4, 3),                                      # ORACLE-FED unless FROM_N
        zone=q.zone,                                                      # ORACLE-FED unless FROM_N
        water_x=q.f(0xd54),                                               # ORACLE-FED unless FROM_N
        row1=row1, heading=heading, ref=s0.f(0xdc8, 3), breaks=beach["breaks"],
        mom=s.mom.copy(), stance=s0.stance, A=s0.f(0xe00, 3))
    t.db420 = ld.db420(t)
    return t, rows_model, hd_rec


EXAMPLES = [("takeoff_sebastian_1", 7025), ("coverage_sebastian_2", None), ("coverage_trestles_1", None)]


def examples(cache):
    """--examples: LANDING.md section 8. None = the file's first touchdown."""
    f = lambda v: "(" + ", ".join("%.7g" % x for x in v) + ")"
    for name, k in EXAMPLES:
        (nm, rec), = lm.recordings([name, "--cache", cache])
        beach = lm.beach_constants(rec.beach)
        if k is None:
            k = next(j for j in range(len(rec.st) - 1) if rec.frame_ok(j) and rec.md[j] == 6
                     and rec.st[j] in ld.LAND_STATES and rec.P[j, 0x454] and not rec.P[j + 1, 0x454])
        s0 = fm.Flip(rec, k)
        s, o, info = fm.step(rec, k, beach)
        t, rows_model, hd = inputs(rec, k, s0, s, o, beach)
        r = ld.landing(t)
        tr = r["test"] or {}
        print("%s rec %d (frame %d): state %#x, h %.7g, stick_x %g, F %d; record N+1 %#x/%d" % (
            nm, k, int(rec.H[k, 0]), s0.state, rec.H[k + 1, 2], rec.H[k + 1, 4], t.f_held, o.state, o.mode))
        print("  N: 0x15d8 %d 0x45f %d 0x460 %d 0x461 %d 0x462 %d 0x1924 %d stance %d ref %s mom %s" % (
            t.b15d8, t.b45f, t.b460, t.b461, t.b462, t.i1924, t.stance, f(t.ref), f(t.mom)))
        print("  rows (%s): row1 %s heading %s; N+1 heading 0x378 %s" % (
            "model" if rows_model else "record N+1", f(t.row1), f(t.heading), f(hd)))
        print("  N+1 (oracle): zone %d surface %s water_x %.7g; db420 %d; |row1.y| %.7g" % (
            t.zone, f(t.surface_point), t.water_x, t.db420, abs(t.row1[1])))
        print("  test: branch %s, ret %d, grade %s, ref %s%s" % (
            tr.get("branch"), tr.get("ret", 0), tr.get("grade"), f(tr.get("ref", t.ref)),
            (", dot %.7g" % tr["dot"]) if "dot" in tr else ""))
        if tr.get("code") is not None:
            code, c, sg, fv, mv = ld.code_1520(t, detail=True)
            print("  FUN_004b1520: f %s m %s c %.7g s %.7g -> code %d" % (f(fv), f(mv), c, sg, code))
        print("  outcome %s; recorded: 0xd9c %d, ref %s, 0xda0 %d, steer_mode %d, airborne %d" % (
            r["outcome"], o.i(0xd9c), f(o.f(0xdc8, 3)), o.i(0xda0), o.i(0xd14), o.air))


def refs():
    """--refs: every occurrence of DAT_006ecfdc's address in kspsOLD.exe's
    file-backed sections, with the three bytes before it (the opcode)."""
    d = open(os.path.join(lm.GAME, "kspsOLD.exe"), "rb").read()
    pe = struct.unpack_from("<I", d, 0x3c)[0]
    nsec = struct.unpack_from("<H", d, pe + 6)[0]
    opt = struct.unpack_from("<H", d, pe + 20)[0]
    base = struct.unpack_from("<I", d, pe + 24 + 28)[0]
    off = pe + 24 + opt
    pat = struct.pack("<I", 0x6ecfdc)
    for _ in range(nsec):
        name = d[off:off + 8].rstrip(b"\0").decode()
        va0, rsz, raw = struct.unpack_from("<III", d, off + 12)
        sec = d[raw:raw + rsz]
        i = sec.find(pat)
        while i >= 0:
            print("%s %#x: %s" % (name, base + va0 + i, sec[max(0, i - 3):i + 4].hex()))
            i = sec.find(pat, i + 1)
        off += 40


def main(argv):
    if "--refs" in argv:
        return refs()
    names, cache, detail = args(argv)
    if "--examples" in names:
        return examples(cache)
    det, out = [], []
    C = collections.Counter()
    branches = collections.Counter()
    distinct = set()
    nfiles = 0
    for name, rec in lm.recordings(names + ["--cache", cache]):
        nfiles += 1
        beach = lm.beach_constants(rec.beach)
        st, md, P = rec.st, rec.md, rec.P
        fl = rec.H[:, 3].astype(int)
        for k in range(len(st) - 1):
            if not (md[k] == 6 and st[k] in ld.LAND_STATES and P[k, 0x454]):
                continue
            crashed = (st[k + 1], md[k + 1]) == (0x54, 3)
            if P[k + 1, 0x454] and not crashed:
                continue
            if not rec.frame_ok(k):
                if rec.H[k + 1, 0] - rec.H[k, 0] == 1:
                    o = fm.Flip(rec, k + 1)
                    C["flagged %d/%d" % (fl[k], fl[k + 1])] += 1
                    det.append("FLAGGED %s rec %d flags %d/%d: heading %s 0xd9c %d" % (
                        name, k, fl[k], fl[k + 1], np.round(o.f(0x378, 3), 4), o.i(0xd9c)))
                continue
            C["touchdowns"] += 1
            s0 = fm.Flip(rec, k)
            # the coverage windows repeat one seed: count distinct situations too
            distinct.add((name.replace("_lib", ""), int(st[k]), tuple(np.round(s0.mom, 2))))
            s, o, info = fm.step(rec, k, beach)
            t, rows_model, hd_rec = inputs(rec, k, s0, s, o, beach)
            r = ld.landing(t)
            C["rows model" if rows_model else "rows oracle"] += 1
            if rows_model and s.state != 0x59:
                e = float(np.max(np.abs(s.Rm[2] - hd_rec)))
                C["heading max err (model rows)"] = max(C["heading max err (model rows)"], e)
            pred_contact = bool(info.get("contact")) and r["outcome"] not in ("no landing",)
            C["contact predicted (oracle)"] += pred_contact
            tr = r["test"] or {}
            branches[(hex(s.state), r["outcome"], tr.get("branch", "-"))] += 1
            # scores
            pred_crash = r["outcome"] in ("crash", "assist crash")
            ok_out = pred_crash == crashed
            C["outcome ok"] += ok_out
            C["crash recorded"] += crashed
            C["crash predicted"] += pred_crash
            g_rec, g0 = o.i(0xd9c), s0.i(0xd9c)
            g_pred = tr.get("grade")
            g_exp = g0 if g_pred is None else g_pred
            C["grade ok"] += g_exp == g_rec
            C["grade written"] += g_pred is not None
            ref_ok = bits(tr.get("ref", s0.f(0xdc8, 3))) == bits(o.f(0xdc8, 3))
            C["ref bits ok"] += ref_ok
            C["ref rewritten"] += bits(tr.get("ref", s0.f(0xdc8, 3))) != bits(s0.f(0xdc8, 3))
            z1 = [o.i(0x19d0 + 4 * j) for j in range(8)]
            z0 = [s0.i(0x19d0 + 4 * j) for j in range(8)]
            if tr.get("zero19d0"):
                C["19d0 zeroed"] += 1
                C["19d0 zero ok"] += all(v == 0 for v in z1)
            C["19d0 nonzero at N"] += any(v != 0 for v in z0)
            if pred_crash:
                C["code ok"] += tr.get("code") == o.i(0xda0)
                C["launch return ok"] += (o.i(0xd14) == 8 and o.air == 1)
            tilt = abs(float(t.row1[1]))
            C["min |tilt - 0.9063|"] = min(C.get("min |tilt - 0.9063|", 9.0), abs(tilt - ld.LEVEL_COS))
            line = ("%s rec %d %#x->%#x/%d out pred %s rec %s | branch %s grade %s/%d ref %s code %s/%d | "
                    "zone %d 461 %d 460 %d 1924 %d F %d db420 %d tilt %.4f rows %s%s" % (
                        name, k, st[k], o.state, o.mode, r["outcome"], "crash" if crashed else "clean",
                        tr.get("branch", "-"), g_pred, g_rec, "ok" if ref_ok else "MISS",
                        tr.get("code"), o.i(0xda0), t.zone, t.b461, t.b460, t.i1924, t.f_held, t.db420,
                        tilt, "model" if rows_model else "N+1",
                        (" dot %.5f" % tr["dot"]) if "dot" in tr else ""))
            if not (ok_out and g_exp == g_rec and ref_ok):
                line = "MISS " + line
            det.append(line)
    n = C["touchdowns"]
    out.append("check_landing: %d files, %d touchdowns (%d distinct, %d crash recorded); detail %s%s" % (
        nfiles, n, len(distinct), C["crash recorded"], detail, ((" ABLATE " + ",".join(sorted(ld.ABLATE))) if ld.ABLATE else "")
        + (" FROM-N (no record N+1 value)" if FROM_N else "")))
    out.append("outcome (clean/crash) agrees: %d of %d; crashes predicted %d" % (
        C["outcome ok"], n, C["crash predicted"]))
    out.append("grade 0xd9c equal: %d of %d (written by the test on %d)" % (C["grade ok"], n, C["grade written"]))
    out.append("landing_ref_dir 0xdc8 bit-equal: %d of %d (rewritten on %d)" % (C["ref bits ok"], n, C["ref rewritten"]))
    out.append("crash code 0xda0 equal: %d of %d; steer_mode 8 + airborne kept: %d of %d" % (
        C["code ok"], C["crash predicted"], C["launch return ok"], C["crash predicted"]))
    out.append("0x19d0..0x19ec zero after a zeroing test: %d of %d (nonzero at N on %d touchdowns)" % (
        C["19d0 zero ok"], C["19d0 zeroed"], C["19d0 nonzero at N"]))
    out.append("rows at the test: modelled %d, not modelled %d (%s); modelled row2 vs recorded heading "
               "0x378 max %.1e; closest |row1.y| to 0.9063: %.4f" % (
                   C["rows model"], C["rows oracle"], "record N's after the arm" if FROM_N else "record N+1's",
                                                  C["heading max err (model rows)"], C["min |tilt - 0.9063|"]))
    out.append("contact (oracle-fed) on %d of %d; touchdown-shaped pairs not scored (flags N/N+1): %s" % (
        C["contact predicted (oracle)"], n,
        ", ".join("%s %d" % (key[8:], v) for key, v in sorted(C.items()) if key.startswith("flagged")) or "none"))
    out.append("branch counts (state, outcome, test branch):")
    for key, v in sorted(branches.items()):
        out.append("  %-6s %-12s %-14s %d" % (key[0], key[1], key[2], v))
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as f:
        f.write("\n".join(det) + "\n")
    print("\n".join(out[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
