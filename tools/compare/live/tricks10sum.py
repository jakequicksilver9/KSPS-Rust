"""Offline summary of plan-10 L1 recordings (no game, no lease).

python3 tricks10sum.py [--csv OUT.csv] NAME...   (NAME = seb_c etc.; reads
captures/compare/plan10_NAME.snap and captures/compare/live/plan10-L1/logs/NAME.log)

Trials come from the log's RESULT lines ("recs A-B"); every figure below is read from
the snapshot records A..B (player region words, the `hook` region):
  hook    every third-consume hit (frame, id, bl, esp) once, plus the dump check: for a
          hit on frame F, the dump of frame F holds the stack at the 0x52832e call; ids
          18..218 sit at dump offset 4 id - 0x48 (TRICK.md 12.2: E = ESP_call - 0x20,
          the slot is E - 0x28 + 4 id), so the low byte there should equal BL.
  outcome per trial: the rows started (0x1814 values in state 1) and whether a mode-3
          record follows the first state-1 record before the rider is back in mode 2
          (crashed) or not (landed); "no trick" when state 1 never runs. 0x462 is
          printed at the crash record.
  second  every record in state 1 (at N-1 and N) where 0x181c changes or 0x1827 goes
          0 -> 1: 0x1814 at N, P+0x1e8 at N-1 and N, and the record where 0x1814 next
          changes.
"""
import argparse
import csv
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import snapshot  # noqa: E402
import trickhook  # noqa: E402

import dataroot  # noqa: E402

CAP = os.path.join(dataroot.captures(), "compare")


def w(p, o, t):
    return struct.unpack_from("<" + t, p, o)[0]


def trials_of(log):
    out = []
    for ln in open(log, encoding="utf-8"):
        m = re.match(r"  RESULT (\S+) rep (\d+) recs (-?\d+)-(\d+):", ln)
        if m:
            out.append((m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("names", nargs="+")
    ap.add_argument("--csv", default=None)
    a = ap.parse_args()
    hits = []
    for name in a.names:
        _, it = snapshot.read(os.path.join(CAP, "plan10_%s.snap" % name))
        recs = list(it)
        print("== %s: %d records" % (name, len(recs)))
        seen = set()
        for i, r in enumerate(recs):
            if "hook" not in r.regions:
                continue
            n, ring, dframe, dump = trickhook.parse(r.regions["hook"])
            for f, eid, ebx, esp in ring:
                if (f, eid) in seen:
                    continue
                seen.add((f, eid))
                bl = ebx & 0xFF
                chk = ""
                if dframe == f and 18 <= eid and 4 * eid - 0x48 + 4 <= len(dump):
                    dw = w(dump, 4 * eid - 0x48, "I")
                    chk = "dump %#010x low %#04x %s" % (dw, dw & 0xFF, "==" if dw & 0xFF == bl else "!=")
                hits.append((name, i, f, eid, bl, esp, chk))
        for spec, rep, a0, b0 in trials_of(os.path.join(CAP, "live", "plan10-L1", "logs", name + ".log")):
            seg = recs[max(a0, 0):b0 + 1]
            P = [r.regions.get("player") for r in seg]
            st = [w(p, 0x2C, "I") if p else None for p in P]
            md = [w(p, 0x34, "I") if p else None for p in P]
            rows = []
            first1 = None
            for k, p in enumerate(P):
                if st[k] == 1:
                    first1 = k if first1 is None else first1
                    rid = w(p, 0x1814, "i")
                    if not rows or rows[-1] != rid:
                        rows.append(rid)
            if first1 is None:
                out = "no trick"
            else:
                out = "landed"
                for k in range(first1, len(P)):
                    if md[k] == 3:
                        out = "crashed (0x462 %d at rec %d)" % (P[k][0x462], a0 + k)
                        break
                    if md[k] == 2:
                        break
            had27 = any(p and w(p, 0x181C, "i") == 0x27 for p in P)
            crash = next((a0 + k for k in range(len(P)) if md[k] == 3), None)
            print("trial %-55s rep %d recs %d-%d: rows %s -> %s; 0x27 requested %d; first mode-3 rec %s"
                  % (spec, rep, a0, b0, [hex(x) for x in rows], out, had27, crash))
            for k in range(1, len(P)):
                p0, p1 = P[k - 1], P[k]
                if not (p0 and p1) or st[k - 1] != 1:
                    continue
                c0, c1 = w(p0, 0x181C, "i"), w(p1, 0x181C, "i")
                if c0 != c1 or (p0[0x1827] == 0 and p1[0x1827] == 1):
                    nxt = next((a0 + j for j in range(k + 1, len(P))
                                if P[j] and w(P[j], 0x1814, "i") != w(p1, 0x1814, "i")), None)
                    print("    second request rec %d: 0x181c %#x->%#x 0x1827 %d->%d state %#x->%#x "
                          "0x1814 %#x; 0x1e8 at N-1 %.4f at N %.4f; 0x1814 next changes at rec %s"
                          % (a0 + k, c0, c1, p0[0x1827], p1[0x1827], st[k - 1], st[k],
                             w(p1, 0x1814, "i"), w(p0, 0x1E8, "f"), w(p1, 0x1E8, "f"), nxt))
    print("== hook hits: %d" % len(hits))
    for h in hits:
        print("  %s rec %d frame %d id %d bl %#04x esp %#x %s" % h)
    if a.csv:
        with open(a.csv, "x", newline="") as f:
            cw = csv.writer(f)
            cw.writerow(["file", "rec", "frame", "id", "bl", "esp", "dump_check"])
            for h in hits:
                cw.writerow([h[0], h[1], h[2], h[3], "%#04x" % h[4], "%#x" % h[5], h[6]])


if __name__ == "__main__":
    main()
