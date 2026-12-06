#!/usr/bin/env python3
"""The real game against itself: one saved condition, one key script, several runs.

    python3 tools/compare/repeat_real.py --keys script.txt --seconds 20 --runs 2 \\
        --out captures/compare/repeat_<name> [--data] [--state 4a] [--condition saved.snap]

Root inside WSL; the game must be running in a free surf. Attaches with
gamectl (fixed step on) and pins the rider's step h to 1/60
(coverage_real.HPin). The saved condition: at a stop with the rider standing
in state `--state` (default 0x4a, steady riding), the player object, body,
both node matrices and the wave globals (coverage_real.place, the regions of
snap_real.REGIONS) are read and kept, in `<out>/condition.snap` (record 0 the
saved stop, record 1 the next frame as the game played it). With `--data` the
image's writable globals (.data, .data1) are saved too (`condition.data`) and
written back before the regions, and the globals words that differ on the
first frame are printed. `--condition` reuses a condition saved earlier in this
session (regions only: see DATA below). For
each run: write the condition back, check the first frame after the write
against the saved next frame (the words that differ are printed: state living
outside the regions), then play the key script (snap_real format) and record
every frame to `<out>/run<i>.snap`.

Prints, for each pair of runs against run 0, the time (game seconds, 60 frames
per second) at which the two runs' rider positions (node+0x30) first part by
more than 0.01, 0.1, 1 and 5 units, and the first frame their state ids differ.
"""

import argparse
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import coverage_real as cr  # noqa: E402
import snap_real            # noqa: E402
import snapshot             # noqa: E402

THRESHOLDS = (0.01, 0.1, 1.0, 5.0)


def euclid(a, b):
    return math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b)))


def parting(a, b):
    """a, b: lists of Records (index = frames since the write). Returns
    ({threshold: frame or None}, first state-difference frame or None, n)."""
    n = min(len(a), len(b))
    out = {t: None for t in THRESHOLDS}
    first_state = None
    for k in range(n):
        ra, rb = a[k], b[k]
        if (ra.flags | rb.flags) & snapshot.NO_RIDER:
            continue
        d = euclid(cr.node_pos(ra), cr.node_pos(rb))
        for t in THRESHOLDS:
            if out[t] is None and d > t:
                out[t] = k
        if first_state is None and cr.state_of(ra) != cr.state_of(rb):
            first_state = k
    return out, first_state, n


def fmt_parting(p, fs, n):
    cells = ["%g: %s" % (t, "%.2f s (frame %d)" % (k / 60, k) if k is not None
                         else "never in %.1f s" % (n / 60)) for t, k in p.items()]
    return "; ".join(cells) + "; states first differ: %s" % (
        "%.2f s (frame %d)" % (fs / 60, fs) if fs is not None else "never")


# The image's writable globals (.data, VirtualSize 0x6848d8 at 0x658000, and
# .data1): --data saves and restores all of them with the regions. Measured:
# restored within the same attach it works (the 20 s coast below); restored
# from a condition saved by an earlier attach (the game ran unheld in between)
# it hung the game (no frame after the write; restarted). So --data refuses
# --condition.
DATA = [(0x658000, 0x6848D8), (0xCDD000, 0x8E0)]


def read_data(g):
    return [g.read(a, n) for a, n in DATA]


def write_data(g, blobs):
    for (a, n), b in zip(DATA, blobs):
        g.write(a, b)


def data_diff(want, got):
    """Words of the globals that differ: [(address, want, got)]."""
    out = []
    for (a, n), w, gt in zip(DATA, want, got):
        if w == gt:
            continue
        for o in range(0, n - 3, 4):
            if w[o:o + 4] != gt[o:o + 4]:
                out.append((a + o, w[o:o + 4], gt[o:o + 4]))
    return out


