"""Check FACETRICK.md on the recordings.

Groups (pairs N -> N+1: consecutive frames, both records live, no demo):

  dispatch  record N in mode 2, its state not one of this family's, and a
            request pending when the mode-2 prologue runs (0x1827 after the
            matcher of this frame, run by trick_model from record N plus the
            step's inputs): FUN_004cf440's outcome (drop, 0x2e and the state
            it picks, 0x5f, untouched) against record N+1's state and request
            words.
  negative  every other mode-2 pair with N outside the family: N+1 must not
            be in the family (no face state without a request).
  arms      record N in a family state (0x14, 0x17..0x1b, 0x35, 0x38..0x3c,
            0x42..0x46, 0x5f): the state the arm leaves (stay, or the chain
            out), and the words it writes.
  freerun   each trial of the plan7_face_* recordings (trial starts from the
            .log), from its first record: the matcher object, the request
            words and the family's states and words carried forward with
            recorded inputs only; the clip timer is the model's own.

Prediction inputs, record N: the matcher object and trick words (TRICK.md),
state, base, mode, mode_copy, airborne 0x454, break 0x474/0x478, zone 0xdb4,
clip_alt 0x190c, body position z (+0x28), momentum and mass, node2 rows 0
and 2 and translation, the axis P+0xe0c, track 0 of the timers region
(FUN_004cd070). The step's own inputs, record N+1: stick_x, stick_y,
buttons, the body step h, and the wave markers 0x28/0x2b (wave2; the wave
ticks before the rider, PRIMER). ORACLE-FED reads (record N+1), named where
they are used: the other families' transitions that pre-empt this family in
the same frame (the F-release jump to 0xe, 0x58, 0x24, a crash), and the
state the chain reaches after it leaves the family (another family's arm).
RECORD-FED in the free run: the clip length (the track's `end` for the
model's clip id, install data read from the recording at run time), and the
words other families own, re-read from each record.

Usage: python check_facetrick.py [files...] [--cache DIR] [--detail FILE]
Default files: every recording under captures/compare and captures/compare/snap.
Prints at most 40 lines; detail to --detail (default .superpowers/lane/facetrick_detail.txt).
"""
import collections
import glob
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "trick"))
import facetrick_model as fm  # noqa: E402
import check_trick as ct  # noqa: E402

tm = fm.tm
f32 = np.float32
REPO = tm.REPO
LANE = os.path.join(REPO, ".superpowers", "lane")
CAP = os.path.join(tm.lm.dataroot.captures(), "compare")

REQ = (("0x1814", "cur", 0x1814, "i"), ("0x1818", "evl", 0x1818, "i"), ("0x181c", "req", 0x181c, "i"),
       ("0x1827", "pend", 0x1827, "b"), ("0x15d8", "f20", 0x15d8, "b"), ("0x1824", "f1824", 0x1824, "b"),
       ("0x1913", "f1913", 0x1913, "b"))
ARM = (("base", "base", 0x30, "i"), ("0xdd4", "man", 0xdd4, "i"), ("clip", "clip", 0x210, "h"),
       ("clip2", "clip2", 0x216, "h"), ("0x50", "w50", 0x50, "i"), ("0x3c", "w3c", 0x3c, "i"),
       ("0x1828", "in1", 0x1828, "b"))
# N+1 states whose arms (or entries) write request words themselves: the
# F-turn/rail-grab first passes (FUN_004c8ec0), 0xe (FUN_004cd4a0, FUN_004c8f00),
# 0xf (FUN_004c8f00), 0x57 (FUN_004cdc80), 0x58 (0x4cfdb0), 0x24, a crash.
OTHER_WRITERS = {0x29, 0x2a, 0x2b, 0x2c, 0xe, 0xf, 0x57, 0x58, 0x24, 0x54, 0x48, 0x47}


def word(r, x, k, off, kind):
    if off in (0x1913, 0xdd4, 0x50, 0x3c):
        v = {"i": x.i, "b": x.b}[kind](off)[k]
    else:
        v = {"i": r.i, "b": r.b, "f": r.f, "h": r.h16}[kind](off)[k]
    return int(v)


def diff(r, x, k1, c, words):
    out = []
    for lab, attr, off, kind in words:
        a, b = getattr(c, attr), word(r, x, k1, off, kind)
        if a != b:
            out.append("%s %s/%s" % (lab, a, b))
    return out


def track_end(tr):
    return tm.lm.clip_finished(tr)


def rec_clip_end(r, k):
    tr = r.track(k)
    return lambda c, fr: tm.lm.clip_finished(tr)


