"""OBJECTS.md 5: every crash with code 0xc in the recordings, sorted by the
raise that can explain it.

A pair N -> N+1 counts when N is not in mode 3, N+1 is in mode 3 and N+1's
crash code (P+0xda0 = M+0xa34) is 0xc. Code 0xc has seven raising sites in the
binary (OBJECTS.md 5); for each pair this script tests the ones that do
not need the level objects, from the records:

  zone0    FUN_004b0dd0 case 0 (0x4b0e31): zone P+0xdb4 == 0, state at N
           not 0x57, N not airborne (P+0x454), mode at N not 1. The zone is
           taken from N+1: the board update's own query writes it before
           the crash test runs (it is recorded on the record the step lands
           on).
  marker   FUN_004b0dd0 0x4b10a9: mode at N is 2 or 5 and
           (pos - marker 0x2f) . A < 0, pos the body position (body+0x20),
           marker 0x2f's point (wave2 + 0x4d7c + 32*0x2f), A = P+0xe00.
           Tested twice: all three from N, and pos + marker from N+1 with A
           from N (the board update runs after the wave tick and the RK4).
  life     FUN_004cf580 0x4cfe16: mode 2 at N and wave life
           (0x952a38 - 0x949840: wave region words 7 and 0) < 2.5, from N+1
           (the wave ticks before the rider).
  late     FUN_004cf580 case 0x56 (0x4d00ac): N in state 0x56.
  mode6    FUN_004d48d0 0x4d59da: mode 6 at N (a clip-end raise, not
           tested here; it needs the clip timers).
  nowave2  mode 2 or 5 at N but a record lacks the wave2 region, so the
           marker test cannot be run (the '_lib' coverage files).
  airborne P+0x454 set at N: FUN_004b0dd0 jumps straight to the object
           test (0x4b0e05), so only the object test can raise 0xc there.

A pair none of these explains is left to the object test FUN_004ab790
(the 'objects' row). 'nowave2' pairs are not tested at all, so the
'objects' count is a lower bound. Inputs come from records N and N+1 as listed; no
step is run, nothing is predicted: this is a census.

    python tools/compare/checks/objects/crash0c.py [SNAP ...]

Prints at most 40 lines; one line per pair to
.superpowers/lane/objects_crash0c.txt.
"""
import collections
import glob
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))
import dataroot  # noqa: E402
import snapshot  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
LANE = os.path.join(REPO, ".superpowers", "lane")
MARKER = 0x2F


def files(args):
    if args:
        return args
    return sorted(set(glob.glob(os.path.join(dataroot.snap_dir(), "*.snap"))
                      + glob.glob(os.path.join(dataroot.captures(), "compare", "*.snap"))))


def u32(b, o):
    return struct.unpack_from("<I", b, o)[0]


def f32(b, o):
    return struct.unpack_from("<f", b, o)[0]


def v3(b, o):
    return struct.unpack_from("<3f", b, o)


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def marker_side(body, wave2, axis):
    if body is None or wave2 is None:
        return None
    pos = v3(body, 0x20)
    m = v3(wave2, 0x4D7C + 32 * MARKER)
    return dot((pos[0] - m[0], pos[1] - m[1], pos[2] - m[2]), axis)


def classify(n, n1):
    """n, n1: dicts of regions for records N and N+1. Returns (labels, info)."""
    pl, pl1 = n["player"], n1["player"]
    st, mode, zone, air = u32(pl, 0x2C), u32(pl, 0x34), u32(pl, 0xDB4), pl[0x454]
    axis = v3(pl, 0xE00)
    labels = []
    if air:
        labels.append("airborne")
    zone1 = u32(pl1, 0xDB4)
    if mode != 1 and not air and zone1 == 0 and st != 0x57:
        labels.append("zone0")
    side_n = side_n1 = None
    if mode in (2, 5):
        side_n = marker_side(n.get("body"), n.get("wave2"), axis)
        side_n1 = marker_side(n1.get("body"), n1.get("wave2"), axis)
        if side_n is None or side_n1 is None:
            labels.append("nowave2")
        elif side_n < 0 or side_n1 < 0:
            labels.append("marker")
    if mode == 6:
        labels.append("mode6")
    life = None
    if n1.get("wave") is not None:
        life = f32(n1["wave"], 28) - f32(n1["wave"], 0)
        if mode == 2 and life < 2.5:
            labels.append("life")
    if st == 0x56:
        labels.append("late")
    info = "st %#x md %d zone %#x/%#x air %d -> st %#x; marker side N %s N+1 %s; life %s" % (
        st, mode, zone, zone1, air, u32(pl1, 0x2C),
        "-" if side_n is None else "%.3f" % side_n,
        "-" if side_n1 is None else "%.3f" % side_n1,
        "-" if life is None else "%.2f" % life)
    return labels, info


def main():
    os.makedirs(LANE, exist_ok=True)
    rows = collections.Counter()
    lines = []
    left = []
    nfiles = 0
    for path in files(sys.argv[1:]):
        try:
            hdr, recs = snapshot.read(path)
        except Exception:
            continue
        nfiles += 1
        name = os.path.basename(path)[:-5]
        prev = None
        for r in recs:
            pl = r.regions.get("player")
            if pl and prev is not None and r.frame == prev[0] + 1:
                ppl = prev[1]["player"]
                if u32(pl, 0x34) == 3 and u32(ppl, 0x34) != 3 and u32(pl, 0xDA0) == 0xC:
                    labels, info = classify(prev[1], r.regions)
                    key = "+".join(labels) if labels else "objects"
                    rows[key] += 1
                    line = "%s %s frame %d: %s; %s" % (name, hdr.get("beach"), r.frame, key, info)
                    lines.append(line)
                    if key in ("objects", "airborne"):
                        left.append(line)
            prev = (r.frame, r.regions) if pl else None
    with open(os.path.join(LANE, "objects_crash0c.txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print("files read %d; code-0xc crash pairs %d" % (nfiles, sum(rows.values())))
    for k, v in sorted(rows.items(), key=lambda kv: -kv[1]):
        print("  %-16s %d" % (k, v))
    print("left to the object test (FUN_004ab790):")
    for line in left[:30]:
        print("  " + line)
    print("detail: .superpowers/lane/objects_crash0c.txt")


if __name__ == "__main__":
    main()
