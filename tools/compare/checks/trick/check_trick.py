"""Check TRICK.md on the recordings.

Groups (pairs N -> N+1: consecutive frames, both records live, no demo):

  matcher  every pair: the matcher object P+0xe2c..0x1008 at N+1, predicted
           by FUN_004f1c30 from record N's object and words plus the step's
           own inputs (record N+1's stick, buttons, h), then FUN_004f10a0 when
           the frame passes one of the flush sites R1-R7 (TRICK.md
           4.1). Bit-equal, floats included.
  press    the pairs where FUN_004f1210 appends a key-down event: the row the
           matcher queues and the id FUN_004f1b40 requests, against the
           record (requested = 0x181c/0x1827 written, or the queue head moved).
  entry    record N in 0xb/0xc, or in 0x12/0x25 with N+1 in 0xb/0xc/1 (the
           chain into 0xb/0xc is AIR.md's, ORACLE-FED here): state 1 at N+1
           or not.
  state1   record N in state 1: next state (1, 0xb, 0x11; a touchdown,
           ORACLE-FED, is scored as the trick crash 0x54), and the words the
           arm writes (0x19b4, 0x1e8, 0x1f0, 0x1814, 0x1818, 0x181c, 0x1820,
           0x1825..0x1828, 0x15d8, clip ids, base).
  freerun  each trial of the plan6_land_seb_trick_* files, from its start
           record: the matcher object and the trick words carried forward
           from the start with recorded inputs only; the words other
           families own are read from each record (listed in TRICK.md 9).

Plan 10 (TRICK.md 12):
  rows     static: the recorded surfer's list (exe) with the install's keys
           and windows at run time: rows that never match, rows an earlier
           row always takes first (face row 5), the three-key rows and the
           class of the byte their third consume reads (12.2, 12.6).
  third    the player pointer P (T+0x1d8) of every recording: 16-aligned,
           and whether rows 9 and 11's third byte is a pressable key.
  s1crash  state 1 -> mode 3 (the touchdown): clip2 at N+1 is the last arm's
           (the crash sets none; 12.5). N+1's base/clip2 classify it.
  need-L1  counts of what only L1 recordings can hold: 0x462/0x19c8 set, a
           type-6 pass, a clip-end exit, a second request in state 1, a
           flag-0x80 or three-key request (all 0 before plan 10's L1).

Prediction inputs: record N (state, base, mode, mode_copy, airborne 0x454,
0x45d, 0x460..0x462, 0xd6c, 0xd78, zone, stance 0x1dc, 0x1e4, 0x1e8, 0x1f0,
clip 0x210/0x216, 0x1574, surfer 0x1598, 0x15d8, 0x1814..0x1828, 0x19b4,
0x19c8, the matcher object, track 0 of the timers region); record N+1's
header stick_x, stick_y, buttons and body step h. Shipped data: the trick
table (exe columns + TRICKDATA.DAT, read at run time), the surfer lists.
ORACLE-FED: the flush sites R1b, R2 (in-frame mode change), R3-R7 and
the clears (which transition the frame takes, from N+1's state/mode; R1a
and R2 after an earlier mode change come from record N alone), the chain
0x12/0x25 -> 0xb/0xc, the touchdown.

Usage: python check_trick.py [files...] [--cache DIR] [--detail FILE] [--examples]
       [--ablate-stores]  (drop the five stores of TRICK.md 4.2 added in review:
       the reqwords group must then miss)
Default files: every recording under captures/compare and captures/compare/snap.
Prints at most 40 lines; detail to --detail (default .superpowers/lane/trick_detail.txt).
"""
import collections
import glob
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import trick_model as tm  # noqa: E402

REPO = tm.REPO
LANE = os.path.join(REPO, ".superpowers", "lane")
CAP = os.path.join(tm.lm.dataroot.captures(), "compare")
FREERUN = ["plan6_land_seb_trick_cup", "plan6_land_seb_trick_g", "plan6_land_seb_trick12_gdown"]
f32 = np.float32