def begin(r, x, k, notes):
    """Record N's context after the matcher and the driver's clears."""
    c = fm.ctx(r, x, k)
    H = r.H[k + 1]
    tm.trick_input(c, f32(r.hb[k + 1]), H[4], H[5], H[6], notes)
    c.in1 = 0; c.f1824 = 0; c.f1913 = 0                 # 0x4d6f5d..0x4d6f6b
    return c


def pre_empted(r, k):
    """Another family's step that runs before FUN_004cf440 or ends the frame
    first, read from N+1 (ORACLE-FED): (tag, stores) or None."""
    s0, s1, m1 = int(r.st[k]), int(r.st[k + 1]), int(r.md[k + 1])
    if s1 == 0xe and s0 != 0xe:
        return "F-release jump 0xe (TAKEOFF.md 5.3)", ("cd4a0",)
    if m1 == 3:
        return "crash", ("c8f10",)
    if s1 == 0x58 and s0 != 0x58:
        return "0x58", ("pend", "f20", "c8f00")
    if s1 == 0x24 and s0 != 0x24:
        return "0x24", ("pend", "f20")
    return None


def run_file(path, cache, out, tot):
    name = os.path.splitext(os.path.basename(path))[0]
    r = tm.load(path, cache)
    x = fm.load_x(path, cache)
    beach = None
    try:
        beach = tm.lm.beach_constants(r.beach) if r.beach else None
    except KeyError:
        pass
    n = len(r.H)
    for k in range(n - 1):
        if not r.pair_ok(k) or int(r.md[k]) != 2:
            continue
        s0, s1 = int(r.st[k]), int(r.st[k + 1])
        notes = []
        if s0 in fm.FAMILY:
            arms(r, x, k, beach, name, out, tot)
            continue
        if ct.mode2_prologue(r, k):
            continue                      # the mode-change first pass flushes (TRICK.md R2)
        c = begin(r, x, k, notes)
        if not c.pend:
            tot["negative", "pairs"] += 1
            if s1 in fm.FAMILY:
                tot["negative", "MISS: family state with no request"] += 1
                out.write("NEG %s %d: 0x%x -> 0x%x\n" % (name, k, s0, s1))
            continue
        # a request reaches the prologue
        tot["dispatch", "pairs"] += 1
        pe = pre_empted(r, k)
        if pe:
            tot["dispatch", "pre-empted by " + pe[0] + " (ORACLE-FED)"] += 1
            continue
        fr = fm.Frame(r, x, k, beach)
        if np.isnan(fr.m2b):
            tot["dispatch", "no wave2 (marker 0x2b unknown)"] += 1
            continue
        rq = c.req
        outc, st = fm.mode2_frame(c, fr, rec_clip_end(r, k), notes)
        kind = ("0x2e" if any("-> 0x2e" in t for t in notes) else
                "0x5f" if any("-> 0x5f" in t for t in notes) else
                "drop" if any("dropped" in t for t in notes) else
                "0x47 takes it" if any("-> 0x48" in t for t in notes) else "untouched")
        tot["dispatch", "request %d: %s" % (rq, kind)] += 1
        ok_state = (st == s1) if outc == "done" else (s1 not in fm.FAMILY)
        bad = [] if ok_state else ["state 0x%x/0x%x" % (st if st is not None else -1, s1)]
        if kind == "untouched" and s1 != s0:
            # the request is left for the next state's family (0x47 -> 0x48
            # takes request 0x15, LIMITS.md): its words are not scored here
            tot["dispatch", "untouched, next state another family's (words not scored)"] += 1
        elif s1 not in OTHER_WRITERS:
            bad += diff(r, x, k + 1, c, REQ)
            if outc == "done":
                bad += diff(r, x, k + 1, c, ARM)
        tot["dispatch", "scored"] += 1
        tot["dispatch", "ok" if not bad else "MISS"] += 1
        out.write("DISPATCH %s %d req %d %s -> %s 0x%x (rec 0x%x) %s | %s\n" % (
            name, k, rq, kind, outc, st, s1, "; ".join(bad) or "ok", "; ".join(notes)))


