"""Score FTURN.md's account (fturn_model.py) on the recordings.

Pairs N -> N+1 (consecutive, live, mode 2 in record N):
- "0x29" / "0x2a": record N in that state;
- "0x30": record N in 0x30 (entered from the crash test's 0x53 branch);
- "entry": record N in 0x4a, 0x32 or 0x53 and either the model or the
  recording puts N+1 in 0x29, 0x2a or 0x30 (so both false entries and missed
  entries count).

Headline per row, from record N plus the step's inputs (record N+1's stick,
buttons, h; record N's buttons as the previous poll):
- next state: agreement of the predicted state with record N+1's;
- handler fields: base_state, maneuver, lean_max, turn_scale, steer cache,
  input class, class_changed, steer_mode, turn_rate, turned, turned_abs
  (exact to 1e-4 relative);
- RK4 position: pos(N) + h momentum(N) / mass against pos(N+1) (no oracle;
  the part the wave query does not supply).

ORACLE-FED rows (record N+1's wave query outputs, limits_model.board_general):
position, speed |momentum| / mass, lean. Pairs that leave for another
family's handler (the jump 0xe, mode 5, the other pick states) score the
next state only.

Usage: python check_fturn.py [stems...] [--cache DIR] [--out FILE]
Prints at most 40 lines; the per-pair detail goes to --out (default
.superpowers/lane/fturn_detail.txt in the worktree).
"""
import collections
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import fturn_model as fm  # noqa: E402

lm = fm.lm
WT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(HERE))))
DEFAULT = ["coverage_sebastian_1", "coverage_trestles_1", "coverage_wavehouse_1", "takeoff_sebastian_1",
           "takeoff_sebastian_2", "takeoff_trestles_1", "takeoff_wavehouse_1"]
FIELDS = [("base", 0x30, "u"), ("man", 0xdd4, "u"), ("lmax", 0x448, "f"), ("e0", 0x44c, "f"),
          ("sc", 0x15c8, "f"), ("sa", 0x15cc, "f"), ("cls", 0x15b8, "u"), ("cls_changed", 0x15c0, "u"),
          ("sm", 0xd14, "u"), ("rate", 0xdd8, "f"), ("turned", 0xdc4, "f"), ("turned_abs", 0xdc0, "f"),
          ("b1a05", 0x1a05, "b"), ("b1824", 0x1824, "b"), ("ev", 0x1818, "u")]
CLIPS = [("clip", 0x210, "u"), ("clip2", 0x216, "u")]
FSET = (0x29, 0x2a, 0x30)


def row_of(rec, k, s):
    st = int(rec.st[k]); nxt = int(rec.st[k + 1])
    if st in FSET:
        return "%#x" % st
    if st in (0x4a, 0x32, 0x53) and (s.state in FSET or nxt in FSET):
        return "entry"
    return None


def fields_ok(s, o):
    bad = []
    for name, off, ty in FIELDS + ([] if s.clip_unknown else CLIPS):
        a = getattr(s, name); b = getattr(o, name)
        if ty == "f":
            if abs(a - b) > 1e-4 * max(1.0, abs(b)):
                bad.append("%s %.6g/%.6g" % (name, a, b))
        elif int(a) != int(b):
            bad.append("%s %s/%s" % (name, a, b))
    return bad


def runs(rec, rl):
    """Runs of 0x29/0x2a records (consecutive frames). The F-turn has no timer:
    a run lasts while F is held, plus the release frame (the release is an F
    change, class 4 again), then 0x32 - or 0xe on the release frame."""
    st = rec.st; k = 0
    while k < len(st):
        if int(st[k]) not in fm.FSTATES:
            k += 1; continue
        j = k
        while j + 1 < len(st) and int(st[j + 1]) == int(st[k]) and rec.H[j + 1, 0] == rec.H[j, 0] + 1:
            j += 1
        L = j - k + 1
        fh = int(sum(int(rec.H[x, 6]) & 1 for x in range(k, j + 1)))
        rl["runs"] += 1; rl["len %d" % L] += 1
        nxt = int(st[j + 1]) if j + 1 < len(st) else -1
        rl["held+1"] += L == fh + 1
        rl["held, then 0xe"] += L == fh and nxt == 0xe
        k = j + 1


def pct(v, q):
    return float(np.percentile(v, q)) if len(v) else float("nan")


