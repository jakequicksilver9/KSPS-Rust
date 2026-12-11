"""Check SCORE.md on the recordings: the special meter and the score
object's in-player words, record N -> N+1.

The player region (0x2000 bytes) already holds the meter object
(P+0x1568..0x1594) and the score object's fixed part (P+0x1008..0x120c);
only the combo's entries (heap lists behind P+0x11c8) are not recorded.

Inputs, by source:
  record N      the meter's words (value 0x1570, full 0x1574, clocks 0x1578
                and 0x158c, event count 0x1584, window 0x1588, perfect
                landings 0x1590); the session trick counts P+0x101c + 4 id;
                the mouth band S+0x1e4 (P+0x11ec, written by record N's board
                update and read by record N+1's trick events).
  step          h (body+0x80 of record N+1: the step's own value).
  record N+1    surface P+0xfc, mode, state, P+0x1814/0x1974/0x1990 (the
                running trick, FUN_004d6170): the frame's own end-of-frame
                words, which the meter update reads after the state machine.
                ORACLE-FED: the number of code-4 events in the frame (from
                the event count 0x1584), which trick rows were added (from
                the session counts), whether a fill reached 1 (the full byte),
                a crash recognised by the value dropping to 0, and the banks
                (seen as a change of S+4 / S+0x1ec): the events themselves
                are the state machine's, which this checker does not run.
                The lip band and an event's id are not recorded: the checker
                keeps every combo the fills allow, and a bank's points pick
                among them (counted as "told the combo apart").
  install       the tuning file (SYSTEM.ST2, read at run time) and the trick
                table's points (TRICKDATA); the beach's wave letters (.BEACH).

Checks:
  identity   M+0x14 == P+0xfc, busy byte rule, S+0x1dc == P+0xfc (N+1).
  window     event count and window (0x1584, 0x1588) bit-exact from N.
  drain      value, full, clocks bit-exact on pairs with no fill.
  fills      each fill explained: a trick row's points (entry_points) or an
             event's points (the event table), x the wave letter / divisor;
             holds, half-turns, F-turns, lip writes, landing classes.
  banks      the total S+4 is the last combo (free surf assigns, not adds);
             each bank's cause and points (combo_points) on the tracked combo;
             a bail lowers the session count of each trick in the combo.
  gate       records with the meter full, state 0x5f, a flag-0x80 request.

Usage: python check_score.py [names...] [--cache DIR] [--detail FILE] [--trace A-B]
Default: the gameplay recordings in the snap directory (no demos) and the
plan5..7 recordings beside it. Prints at most 40 lines.
"""
import collections
import glob
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, CHECKS)
sys.path.insert(0, os.path.dirname(CHECKS))                   # tools/compare
sys.path.insert(0, os.path.dirname(os.path.dirname(CHECKS)))  # tools
sys.path.insert(0, os.path.join(CHECKS, "trick"))
sys.path.insert(0, os.path.join(CHECKS, "timeline"))
import dataroot  # noqa: E402
import snapshot  # noqa: E402
import score_model as sm  # noqa: E402
import trick_model as tm  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(CHECKS)))
f32 = np.float32
PSIZE = 0x1a54
SKIP = snapshot.NO_RIDER | snapshot.PAUSED | snapshot.WRITTEN | snapshot.DEMO
NOT_GAMEPLAY = ("fm_demo", "nullrider", "selftest", "keys", "death")


TRACE = None        # (first, end) record numbers: write every allowed fill to the detail


def default_names():
    snaps = dataroot.snap_dir()
    out = [p for p in sorted(glob.glob(os.path.join(snaps, "*.snap")))
           if os.path.getsize(p) > 1 << 20 and not os.path.basename(p).startswith(NOT_GAMEPLAY)]
    out += sorted(glob.glob(os.path.join(os.path.dirname(snaps), "plan[5-7]_*.snap")))
    return out


