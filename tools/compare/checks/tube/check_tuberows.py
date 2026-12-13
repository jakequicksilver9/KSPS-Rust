"""Check TUBE.md section 13 (the trick-table rows in the tube) on the recordings.

Groups (pairs N -> N+1, consecutive and live, neither record written):
  rows     static, from kspsOLD.exe and the trick table as the game builds it
           (exe columns + the install's key file, read at run time; nothing of
           it is printed to a tracked path): the rows with flags 0x02 or 0x04
           or type 4, whether the matcher can ever take them (key 1 not 0xff
           and flag 0x400 clear, 0x4f1607/0x4f1615) and whether the recorded
           surfer's list (3) holds them.
  request  record N in 0x4c (mode 7, no crash, G not held, d <= T2, the N/M
           branch not taken): the tube trick started this frame, predicted
           from P+0x1974 of N or, when that is -1, from the trick matcher
           (trick_model.trick_input) run on record N with the step's inputs:
           N+1 in 0x4f with P+0x1990 = the id, or not in 0x4f.
  start    every 0x4c -> 0x4f pair: the words the start writes (P+0x1990 =
           id, P+0x1974 = -1, P+0x1994 = 0, P+0x19a0 = 1, P+0x1814 = id) and
           the clips: clip_id = clip (+ pose when flags 0x40) + X, clip2_id =
           clip2 (+ X for 0x51/0x52), X the offset of 0x4da6a5..0x4da7c9.
  replay   every 0x4f -> 0x4f pair: the clip replayed when the pose index
           changed and flags 0x40 is set (clip + pose + X, 0x4dac57..0x4daca3),
           else clip_id unchanged; P+0x1974 stays -1 (FUN_004f14a0 refuses the
           tube path in 0x4f, 0x4f152f); P+0x1814 stays the trick.
           In 0x4f the matcher (trick_model) is run too: a row it queues there
           must be the running trick, which FUN_004c8e40 drops (0x1827 stays 0).
  drop     every 0x4e pair staying in mode 7: P+0x1974 is -1 at N+1. No recorded
           pair has P+0x1974 >= 0 at N, so this shows a value staying -1; the
           drop itself (0x4daf59..0x4daf67) is asm-only. The same holds for the
           0x4f row "P+0x1974 stays -1"; there the 38 queued frames are the test.
  N/M      the 0x4c arm's N/M request: in zone 9 P+0x1974 = 0x51/0x52 at N+1;
           outside zone 9 the queue count P+0xfe4 grows by one.
  census   the 0x4f runs by trick id and source, how they end, and how often
           the pose index (the balance) or X changed a clip.

Prediction inputs. From record N: state, mode, P+0x1974, P+0x1978, P+0x198c,
P+0x1990, P+0x197c (pose), P+0x1980, stance P+0x1dc, zone, the matcher object
P+0xe2c and the words trick_model reads. The step's own inputs from N+1's
header: h, stick_x, stick_y, buttons. Shipped: BEACHDATA column 7, the trick
table, constants in kspsOLD.exe.
ORACLE-FED (counted in the output): the tube depth d (check_tube's recovery
from N+1's P+0x19c0) in the request group, used only for the d > T2 branch.
In the start group the trick id is N+1's P+0x1990 (the request group predicts
the same id from record N); a start the matcher made in the same frame takes
its clip words from the row's exe columns, as FUN_004f14a0 passes them.

--after-write also scores the pairs whose record N carries WRITTEN (rows
suffixed "[N written]"); check_tube.py never scores them. Ten of the eleven
recorded matcher-started tube tricks begin on such a pair.

Usage: python check_tuberows.py [files...] [--cache DIR] [--detail FILE] [--after-write]
       [--ablate no_x|no_pose]
--ablate no_x drops the clip offset X; no_pose takes the pose index as 0 (what
the balance held at 0 gives in play): the clip rows must then miss.
Default files: check_tube.py's DEFAULT (every recording with a tube record).
Prints at most 40 lines; detail to --detail (default
<worktree>/.superpowers/lane/tuberows_detail.txt).
"""
import collections
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "trick"))
import limits_model as lm  # noqa: E402
import tube_model as tm  # noqa: E402
import check_tube as ct  # noqa: E402
import trick_model as trm  # noqa: E402

LANE = ct.LANE
SURFER = 3                              # the recorded surfer (TRICK.md 2.2)
X_GROUP = (0x47, 0x48, 0x4a, 0x4c)      # 0x4da6b3..0x4da6f7
T_N, T_M = 0x51, 0x52
ABLATE = None    # --ablate no_x (X taken as 0), no_pose (pose index 0: the balance held at 0)