# words compared in the state1 / entry / freerun groups: (label, Ctx attr, offset, kind)
WORDS = [("0x19b4", "clk", 0x19b4, "f"), ("0x1e8", "t1e8", 0x1e8, "f"), ("0x1f0", "start", 0x1f0, "b"),
         ("0x1814", "cur", 0x1814, "i"), ("0x1818", "evl", 0x1818, "i"), ("0x181c", "req", 0x181c, "i"),
         ("0x1820", "req_prev", 0x1820, "i"), ("0x1825", "loop", 0x1825, "b"),
         ("0x1826", "looping", 0x1826, "b"), ("0x1827", "pend", 0x1827, "b"),
         ("0x1828", "in1", 0x1828, "b"), ("0x15d8", "f20", 0x15d8, "b"),
         ("0x1824", "f1824", 0x1824, "b"), ("clip 0x210", "clip", 0x210, "h"),
         ("clip2 0x216", "clip2", 0x216, "h")]


def rec_word(r, k, off, kind):
    v = {"i": r.i, "b": r.b, "f": r.f, "h": r.h16}[kind](off)[k]
    return f32(v) if kind == "f" else int(v)


def _n(r, k):
    """Record N's state, base, mode and mode copy; N+1's state, mode and copy."""
    return (int(r.st[k]), int(r.i(0x30)[k]), int(r.md[k]), int(r.i(0x38)[k]),
            int(r.st[k + 1]), int(r.md[k + 1]), int(r.i(0x38)[k + 1]))


def mode2_prologue(r, k):
    """The mode-2 arm's first pass (0x4cf5c2..0x4cf5ef: P+0x38 != P+0x34, then
    the flush and the 0x15d8/0x1827 clears unless base P+0x30 == 0x11) runs in
    frame N+1.  From record N when the mode changed to 2 in an earlier frame
    (mode 2, copy != 2).  When an arm moves the mode to 2 inside the frame
    (0x11, 0x5e) the flush is R3/R6's; the chains 0x59/0xb -> 0x11 -> 0x57
    leave base 0x11 and flush nothing."""
    s0, b0, m0, c0, s1, m1, c1 = _n(r, k)
    return m0 == 2 and c0 != 2 and b0 != 0x11


def sites(r, k):
    """The sites of TRICK.md 4.1/4.2 the frame N -> N+1 passes, in frame order,
    as (tag, flush, stores).  R1a and R2 read record N only; the rest read
    N+1's state, mode or base (ORACLE-FED: the transition another family
    decides).  stores: names of the store groups applied by apply_stores."""
    s0, b0, m0, c0, s1, m1, c1 = _n(r, k)
    b1 = int(r.i(0x30)[k + 1])
    out = []
    if m0 == 6 and s0 in (0x12, 0x25) and b0 != s0:
        out.append(("R1a 0x%x first pass (base 0x%x)" % (s0, b0), True, ["c8f10"]))
    elif s1 in (0x12, 0x25) and s0 != s1 and s0 != 0x57:
        # 0x12: flush 0x4d4ede, FUN_004c8f10 0x4d4f58; 0x25: 0x4d52db + FUN_004c8f10
        out.append(("R1b 0x%x first pass" % s1, True, ["c8f10"]))
    if mode2_prologue(r, k):
        out.append(("R2 mode-2 first pass (0x4cf5e3)", True, ["pend", "f20"]))
    if s0 == 0x59 and s1 != 0x59:
        out.append(("0x59 airborne-clear exit (0x4d4e3e)", False, ["f20"]))
    if s0 == 0x11 and s1 != 0x11:
        if s1 == 0x54:
            # a crash in the board update: flushed only when the arm's clip-end
            # exit (0x4d56f5, base 0x4a) ran first and the mode-2 first pass
            # flushed; with base still 0x11 the arm took neither exit
            if b1 != 0x11:
                out.append(("R3 0x11 clip-end exit then crash", True, ["pend", "f20"]))
        elif s1 == 0x4a and int(r.b(0x1827)[k + 1]) == 1 and b1 == 0x11:
            # the 0x4d5513 face-trick landing (FUN_004cf440 true): no flush
            out.append(("0x11 face-trick exit (0x4d5513)", False, []))
        elif s1 == 0x4a and b1 == 0x4a:
            # clip-end exit 0x4d56f5: state and base 0x4a, mode 2; the mode-2
            # first pass (base != 0x11) flushes and clears 0x1827/0x15d8
            out.append(("R3 0x11 clip-end exit (0x4d56f5 + 0x4cf5e3)", True, ["pend", "f20"]))
        else:
            # the landing path: flush 0x4d5644, FUN_004c8f10 0x4d564b,
            # FUN_004cd4a0 0x4d5681 (0x1814 := 0x40, 0x1827, 0x15d8 := 0)
            st = ["c8f10", "cd4a0"]
            if s1 == 0x57:
                st.append("cdc80")      # then the mode-2 arm's FUN_004cdc80
            out.append(("R3 0x11 landing (0x4d5644)", True, st))
    if m0 == 2 and s1 == 0xe and s0 != 0xe and int(r.i(0xd14)[k]) != 2:
        # 0x4cfa89 FUN_004cd4a0, then the flush 0x4cfa94
        out.append(("R4 F-release jump 0xe (0x4cfa94)", True, ["cd4a0"]))
    if s0 == 2 and m0 == 2 and s1 == 0x4a:
        out.append(("R5 state 2 clip end (0x4d0011)", True, []))
    if s0 == 0x5e and s1 == 0x4a:
        # flush 0x4d5906/0x4d5a1d, FUN_004c8f10 0x4d590d/0x4d5a24
        out.append(("R6 0x5e -> 0x4a (0x4d5906/0x4d5a1d)", True, ["c8f10"]))
    if s1 == 0x57 and s0 != 0x57 and m0 in (2, 5):
        # FUN_004cdc80 (callers: the mode-2 and mode-5 arms); the 0x11 arm's
        # zone-0/7 exit 0x4d56b8 sets 0x57 itself with no store
        out.append(("0x57 via FUN_004cdc80", False, ["cdc80"]))
    if s1 == 0x58 and s0 != 0x58:
        out.append(("0x58 entry (0x4cfdb7)", False, ["pend", "f20", "c8f00"]))
    if s1 == 0x24 and s0 != 0x24 and m0 == 2:
        out.append(("0x1a04 -> 0x24 (0x4cfdf5)", False, ["pend", "f20"]))
    if m1 == 5 and m0 != 5:
        out.append(("mode-5 first pass (0x4ce90e)", False, ["pend", "f20"]))
    if m1 == 3 and m0 != 3:
        out.append(("crash (FUN_004b0520)", False, ["c8f10"]))
    if m0 == 3 and m1 == 4:
        out.append(("R7 respawn (FUN_004cbf80)", True, ["c8f10"]))
    return _ablate(out) if ABLATE_STORES else out