def load(path, cache):
    """Header columns, player bytes, h (body+0x80), rw_wave (wave word 8)."""
    stem = os.path.splitext(os.path.basename(path))[0]
    cp = os.path.join(cache, "score_" + stem + ".npz")
    if os.path.exists(cp):
        d = dict(np.load(cp, allow_pickle=False))
        d["beach"] = str(d["beach"])
        return d
    header, recs = snapshot.read(path)
    H, P, h, rw = [], [], [], []
    for r in recs:
        H.append((r.frame, r.flags, r.buttons))
        g = r.regions
        if not g or "player" not in g:
            P.append(bytes(PSIZE)); h.append(0.0); rw.append(-1); continue
        P.append(g["player"][:PSIZE])
        b = g.get("body", b"")
        h.append(np.frombuffer(b[0x80:0x84], np.float32)[0] if len(b) >= 0x84 else 0.0)
        w = g.get("wave", b"")
        rw.append(int.from_bytes(w[32:36], "little") if len(w) >= 36 else -1)
    d = dict(H=np.array(H, np.int64), P=np.frombuffer(b"".join(P), np.uint8).reshape(len(P), PSIZE),
             h=np.array(h, np.float32), rw=np.array(rw, np.int64), beach=header.get("beach", ""))
    os.makedirs(cache, exist_ok=True)
    np.savez(cp, **d)
    return d


_LETTERS = {}


def letters(beach):
    """The wave letters of the beach's .BEACH rows (column 2), install data."""
    if beach not in _LETTERS:
        import timeline_model as tl
        try:
            b = tl._stash_files(dataroot.game(), [beach + ".BEACH"]).get(beach.upper() + ".BEACH")
        except Exception:
            b = None
        rows = [l.split("//")[0].split() for l in (b or "").splitlines()]
        _LETTERS[beach] = [r[1] for r in rows if r[:1] == ["wave"]]
    return _LETTERS[beach]


def col(P, o, t):
    return P[:, o:o + 4].copy().view(t)[:, 0]


class Tally:
    def __init__(s):
        s.c = collections.Counter()
        s.bad = collections.defaultdict(list)
        s.files = collections.Counter()

    def ok(s, key, good, note=None):
        s.c[key + (" ok" if good else " bad")] += 1
        if not good and note is not None:
            s.files[(key, note.split()[0])] += 1
        if not good and note is not None and len(s.bad[key]) < 40:
            s.bad[key].append(note)


def grade_class(g):
    """S's landing handler (0x4f3db6..0x4f3e18): class and fakie from the grade."""
    q = 1
    if g & 1:
        q = 0
    if g & 2:
        q = 2
    if g & 4:
        q = 3
    return q, bool(g & 0x10)


def latest(combo, test):
    """FUN_004f4570/46a0's search: the newest entry passing test, newest chain first."""
    for c in reversed(combo):
        for e in reversed(c.entries):
            if test(e):
                return e
    return None


def show(combo):
    """A combo, short: per chain (n, land, flags, [(kind, id, pos, hold, n, lip)])."""
    return [(c.n, c.land, c.flags, [(e.kind, e.rid if e.pts is None else e.pts, round(float(e.pos), 2),
                                     round(float(e.hold), 2), e.n, float(e.lip)) for e in c.entries])
            for c in combo]


def apply_ops(combo, ops, rows, wave, cap):
    """Run ops on a copy of the combo; returns (combo', fill) where fill sums
    each call's positive change of the meter value (FUN_004f6d20)."""
    cb = [c.copy() for c in combo]
    fill = np.float64(0)
    v = sm.meter_value(cb, rows, wave)
    for op in ops:
        kind = op[0]
        tail = cb[-1]
        if kind == "add":
            _, r, pos, prior = op
            incombo = sum(1 for c in cb for e in c.entries if e.kind == 0 and e.rid == r)
            fl = 2 if (incombo >= cap and not rows[r].flags & 0x3000) else 0
            if len(tail.entries) >= 0x40:
                continue
            tail.entries.append(sm.Entry(0, r, pos, prior, fl))
        elif kind == "event":
            _, pts = op
            tail.entries.append(sm.Entry(1, -1, pts=pts))
        elif kind == "lip":
            e = latest(cb, lambda e: e.kind == 0)
            if e is None:
                continue
            e.lip = op[1]
        elif kind == "holdA":
            e = latest(cb, lambda e: e.kind == 0)
            if e is None:
                continue
            e.hold = f32(e.hold + op[1])
        elif kind == "holdB":
            e = latest(cb, lambda e: e.kind == 0 and rows[e.rid].flags & 0x1000)
            if e is None:
                continue
            e.hold = f32(e.hold + op[1])
        elif kind == "turn":
            # FUN_004f46a0(10, ftol(A / pi), 0): the F-turn awards (0x4d13f2,
            # 0x4d15a6, 0x4d17f2) set the newest trick entry's E+0x10
            e = latest(cb, lambda e: e.kind == 0)
            if e is None:
                continue
            e.n = op[1]
        elif kind == "half":
            # FUN_004f4790(9, 1) (FUN_004aeed0: one half-turn per pi of yaw).
            # On a chain with no entry, the first half-turn adds row 0x11 (or
            # 0x12 with chain flag 4) through FUN_004f3fc0, which fills the
            # meter by its own change; FUN_004f4790 then adds its own
            # after - before, which holds the same change: the auto row's
            # share counts twice (0x4f47aa, 0x4f47ec / 0x4f47fb, 0x4f486d..0x4f487f).
            _, pos, auto = op
            tail.n += 1
            if not tail.entries and tail.n > 0:
                if auto is None:
                    return cb, np.float64(-1)        # the count shows no auto row
                r, prior = auto
                if r == 0x12:
                    tail.flags |= 4
                tail.entries.append(sm.Entry(0, r, pos, prior, 0))
                v1 = sm.meter_value(cb, rows, wave)
                d = np.float64(f32(v1 - v))
                if d > 0:
                    fill += d + d
                v = v1
                continue
        elif kind == "land":
            _, q, fakie = op
            tail.land = q
            if fakie:
                tail.flags |= 2
        elif kind == "flag":
            tail.flags |= op[1]
        v1 = sm.meter_value(cb, rows, wave)
        d = np.float64(f32(v1 - v))
        if d > 0:
            fill += d
        v = v1
    return cb, fill


