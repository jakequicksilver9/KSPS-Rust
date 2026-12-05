"""Check the respawn position FUN_004b0110 (LIMITS.md section 4.1).

For every recorded respawn pair N -> N+1 (state(N) == 0x54, state(N+1) == 4,
consecutive frames), the position's x and z are predicted from the wave of
record N+1 (marker 0x33, WAVEDATA +0x10 and +0x14, the grid box) and the
beach's break flag (BEACHDATA.DAT column 7):

    p = marker33 + (-3.5 * (flag ? wd10 : -wd10), 0, 3.5 * wd14)
    p.x += flag ? -5 : +5
    clamp p.x, p.z to 5 inside the grid box

The y is the solved surface (not checked here). Also printed: the same
prediction from record N's wave, and whether the exit frame agrees with the
animation controller (timers region) where the file has it: the clip-5
track of record N must be finished (FUN_004cd070) and that of N-1 not.

Usage: python check_respawn.py [files...] [--cache DIR]
"""
import sys

import numpy as np

import limits_model as lm


def main(argv):
    n = ok = 0; worst = 0.0; tn = tok = 0
    for name, rec in lm.recordings(argv):
        beach = lm.beach_constants(rec.beach)
        for k in range(len(rec.st) - 1):
            if not (rec.st[k] == 0x54 and rec.st[k + 1] == 4 and rec.frame_ok(k)):
                continue
            p = lm.respawn_point(rec, k + 1, beach)
            q = lm.respawn_point(rec, k, beach)
            pos = rec.bf(0x20, 3)[k + 1].astype(float)
            e = max(abs(p[0] - pos[0]), abs(p[2] - pos[2])); eN = max(abs(q[0] - pos[0]), abs(q[2] - pos[2]))
            n += 1; ok += e < 1e-4; worst = max(worst, e)
            m = rec.marker(0x33, k + 1)
            line = ("%s k=%d frame %d: marker33 (%.6f, %.6f, %.6f) wd10 %.4f wd14 %.4f flag %d box %s -> "
                    "(%.6f, %.6f) recorded (%.6f, %.6f) err %.1e [from N's wave: err %.1e]"
                    % (name, k, rec.H[k + 1, 0], m[0], m[1], m[2], rec.wd(0x10, k + 1), rec.wd(0x14, k + 1),
                       beach["breaks"], np.round(rec.box(k + 1), 4), p[0], p[2], pos[0], pos[2], e, eN))
            if rec.T is not None:
                clip5 = lm.State(rec, k).clips[5]
                fin = lambda j: rec.h16(0x210)[j] == clip5 and lm.clip_finished(rec.track(j))
                good = fin(k) and not (rec.frame_ok(k - 1) and fin(k - 1))
                tn += 1; tok += good
                line += " timers: exit %s" % ("on time" if good else "MISMATCH")
            print(line)
    print("respawns: %d, position within 1e-4: %d, max error %.1e; exit frame from timers: %d/%d"
          % (n, ok, worst, tok, tn))


if __name__ == "__main__":
    main(sys.argv[1:])