ABLATE_STORES = False   # --ablate-stores: drop the stores added in the A1 review


def _ablate(out):
    """Drop the 0x12 first pass's FUN_004c8f10, the 0x5e exits' FUN_004c8f10,
    FUN_004cd4a0 (R3 landing path, R4) and the 0x59 exit's 0x15d8 store."""
    res = []
    for t, fl, st in out:
        if t.startswith(("R1a 0x12", "R1b 0x12", "R6")):
            st = []
        elif t.startswith(("R3 0x11 landing", "R4")):
            st = [x for x in st if x != "cd4a0"]
        elif t.startswith("0x59"):
            st = []
        res.append((t, fl, st))
    return res


def flush_sites(r, k):
    """The tags of the sites that flush (FUN_004f10a0) in frame N -> N+1."""
    return [t for t, fl, _ in sites(r, k) if fl]


def apply_stores(c, names):
    for n in names:
        if n == "c8f10":
            tm.c8f10(c)
        elif n == "c8f00":
            tm.c8f00(c)
        elif n == "cdc80":              # FUN_004cdc80: 0x1827, 0x15d8 := 0; FUN_004c8f00
            c.pend = 0; c.f20 = 0; tm.c8f00(c)
        elif n == "cd4a0":              # FUN_004cd4a0: 0x4cd6c6, 0x4cd832, 0x4cd838
            c.cur = 0x40; c.pend = 0; c.f20 = 0
        elif n == "pend":
            c.pend = 0
        elif n == "f20":
            c.f20 = 0


def clears_tags(r, k):
    return [t for t, fl, st in sites(r, k) if st]


def clears(r, k, c):
    """Apply the stores of the trick words at the frame's sites (TRICK.md
    4.2) outside the state-1 family; returns their tags."""
    tags = []
    for t, fl, st in sites(r, k):
        if st:
            apply_stores(c, st)
            tags.append(t)
    return tags