def run(name, d, T, det, rows):
    P = d["P"]; H = d["H"]; h = d["h"]; rw = d["rw"]; beach = d["beach"]
    lets = letters(beach)
    fc = col(P, sm.SURFACE, np.int32); md = col(P, sm.MODE, np.uint32); st = col(P, sm.STATE, np.uint32)
    cnt = P[:, 0x101c:0x101c + 0x5f * 4].copy().view(np.int32)
    tot = col(P, sm.S + 4, np.int32); last = col(P, sm.S + 0x1ec, np.int32)
    s1dc = col(P, sm.S + 0x1dc, np.int32); mouth = col(P, sm.S + 0x1e4, np.float32)
    grade = col(P, 0xd9c, np.int32)
    req = col(P, 0x181c, np.int32)
    rf = lambda i: rows[i].flags if 0 <= i < len(rows) else 0
    c = sm.consts()
    cap = c["repeat_cap"]
    # The combo is known up to choices the meter cannot show (a write that
    # lowers the value adds nothing): cands holds every combo the fills allow
    # (list of lists of sm.Chain); None = not known (after a write).
    cands = None
    # After a write (a WRITTEN record) the game's combo is not the one the
    # record shows (the write restores the chain list head and count, not the
    # heap): banks after it score an older combo (open question, report).
    # A bank miss is counted apart ("stale") while no bank since the last
    # write has matched the tracked combo (a bail also ends the state).
    stale = False
    for N in range(len(P) - 1):
        a, b = N, N + 1
        if (H[a, 1] & SKIP) or (H[b, 1] & SKIP) or H[b, 0] != H[a, 0] + 1:
            cands = None
            stale = stale or bool((H[a, 1] | H[b, 1]) & snapshot.WRITTEN)
            continue
        T.c["pairs"] += 1
        # gate words, every live record
        T.c["full records"] += int(P[b, sm.M + 0xc] != 0)
        if P[b, sm.M + 0xc]:
            T.files[("full records", name)] += 1
        T.c["state 0x5f records"] += int(st[b] == 0x5f)
        T.c["flag-0x80 requests"] += int(0 <= req[b] < len(rows) and bool(rows[req[b]].flags & 0x80)
                                         and bool(P[b, 0x1827]))
        m0 = sm.Meter.at(P, a); m1 = sm.Meter.at(P, b)
        tid = sm.trick_id(P, b)
        where = "%s %d" % (name, b)
        T.ok("identity fc", m1.fc == fc[b], where)
        T.ok("identity busy", m1.busy == int(fc[b] in (1, 2) or tid != -1), where)
        T.ok("identity S+0x1dc", s1dc[b] == fc[b], where)
        dd = cnt[b] - cnt[a]
        dc = [int(x) for x in np.nonzero(dd > 0)[0]]
        if (dd < 0).any():
            # the bail (FUN_004f4990(0), 0x4f4def..0x4f4e17) takes one off the
            # session count of every trick entry in the combo
            down = sorted(int(x) for x in np.nonzero(dd < 0)[0] for _ in range(-int(dd[x])))
            if cands is not None:
                have = [sorted(e.rid for c_ in cb for e in c_.entries if e.kind == 0) for cb in cands]
                T.ok("bail: session counts lowered by the combo's tricks", down in have,
                     "%s lowered %s combo %s" % (where, down, have[:2]))
            else:
                T.c["bail with the combo unknown"] += 1
            cands = [[sm.Chain()]]
        crash = st[b] == 0x54 and md[b] == 3 and not (st[a] == 0x54 and md[a] == 3)
        reset = md[b] != md[a] and (md[b] == 4 or md[a] == 4 or md[a] == 3)
        if md[a] == 4 and md[b] != 4:
            # leaving the respawn: FUN_004f6ac0 (0x4cc0d4) zeroes M+8..+0x28
            # before the state machine, which may add on the same frame
            m0 = sm.Meter.at(P, a)
            for k_ in sm.Meter.__slots__:
                setattr(m0, k_, f32(0) if isinstance(getattr(m0, k_), np.floating) else 0)
            T.c["respawn exits scored from a zeroed meter"] += 1
        elif crash:
            # the crash entry (FUN_004b0520 / FUN_004b0c10) sets the meter to 0
            # (0x4b05a6, 0x4b0c6f) and sends the bail, which empties the combo;
            # the same frame may then add (an event): scored from there
            T.c["crash entries: scored from a zeroed meter after the bail"] += 1
            sm.set_value(m0, f32(0))
            cands = [[sm.Chain()]]
        elif reset:
            T.c["pairs skipped: crash or respawn (meter set 0 / reset)"] += 1
            cands = [[sm.Chain()]]      # the bail (event 1) leaves one empty chain
            continue
        hb = f32(h[b])
        # The events run before the meter update (0x4cc55b): a fill that takes
        # the meter to 1 sets the full flag first, and the update then drains
        # from 1 with the full branch (ORACLE-FED: "reached" reads N+1's flag).
        reached = bool(m1.full) and not m0.full
        best = None
        for e in range(0, 4):
            m = m0.copy()
            if reached:
                sm.set_value(m, f32(1))
            for _ in range(e):
                sm.on_event(m, 4, 0)
            m.n = m1.n            # code 0 (landing grade): count read from N+1
            dr = sm.update(m, hb, int(fc[b]), tid, 0, rf)
            if m.k == m1.k and m.w == m1.w:
                best = (e, m, dr)
                break
        T.ok("window (count 0x1584, window 0x1588)", best is not None,
             "%s k %d->%d w %r->%r fc %d busy %d" % (where, m0.k, m1.k, m0.w, m1.w, fc[b], m1.busy))
        if best is None:
            cands = None
            continue
        e, m, dr = best
        T.c["code-4 events counted"] += e
        T.ok("clocks/flags (0x1578, 0x158c, 0x1574, 0x1580)",
             m.t10 == m1.t10 and m.t24 == m1.t24 and m.full == m1.full and m.busy == m1.busy, where)
        w = int(rw[a]) if rw[a] >= 0 else -1
        letter = lets[w] if 0 <= w < len(lets) else "?"
        wave = float(sm.difficulty(letter))
        banked = tot[b] != tot[a] or last[b] != last[a]
        was_stale = stale           # no bank seen since the last write
        # the surface change comes first in the frame (the handler's prologue)
        surf_old = None
        if cands is None and fc[b] != fc[a] and not m0.full:
            cands = [[sm.Chain()]]      # the surface change banks whatever was there
        elif cands is not None and fc[b] != fc[a]:
            if not m0.full:
                # The surface change banks (S's listener, code 3). The frame's
                # adds may come before it (the old surface's handler, e.g. a
                # face event on the launch frame) or after it (the new
                # surface's handler, after its prologue's FUN_004d6110): both
                # orders are tried below, and the bank's points pick.
                surf_old = cands
                surf_pts = {sm.combo_points(cb, rows, wave) for cb in cands}
                cands = [[sm.Chain()]]
            else:
                for cb in cands:
                    cb.append(sm.Chain())
        f = float(m1.v) + float(dr or 0) - float(m0.v)
        if reached:
            f = float(f32(1) - m0.v)     # the fill is only seen up to the cap
        elif m1.v == 0 and m.v == 0:
            f = 0.0                      # the drain stopped at 0
        # the landing grade (code 0) is sent from the 0x11 arm (0x4d54e9)
        landing = (md[a] == 6 and md[b] != 6) or (st[b] == 0x11 and st[a] != 0x11)
        if m.v == m1.v and not dc and not e and not landing and not reached:
            T.c["drain (value 0x1570, no fill) ok"] += 1
            if m0.full:
                T.c["drain while full (6.2 step 4) ok"] += 1
        elif (landing and grade_class(int(grade[b]))[0] in (2, 3) and not dc and not e
              and cands is not None and any(any(c_.entries for c_ in cb) for cb in cands)):
            # S's landing handler (0x4f3e18..0x4f3e79): a sloppy (2) or junk (3)
            # class with a non-empty combo takes meter_penalty_sloppy / _junk off
            q = grade_class(int(grade[b]))[0]
            pen = c["land_q2"] if q == 2 else c["land_q3"]
            mm = m0.copy()
            sm.sub(mm, pen)
            sm.update(mm, hb, int(fc[b]), tid, 0, rf)
            T.ok("landing penalty (sloppy / junk)", mm.v == m1.v,
                 "%s v %r -> %r pred %r class %d" % (where, m0.v, m1.v, mm.v, q))
            for cb in cands:
                cb[-1].land = q
                if grade[b] & 0x10:
                    cb[-1].flags |= 2           # fakie (0x4f3e13)
        elif m1.v == 0 and m.v > 0 and not dc:
            # FUN_004b0520 / FUN_004b0c10 (a wipe-out) set the meter to 0
            # (0x4b05a6, 0x4b0c6f) and send the bail (code 1): the combo empties.
            # Recognised by the value (ORACLE-FED).
            T.c["meter set to 0 by a wipe-out (value read from N+1)"] += 1
            cands = [[sm.Chain()]]
        elif f <= 0 and not landing and not dc and not e and not reached:
            if m0.full:
                T.ok("drain while full (6.2 step 4)", False, where)
            T.ok("drain (value 0x1570, no fill)", False,
                 "%s v %r -> %r pred %r fc %d dc %s e %d" % (where, m0.v, m1.v, m.v, fc[b], dc, e))
        elif cands is None:
            T.c["fill with the combo unknown (after a write): not scored"] += 1
        else:
            # hypotheses: the observed adds (ORACLE-FED), then lip / hold / half-turn
            # rows 0x11 / 0x12 come only from FUN_004f4790's half-turn (below)
            base = [("add", r, mouth[a], int(cnt[a][r])) for r in dc if r not in (0x11, 0x12)]
            auto = next(((r, int(cnt[a][r])) for r in dc if r in (0x11, 0x12)), None)
            hf = ("half", mouth[a], auto)
            lips = [[]]
            if dc and rf(dc[-1]) & 1:
                lips = [[], [("lip", f32(0.0))], [("lip", f32(1.0))]]
            hold0 = [("holdA", hb)] if dc and rf(dc[-1]) & 0x12 else []
            extras = [[], [("holdA", hb)], [("holdB", hb)], [("holdA", hb), ("holdB", hb)],
                      [hf], [hf, hf], [hf, hf, hf]] + [[("turn", k)] for k in range(1, 5)]
            if auto is not None:
                extras = [x for x in extras if hf in x]     # the auto row needs a half-turn
            lands = [[]]
            if landing:
                q, fk = grade_class(int(grade[b]))
                lands = [[], [("land", q, fk)]] + ([[("land", q, False)]] if fk else [])
            target = f
            # FUN_004f3fc0 sends code 4 for a row with flag 1 (0x4f4048..0x4f405f):
            # the code-4 events left over are combo events (FUN_004f4300).
            ev = e - sum(1 for r in dc if rf(r) & 1)
            hyps = [base + L + hold0 + X + G for L in lips for X in extras for G in lands]
            # Per combo, only the matches with the fewest hold / half-turn /
            # F-turn ops are kept (a half-turn that leaves the value alone,
            # T[1] = 1, is not evidence of one); the lip choices are kept all.
            def explain(cs_in):
                found = []
                seen = set()
                cost = lambda ops: sum(1 for o in ops if o[0] in ("half", "turn", "holdA", "holdB"))
                for combo in cs_in:
                    mine = []
                    for ops in hyps:
                        if ev > 0:
                            cb, f0 = apply_ops(combo, ops, rows, wave, cap)
                            pts = (target - f0) * c["div"] / wave
                            if reached:
                                # the event filled past 1: its points are not seen,
                                # and the combo is not known after it
                                ok = pts > -0.05
                                if ok:
                                    mine.append((cost(ops), ops + [("event",)], None))
                                continue
                            ok = any(abs(pts - k * t) < 0.05 for t in set(c["events"]) for k in (1, 2, 3))
                            if ok and ev == 1:
                                ops = ops + [("event", int(round(pts)))]
                                cb, f1 = apply_ops(combo, ops, rows, wave, cap)
                                ok = abs(f1 - target) < 2e-6
                        else:
                            cb, f1 = apply_ops(combo, ops, rows, wave, cap)
                            ok = abs(f1 - target) < 2e-6 or ((reached or m1.v == f32(1)) and f1 >= target - 2e-6)
                        if ok:
                            mine.append((cost(ops), ops, cb))
                    best_cost = min((m[0] for m in mine), default=None)
                    for k_, ops, cb in mine:
                        if k_ != best_cost:
                            continue
                        key = None if cb is None else repr(show(cb))
                        if key is None or key not in seen:
                            seen.add(key)
                            found.append((ops, cb))
                return found

            found = explain(cands)
            if surf_old is not None:
                # adds before the bank: explained on the old combo, then banked
                pre = explain(surf_old)
                surf_pts = set()
                if found:
                    surf_pts |= {sm.combo_points(cb, rows, wave) for cb in surf_old}
                for ops, cb in pre:
                    surf_pts.add(-1 if cb is None else sm.combo_points(cb, rows, wave))
                if pre:
                    T.c["surface banks: the frame's adds came first allowed"] += 1
                    found = found + [(ops, [sm.Chain()]) for ops, _ in pre]
            kind = ("trick row added" if dc else "event(s) added" if ev > 0 else
                    "landing class" if landing else "hold / half-turn")
            T.ok("fill: " + kind, bool(found),
                 "%s f %.7f dc %s e %d fc %d tid %d letter %s mouth %.2f combo %s" % (
                     where, target, dc, e, fc[b], tid, letter, mouth[a], show(cands[0])[-2:]))
            if TRACE and TRACE[0] <= b < TRACE[1]:
                det.write("trace %s f %.7f e %d dc %s: %s\n" % (where, target, e, dc, [
                    (ops[len(base):], None if cb is None else show(cb)) for ops, cb in found]))
            if found:
                for o in found[0][0]:
                    T.c["fill op: " + o[0]] += 1
                T.c["fills with more than one combo allowed"] += int(len(found) > 1)
                cands = None if any(cb is None for _, cb in found) else [cb for _, cb in found][:64]
            else:
                cands = None
        bank_ok = None              # a bank this pair checked: did its points match?
        if surf_old is not None:
            # a bank that scores what the last one did changes neither word
            empty = all(not any(c_.entries for c_ in cb) for cb in surf_old) and surf_pts == {0}
            bank_ok = last[b] in surf_pts or -1 in surf_pts
            T.ok("bank points (surface change)" + (" [stale after a write]" if was_stale and not bank_ok else
                                                   " [empty combo, 0]" if empty else ""),
                 bank_ok,
                 "%s pred %s rec %d banked %d combo %s" % (where, sorted(surf_pts), last[b], banked,
                                                           show(surf_old[0])))
        if landing and cands is not None:
            q, fk = grade_class(int(grade[b]))
            live = all(cb[-1].entries for cb in cands)     # the landing chain holds points
            T.c["landings, chain not empty, class perfect"] += int(live and q == 0)
            T.c["landings, chain not empty, class sloppy"] += int(live and q == 2)
            T.c["landings, chain not empty, fakie bit"] += int(live and bool(fk))
            for cb in cands:
                if cb[-1].land == 1 and q != 1:
                    cb[-1].land = q
        # the end-of-frame bank (FUN_004f3ca0): window out on the face, not full
        nonempty = cands is not None and all(any(c_.entries for c_ in cb) for cb in cands)
        if banked:
            T.ok("bank: total S+4 == last combo S+0x1ec", tot[b] == last[b], where)
            if crash:
                cause = "bail at a crash (total := 0)"
                T.ok("bail: total S+4 := 0", tot[b] == 0, where)
            elif fc[b] != fc[a]:
                cause = "surface change (event 3)"
            elif fc[b] == 0 and m1.w <= f32(0.01) and not m1.full:
                cause = "window expired (FUN_004f3ca0)"
                if cands is not None:
                    pts = {sm.combo_points(cb, rows, wave) for cb in cands}
                    bank_ok = last[b] in pts
                    T.ok("bank points (window)" + (" [stale after a write]" if was_stale and not bank_ok else ""),
                         bank_ok,
                         "%s pred %s rec %d combo %s" % (where, sorted(pts), last[b], show(cands[0])))
                    T.c["bank points told the combo apart"] += int(len(pts) > 1 and last[b] in pts)
            else:
                cause = "other"
                T.bad["bank cause other"].append("%s fc %d w %r" % (where, fc[b], m1.w))
            T.c["bank cause: " + cause] += 1
            if not cause.startswith(("surface change", "bail")):    # those came before the adds
                cands = [[sm.Chain()]]
            # The stale state ends at a bail (a fresh chain list) or at a bank
            # whose points the tracked combo predicted; a stale bank that
            # missed leaves the following banks tagged too.
            if crash or bank_ok:
                stale = False
        elif nonempty and fc[b] == 0 and m1.w <= f32(0.01) and not m1.full:
            # a bank that scores what the last one did changes neither word
            pts = {sm.combo_points(cb, rows, wave) for cb in cands}
            T.ok("bank predicted (window out, combo not empty)" + (
                " [stale after a write]" if was_stale and last[b] not in pts else ""),
                 last[b] in pts,
                 "%s no change of S+4 (pred %s, combo %s)" % (where, sorted(pts), show(cands[0])))
            cands = [[sm.Chain()]]


