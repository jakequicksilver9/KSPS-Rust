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
                  mirrored after the test), body rows, turned as the frame
                  turns them before the board update (rows_at_test): the
                  arm's steering (flip_model; the state-1 arm's here),
                  FUN_004d5bc0 where the arm calls it, and the rotation
                  driver FUN_004c7e90 (auto-yaw type 4, spins 0..3).
  step's inputs   h, stick_x, buttons (F = control 0xcf; Spin Left/Right =
                  bits 0x10/0x20, the rotation driver's button clock) from
                  record N+1's header.
  shipped data    the beach's break flag (SYSTEM.ST2).
  record N+1      ORACLE-FED: the contact test (solved point 0xcfc), the zone
                  0xdb4 and surface point 0xdf4 of this frame's wave query, and
                  water_velocity.x 0xd54 (FUN_004b1520's drift term), and the
                  heading 0x378 (the board update's own copy of row 2, taken
                  before the test: exact). Row 1 is always the model's: record
                  N+1's row 1 is after the grounded path has levelled the
                  board, so it cannot stand for the tilt at the test.

Scored against record N+1: outcome (clean / crash: state 0x54 mode 3),
grade 0xd9c, landing_ref_dir 0xdc8 (bit-equal), crash code 0xda0 on a
crash, 0x19d0..0x19ec zero when the test zeroes them, steer_mode 0xd14 = 8
on a crash, with airborne still 1 after a FUN_004b19e0 crash (the early
return at 0x4b2fb6) and 0 after a FUN_004b11f0 crash (no early return).

Usage: python check_landing.py [files...] [--cache DIR] [--detail FILE] [--from-n] [--ablate G]...
       python check_landing.py --examples [--cache DIR]   (LANDING.md section 10)
       python check_landing.py --refs   (references to DAT_006ecfdc in the image)
--all adds every recording over 1 MB in the snap directory to the files;
--land adds lane L2's landing recordings (plan6_land_seb_*, beside it).
--from-n takes the query outputs (zone, surface point, water velocity) from
record N and the heading from the model's row 2: the landing outcome as a
prediction from record N alone (the contact test still decides
which pairs are touchdowns: the pairs are the recorded ones).
--ablate G drops one gate of FUN_004b19e0 (G = 0x59, 0x461, zone, tilt) or
inverts the tilt test (G = "tilt reversed"): the outcome count then shows
what the recordings say about that gate.
Default files: the recordings with flip states (check_flip.DEFAULT).
Prints at most 40 lines; per-touchdown detail to --detail (default
.superpowers/lane/landing_detail.txt).
"""
import collections
import copy
import math
import glob
import os
import struct
import sys
import types

import numpy as np

f32 = np.float32

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, CHECKS)
sys.path.insert(0, os.path.join(CHECKS, "flip"))
import limits_model as lm  # noqa: E402
import flip_model as fm  # noqa: E402
sys.path.insert(0, os.path.join(CHECKS, "air"))
import air_model as am  # noqa: E402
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
        elif a == "--land":
            names += LAND()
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


def LAND():
    """--land: lane L2's landing recordings (captures/compare/plan6_land_seb_*.snap,
    land.py), which sit beside the snap directory, not in it."""
    return sorted(glob.glob(os.path.join(os.path.dirname(lm.SNAPS), "plan6_land_seb_*.snap")))


FROM_N = False   # --from-n: no record-N+1 value (zone, surface point, water, rows from record N)


BTN_SPIN = 0x30   # Spin Left / Right: controls 0x10/0x11 = actions 0xbc/0xbf (LIVE_NOTES, bits 0x10/0x20)


def rotation_driver(a, h, btn):
    """FUN_004c7e90(P+0x184c, h) as air_model.autorot_step, with the button
    clock fed: actions 0xbc/0xbf are the recorded bits 0x10/0x20 (AIR.md
    6.2 takes them 0; with them 0 a type 0..3 spin held past 0.2 s ends
    here, while the game goes on turning: coverage_wavehouse_1)."""
    if not a.bytes_[0x1878]:
        return None
    down = bool(btn & BTN_SPIN)
    typ = a.rtype
    h_ = h

    def off():
        a.bytes_[0x1878] = 0; a.rc = 0
    if typ < 4 and not down and 0.2 < a.r2:
        off(); return "rotation %d ended (released)" % typ
    if down:
        a.r2 = float(f32(f32(h) + f32(a.r2)))
    else:
        a.r2 = 0.0
    dur = a.rtab[typ] if 0 <= typ <= 5 else 0.0
    rate = a.rrate
    if typ < 4:
        st = am.stat(a, 2)
        if st > 0.0:
            dur = float(f32(dur / st)); rate = float(f32(st * rate))
    if dur < a.rt:
        c = a.rc - 1; a.rc = c
        if c == 0:
            if typ > 3 or not down:
                off(); return "rotation %d ended" % typ
            a.rc = 1
        elif typ > 3:
            off(); return "rotation %d ended" % typ
        a.rt = 0.0
    v = float(f32(f32(h) + f32(a.rt))); a.rt = v
    if dur < v and typ < 4 and a.rc > 1:
        h_ = float(f32(dur - f32(v - h)))
    deg = float(f32(f32(rate) * f32(a.rsign) * f32(h_)))
    if typ < 5:
        am.spin_add(a, float(f32(f32(math.pi) * f32(1 / 180.0) * f32(deg))))
    if not a.wiped:
        am.turn_rows(a, (0.0, 1.0, 0.0), float(f32(f32(math.pi) * f32(1 / 180.0) * f32(deg))))
    return "rotation %d %.3f deg" % (typ, deg)


def rows_at_test(rec, k, s0, s, yaw=True):
    """The body rows the landing test reads, from record N: the arm's rows
    (flip_model: 0x59's slerp, 0xb/0xc's air steering), then what runs
    between the arm and the board update (AIR.md, FLIP.md 3.3):
      - FUN_004d6380 step 8 (0x4d660e): when 0x45e is clear or 0x462 is
        set, FUN_004d5bc0(0x462, h, [0x669f48] = 1), the flight
        orientation, body rows only (air_model.settle);
      - the rotation driver FUN_004c7e90 on P+0x184c (frame order
        0x4cc4e3..0x4cc50b), when 0x1878 is still set after the arm: the
        type-4 auto-yaw or a type 0..3 spin, about world up
        (rotation_driver).
    The yaw keeps row 1's y (the tilt gate's input) and turns row 2 (the
    heading the ref branch mirrors). Returns (rows, notes)."""
    h = float(rec.H[k + 1, 2]); btn = int(rec.H[k + 1, 6])
    notes = []
    if s.state == 1 and s0.state == 1 and s0.air:   # s.air: already cleared by the contact
        # FUN_004d6620 (FLIP.md 3.4), which flip_model leaves out: the trick
        # goes on (step 5), the air steering FUN_004cdb30 when 0x1878 is
        # clear, then step 6's FUN_004d5bc0 (below). The clip and trick
        # bookkeeping do not touch the rows.
        s = copy.deepcopy(s)
        if s.b[0x19c8]:
            s.f1960 = 0.0; s.b[0x462] = 1
        if not s.b[0x1878]:
            fm.steer(s, float(rec.H[k + 1, 4]), h, lm.beach_constants(rec.beach))
            notes.append("steer")
    a = am.Air(rec, k)
    a.Rm = np.array(s.Rm, np.float64)
    a.f1960, a.f1964 = s.f1960, s.f1964
    a.bytes_[0x1878] = s.b[0x1878]
    a.rc = s.i184c
    if s.state in (0xb, 0xc, 1) and ((not s0.b[0x45e]) or s.b[0x462]):
        am.settle(a, bool(s.b[0x462]), h)
        notes.append("5bc0(%d)" % s.b[0x462])
    n = rotation_driver(a, h, btn) if yaw else None
    if n:
        notes.append(n)
    return a.Rm, notes


def inputs(rec, k, s0, s, o, beach):
    """The namespace landing_model reads; also returns the rows' source.
    Rows: the model's (rows_at_test) for row 1 in both modes; the heading
    is record N+1's 0x378 (the board update's copy of row 2 before the
    test, ORACLE-FED, exact) by default, the model's row 2 with FROM_N.
    With FROM_N the query outputs come from record N too (the previous
    frame's query): a prediction from record N."""
    R, notes = rows_at_test(rec, k, s0, s)
    hd_rec = o.f(0x378, 3)
    q = s0 if FROM_N else o
    row1 = R[1]
    heading = R[2] if FROM_N else hd_rec                                  # ORACLE-FED unless FROM_N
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
    return t, (R, notes), hd_rec


EXAMPLES = [("takeoff_sebastian_1", 7025), ("coverage_sebastian_2", None), ("coverage_trestles_1", None),
            ("plan6_land_seb_spin12", 87), ("plan6_land_seb_jumps12", 83)]


def examples(cache):
    """--examples: LANDING.md section 8. None = the file's first touchdown."""
    f = lambda v: "(" + ", ".join("%.7g" % x for x in v) + ")"
    for name, k in EXAMPLES:
        if name.startswith("plan6_land"):
            name = os.path.join(os.path.dirname(lm.SNAPS), name + ".snap")
        (nm, rec), = lm.recordings([name, "--cache", cache])
        beach = lm.beach_constants(rec.beach)
        if k is None:
            k = next(j for j in range(len(rec.st) - 1) if rec.frame_ok(j) and rec.md[j] == 6
                     and rec.st[j] in ld.LAND_STATES and rec.P[j, 0x454] and not rec.P[j + 1, 0x454])
        s0 = fm.Flip(rec, k)
        s, o, info = fm.step(rec, k, beach)
        t, (R, notes), hd = inputs(rec, k, s0, s, o, beach)
        r = ld.landing(t)
        tr = r["test"] or {}
        print("%s rec %d (frame %d): state %#x, h %.7g, stick_x %g, F %d; record N+1 %#x/%d" % (
            nm, k, int(rec.H[k, 0]), s0.state, rec.H[k + 1, 2], rec.H[k + 1, 4], t.f_held, o.state, o.mode))
        print("  N: 0x15d8 %d 0x45f %d 0x460 %d 0x461 %d 0x462 %d 0x1924 %d stance %d ref %s mom %s" % (
            t.b15d8, t.b45f, t.b460, t.b461, t.b462, t.i1924, t.stance, f(t.ref), f(t.mom)))
        print("  rows (arm%s): row1 %s heading %s; model row2 %s; N+1 heading 0x378 %s" % (
            "".join(" + " + x for x in notes), f(t.row1), f(t.heading), f(R[2]), f(hd)))
        print("  N+1 (oracle): zone %d surface %s water_x %.7g; db420 %d; |row1.y| %.7g" % (
            t.zone, f(t.surface_point), t.water_x, t.db420, abs(t.row1[1])))
        print("  test: branch %s, ret %d, grade %s, ref %s%s" % (
            tr.get("branch"), tr.get("ret", 0), tr.get("grade"), f(tr.get("ref", t.ref)),
            (", dot %.7g" % tr["dot"]) if "dot" in tr else ""))
        if notes and notes[-1].startswith("rotation") and "dot" in tr:
            R0, _ = rows_at_test(rec, k, s0, s, yaw=False)
            t0 = types.SimpleNamespace(**vars(t)); t0.heading = R0[2]; t0.row1 = R0[1]
            print("  without this frame's rotation-driver step: heading %s, dot %.7g, grade %s" % (
                f(R0[2]), ld.test_19e0(t0)["dot"], ld.test_19e0(t0)["grade"]))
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
            t, (R, notes), hd_rec = inputs(rec, k, s0, s, o, beach)
            r = ld.landing(t)
            for nt in notes:
                C["turn " + (" ".join(nt.split()[:2]) if nt.startswith("rotation") else nt)] += 1
            e = float(np.max(np.abs(R[2] - hd_rec)))
            C["heading max err"] = max(C["heading max err"], e)
            C["heading bit-equal"] += bits(R[2]) == bits(hd_rec)
            pred_contact = bool(info.get("contact")) and r["outcome"] not in ("no landing",)
            C["contact predicted (oracle)"] += pred_contact
            tr = r["test"] or {}
            fn = ("11f0 " if not t.b45f else "no test ") if t.b460 else ""
            branches[(hex(s.state), r["outcome"], fn + tr.get("branch", "-"))] += 1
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
                # FUN_004b19e0's crash launches and returns early (0x4b2fb6): steer_mode 8,
                # airborne kept; FUN_004b11f0's goes on to 0x4b2fee: steer_mode 8, airborne cleared.
                C["launch return ok"] += (o.i(0xd14) == 8 and o.air == (1 if r["early_return"] else 0))
            tilt = abs(float(t.row1[1]))
            C["min |tilt - 0.9063|"] = min(C.get("min |tilt - 0.9063|", 9.0), abs(tilt - ld.LEVEL_COS))
            line = ("%s rec %d %#x->%#x/%d out pred %s rec %s | branch %s grade %s/%d ref %s code %s/%d | "
                    "zone %d 461 %d 460 %d 1924 %d F %d db420 %d tilt %.4f rows %s%s" % (
                        name, k, st[k], o.state, o.mode, r["outcome"], "crash" if crashed else "clean",
                        tr.get("branch", "-"), g_pred, g_rec, "ok" if ref_ok else "MISS",
                        tr.get("code"), o.i(0xda0), t.zone, t.b461, t.b460, t.i1924, t.f_held, t.db420,
                        tilt, "+".join(notes) or "arm",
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
    out.append("crash code 0xda0 equal: %d of %d; steer_mode 8 + airborne as the path leaves it: %d of %d" % (
        C["code ok"], C["crash predicted"], C["launch return ok"], C["crash predicted"]))
    out.append("0x19d0..0x19ec zero after a zeroing test: %d of %d (nonzero at N on %d touchdowns)" % (
        C["19d0 zero ok"], C["19d0 zeroed"], C["19d0 nonzero at N"]))
    out.append("rows at the test (model; heading %s): %s; model row2 vs recorded 0x378: bit-equal %d of %d, "
               "max %.1e; closest |row1.y| to 0.9063: %.4f" % (
                   "model row2" if FROM_N else "record N+1's 0x378",
                   ", ".join("%s %d" % (key[5:], v) for key, v in sorted(C.items()) if key.startswith("turn ")) or "arm only",
                   C["heading bit-equal"], n, C["heading max err"], C["min |tilt - 0.9063|"]))
    out.append("contact (oracle-fed) on %d of %d; touchdown-shaped pairs not scored (flags N/N+1): %s" % (
        C["contact predicted (oracle)"], n,
        ", ".join("%s %d" % (key[8:], v) for key, v in sorted(C.items()) if key.startswith("flagged")) or "none"))
    out.append("branch counts (state, outcome, test branch):")
    for key, v in sorted(branches.items()):
        out.append("  %-6s %-12s %-16s %d" % (key[0], key[1], key[2], v))
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as f:
        f.write("\n".join(det) + "\n")
    print("\n".join(out[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