def step(r, k, c, notes, oracle_state=True):
    """One frame N -> N+1 on Ctx c (record N's words, carried trick words).
    Returns (predicted next state or None when another family decides it,
    group tag)."""
    H = r.H[k + 1]
    h = r.hb[k + 1]
    q, rq = tm.trick_input(c, h, H[4], H[5], H[6], notes)
    c.in1 = 0; c.f1824 = 0                          # 0x4d6f5d, 0x4d6f64
    s0, s1 = int(r.st[k]), int(r.st[k + 1])
    nxt = None
    tr = r.track(k)
    group = None
    if c.mode == 6:
        tm.prologue6(c)
    if s0 in (0xb, 0xc) or (s0 in (0x12, 0x25) and s1 in (0xb, 0xc, 1)):
        group = "entry"
        if s0 in (0x12, 0x25):
            notes.append("chain 0x%x -> 0xb/0xc (ORACLE-FED)" % s0)
            if s0 == 0x25:
                pass                                   # first pass of 0xc: no trick words
        if tm.trick_exit_b(c, h, notes):
            nxt, _ = tm.state1(c, h, tr, notes)
            nxt = 1 if nxt == 1 else nxt
        else:
            nxt = c.state if c.state == 0x11 else (s0 if s0 in (0xb, 0xc) else s1)
    elif s0 == 1:
        group = "state1"
        nxt, _ = tm.state1(c, h, tr, notes)
    if group is None:
        clears(r, k, c)
    sites = flush_sites(r, k)
    if sites:
        c.m.flush()
    # the touchdown (board update, after the state machine): ORACLE-FED
    if group in ("entry", "state1") and c.in1 and int(r.md[k + 1]) == 3:
        notes.append("touchdown with the state-1 arm run this frame (0x1828): trick branch crash (ORACLE-FED contact)")
        nxt = 0x54; tm.c8f10(c)
    return nxt, group, q, rq, sites


REQ_WORDS = ("0x1814", "0x1818", "0x181c", "0x1827", "0x15d8")


def compare_words(r, k1, c, only=None):
    bad = []
    for label, attr, off, kind in WORDS:
        if only and label not in only:
            continue
        a = getattr(c, attr); b = rec_word(r, k1, off, kind)
        if not tm._eq(a, b):
            bad.append("%s %s/%s" % (label, a, b))
    return bad