def main(argv):
    cache = os.path.join(REPO, ".superpowers", "lane", "cache")
    detail = os.path.join(REPO, ".superpowers", "lane", "score_detail.txt")
    names = []
    it = iter(argv)
    for x in it:
        if x == "--cache":
            cache = next(it)
        elif x == "--detail":
            detail = next(it)
        elif x == "--trace":
            global TRACE
            TRACE = tuple(int(v) for v in next(it).split("-"))
        else:
            names.append(x)
    paths = []
    for n in names or default_names():
        if os.path.exists(n):
            paths.append(n)
        else:
            for base in (dataroot.snap_dir(), os.path.dirname(dataroot.snap_dir())):
                p = os.path.join(base, n + ".snap")
                if os.path.exists(p):
                    paths.append(p); break
    rows = tm.table()
    c = sm.consts()
    T = Tally()
    os.makedirs(os.path.dirname(detail), exist_ok=True)
    with open(detail, "w") as det:
        for p in paths:
            d = load(p, cache)
            run(os.path.splitext(os.path.basename(p))[0], d, T, det, rows)
        det.write("== failures by recording\n")
        for (k, f), n in sorted(T.files.items()):
            det.write("  %-55s %-40s %d\n" % (k, f, n))
        for k, v in T.bad.items():
            det.write("== %s\n" % k)
            for x in v:
                det.write("  %s\n" % x)
    print("SCORE.md check: %d recordings, %d live pairs; tuning keys read %d/%d" % (
        len(paths), T.c["pairs"], len(c["tuned"]), len(sm.KEYS)))
    keys = sorted(k for k in T.c if k.endswith(" ok") or k.endswith(" bad"))
    groups = sorted({k.rsplit(" ", 1)[0] for k in keys})
    for g in groups:
        okn, badn = T.c[g + " ok"], T.c[g + " bad"]
        print("  %-62s %7d / %7d" % (g, okn, okn + badn))
    # counters: the gate and cause rows on screen, the rest in the detail file
    shown = ("full records", "flag-0x80 requests", "state 0x5f records", "bank cause:",
             "bank points told", "landings")
    with open(detail, "a") as det:
        det.write("== counters\n")
        for k in sorted(T.c):
            if k.endswith(" ok") or k.endswith(" bad") or k == "pairs":
                continue
            det.write("  %-62s %7d\n" % (k, T.c[k]))
            if k.startswith(shown):
                print("  %-62s %7d" % (k, T.c[k]))
    print("detail: %s" % detail)


if __name__ == "__main__":
    main(sys.argv[1:])