def clip_offset(t1990, t1974, col7, goofy):
    """X, the float local [ESP+0x1c] (0x4da6a5..0x4da7c9): 7 for the four
    rows of X_GROUP when col7 xor goofy; for a goofy stance +1 for 0x51 and
    -1 for 0x52; else 0."""
    if ABLATE == "no_x":
        return 0
    if t1990 in X_GROUP or t1974 in X_GROUP:
        return 7 if bool(col7) != bool(goofy) else 0
    if goofy:
        if t1990 == T_N or t1974 == T_N:
            return 1
        if t1990 == T_M or t1974 == T_M:
            return -1
    return 0


def pose_index(rec, k):
    """trunc(4 * P+0x197c) of record k, negated for a goofy stance (6.1)."""
    if ABLATE == "no_pose":
        return 0
    p = int(tm.consts().pose_k * tm.pf(rec, k, 0x197c))
    return -p if tm.pb(rec, k, 0x1dc) else p


def static_rows(det):
    rows = trm.table()
    lst = trm.surfer_list(SURFER)
    out = collections.Counter()
    for r in rows:
        if not (r.flags & 6 or r.type == 4):
            continue
        never = r.k1 == 0xff or bool(r.flags & 0x400)
        kind = "hold(0x02)" if r.flags & 2 else ("tube(0x04)" if r.flags & 4 else "type4-noflag")
        out["%s rows" % kind] += 1
        if never:
            out["%s never matched" % kind] += 1
        if r.id in lst and not never:
            out["%s matchable, in surfer-3 list" % kind] += 1
        det.append("row %#x flags %#x type %d never %s in_list %s special %s" % (
            r.id, r.flags, r.type, never, r.id in lst, bool(r.flags & 0x80)))
    return out


def matcher_request(trec, k):
    """The tube request the matcher makes in frame k -> k+1, or None.
    trick_model runs FUN_004f1c30 on record k with the step's inputs; its
    FUN_004f14a0 notes the flag-4 tube path."""
    c = trm.Ctx.from_rec(trec, k)
    notes = []
    h = float(trec.hb[k + 1]); sx = float(trec.H[k + 1, 4]); sy = float(trec.H[k + 1, 5])
    trm.trick_input(c, h, sx, sy, int(trec.H[k + 1, 6]), notes)
    for n in notes:
        if n.startswith("flag-4 row"):
            return int(n.split()[2])
    return None


def pairs(rec, after_write):
    """check_tube's pairs; with after_write, also the pairs whose record N
    carries WRITTEN (the coverage recorder wrote a cell before N was taken)
    and N+1 does not. Yields (k, N written)."""
    fl = rec.H[:, 3].astype(int)
    skip = lm.SKIP_FLAGS & ~ct.WRITTEN
    for k in range(len(rec.H) - 1):
        if fl[k] & skip or fl[k + 1] & lm.SKIP_FLAGS or rec.H[k + 1, 0] != rec.H[k, 0] + 1:
            continue
        w = bool(fl[k] & ct.WRITTEN)
        if w and not after_write:
            continue
        yield k, w


def matcher_queued(trec, k):
    """The row the matcher queues in frame k -> k+1 (a 0x4f frame: FUN_004f14a0
    refuses the tube path there, so a flag-4 row goes to the queue), or None."""
    c = trm.Ctx.from_rec(trec, k)
    notes = []
    q, _ = trm.trick_input(c, float(trec.hb[k + 1]), float(trec.H[k + 1, 4]), float(trec.H[k + 1, 5]),
                           int(trec.H[k + 1, 6]), notes)
    return q