def get_standing(rig, settle=60, want=0x4A):
    rig.unpause()
    for i in range(1800):
        s = rig.stop()
        rig.unidle(s)
        if s.regions is not None and cr.state_of(s.regions) not in cr.RIDING_NOT \
                and not s.regions[0][0x454]:
            break
        # paddle (Up) toward the wave; F every other 20 frames. Measured: from
        # the respawn (state 4) F alone does not stand him up.
        rig.keys(["Up", "f"] if (i // 20) % 2 == 0 else ["Up"])
        rig.step()
    else:
        raise RuntimeError("the rider did not stand up")
    rig.keys([])
    for _ in range(settle):
        rig.step()
    for _ in range(600):
        s = rig.stop()
        if s.regions is None or cr.state_of(s.regions) in cr.RIDING_NOT:
            return get_standing(rig, settle, want)
        if want is None or cr.state_of(s.regions) == want:
            return s
        rig.step()
    raise RuntimeError("no frame in state %x" % want)


def run(keys, frames, runs, out, condition=None, data=False, state=0x4A, log=print):
    os.makedirs(out, exist_ok=True)
    note = cr.H_NOTE + "repeat_real.py: "
    results = []
    rig = cr.Rig()
    try:
        beach = cr.tap_real.beach_name(rig.p) or ""
        if condition:
            _, recs = snapshot.read(condition)
            recs = list(recs)
            saved, saved_next = recs[0], recs[1]
            rig.unpause()
            if data:
                blobs = load_data(condition)
        else:
            s = rig.stop()
            rig.unidle(s)
            s = get_standing(rig, want=state)
            if data:
                blobs0 = read_data(rig.g)
            rig.step()
            n1 = rig.stop()
            if data:
                nblobs = read_data(rig.g)
                save_data(os.path.join(out, "condition.snap"), blobs0, nblobs)
                blobs = [blobs0, nblobs]
            rec = cr.Recorder(os.path.join(out, "condition.snap"), beach,
                              note + "record 0 is the saved condition, record 1 the next frame.")
            rec.write(s)
            rec.write(n1)
            rec.close()
            saved, saved_next = s, n1
        for i in range(runs):
            rig.unpause()
            if data:
                write_data(rig.g, blobs[0])
            cr.place(rig.g, rig.p, saved.regions)
            rec = cr.Recorder(os.path.join(out, "run%d.snap" % i), beach,
                              note + "run %d: the condition written back at the stop "
                              "before record 0 (WRITTEN), then the key script from record 0."
                              % i)
            try:
                for k in range(frames):
                    rig.step()
                    s = rig.stop()
                    if k == 0:
                        rep = cr.compare(saved_next.regions, s.regions)
                        log("run %d, first frame after the write vs the saved next frame:\n%s"
                            % (i, cr.fmt_diff(rep, 60)))
                        results.append(rep)
                        if data:
                            dd = data_diff(blobs[1], read_data(rig.g))
                            log("  globals: %d words differ from the saved next frame's%s" % (
                                len(dd), "".join("\n    %#x want %s got %s" % (
                                    a, w.hex(), gt.hex()) for a, w, gt in dd[:40])))
                    rec.write(s, written=k == 0)
                    for down, name in keys.get(k, ()):
                        rig.key(name, down)
            finally:
                rig.keys([])
                rec.close()
    finally:
        rig.close()
    recs = [list(snapshot.read(os.path.join(out, "run%d.snap" % i))[1]) for i in range(runs)]
    lines = []
    for i in range(1, runs):
        p, fs, n = parting(recs[0], recs[i])
        lines.append("run 0 vs run %d (%s, %d frames): %s" % (i, beach, n, fmt_parting(p, fs, n)))
    for ln in lines:
        log(ln)
    with open(os.path.join(out, "parting.txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
    return results, lines


def save_data(cond, before, after):
    with open(os.path.splitext(cond)[0] + ".data", "wb") as f:
        for b in before + after:
            f.write(b)


def load_data(cond):
    with open(os.path.splitext(cond)[0] + ".data", "rb") as f:
        raw = f.read()
    out, o = [], 0
    for _ in range(2):
        part = []
        for _, n in DATA:
            part.append(raw[o:o + n])
            o += n
        out.append(part)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--keys", help="key script (snap_real format); none = no keys")
    ap.add_argument("--seconds", type=float, default=20)
    ap.add_argument("--runs", type=int, default=2)
    ap.add_argument("--out", required=True)
    ap.add_argument("--condition", help="a condition.snap saved earlier in this session")
    ap.add_argument("--state", type=lambda v: int(v, 16), default=0x4A,
                    help="state id (hex) the saved condition is taken in (default 4a)")
    ap.add_argument("--data", action="store_true",
                    help="also save and restore the image's writable globals (.data, .data1)")
    a = ap.parse_args()
    import lease
    lease.guard("repeat_real")
    if a.data and a.condition:
        ap.error("--data cannot be used with --condition (a stale globals image hangs the game)")
    keys = snap_real.load_keys(a.keys) if a.keys else {}
    # key names in scripts are X keysyms (snap_real); F is "f" etc.
    run(keys, int(round(a.seconds * 60)), a.runs, a.out, a.condition, a.data, a.state)


if __name__ == "__main__":
    main()
