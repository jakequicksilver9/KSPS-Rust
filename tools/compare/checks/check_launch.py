"""Check the crash frame: the launch FUN_004b07c0 and the codes without one.

For every recorded crash pair N -> N+1 (state(N) != 0x54, state(N+1) == 0x54,
consecutive frames):

- Codes with a launch (crash-table clip 7 set and flags1 without 0x20):
  momentum(N+1) predicted from
    record N's momentum and mass,
    record N's node2 rows (the board node's world axes),
    record N+1's surface normal (0xd60),
    the crash-table row of the recorded code (kspsOLD.exe 0x66fa38).
  Also steer_mode 8 and airborne 1.
- Codes without a launch (0xd..0x14, and the tube's): the whole frame run by
  limits_model.step from record N: the prologue's upside-down crash with
  FUN_004b1830's code, then the wiped board update. Scored: code, state,
  steer_mode, airborne, position, momentum.

Oracle-fed: the normal and the rest of record N+1's query outputs (see
limits_model). The crash code itself is predicted only for the no-launch
frames (FUN_004b1830); for the launch frames it is read from N+1.

Usage: python check_launch.py [files...] [--cache DIR]
"""
import sys

import numpy as np

import limits_model as lm

np.set_printoptions(precision=7, suppress=True, linewidth=160)


def main(argv):
    worst_launch = 0.0; nl = 0; bad = 0
    for name, rec in lm.recordings(argv):
        beach = lm.beach_constants(rec.beach)
        for k in range(len(rec.st) - 1):
            if not (rec.st[k] != 0x54 and rec.st[k + 1] == 0x54 and rec.frame_ok(k)):
                continue
            s = lm.State(rec, k); o = lm.State(rec, k + 1)
            row = lm.crash_row(o.code)
            launch = not (row["flags1"] & 0x20) and row["clips"][7] != -1
            if launch:
                mom0 = s.mom.copy(); rows = s.node_rows.copy()
                lm.crash(s, o.code, o.normal)
                e = lm.vmax(s.mom, o.mom); worst_launch = max(worst_launch, e); nl += 1
                ok = e < 1e-4 and o.sm == 8 and o.air == 1
                bad += not ok
                print("%s k=%d frame %d %#x -> 0x54 code %#x launch: mom(N) %s node z-axis %s n(N+1) %s"
                      " -> predicted %s recorded %s err %.1e sm %d air %d %s"
                      % (name, k, rec.H[k, 0], rec.st[k], o.code, mom0, rows[2], o.normal, s.mom, o.mom, e,
                         o.sm, o.air, "ok" if ok else "MISMATCH"))
            else:
                p, _, ev = lm.step(rec, k, beach=beach)
                e = max(lm.vmax(p.pos, o.pos), lm.vmax(p.mom, o.mom))
                ok = (p.code == o.code and p.state == o.state and p.sm == o.sm and p.air == o.air and e < 1e-4)
                bad += not ok
                print("%s k=%d frame %d %#x mode %d -> 0x54 recorded code %#x, predicted %#x (%s); sm %d/%d "
                      "air %d/%d pos+mom err %.1e %s"
                      % (name, k, rec.H[k, 0], rec.st[k], rec.md[k], o.code, p.code, ",".join(ev), p.sm, o.sm,
                         p.air, o.air, e, "ok" if ok else "MISMATCH"))
    print("launches: %d, max momentum error %.1e; mismatches (all crash frames): %d" % (nl, worst_launch, bad))


if __name__ == "__main__":
    main(sys.argv[1:])