def run_file(path, cache, out, tot):
    name = os.path.splitext(os.path.basename(path))[0]
    r = tm.load(path, cache)
    for k in range(len(r.H) - 1):
        if not r.pair_ok(k):
            continue
        c = tm.Ctx.from_rec(r, k)
        notes = []
        nxt, group, q, rq, sites = step(r, k, c, notes)
        m1 = tm.Matcher.from_bytes(r.pbytes(k + 1, tm.MO, 0x1dc))
        d = c.m.diff(m1)
        tot["matcher", "pairs"] += 1
        # the request words on every pair: the matcher's request, the state-1
        # family and the stores of 4.2 (other modes' writers are out of scope)
        wr = compare_words(r, k + 1, c, REQ_WORDS)
        m0_ = int(r.md[k])
        scope = "mode-2/7 arm ran (out of scope)" if (m0_ in (2, 7) or int(r.md[k + 1]) in (2, 7)) else "in scope"
        tot["reqwords", scope + " pairs"] += 1
        tot["reqwords", scope + (" ok" if not wr else " miss")] += 1
        if wr:
            out.write("%s %d reqwords 0x%x->0x%x m%d->m%d %s | %s\n" % (
                name, k, r.st[k], r.st[k + 1], m0_, r.md[k + 1], wr, clears_tags(r, k)))
        if (int(r.u(tm.MO + 0x1d8)[k + 1]) == int(r.u(0xd2c)[k + 1])
                and int(r.u(tm.MO + 0x1d0)[k + 1]) == 0x3c888889):
            tot["matcher", "scale 1/60 and T+0x1d8 = P+0xd2c"] += 1
        tot["matcher", "exact" if not d else "miss"] += 1
        if sites:
            tot["matcher", "flush"] += 1
            for t in sites:
                tot["flush-rule", t.split()[0]] += 1
        if int(r.st[k]) in (0x11, 0x59, 0xb) and int(r.st[k + 1]) == 0x57:
            tot["flush-rule", "0x%x->0x57 %s" % (int(r.st[k]), "flushed" if sites else "kept")] += 1
        if int(r.st[k]) == 0x11 and int(r.st[k + 1]) == 0x54:
            tot["flush-rule", "0x11->0x54 base1 %s %s" % (
                "0x11" if int(r.i(0x30)[k + 1]) == 0x11 else "other",
                "flushed" if sites else "kept")] += 1
        if d:
            out.write("%s %d matcher %s 0x%x->0x%x sites %s\n" % (name, k, d, r.st[k], r.st[k + 1], sites))
        # press: did FUN_004f1210 append a key-down event?
        if int(r.md[k]) not in (1, 3, 4, 8):
            m0 = tm.Matcher.from_bytes(r.pbytes(k, tm.MO, 0x1dc))
            m_ = m0.copy(); tm.read_keys(m_, r.H[k + 1, 4], r.H[k + 1, 5], r.H[k + 1, 6])
            napp = (m_.wi - m0.wi) % 32
            downs = [m_.ev_key[(m0.wi + j) % 32] for j in range(napp) if m_.ev_down[(m0.wi + j) % 32]]
            if downs:
                tot["press", "presses"] += 1
                hd0, hd1 = int(r.i(tm.MO + 0x1bc)[k]), int(r.i(tm.MO + 0x1bc)[k + 1])
                n0, n1 = int(r.i(tm.MO + 0x1b8)[k]), int(r.i(tm.MO + 0x1b8)[k + 1])
                rec_q = None
                if n1 > n0 or (hd1 != hd0 and n1 == n0):
                    slot = (hd0 + n0) % 10
                    rec_q = (int(r.u(tm.MO + 0x100 + 16 * slot)[k + 1]) - tm.ROW0) // tm.STRIDE
                ok = q == rec_q
                tot["press", "agree" if ok else "disagree"] += 1
                if q is not None:
                    tot["press", "queued"] += 1
                    tot["press-id", "%d%s" % (q, "" if ok else "?")] += 1
                    if rq is not None:
                        tot["press", "requested"] += 1
                        if int(r.b(0x1827)[k + 1]) or int(r.i(0x1814)[k + 1]) == rq or int(r.b(0x1828)[k + 1]):
                            tot["press", "request seen at N+1"] += 1
                if not ok:
                    out.write("%s %d press keys %s q %s rec %s\n" % (name, k, downs, q, rec_q))
        leftovers(r, k, tot, out, name)
        if group in ("entry", "state1"):
            s1 = int(r.st[k + 1])
            g = group
            tot[g, "pairs"] += 1
            if g == "entry":
                pred1 = c.in1 == 1
                rec1 = int(r.b(0x1828)[k + 1]) == 1       # the state-1 arm ran in frame N+1
                good = pred1 == rec1
                if rec1:
                    tot[g, "to 1"] += 1
            else:
                good = nxt == s1
            tot[g, "next ok" if good else "next miss"] += 1
            if g == "state1":
                tot[g, "-> 0x%x" % s1] += 1
                if int(r.b(0x1827)[k]):
                    tot[g, "second request (0x1827 at N)"] += 1
            wb = compare_words(r, k + 1, c) if (c.in1 or g == "state1") else []
            if int(r.md[k + 1]) == 3 or s1 in (0xb, 0xc, 0x11):
                wb = [w for w in wb if not w.startswith("clip")]   # the next arm's or the crash's clip
            tot[g, "words ok" if not wb else "words miss"] += 1
            if not good or wb:
                out.write("%s %d %s 0x%x->0x%x pred %s words %s | %s\n" % (
                    name, k, g, r.st[k], s1, nxt, wb, "; ".join(notes)))
    return r


