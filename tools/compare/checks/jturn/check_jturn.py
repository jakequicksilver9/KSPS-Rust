"""Check JTURN.md (states 0x1d, 0x3e and their re-pick 0x2f) on the recordings.

For every scorable pair N -> N+1 whose state N is 0x1d, 0x3e or 0x2f,
jturn_model.step runs the mode-5 handler FUN_004ce8a0 from record N plus the
step's own inputs (record N+1's stick, buttons, h; record N's buttons as the
previous poll). Three measures:

1. next state (headline): predicted from N + inputs, no N+1 read. A chain
   into mode 6 (0x25 / 0x12, lane C's handler FUN_004d48d0) is scored on the
   state handed over.
2. handler words: every word the handler and its turn write (thrust, turn
   words, class words, lean step, ...), predicted from N + inputs, compared
   with record N+1 (exact for integers, 1e-4 relative for floats). Pairs that
   chain out of the family are skipped (another handler writes after).
3. position and speed after the body step and the board update
   (limits_model.board_general): ORACLE-FED. The query outputs (solved point,
   normal, water velocity, zone, surface point, s2, break flags) come from
   record N+1, and the markers and grid box are borrowed from a query_*
   recording of the same beach (the J-turn recordings have no wave2). The
   same board model on 0x1c/0x3d stay pairs of the same coverage_* sessions
   (ported; the Rust engine is exact there) is the control row: its error is
   the board model's, not the handler's. (On fm_ride the borrowed markers do
   not fit: that session's wave geometry differs; it has no J-turns.)

Output: at most 40 lines on stdout; detail in
.superpowers/lane/check_jturn.md.

Usage: python check_jturn.py [files...]           the three measures
       python check_jturn.py --ablate [files...]  next-state misses with one rule replaced
       python check_jturn.py --wave2-report       spread of the borrowed markers and box
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import jturn_model as jm  # noqa: E402

lm = jm.lm


def pct(a, q):
    return float(np.percentile(a, q)) if len(a) else float("nan")


def word_val(off, rec1):
    if off in jm.BYTE_WORDS:
        return rec1.bytes[off]
    return rec1.i(off) if off in jm.INT_WORDS else rec1.f(off)


def word_ok(off, pred, rec1):
    if off in jm.BYTE_WORDS:
        return int(pred) == rec1.bytes[off]
    if off in jm.INT_WORDS:
        return int(pred) == rec1.i(off)
    v = rec1.f(off)
    return abs(float(pred) - v) <= 1e-4 * max(1.0, abs(v))


def run_lengths(data):
    """Run lengths of 0x1d / 0x3e over consecutive recorded frames (the
    extracted pairs cover every frame next to a J-turn state)."""
    runs = collections.Counter()
    for name, d in data:
        seq = {}
        for i in range(len(d["H0"])):
            for tag in ("0", "1"):
                seq[int(d["H" + tag][i, 0])] = int(d["P" + tag][i, 0x2c:0x30].copy().view(np.uint32)[0])
        cur, n, prevf = None, 0, None
        for f in sorted(seq) + [None]:
            st = seq.get(f)
            if f is not None and prevf is not None and f == prevf + 1 and st == cur:
                n += 1
            else:
                if cur in (0x1d, 0x3e):
                    runs[(cur, min(n, 8))] += 1
                cur, n = st, 1
            prevf = f
    out = []
    for st in (0x1d, 0x3e):
        out.append("run lengths %#x (8 = 8 or more): " % st + ", ".join(
            "%d:%d" % (k[1], v) for k, v in sorted(runs.items()) if k[0] == st))
    return out


def wave2_report():
    """How constant the borrowed wave2 slices are: over every extracted live
    record of each beach's query_* file, the spread (max - min) of the grid
    box and of the x and z of the markers the models read."""
    out = []
    used = (0x11, 0x1b, 0x1d, 0x28, 0x2f, 0x30, 0x33, 0x35, 0x36, 0x38, 0x39)
    for beach, src in sorted(jm.BEACH_WAVE2.items()):
        got = jm.pairs([src])
        if not got:
            continue
        d = got[0][1]
        boxes, mks = [], {i: [] for i in used}
        for i in range(len(d["W0"])):
            if not d["W0"][i, :0x60].any():
                continue
            rec = jm.PairRec(d, i)
            boxes.append(rec.box(0))
            for m in used:
                mks[m].append(rec.marker(m, 0))
        if not boxes:
            continue
        box_sp = float(np.max(np.ptp(np.array(boxes), axis=0)))
        xz = max(float(np.max(np.ptp(np.array(v)[:, [0, 2]], axis=0))) for v in mks.values())
        y = max(float(np.ptp(np.array(v)[:, 1])) for v in mks.values())
        out.append("%s (%s, %d records): box spread %.6f, marker x/z spread %.6f, marker y spread %.4f"
                   % (beach, src, len(boxes), box_sp, xz, y))
    return out


def ablations(argv):
    """Next-state misses with each ablation of jturn_model.ABLATIONS."""
    out = []
    data = jm.pairs(argv)
    for key, what in jm.ABLATIONS.items():
        jm.ABLATE.clear(); jm.ABLATE.add(key)
        miss = collections.Counter(); n = 0
        for name, d in data:
            for i in range(len(d["H0"])):
                rec = jm.PairRec(d, i)
                if not rec.frame_ok(0) or int(rec.st[0]) not in jm.STUDY:
                    continue
                m = jm.Mode5(rec, 0)
                H1 = rec.H[1]
                jm.state_machine(m, float(H1[4]), float(H1[5]), int(H1[6]), int(rec.H[0, 6]), float(H1[2]))
                n += 1
                if m.state != int(rec.st[1]):
                    miss["%#x" % int(rec.st[0])] += 1
        out.append("ablation %-12s next-state misses %4d of %d (%s): %s" % (
            key, sum(miss.values()), n, ", ".join("%s:%d" % kv for kv in sorted(miss.items())) or "-", what))
    jm.ABLATE.clear()
    return out


def main(argv):
    if "--wave2-report" in argv:
        for line in wave2_report():
            print(line)
        return
    if "--ablate" in argv:
        for line in ablations([a for a in argv if a != "--ablate"]):
            print(line)
        return
    trans = {st: collections.Counter() for st in jm.STUDY}
    pred = {st: collections.Counter() for st in jm.STUDY}
    entries = {st: collections.Counter() for st in jm.STUDY}
    why = {st: collections.Counter() for st in jm.STUDY}
    causes = {st: collections.Counter() for st in jm.STUDY}
    wtot = {st: collections.Counter() for st in jm.STUDY}
    wbad = {st: collections.Counter() for st in jm.STUDY}
    pos_err = {st: [] for st in jm.STUDY + ("ctl",)}
    spd_err = {st: [] for st in jm.STUDY + ("ctl",)}
    vel_err = {st: [] for st in jm.STUDY + ("ctl",)}
    rot_err = {st: [] for st in jm.STUDY + ("ctl",)}
    misses, wmiss = [], []
    for name, d in jm.pairs(argv):
        if len(d["H0"]) == 0:
            continue
        beach_name = str(d["beach"])
        beach = lm.beach_constants(beach_name)
        w2 = jm.beach_wave2(beach_name)
        for i in range(len(d["H0"])):
            rec = jm.PairRec(d, i, w2)
            if not rec.frame_ok(0):
                continue
            s0, s1 = int(rec.st[0]), int(rec.st[1])
            if s1 in jm.STUDY and s0 != s1:
                entries[s1][s0] += 1
            if s0 in jm.CONTROL and name.startswith("coverage_"):
                s, o = jm.control_step(rec, beach)
                if s is not None:
                    pos_err["ctl"].append(float(np.max(np.abs(s.pos - o.pos))))
                    v1 = np.linalg.norm(o.mom / o.mass)
                    spd_err["ctl"].append(abs(np.linalg.norm(s.mom / s.mass) - v1) / max(v1, 1e-6))
                    vel_err["ctl"].append(lm.vmax(s.mom / s.mass, o.mom / o.mass))
                    rot_err["ctl"].append(lm.vmax(s.Rm, o.Rm))
                continue
            if s0 not in jm.STUDY:
                continue
            trans[s0][s1] += 1
            m, t, s, o = jm.step(rec, beach)
            p = m.state
            pred[s0][(p, s1)] += 1
            why[s0]["%s->%#x" % ("/".join("%#x" % x for x in m.trail), p)] += 1
            causes[s0]["%#x: %s" % (p, m.cause or "-")] += 1
            if p != s1 and len(misses) < 400:
                misses.append("%s rec %d: %#x -> pred %#x rec %#x trail %s J=%d sx=%.3f sy=%.3f zone=%d"
                              % (name, int(rec.H[0, 0]), s0, p, s1, [hex(x) for x in m.trail],
                                 int(rec.H[1, 6]) & 2 != 0, rec.H[1, 4], rec.H[1, 5], m.zone))
            o1 = jm.Mode5(rec, 1)
            if m.chain_out is None and not m.exit_mode6 and p == s1:
                for off, wname, expr in jm.WORDS:
                    val = eval(expr, {"m": m, "t": t})
                    wtot[s0][wname] += 1
                    if not word_ok(off, val, o1):
                        wbad[s0][wname] += 1
                        if len(wmiss) < 200:
                            wmiss.append("%s rec %d %#x %s pred %r rec %r" % (
                                name, int(rec.H[0, 0]), s0, wname, val,
                                word_val(off, o1)))
            if s is not None and p == s1:
                pos_err[s0].append(float(np.max(np.abs(s.pos - o.pos))))
                v1 = np.linalg.norm(o.mom / o.mass)
                spd_err[s0].append(abs(np.linalg.norm(s.mom / s.mass) - v1) / max(v1, 1e-6))
                vel_err[s0].append(lm.vmax(s.mom / s.mass, o.mom / o.mass))
                rot_err[s0].append(lm.vmax(s.Rm, o.Rm))
    lines = ["| state | pairs | identity % | next-state % | words exact % | pos p50 | pos p95 "
             "| speed p95 | vel p95 | rows p95 | board pairs |", "|---|---|---|---|---|---|---|---|---|---|---|"]
    for st in jm.STUDY + ("ctl",):
        pe, se = np.array(pos_err[st]), np.array(spd_err[st])
        ve, re_ = np.array(vel_err[st]), np.array(rot_err[st])
        if st == "ctl":
            lines.append("| ctl 0x1c/0x3d | - | - | - | - | %.4f | %.4f | %.4f | %.4f | %.4f | %d |"
                         % (pct(pe, 50), pct(pe, 95), pct(se, 95), pct(ve, 95), pct(re_, 95), len(pe)))
            continue
        n = sum(trans[st].values())
        if not n:
            continue
        ok = sum(c for (p, r), c in pred[st].items() if p == r)
        wt = sum(wtot[st].values()); wb = sum(wbad[st].values())
        lines.append("| %#x | %d | %.1f | %.1f | %.2f | %.4f | %.4f | %.4f | %.4f | %.4f | %d |" % (
            st, n, 100.0 * trans[st][st] / n, 100.0 * ok / n, 100.0 * (wt - wb) / max(wt, 1),
            pct(pe, 50), pct(pe, 95), pct(se, 95), pct(ve, 95), pct(re_, 95), len(pe)))
    detail = list(lines) + [""]
    for st in jm.STUDY + ("ctl",):
        if pos_err[st]:
            detail.append("%s max: pos %.6f speed %.6f vel %.6f rows %.6f" % (
                st if st == "ctl" else "%#x" % st, max(pos_err[st]), max(spd_err[st]),
                max(vel_err[st]), max(rot_err[st])))
    detail.append("")
    for st in jm.STUDY:
        detail.append("### %#x" % st)
        detail.append("recorded next: " + ", ".join("%#x:%d" % kv for kv in trans[st].most_common()))
        detail.append("entered from: " + ", ".join("%#x:%d" % kv for kv in entries[st].most_common()))
        detail.append("(predicted, recorded): " + ", ".join(
            "(%#x,%#x):%d" % (p, r, c) for (p, r), c in pred[st].most_common()))
        detail.append("chains (passes->end): " + ", ".join("%s:%d" % kv for kv in why[st].most_common()))
        detail.append("causes (last J-turn pass): " + ", ".join("%s:%d" % kv for kv in causes[st].most_common()))
        detail.append("words compared on %d pairs (%d words)" % (wtot[st]["state"], sum(wtot[st].values())))
        detail.append("word misses: " + (", ".join("%s %d/%d" % (w, wbad[st][w], wtot[st][w])
                                                   for w in wtot[st] if wbad[st][w]) or "none"))
        detail.append("")
    detail.extend(run_lengths(jm.pairs(argv)))
    detail.append("")
    detail.append("### next-state misses (first %d)" % len(misses))
    detail.extend(misses)
    detail.append("")
    detail.append("### word misses (first %d)" % len(wmiss))
    detail.extend(wmiss)
    os.makedirs(jm.LANE, exist_ok=True)
    path = os.path.join(jm.LANE, "check_jturn.md")
    with open(path, "w") as f:
        f.write("# check_jturn\n\nnext-state and words: record N + the step's inputs (no N+1 read). "
                "pos/speed: ORACLE-FED query outputs from N+1 (limits_model.board_general), "
                "markers/box borrowed from a query_* file of the same beach; only pairs whose "
                "predicted state is right and that stay in modes 5/2.\n\n")
        f.write("\n".join(detail) + "\n")
    print("\n".join(lines))
    for st in jm.STUDY:
        print("%#x recorded next: %s" % (st, ", ".join("%#x:%d" % kv for kv in trans[st].most_common(6))))
        bad = [(w, wbad[st][w]) for w in wtot[st] if wbad[st][w]]
        if bad:
            print("  word misses: " + ", ".join("%s:%d" % b for b in bad[:8]))
    print("next-state misses: %d" % sum(c for st in jm.STUDY for (p, r), c in pred[st].items() if p != r))
    print("detail: %s" % path)


if __name__ == "__main__":
    main(sys.argv[1:])
