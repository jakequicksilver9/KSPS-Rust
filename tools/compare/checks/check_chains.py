"""Multi-frame chains through the LIMITS.md states, nothing reloaded.

End to end (default): each chain starts at one recorded record and then
carries everything from its own predictions:
- start: the entry record of a 0x53 run that ends in a crash, or else the
  record before a crash; in files whose 0x54 runs are cut (the takeoff_*
  recordings keep only the last 30 stops of each 0x54), the first record of
  the cut run;
- it then runs crash -> flight -> landing -> wiped ride -> respawn, scoring
  every step including the transition frames, and stops after the respawn
  frame (whose momentum belongs to the paddle, TAKEOFF.md, and is not
  scored), at a frame gap, or before a zone-7 frame (the zone-7 keel is not
  ported).
Carried: state, mode, steer_mode, airborne, airborne_prev, position,
momentum, orientation, lean, lean_integral, node rows and translation,
backward_timer, wipe_timer, wipe_limit, the turn's fields, the crash code
and the crash-table clips.
Fed from record N+1 (oracle): stick, h, wave globals (markers, grid box,
WAVEDATA), the query outputs (solved point, normal, water velocity, zone,
surface point, s2, tube_refused, break_active/break_mode), the flight
query's record; from record N: the animation controller (timers region) and
the current clip id (P+0x210), for the clip-timed exits. Without a timers
region those exits (0x54 -> 4, 0x24 -> 0x4a) are taken from the recorded
state and counted as "exit:oracle".
Not scored: orientation in the launch frame and during the flight
(FUN_004d5bc0, not ported; listed apart as R_flight), momentum and
orientation in the respawn frame.

Segments (--segments STATES [--sm LIST] [--cap N]): the LIMITS.md section 6
table: chains that start at any record in STATES (hex, comma separated,
optionally with steer_mode in LIST), carry as above, and stop when the
recorded state leaves STATES, after N frames, or before zone 7. The frame
that leaves is scored for its state only.

--feed-flight-R: in the launch frame and during the flight (steer_mode 8)
take the orientation from record N+1 after scoring it, standing in for the unported settle
FUN_004d5bc0, so that what follows the landing is checked on its own.

Usage: python check_chains.py [files...] [--cache DIR] [--feed-flight-R]
                             [--segments 53,24 [--sm 0] [--cap 60]]
"""
import collections
import copy
import sys

import numpy as np

import limits_model as lm

WIPE_SET = (0x53, 0x24, 0x54)


def score(p, o, flight, respawned):
    d = dict(pos=lm.vmax(p.pos, o.pos), lean=abs(p.lean - o.lean), wt=abs(p.wt - o.wt))
    if not respawned:
        d["mom"] = lm.vmax(p.mom, o.mom)
        d["R_flight" if flight else "R"] = lm.vmax(p.Rm, o.Rm)
    disc = []
    for f in ("state", "mode", "sm", "air", "wiped"):
        if getattr(p, f) != getattr(o, f):
            disc.append("%s %#x/%#x" % (f, getattr(p, f), getattr(o, f)))
    if not respawned and p.airp != o.airp:
        disc.append("airp %d/%d" % (p.airp, o.airp))
    return d, disc


def run_chain(rec, k0, beach, keep, cap=100000, feed_flight_R=False):
    s = None; k = k0; rows = []; evs = []; stop = "end of file"
    while k < len(rec.st) - 1 and len(rows) < cap:
        if not rec.frame_ok(k):
            stop = "frame gap"; break
        if rec.i(0xdb4)[k + 1] == 7 or rec.i(0xdb4)[k] == 7:
            stop = "zone 7"; break
        flight = (s.sm if s is not None else int(rec.i(0xd14)[k])) == 8
        notes = []
        s, o, ev = lm.step(rec, k, s=copy.deepcopy(s) if s is not None else None, notes=notes, beach=beach)
        flight = flight or s.sm == 8          # the flight, and the crash frame that launched
        d, disc = score(s, o, flight, "respawn" in ev)
        if feed_flight_R and s.sm == 8:
            s.Rm = o.Rm.copy(); s.node_rows = o.Rm.copy()   # oracle: the unported settle's output
        rows.append((k, d, disc, ev))
        evs += ["%s@%d" % (e, rec.H[k + 1, 0]) for e in ev]
        k += 1
        if "respawn" in ev or o.state == 4:
            stop = "respawn"; break
        if not keep(o):
            stop = "left %#x" % o.state; break
    return rows, evs, stop