def leftovers(r, k, tot, out, name):
    """TRICK.md 12: what the recordings hold of the plan-10 leftovers, from
    record N's words (and N+1's state/mode/base/clip2 to classify). Groups
    s1crash and need-L1."""
    st0, st1, md1 = int(r.st[k]), int(r.st[k + 1]), int(r.md[k + 1])
    cur, req = int(r.i(0x1814)[k]), int(r.i(0x181c)[k])
    looping, pend = int(r.b(0x1826)[k]), int(r.b(0x1827)[k])
    rows = tm.table()
    if st0 == 1 and md1 == 3:
        # 12.4: a touchdown in a frame the state-1 arm ran. FUN_004b0520 and
        # FUN_004b0c10 call no FUN_004ccdf0, so clip2 at N+1 is the last arm's.
        c2n, c21 = int(r.h16(0x216)[k]), int(r.h16(0x216)[k + 1])
        if c21 == c2n:
            tot["s1crash", "clip2 kept (state-1 arm last)"] += 1
        elif int(r.i(0x30)[k + 1]) == 0xb and c21 == 0x69:
            tot["s1crash", "clip2 of the 0xb first pass (release exit that frame)"] += 1
        else:
            tot["s1crash", "clip2 other"] += 1
            out.write("%s %d s1crash clip2 %d -> %d base %#x\n" % (name, k, c2n, c21, int(r.i(0x30)[k + 1])))
        tot["s1crash", "pairs"] += 1
    # need-L1: none of these is in a recording before plan 10's L1
    if int(r.b(0x462)[k]):
        tot["need-L1", "air_assist 0x462 set"] += 1
    if int(r.b(0x19c8)[k]) and int(r.md[k]) == 6 and k > 0 and int(r.md[k - 1]) == 6:
        # outside mode 6 the byte holds other values (not a 0/1 flag there);
        # the first mode-6 record after 0x57 -> 0x12 still holds them (the
        # mode-6 arm has not run yet); its prologue zeroes the byte before
        # any reader (0x4d490f). Counted: records whose frame ran the prologue.
        tot["need-L1", "0x19c8 set in mode 6"] += 1
    if int(r.b(0x19c8)[k]) and int(r.md[k]) == 6 and k > 0 and int(r.md[k - 1]) == 2 and st0 == 0x12:
        tot["need-L1", "(0x19c8 left on the first 0x12 record after mode 2)"] += 1
    if st0 == 1:
        if 0 <= cur < tm.NROWS and rows[cur].type == 6:
            tot["need-L1", "type-6 pass"] += 1
        if st1 == 0xb and not looping:
            tot["need-L1", "clip-end exit"] += 1
        if pend:
            tot["need-L1", "second request in 1"] += 1
    if pend and 0 <= req < tm.NROWS:
        R = rows[req]
        if R.flags & 0x80:
            tot["need-L1", "flag-0x80 request"] += 1
        if R.k3 != 0xff:
            tot["need-L1", "three-key request"] += 1


def rows_static(tot):
    """TRICK.md 12.2, 12.5 on the recorded surfer's list (exe list, install
    keys and windows read at run time; only counts and row ids printed)."""
    ids = tm.surfer_list(3)
    rows = tm.table()
    never = [i for i in ids if tm.never_match(rows[i])]
    sh = tm.shadowed(ids)
    three = [i for i in ids if not tm.never_match(rows[i]) and rows[i].k3 != 0xff]
    cons = [i for i in three if not rows[i].flags & 0x12]
    cls = collections.Counter()
    for i in cons:
        cl = tm.third_slot(i)[0]
        cls["C" if cl == "saved C" else "P-derived" if i in (9, 11) else
            "fixed non-key" if tm.third_key(i) is not None and not tm.pressable(tm.third_key(i)) else
            "world-update local"] += 1
    tot["rows", "list"] = len(ids)
    tot["rows", "never match"] = len(never)
    tot["rows", "three-key"] = len(three)
    tot["rows", "three-key consumed"] = len(cons)
    return sh, cls, cons


def third_bytes(path, cache, tot):
    """12.2: the player pointer P (T+0x1d8) of each recording and the third
    byte of rows 9 and 11 it gives."""
    r = tm.load(path, cache)
    p = r.u(tm.MO + 0x1d8)
    vals = set(int(p[k]) for k in range(len(p)) if r.live(k) and p[k])
    for v in vals:
        tot["third", "P values"] += 1
        tot["third", "P 16-aligned"] += int(v & 0xf == 0)
        for rid in (9, 11):
            if tm.pressable(tm.third_key(rid, v)):
                tot["third", "row %d byte pressable" % rid] += 1


def trial_starts(r, name):
    log = os.path.join(CAP, name + ".log")
    starts = []
    if os.path.exists(log):
        for line in open(log):
            if line.startswith("trial ") and ": record " in line:
                starts.append(int(line.rsplit("record", 1)[1].split()[0]))
    if not starts:
        starts = [0] + [k for k in range(1, len(r.H)) if r.H[k, 0] != r.H[k - 1, 0] + 1]
    return starts