def check_file(name, rec, trec, sc, det, census, after_write):
    beach = tm.beach_row(rec.beach)
    col7 = beach["breaks"]
    run = None
    for k, wn in pairs(rec, after_write):
        sfx = " [N written]" if wn else ""
        st, md = int(rec.st[k]), int(rec.md[k])
        st1, md1 = int(rec.st[k + 1]), int(rec.md[k + 1])
        if md != 7:
            continue
        btn = int(rec.H[k + 1, 6])
        t1974, t1990 = tm.pi(rec, k, 0x1974), tm.pi(rec, k, 0x1990)
        goofy = tm.pb(rec, k, 0x1dc)
        pose = pose_index(rec, k)
        # ---- request: N in 0x4c.
        if st == 0x4c and md1 == 7:
            T, _ = tm.thresholds(rec, k + 1)
            d = tm.depth(rec, k, T[2]); sc.c["oracle:d (request group)"] += 1
            free = t1974 == -1 and t1990 == -1
            nm = (btn & tm.BTN_N or btn & tm.BTN_M) and free
            if not (btn & tm.BTN_G or d > T[1] or nm):
                if t1974 >= 0:
                    pid, src = t1974, "handler (P+0x1974 of N)"
                else:
                    pid, src = matcher_request(trec, k), "matcher (same frame)"
                rid = tm.pi(rec, k + 1, 0x1990) if st1 == 0x4f else None
                good = (pid is None and st1 != 0x4f) or (pid is not None and st1 == 0x4f and rid == pid)
                sc.ok("request" + sfx, good)
                if pid is not None:
                    sc.ok("request start" + sfx, good)
                    sc.c["request source: " + src] += 1
                if not good:
                    det.append("%s %d request pred %s rec %#x id %s" % (name, k, pid, st1, rid))
            elif nm:
                sc.c["N/M branch (request only)" + sfx] += 1
                if tm.pi(rec, k, 0xdb4) != 9:
                    # FUN_004f14a0 outside zone 9: the queue path (count P+0xfe4 + 1)
                    sc.ok("N/M outside zone 9 queues" + sfx,
                          tm.pi(rec, k + 1, 0xfe4) == tm.pi(rec, k, 0xfe4) + 1)
                else:
                    sc.ok("N/M in zone 9: P+0x1974 = row" + sfx,
                          tm.pi(rec, k + 1, 0x1974) == (T_N if btn & tm.BTN_N else T_M))
        # ---- 0x4e drops a pending request (0x4daf59..0x4daf67).
        if st == 0x4e and md1 == 7:
            sc.ok("0x4e: P+0x1974 = -1 at N+1" + sfx, tm.pi(rec, k + 1, 0x1974) == -1)
        # ---- start: 0x4c -> 0x4f.
        if st == 0x4c and st1 == 0x4f and md1 == 7:
            tid = tm.pi(rec, k + 1, 0x1990)
            src = "handler" if t1974 >= 0 else "matcher"
            if t1974 >= 0:
                clip, clip2 = tm.pi(rec, k, 0x1978), tm.pi(rec, k, 0x198c)
            else:
                # FUN_004f14a0 passes the row's exe columns +4, +8 to FUN_004da580.
                row = trm.table()[tid]
                clip, clip2 = row.clip, row.clip2
                sc.ok("matcher start: P+0x1978/0x198c = row columns" + sfx,
                      (tm.pi(rec, k + 1, 0x1978), tm.pi(rec, k + 1, 0x198c)) == (clip, clip2))
            fl = tm.consts().trick_flags(tid)
            X = clip_offset(t1990, tid, col7, goofy)
            pc = clip + (pose if fl & 0x40 else 0) + X
            pc2 = clip2 + X if tid in (T_N, T_M) else clip2
            c1, c21 = int(rec.h16(0x210)[k + 1]), int(rec.h16(0x216)[k + 1])
            words = (tm.pi(rec, k + 1, 0x1974) == -1 and abs(tm.pf(rec, k + 1, 0x1994)) == 0.0
                     and tm.pb(rec, k + 1, 0x19a0) == 1 and tm.pi(rec, k + 1, 0x1814) == tid)
            sc.ok("start words" + sfx, words)
            sc.ok("start clip" + sfx, c1 == pc)
            sc.ok("start clip2" + sfx, c21 == pc2)
            # the port's clip2 for 0x51/0x52 (the first clip again), for the record
            if tid in (T_N, T_M):
                sc.ok("start clip2 = clip (port today)" + sfx, c21 == pc)
            if pose and fl & 0x40:
                sc.c["census: start clip moved by the pose (balance)"] += 1
            if X:
                sc.c["census: start clip moved by X"] += 1
            census[(tid, src + sfx)] += 1
            det.append("%s %d start %#x by %s clip %d/%d pred %d/%d pose %d X %d words %s" % (
                name, k, tid, src, c1, c21, pc, pc2, pose, X, words))
            run = [name, k, tid, 0]
        # ---- replay: 0x4f -> 0x4f.
        if st == 0x4f and st1 == 0x4f and md1 == 7:
            fl = tm.consts().trick_flags(t1990) if t1990 >= 0 else 0
            X = clip_offset(t1990, t1974, col7, goofy)
            c0, c1 = int(rec.h16(0x210)[k]), int(rec.h16(0x210)[k + 1])
            if pose != tm.pi(rec, k, 0x1980) and fl & 0x40:
                pc = tm.pi(rec, k, 0x1978) + pose + X
                sc.ok("replay clip (pose changed)" + sfx, c1 == pc)
                sc.c["census: replays (pose changed, flags 0x40)"] += 1
            else:
                pc = c0
                sc.ok("replay clip (unchanged)" + sfx, c1 == pc)
            if c1 != pc:
                det.append("%s %d replay %#x clip %d pred %d pose %d" % (name, k, t1990, c1, pc, pose))
            sc.ok("0x4f: P+0x1974 stays -1" + sfx, tm.pi(rec, k + 1, 0x1974) == -1)
            q = matcher_queued(trec, k)
            if q is not None:
                sc.c["census: rows the matcher queues in 0x4f"] += 1
                # FUN_004c8e40 drops a request equal to P+0x1814 (the running trick)
                sc.ok("0x4f: queued row = running trick, 0x1827 not set" + sfx,
                      q == t1990 and not tm.pb(rec, k + 1, 0x1827))
            sc.ok("0x4f: P+0x1814 = trick" + sfx, tm.pi(rec, k + 1, 0x1814) == t1990)
            if tm.pb(rec, k + 1, 0x1827) and not tm.pb(rec, k, 0x1827):
                sc.c["census: request word 0x1827 set during 0x4f"] += 1
                det.append("%s %d 0x4f request 0x181c %#x" % (name, k, tm.pi(rec, k + 1, 0x181c)))
            if run:
                run[3] += 1
        if st == 0x4f and st1 != 0x4f and run:
            sc.c["census: 0x4f end -> %#x/%d" % (st1, md1)] += 1
            det.append("%s run from %d trick %#x len %d ends %#x/%d" % (run[0], run[1], run[2], run[3] + 1, st1, md1))
            run = None