def summarise(label, chains):
    agg = collections.defaultdict(list); last = collections.defaultdict(list)
    frames = mism = 0
    where = {}
    for rows, evs, stop in chains:
        frames += len(rows)
        for k, d, disc, ev in rows:
            mism += bool(disc)
            for q, v in d.items():
                agg[q].append(v)
                if v >= where.get(q, (-1, None))[0]:
                    where[q] = (v, (k, ",".join(ev)))
        for q, v in rows[-1][1].items():
            last[q].append(v)
    print("%s: chains %d, frames %d, frames with a discrete mismatch %d" % (label, len(chains), frames, mism))
    for q in ("pos", "mom", "R", "lean", "wt", "R_flight"):
        if agg[q]:
            print("  %-8s all max %.2e median %.2e | last frame max %.2e | worst step k=%d %s" % (
                q, max(agg[q]), float(np.median(agg[q])), max(last[q]) if last[q] else float("nan"),
                where[q][1][0], where[q][1][1]))


def e2e(recs, feed_flight_R):
    allch = []
    for name, rec in recs:
        beach = lm.beach_constants(rec.beach)
        starts = []
        for k in range(1, len(rec.st) - 1):
            if rec.st[k] != 0x54 and rec.st[k + 1] == 0x54 and rec.frame_ok(k):
                j = k
                while rec.st[j] == 0x53 and rec.st[j - 1] == 0x53 and rec.frame_ok(j - 1):
                    j -= 1
                starts.append(j)
        if rec.T is not None:
            for k in range(1, len(rec.st) - 1):
                if rec.st[k] == 0x54 and not rec.frame_ok(k - 1) and rec.frame_ok(k):
                    starts.append(k)
        chains = []
        for k0 in sorted(set(starts)):
            if rec.md[k0] in (4, 6, 7):
                print("%s start frame %d (%#x, mode %d): skipped (paddle, upside-down and tube are out of scope)"
                      % (name, rec.H[k0, 0], rec.st[k0], rec.md[k0]))
                continue
            rows, evs, stop = run_chain(rec, k0, beach, lambda o: o.state in WIPE_SET, feed_flight_R=feed_flight_R)
            if not rows:
                continue
            chains.append((rows, evs, stop))
            bad = [(rec.H[k + 1, 0], disc) for k, d, disc, ev in rows if disc]
            mx = {q: max(d[q] for _, d, _, _ in rows if q in d) for q in ("pos", "mom", "R", "lean")
                  if any(q in d for _, d, _, _ in rows)}
            print("%s start frame %d (%#x): %d frames, stop: %s; events %s; max %s; mismatches %s"
                  % (name, rec.H[k0, 0], rec.st[k0], len(rows), stop, " ".join(evs),
                     " ".join("%s %.1e" % kv for kv in mx.items()), bad[:6]))
        summarise(name, chains)
        allch += chains
    summarise("all files", allch)


def segments(recs, states, sms, cap):
    allch = []
    for name, rec in recs:
        beach = lm.beach_constants(rec.beach)
        sm = rec.i(0xd14)
        inset = lambda j: rec.st[j] in states and (sms is None or sm[j] in sms)
        chains = []; k = 0
        while k < len(rec.st) - 1:
            if not (inset(k) and rec.frame_ok(k) and rec.i(0xdb4)[k] != 7):
                k += 1; continue
            keep = lambda o: o.state in states and (sms is None or o.sm in sms)
            rows, evs, stop = run_chain(rec, k, beach, keep, cap)
            if not rows:
                k += 1; continue
            # the frame that leaves the set is scored for its state only
            if stop.startswith("left") or stop == "respawn":
                k_last, d, disc, ev = rows[-1]
                rows[-1] = (k_last, {}, [x for x in disc if x.startswith("state")], ev)
            chains.append((rows, evs, stop))
            k += len(rows)
        summarise("%s segments %s" % (name, ",".join("%x" % x for x in states)), chains)
        allch += chains
    summarise("all files", allch)


def main(argv):
    seg = sms = None; cap = 30; rest = []; feed = False
    it = iter(argv)
    for a in it:
        if a == "--segments":
            seg = [int(x, 16) for x in next(it).split(",")]
        elif a == "--sm":
            sms = [int(x) for x in next(it).split(",")]
        elif a == "--feed-flight-R":
            feed = True
        elif a == "--cap":
            cap = int(next(it))
        else:
            rest.append(a)
    recs = lm.recordings(rest)
    if seg:
        segments(recs, seg, sms, cap)
    else:
        e2e(recs, feed)


if __name__ == "__main__":
    main(sys.argv[1:])