def freerun(name, cache, out, tot):
    path = os.path.join(CAP, name + ".snap")
    if not os.path.exists(path):
        return
    r = tm.load(path, cache)
    starts = trial_starts(r, name) + [len(r.H)]
    for a, b in zip(starts[:-1], starts[1:]):
        c = tm.Ctx.from_rec(r, a)
        state = int(r.st[a])
        clip_t = None                     # the trick clip's elapsed time (model)
        first_bad = {}
        n = 0
        entered = None; rec_entered = None
        for k in range(a, b - 1):
            if r.H[k + 1, 0] != r.H[k, 0] + 1:
                break
            # words other families own, from record k (TRICK.md 9)
            for attr in ("mode", "mode_copy", "air", "f45d", "f460", "f461", "f462", "d6c", "d78",
                         "zone", "stance", "bonus", "surfer", "f19c8", "t1e4", "base"):
                setattr(c, attr, getattr(tm.Ctx.from_rec(r, k), attr))
            if state not in (1, 0xb, 0xc):
                state = int(r.st[k])
            if state != 1:
                c.clip = int(r.h16(0x210)[k]); c.clip2 = int(r.h16(0x216)[k])
            c.state = state
            notes = []
            H = r.H[k + 1]; h = r.hb[k + 1]
            tm.trick_input(c, h, H[4], H[5], H[6], notes)
            c.in1 = 0; c.f1824 = 0
            s1r = int(r.st[k + 1])
            if c.mode == 6:
                tm.prologue6(c)
            nxt = None
            tr = None
            if state == 1 and clip_t is not None:
                tr = dict(time=clip_t, end=f32(np.inf), blend=f32(0.2), elapsed=clip_t,
                          flags=0x800 | (4 if c.looping else 0), loops=-1 if c.looping else 0)
            if state in (0xb, 0xc) or (state in (0x12, 0x25) and s1r in (0xb, 0xc, 1)):
                if tm.trick_exit_b(c, h, notes):
                    nxt, nc = tm.state1(c, h, None, notes)
                    clip_t = f32(0) if nc else clip_t
                else:
                    nxt = 0x11 if c.state == 0x11 else (state if state in (0xb, 0xc) else s1r)
            elif state == 1:
                nxt, nc = tm.state1(c, h, tr, notes)
                if nc:
                    clip_t = f32(0)
            else:
                st_ = int(r.st[k]); r_ = r
                clears(r_, k, c)
                nxt = s1r
            if flush_sites(r, k):
                c.m.flush()
            if c.in1 and int(r.md[k + 1]) == 3:
                nxt = 0x54; tm.c8f10(c)                # touchdown: ORACLE-FED contact
            if nxt == 1 and clip_t is not None:
                clip_t = f32(clip_t + f32(h))          # the controller's step after the board update
            if nxt in (0xb, 0xc) and state == 1:
                clip_t = None
            if nxt == 1 and entered is None:
                entered = k + 1
                # which frame the entry happens on: the hand-over 0x12/0x25 ->
                # 0xb/0xc is read from N+1's recorded state (ORACLE-FED)
                if state in (0x12, 0x25):
                    via = "0x12/0x25 hand-over (ORACLE-FED frame)"
                elif int(r.st[k]) in (0xb, 0xc):
                    via = "0xb/0xc read from record N (other family's hand-over)"
                else:
                    via = "modelled 0xb/0xc"
                tot["freerun", "entries via " + via] += 1
            if s1r == 1 and rec_entered is None:
                rec_entered = k + 1
            state = nxt if nxt is not None else s1r
            n += 1
            # compare
            m1 = tm.Matcher.from_bytes(r.pbytes(k + 1, tm.MO, 0x1dc))
            fields = ["matcher." + x for x in c.m.diff(m1)]
            if (state in (1, 0xb, 0xc) or s1r in (1, 0xb, 0xc)) and state != s1r:
                fields.append("state")
            for w in compare_words(r, k + 1, c):
                lab = w.split(" ")[0] + ("" if not w.startswith("clip") else w.split(" ")[1])
                if w.startswith("clip") and s1r != 1:
                    continue
                fields.append(lab)
            for fld in fields:
                first_bad.setdefault(fld, k + 1)
            if fields:
                c = resync(r, k + 1, c, fields)
        tot["freerun", "trials"] += 1
        tot["freerun", "frames"] += n
        ok = not first_bad
        tot["freerun", "clean" if ok else "diverged"] += 1
        same_entry = entered == rec_entered
        if entered is None and rec_entered is None:
            tot["freerun", "no entry, none recorded"] += 1
        tot["freerun", "state-1 entry same frame" if same_entry else "state-1 entry differs"] += 1
        out.write("freerun %s [%d,%d) frames %d entry pred %s rec %s first misses %s\n" % (
            name, a, b, n, entered, rec_entered, sorted(first_bad.items(), key=lambda x: x[1])[:12]))
        for fld in first_bad:
            tot["freerun-miss", fld] += 1


