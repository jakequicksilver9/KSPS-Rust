"""The duck dive 0x07 with the wave-restart gate closed (plan 5 carried items:
the gate's closed branch and the duck dive's clip-end exit, EXTRA.md 1.4).

Wipe out (Down + Left) if riding; prone (5/6), hold G + Left until the board
nose has z > 0.707, then G + Up until state 7 (LIVE_NOTES "Reaching rare
states"). With --close, on the first record in 7 write the byte 0x71c084 := 0
(the session's infinite-time flag, *inference*; the gate is closed when it is 0
and 0x71c080 - 0x71c07c < 0); it is written back to its old value when the
rider has left 7 (live memory only). Records --before stops before 7, all of
7, and --after stops after.

python3 duck.py --out NAME --entries 3 [--close]
"""
import argparse
import collections
import os
import struct

import common
import coverage_real

G_FLAG, G_CLK, G_LIM = 0x71C084, 0x71C07C, 0x71C080
ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--entries", type=int, default=3)
ap.add_argument("--close", action="store_true")
ap.add_argument("--limit-in", type=float, default=None,
                help="with --close: also write 0x71c080 := clock + this (s), restored after")
ap.add_argument("--close-at", default=None,
                help="comma list, one per entry: write 0x71c084 := 0 only at the K-th record in 7 "
                     "and restore it one record later")
ap.add_argument("--before", type=int, default=30)
ap.add_argument("--after", type=int, default=60)
a = ap.parse_args()

path = os.path.join(common.CAPTURES, "plan6_%s.snap" % a.out)
lv = common.Live(path, "plan6 duck dive (duck.py)%s." % (
    ": byte 0x71c084 := 0 on the first record in state 7 (gate closed), restored after"
    if a.close else ""))
log = lambda *x: print(*x, flush=True)
g = lv.rig.g


def gate():
    return (g.read(G_FLAG, 4).hex(), struct.unpack("<f", g.read(G_CLK, 4))[0],
            struct.unpack("<f", g.read(G_LIM, 4))[0])


buf = collections.deque(maxlen=a.before)
done = 0
try:
    log("beach", lv.beach, common.desc(lv.s), "gate", gate())
    phase = "turn"
    tries = 0
    while done < a.entries and tries < 40000:
        tries += 1
        s = lv.s
        st = common.fld(s, "state") if s.regions else None
        buf.append(s)
        if st == 7:
            for b in buf:
                lv.record(b)
            buf.clear()
            old = g.read(G_FLAG, 1)
            log("entry %d at %s; gate %s" % (done + 1, common.desc(s), gate()))
            if a.close:
                lv.write(G_FLAG, b"\0")
                log("  wrote 0x71c084 := 0 (was %s)" % old.hex())
                old_lim = g.read(G_LIM, 4)
                if a.limit_in is not None:
                    lv.write(G_LIM, struct.pack("<f", gate()[1] + a.limit_in))
                    log("  wrote 0x71c080 := %.3f" % gate()[2])
            seq, n7, out = [], 0, 0
            wave0 = coverage_real.wave_words(s.regions)
            ks = [int(x) for x in a.close_at.split(",")] if a.close_at else []
            kat = ks[done % len(ks)] if ks else None
            restore = False
            while out < a.after:
                if restore:
                    lv.write(G_FLAG, bytes([1]))
                    restore = False
                    log("    restored 0x71c084 := 1 at %s" % common.desc(s))
                if kat is not None and n7 == kat and common.fld(s, "state") == 7:
                    lv.write(G_FLAG, bytes([0]))
                    restore = True
                    kat = None
                    log("    wrote 0x71c084 := 0 at %s gate %s" % (common.desc(s), gate()))
                s = lv.step(["g"] if common.fld(s, "state") == 7 else [], record=True)
                if s.regions is None:
                    log("    no rider at frame %d" % s.frame)
                    out += 1; continue
                st = common.fld(s, "state")
                seq.append(st)
                if len(seq) < 3 or (seq[-2] != st):
                    log("    rec %d: %s gate %s" % (len(seq), common.desc(s), gate()))
                if st == 7:
                    n7 += 1
                else:
                    out += 1
            w1 = coverage_real.wave_words(s.regions)
            if a.close:
                lv.write(G_FLAG, old)
                lv.write(G_LIM, old_lim)
            log("  %d records in 7; states %s; wave word8 %s -> %s phase %s -> %s; gate %s; %s" % (
                n7, [hex(x) for x in dict.fromkeys(seq)], wave0[8], w1[8], wave0[1], w1[1],
                gate(), common.desc(s)))
            done += 1
            phase = "turn"
            continue
        if st in coverage_real.RIDING or st in (0x4A, 2):
            lv.step(["Down", "Left"]); continue
        if st in (5, 6):
            m = struct.unpack_from("<16f", s.regions[1], 0)
            nz = -m[2]
            if phase == "turn" and nz > 0.707:
                phase = "paddle"
            lv.step(["g", "Left"] if phase == "turn" else ["g", "Up"]); continue
        phase = "turn"
        lv.step([])
finally:
    lv.close()
    log("records", lv.rec.n)