def arms(r, x, k, beach, name, out, tot):
    notes = []
    s0, s1 = int(r.st[k]), int(r.st[k + 1])
    c = begin(r, x, k, notes)
    tot["arms", "pairs"] += 1
    pe = pre_empted(r, k)
    if pe:
        tot["arms", "pre-empted by " + pe[0] + " (ORACLE-FED)"] += 1
        return
    fr = fm.Frame(r, x, k, beach)
    if np.isnan(fr.m2b):
        fr.m2b = f32(np.inf)
    outc, st = fm.mode2_frame(c, fr, rec_clip_end(r, k), notes)
    if outc == "done":
        ok = st == s1
        tag = "stay 0x%x" % st if st == s0 else "0x%x -> 0x%x" % (s0, st)
    else:
        ok = s1 not in fm.FAMILY
        tag = "0x%x -> chain 0x%x (rec 0x%x, ORACLE-FED)" % (s0, st, s1)
        tot["arms-chain", "0x%x via 0x%x -> rec 0x%x" % (s0, st, s1)] += 1
    bad = [] if ok else ["state"]
    if s1 not in OTHER_WRITERS:
        bad += diff(r, x, k + 1, c, REQ)
        if outc == "done":
            bad += diff(r, x, k + 1, c, ARM)
    tot["arms", "ok" if not bad else "MISS"] += 1
    if outc == "done" and st == s0:
        tot["arms", "stays"] += 1
    else:
        tot["arms", "leaves"] += 1
    if bad or st != s0:
        out.write("ARM %s %d %s %s | %s\n" % (name, k, tag, "; ".join(bad) or "ok", "; ".join(notes)))


# ---------------------------------------------------------------------------
# The free run

def trial_starts(name, r):
    log = os.path.join(CAP, name + ".log")
    starts = []
    if os.path.exists(log):
        for line in open(log):
            if line.startswith("trial ") and ": rec " in line:
                starts.append(int(line.split(": rec ", 1)[1].split()[0]))
    if not starts:
        starts = [0] + [k for k in range(1, len(r.H)) if r.H[k, 0] != r.H[k - 1, 0] + 1]
    return sorted(set(starts))


def clip_ends(r):
    """clip id -> the track's end, from the recording (install data, run time)."""
    m = {}
    clips = r.h16(0x210)
    for k in range(len(r.H)):
        tr = r.track(k)
        if tr is not None and int(clips[k]) not in m:
            m[int(clips[k])] = tr["end"]
    return m


class Timer:
    """The model's channel-0 clip: time and elapsed since FUN_004ccc70."""

    def __init__(s, cid, end, blend):
        s.cid, s.end, s.blend = cid, end, f32(blend)
        s.t = f32(0); s.el = f32(0)

    def finished(s):
        if s.end is None:
            return False
        if s.t < s.end:
            return False
        return not (s.el < s.blend)