def main(argv):
    global ABLATE
    files, cache, detail = [], os.path.join(LANE, "cache"), os.path.join(LANE, "tuberows_detail.txt")
    after_write = False
    it = iter(argv)
    for a in it:
        if a == "--cache": cache = next(it)
        elif a == "--detail": detail = next(it)
        elif a == "--after-write": after_write = True
        elif a == "--ablate": ABLATE = next(it)
        else: files.append(a)
    files = files or ct.DEFAULT
    os.makedirs(LANE, exist_ok=True)
    sc = ct.Score(); det = []; census = collections.Counter()
    rows = static_rows(det)
    for name in files:
        path = os.path.join(lm.SNAPS, name + ".snap")
        rec = lm.load(path, cache)
        trec = trm.load(path, cache)
        check_file(name, rec, trec, sc, det, census, after_write)
    with open(detail, "w") as f:
        f.write("\n".join(det) + "\n")
    out = ["check_tuberows: %d files%s%s" % (len(files), ", after-write" if after_write else "",
                                            ", ABLATED " + ABLATE if ABLATE else "")]
    for key in sorted(rows):
        out.append("  rows: %s: %d" % (key, rows[key]))
    keys = ["request", "request start", "start words", "matcher start: P+0x1978/0x198c = row columns",
            "start clip", "start clip2",
            "start clip2 = clip (port today)", "replay clip (pose changed)", "replay clip (unchanged)",
            "0x4f: P+0x1974 stays -1", "0x4f: P+0x1814 = trick",
            "0x4f: queued row = running trick, 0x1827 not set", "0x4e: P+0x1974 = -1 at N+1",
            "N/M in zone 9: P+0x1974 = row", "N/M outside zone 9 queues"]
    for key in keys + [x + " [N written]" for x in keys]:
        g, n = sc.rate(key)
        if n:
            out.append("  %-34s %6d / %6d  %6.2f %%" % (key, g, n, 100.0 * g / n))
    starts = ", ".join("%#x %s %d" % (t, s, n) for (t, s), n in sorted(census.items()))
    out.append("  starts by id: " + starts)
    for key in sorted(k for k in sc.c if not k.endswith(":ok") and not k.endswith(":bad")):
        out.append("  %s: %d" % (key, sc.c[key]))
    out.append("detail: %s" % detail)
    print("\n".join(out[:40]))


if __name__ == "__main__":
    main(sys.argv[1:])