def resync(r, k, c, fields):
    """After a miss the free-run goes on from its own values: nothing is
    re-read (the count of first misses is what is reported)."""
    return c


def main():
    args = sys.argv[1:]
    cache = os.path.join(LANE, "cache")
    detail = os.path.join(LANE, "trick_detail.txt")
    if "--cache" in args:
        i = args.index("--cache"); cache = args[i + 1]; del args[i:i + 2]
    if "--detail" in args:
        i = args.index("--detail"); detail = args[i + 1]; del args[i:i + 2]
    if "--ablate-stores" in args:
        global ABLATE_STORES
        ABLATE_STORES = True; args.remove("--ablate-stores")
    if "--examples" in args:
        return examples(cache)
    files = args or (sorted(glob.glob(os.path.join(CAP, "*.snap")))
                     + sorted(glob.glob(os.path.join(tm.lm.SNAPS, "*.snap"))))
    files = [f if f.endswith(".snap") else os.path.join(CAP, f + ".snap") for f in files]
    tot = collections.Counter()
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as out:
        for p in files:
            if os.path.getsize(p) < 4096:
                continue
            run_file(p, cache, out, tot)
            third_bytes(p, cache, tot)
        for name in FREERUN:
            freerun(name, cache, out, tot)
    sh, cls, cons = rows_static(tot)
    for k_, v in cls.items():
        tot["rows", "third byte " + k_] = v
    tot["rows", "shadowed"] = len(sh)
    tot["third", "row 9 byte pressable"] += 0; tot["third", "row 11 byte pressable"] += 0
    for k_ in ("air_assist 0x462 set", "0x19c8 set in mode 6", "type-6 pass", "clip-end exit",
               "second request in 1", "flag-0x80 request", "three-key request"):
        tot["need-L1", k_] += 0
    print("check_trick: %d files" % len(files))
    for g in ("matcher", "flush-rule", "reqwords", "press", "press-id", "entry", "state1", "freerun",
              "rows", "third", "s1crash", "need-L1"):
        row = {k[1]: v for k, v in tot.items() if k[0] == g}
        print("%-8s %s" % (g, ", ".join("%s %d" % kv for kv in sorted(row.items()))))
    print("shadowed rows (later: earlier): %s" % (", ".join("%d: %d" % kv for kv in sorted(sh.items())) or "none"))
    print("three-key consumed rows by third byte: %s" % ", ".join(
        "%d %s" % (i, tm.third_slot(i)[0]) for i in cons))
    fm = {k[1]: v for k, v in tot.items() if k[0] == "freerun-miss"}
    print("freerun first misses by field (trials): %s" % (", ".join("%s %d" % kv for kv in sorted(fm.items())) or "none"))
    print("detail: %s" % detail)


def examples(cache):
    """TRICK.md section 9 worked examples."""
    r = tm.load(os.path.join(CAP, "plan6_land_seb_trick_cup.snap"), cache)
    for k in (13, 17, 18, 36):
        c = tm.Ctx.from_rec(r, k); notes = []
        nxt, group, q, rq, sites = step(r, k, c, notes)
        print("trick_cup %d->%d: state 0x%x->0x%x pred %s q %s rq %s req %d pend %d hd %d n %d clock %r | %s" % (
            k, k + 1, r.st[k], r.st[k + 1], nxt, q, rq, c.req, c.pend, c.m.hd, c.m.n, float(c.m.clock), "; ".join(notes)))
    r = tm.load(os.path.join(CAP, "plan6_land_seb_trick12_gdown.snap"), cache)
    for k in (18, 23, 47):
        c = tm.Ctx.from_rec(r, k); notes = []
        nxt, group, q, rq, sites = step(r, k, c, notes)
        print("trick12_gdown %d->%d: state 0x%x->0x%x pred %s 0x19b4 %r 0x1e8 %r 0x1818 %d | %s" % (
            k, k + 1, r.st[k], r.st[k + 1], nxt, float(c.clk), float(c.t1e8), c.evl, "; ".join(notes)))


if __name__ == "__main__":
    main()