def freerun(path, cache, out, tot):
    name = os.path.splitext(os.path.basename(path))[0]
    r = tm.load(path, cache)
    x = fm.load_x(path, cache)
    beach = tm.lm.beach_constants(r.beach) if r.beach else None
    ends = clip_ends(r)
    starts = trial_starts(name, r) + [len(r.H)]
    for a, b in zip(starts[:-1], starts[1:]):
        # the trial's first live pair (the start record is the one the live
        # lane wrote, flagged WRITTEN)
        a = next((k for k in range(a, b - 1) if r.pair_ok(k)), b)
        if a >= b - 1:
            continue
        c = fm.ctx(r, x, a)
        timer = None
        first = {}
        entered = []; rec_entered = []; exited = []; rec_exited = []
        nfr = 0
        for k in range(a, b - 1):
            if not r.pair_ok(k):
                break
            # words other families own: from record k (RECORD-FED)
            rk = fm.ctx(r, x, k)
            for attr in ("mode", "mode_copy", "air", "zone", "alt", "brk", "brk_mode", "surfer",
                         "bonus", "f45d", "f460", "f461", "f462", "d6c", "d78", "stance"):
                setattr(c, attr, getattr(rk, attr))
            inside = c.state in fm.FAMILY
            if not inside:
                for attr in ("state", "base", "clip", "clip2", "man", "w50", "w3c", "in1", "s15c8"):
                    setattr(c, attr, getattr(rk, attr))
                timer = None
            c.clip_new = False
            before = c.state
            notes = []
            H = r.H[k + 1]; h = f32(r.hb[k + 1])
            tm.trick_input(c, h, H[4], H[5], H[6], notes)
            c.in1 = 0; c.f1824 = 0; c.f1913 = 0
            s1 = int(r.st[k + 1])
            fr = fm.Frame(r, x, k, beach)
            if np.isnan(fr.m2b):
                fr.m2b = f32(np.inf)
            pe = pre_empted(r, k)
            if c.mode != 2 or pe:
                # another family's frame: its stores (TRICK.md 4) from N+1's transition
                ct.clears(r, k, c)
                nxt = s1; outc = "other"
            else:
                if ct.mode2_prologue(r, k):
                    c.m.flush(); c.pend = 0; c.f20 = 0
                was = c.state

                def clip_end(cc, ff):
                    if timer is None or timer.cid != cc.clip:
                        return tm.lm.clip_finished(r.track(k))     # not the model's clip
                    return timer.finished()
                outc, nxt = fm.mode2_frame(c, fr, clip_end, notes)
                if outc != "done":
                    nxt = s1                        # another family decides (ORACLE-FED chain)
                if was not in fm.FAMILY and nxt in fm.FAMILY:
                    entered.append(k + 1)
            if ct.flush_sites(r, k) and outc == "other":
                c.m.flush()
            # the clip the model plays: timer, advanced after the board update
            if outc == "done" and nxt in fm.FAMILY:
                if c.clip_new or timer is None or timer.cid != c.clip:
                    blend = 0.3 if nxt in fm.RECOV or nxt == 0x5f else (
                        0.2 if nxt in (0x14, 0x35) else 0.1)
                    timer = Timer(c.clip, ends.get(c.clip), blend)
                timer.t = f32(timer.t + h); timer.el = f32(timer.el + h)
            else:
                timer = None
            if s1 in fm.FAMILY and int(r.st[k]) not in fm.FAMILY:
                rec_entered.append(k + 1)
            if s1 not in fm.FAMILY and int(r.st[k]) in fm.FAMILY:
                rec_exited.append(k + 1)
            if before in fm.FAMILY and nxt not in fm.FAMILY:
                exited.append(k + 1)
            c.state = nxt
            nfr += 1
            fields = []
            m1 = tm.Matcher.from_bytes(r.pbytes(k + 1, tm.MO, 0x1dc))
            fields += ["matcher." + f for f in c.m.diff(m1)]
            if (nxt in fm.FAMILY or s1 in fm.FAMILY) and nxt != s1:
                fields.append("state")
            wd = [w.split(" ")[0] for w in diff(r, x, k + 1, c, REQ)]
            if wd and nxt not in fm.FAMILY and s1 not in fm.FAMILY and not any(
                    t.startswith("cf440") for t in notes):
                # another family's arm wrote them (0x47/0x48, mode 5, F-turn
                # first passes, ...): re-read from N+1 (RECORD-FED)
                for lab, attr, off, kind in REQ:
                    setattr(c, attr, word(r, x, k + 1, off, kind))
                tot["freerun", "request words re-read after another family's frame"] += 1
                wd = []
            fields += wd
            if nxt in fm.FAMILY and s1 == nxt:
                fields += [w.split(" ")[0] for w in diff(r, x, k + 1, c, ARM)]
            for fld in fields:
                first.setdefault(fld, k + 1)
        tot["freerun", "trials"] += 1
        tot["freerun", "frames"] += nfr
        tot["freerun", "clean" if not first else "diverged"] += 1
        tot["freerun", "entries same frame" if entered == rec_entered else "entries differ"] += 1
        tot["freerun", "family entries"] += len(rec_entered)
        tot["freerun", "exits same frame" if exited == rec_exited else "exits differ"] += 1
        tot["freerun", "family exits"] += len(rec_exited)
        out.write("FREERUN %s [%d,%d) frames %d entries pred %s rec %s first misses %s\n" % (
            name, a, b, nfr, entered, rec_entered, sorted(first.items(), key=lambda t: t[1])[:10]))
        for fld in first:
            tot["freerun-miss", fld] += 1


def main():
    args = sys.argv[1:]
    cache = os.path.join(LANE, "cache")
    detail = os.path.join(LANE, "facetrick_detail.txt")
    if "--cache" in args:
        i = args.index("--cache"); cache = args[i + 1]; del args[i:i + 2]
    if "--detail" in args:
        i = args.index("--detail"); detail = args[i + 1]; del args[i:i + 2]
    files = args or (sorted(glob.glob(os.path.join(CAP, "*.snap")))
                     + sorted(glob.glob(os.path.join(tm.lm.SNAPS, "*.snap"))))
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    tot = collections.Counter()
    with open(detail, "w") as out:
        out.write("two- and three-key rows (install data, run time only):\n")
        for rid, ks, win, ty, fl in fm.key_names():
            out.write("  row %d keys %s window %d type %d flags %#x\n" % (rid, ",".join(ks), win, ty, fl))
        for p in files:
            run_file(p, cache, out, tot)
            tot["files"] += 1
        for p in files:
            if os.path.basename(p).startswith("plan7_face_"):
                freerun(p, cache, out, tot)
    lines = ["files %d" % tot["files"]]
    for grp in ("dispatch", "negative", "arms", "arms-chain", "freerun", "freerun-miss"):
        items = sorted((k[1], v) for k, v in tot.items() if isinstance(k, tuple) and k[0] == grp)
        if items:
            lines.append("%s: %s" % (grp, ", ".join("%s %d" % kv for kv in items)))
    print("\n".join(lines[:40]))


if __name__ == "__main__":
    main()