def main(argv):
    out = os.path.join(WT, ".superpowers", "lane", "fturn_detail.txt")
    cache = os.path.join(WT, ".superpowers", "lane", "cache")
    stems = []
    it = iter(argv)
    for a in it:
        if a == "--out": out = next(it)
        elif a == "--cache": cache = next(it)
        else: stems.append(a)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    n = collections.Counter(); ok = collections.Counter(); fok = collections.Counter()
    pos = collections.defaultdict(list); rk4 = collections.defaultdict(list); spd = collections.defaultdict(list)
    lean = collections.defaultdict(list); outs = collections.Counter(); m = collections.Counter()
    consts = collections.Counter(); orc = collections.Counter(); nw = collections.Counter()
    ch = collections.Counter(); ch_lean = [0.0]; clipu = [0]; rl = collections.Counter(); latch = collections.Counter()
    with open(out, "w") as fo:
        for name, rec in lm.recordings((stems or DEFAULT) + ["--cache", cache]):
            beach = lm.beach_constants(rec.beach)
            runs(rec, rl)
            chain = None
            for k in range(len(rec.st) - 1):
                if not rec.frame_ok(k) or int(rec.md[k]) != 2:
                    chain = None
                    continue
                s, o, i = fm.step(rec, k, beach)
                row = row_of(rec, k, s)
                if row is None:
                    chain = None
                    continue
                # Multi-frame: handler fields carried from the previous prediction.
                c = fm.step(rec, k, beach, carry=chain)[0] if chain is not None else s
                left_c = any(e.startswith("out:") for e in c.events)
                if chain is not None:
                    ch["steps"] += 1; ch["state ok"] += c.state == o.state
                    if left_c and c.state != 0x54:
                        ch["left (state only)"] += 1     # another family's handler ran next
                    else:
                        ch["fields ok"] += c.state == o.state and not fields_ok(c, o)
                        ch_lean[0] = max(ch_lean[0], abs(c.lean - o.lean))
                if c.state in fm.FSTATES and not left_c:
                    if chain is None:
                        ch["chains"] += 1
                    chain = c
                else:
                    chain = None
                if s.b1a05 and not fm.load_extra(lm.State(rec, k), rec, k).b1a05:
                    latch["0x1a05 0->1"] += 1
                latch["looped clip"] += "clip loop" in s.events
                for e in s.events:
                    if e.startswith("exit:") or e.startswith("prologue:") or e.startswith("crash"):
                        latch[e] += 1
                if int(rec.st[k]) in fm.FSTATES:
                    consts[(rec.beach, round(s.M[0x54], 4), round(s.M[0x58], 4))] += 1
                n[row] += 1
                good = s.state == o.state
                ok[row] += good
                left = any(e.startswith("out:") for e in s.events)
                if "oracle:cl" in s.events:
                    orc[row] += 1
                outs[(row, "%#x->%#x" % (int(rec.st[k]), o.state), good)] += 1
                tag = "" if good else " MISS"
                if left and s.state != 0x54:
                    fo.write("%s %d %s pred %#x rec %#x events %s%s\n" % (name, rec.H[k, 0], row, s.state, o.state,
                                                                          s.events, tag))
                    continue
                clipu[0] += s.clip_unknown
                bad = fields_ok(s, o) if good else ["state"]
                fok[row] += not bad
                mag = lambda v: float(np.linalg.norm(v))
                if "no wave2" in s.events:
                    rk4[row].append(mag(s.p_rk4 - o.pos)); nw[row] += 1
                    lean[row].append(abs(s.lean - o.lean))
                    if bad:
                        m[row] += 1
                        fo.write("%s %d %s pred %#x rec %#x bad %s events %s%s\n"
                                 % (name, rec.H[k, 0], row, s.state, o.state, bad, s.events, tag))
                    continue
                e_pos = mag(s.pos - o.pos); e_rk4 = mag(s.p_rk4 - o.pos)
                v1 = mag(o.mom) / o.mass
                e_spd = abs(mag(s.mom) / s.mass - v1) / max(v1, 1e-6)
                pos[row].append(e_pos); rk4[row].append(e_rk4); spd[row].append(e_spd)
                lean[row].append(abs(s.lean - o.lean))
                if bad or e_pos > 0.02 or e_spd > 0.02:
                    m[row] += 1
                    fo.write("%s %d %s pred %#x rec %#x pos %.2e spd %.2e bad %s events %s%s\n"
                             % (name, rec.H[k, 0], row, s.state, o.state, e_pos, e_spd, bad, s.events, tag))
    print("row     pairs  next-state       fields-exact  pos p95 (ORACLE)  speed p95 (ORACLE)  RK4-only p95")
    for row in ("0x29", "0x2a", "0x30", "entry"):
        if not n[row]:
            print("%-6s  0" % row); continue
        sc = len(pos[row]) + nw[row]
        print("%-6s %6d  %5d (%6.2f%%)  %5d/%-5d   %.2e          %.2e            %.2e"
              % (row, n[row], ok[row], 100.0 * ok[row] / n[row], fok[row], sc, pct(pos[row], 95), pct(spd[row], 95),
                 pct(rk4[row], 95)))
    print("pairs without wave2 (board update not run; pos/speed/lean over the rest): " +
          ", ".join("%s %d" % (r, nw[r]) for r in n) + "; jump-test cl ORACLE-FED: " +
          ", ".join("%s %d" % (r, orc[r]) for r in n))
    print("multi-frame: %d chains, %d carried steps, next state %d; fields exact %d of %d (the rest left the family), lean max %.1e; %s"
          % (ch["chains"], ch["steps"], ch["state ok"], ch["fields ok"], ch["steps"] - ch["left (state only)"], ch_lean[0], dict(latch)))
    print("clip ids not predicted (no timers region; the looped-clip switch needs the controller): %d pairs"
          % clipu[0])
    top = sorted(((v, x) for x, v in rl.items() if x.startswith("len ")), reverse=True)[:4]
    print("runs of 0x29/0x2a: %d; length = F-held records + 1 in %d, = F-held then 0xe in %d; commonest: %s"
          % (rl["runs"], rl["held+1"], rl["held, then 0xe"], ", ".join("%s x%d" % (x[4:], v) for v, x in top)))
    print("lean max |err|: " + ", ".join("%s %.1e" % (r, max(v)) for r, v in lean.items() if v))
    print("transitions (row, recorded, predicted-right):")
    for key, c in sorted(outs.items(), key=lambda kv: (kv[0][0], -kv[1])):
        print("  %s %s %s: %d" % (key[0], key[1], "ok" if key[2] else "MISS", c))
    print("M+0x54, M+0x58 by beach: " + "; ".join("%s %s %s (%d)" % (b, a, c, v) for (b, a, c), v in consts.items()))
    print("detail: %s" % out)


if __name__ == "__main__":
    main(sys.argv[1:])
