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


def flush_sites(r, k):
    """The flush sites (FUN_004f10a0) the frame N -> N+1 passes (TRICK.md 4.1).
    R1a/R2a/R7-from-N use record N only; the rest read N+1's state or mode
    (ORACLE-FED: the transition another family decides)."""
    s0, b0, m0, c0, s1, m1, c1 = _n(r, k)
    out = []
    if m0 == 6 and s0 in (0x12, 0x25) and b0 != s0:
        out.append("R1a 0x%x first pass (base 0x%x)" % (s0, b0))
    elif s1 in (0x12, 0x25) and s0 != s1 and s0 != 0x57:
        out.append("R1b 0x%x first pass" % s1)
    if mode2_prologue(r, k):
        out.append("R2 mode-2 first pass (0x4cf5e3)")
    b1 = int(r.i(0x30)[k + 1])
    if s0 == 0x11 and s1 != 0x11:
        if s1 == 0x54:
            # a crash in the board update: flushed only when the arm's clip-end
            # exit (0x4d56f5, base 0x4a) ran first and the mode-2 first pass
            # flushed; with base still 0x11 the arm took neither exit
            if b1 != 0x11:
                out.append("R3 0x11 clip-end exit then crash")
        elif not (s1 == 0x4a and int(r.b(0x1827)[k + 1]) == 1 and b1 == 0x11):
            # the 0x4d5513 face-trick landing (FUN_004cf440 true) jumps past the flush
            out.append("R3 0x11 leaves (0x%x)" % s1)
    if m0 == 2 and s1 == 0xe and s0 != 0xe and int(r.i(0xd14)[k]) != 2:
        out.append("R4 F-release jump 0xe (0x4cfa94)")
    if s0 == 2 and m0 == 2 and s1 == 0x4a:
        out.append("R5 state 2 clip end (0x4d0011)")
    if s0 == 0x5e and s1 == 0x4a:
        out.append("R6 0x5e -> 0x4a (0x4d5906/0x4d5a1d)")
    if m0 == 3 and m1 == 4:
        out.append("R7 respawn (FUN_004cbf80)")
    return out


def clears(r, k, c):
    """State-machine stores of the trick words outside the state-1 family
    (TRICK.md 4.2), from the transition (ORACLE-FED except the mode-2 first
    pass from record N)."""
    s0, s1 = int(r.st[k]), int(r.st[k + 1])
    m0, m1 = int(r.md[k]), int(r.md[k + 1])
    tags = []
    if mode2_prologue(r, k):
        c.f20 = 0; c.pend = 0; tags.append("mode-2 first pass")
    if s1 == 0x57 and s0 != 0x57 and m1 == 2:
        c.f20 = 0; c.pend = 0; tm.c8f00(c); tags.append("0x57 (FUN_004cdc80)")
    if s1 == 0x58 and s0 != 0x58:
        c.f20 = 0; c.pend = 0; tm.c8f00(c); tags.append("0x58 entry")
    if s1 == 0x24 and s0 != 0x24 and m0 == 2:
        c.f20 = 0; c.pend = 0; tags.append("0x1a04 -> 0x24")
    if m1 == 5 and m0 != 5:
        c.f20 = 0; c.pend = 0; tags.append("mode-5 first pass")
    if s1 == 0x25 and s0 != 0x25:
        tm.c8f10(c); tags.append("0x25 first pass c8f10")
    if m1 == 3 and m0 != 3:
        tm.c8f10(c); tags.append("crash c8f10")
    if m0 == 3 and m1 == 4:
        tm.c8f10(c); tags.append("respawn c8f10 (FUN_004cbf80)")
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


def compare_words(r, k1, c):
    bad = []
    for label, attr, off, kind in WORDS:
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
        if (int(r.u(tm.MO + 0x1d8)[k + 1]) == int(r.u(0xd2c)[k + 1])
                and int(r.u(tm.MO + 0x1d0)[k + 1]) == 0x3c888889):
            tot["matcher", "scale 1/60 and T+0x1d8 = P+0xd2c"] += 1
        tot["matcher", "exact" if not d else "miss"] += 1
        if sites:
            tot["matcher", "flush"] += 1
            for t in sites:
                tot["flush-rule", t.split()[0]] += 1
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
        for name in FREERUN:
            freerun(name, cache, out, tot)
    print("check_trick: %d files" % len(files))
    for g in ("matcher", "flush-rule", "press", "press-id", "entry", "state1", "freerun"):
        row = {k[1]: v for k, v in tot.items() if k[0] == g}
        print("%-8s %s" % (g, ", ".join("%s %d" % kv for kv in sorted(row.items()))))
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
