"""AIRFIX.md (d): the rider node (`node`, *(P+8)+0xc) against the board node
(`node2`, *(P+0xe18)+0xc) in state 0x59, per recording, grouped by the
0x59 clip (P+0x210), clip2 (P+0x216), 0x461 and the beach.

Measured from record N only (no step). Prints at most 40 lines; detail to
.superpowers/lane/airfix_node59.txt.

    python tools/compare/checks/airfix/node59.py [SNAP ...]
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

LANE = os.path.abspath(os.path.join(HERE, "..", "..", "..", "..", ".superpowers", "lane"))


def mat(b):
    m = struct.unpack_from("<16f", b, 0)
    return [m[0:3], m[4:7], m[8:11]], m[12:15]


def local(node, node2):
    """node's translation in node2's frame: (t - t2) . rows2."""
    r2, t2 = mat(node2)
    _, t = mat(node)
    d = [t[i] - t2[i] for i in range(3)]
    return tuple(sum(d[i] * r2[k][i] for i in range(3)) for k in range(3))


def files(args):
    if args:
        return args
    s = dataroot.snap_dir()
    c = os.path.join(dataroot.captures(), "compare")
    return sorted(glob.glob(os.path.join(s, "*.snap")) + glob.glob(os.path.join(c, "plan[67]_*.snap")))


def main():
    groups = collections.defaultdict(list)
    # Each run of 0x59 records: (state and mode before it, entered by a
    # WRITTEN record, any record at node2).
    segs = collections.Counter()
    for path in files(sys.argv[1:]):
        try:
            hdr, recs = snapshot.read(path)
        except Exception:
            continue
        if not any(r["name"] == "node2" for r in hdr["regions"]):
            continue
        name = os.path.basename(path)
        prev = seg = None
        for r in recs:
            pl = r.regions.get("player")
            if not pl or struct.unpack_from("<I", pl, 0x2c)[0] != 0x59:
                if seg:
                    segs[seg] += 1
                seg = None
                prev = None
                if pl:
                    prev = (struct.unpack_from("<I", pl, 0x2c)[0], struct.unpack_from("<I", pl, 0x34)[0])
                continue
            off = local(r.regions["node"], r.regions["node2"])
            at2 = max(abs(x) for x in off) < 1e-4
            if seg is None:
                seg = (hdr.get("beach", "?")[:3], "%#x/%d" % prev if prev else "-", bool(r.flags & 8), at2)
            elif at2 and not seg[3]:
                seg = seg[:3] + (True,)
            clip, clip2 = struct.unpack_from("<hh", pl, 0x210)[0], struct.unpack_from("<h", pl, 0x216)[0]
            key = (hdr.get("beach", "?")[:3], clip, clip2, pl[0x461])
            groups[key].append((name, r.frame, off))
    os.makedirs(LANE, exist_ok=True)
    with open(os.path.join(LANE, "airfix_node59.txt"), "w") as f:
        for key, v in sorted(groups.items()):
            for name, fr, off in v:
                f.write("%s %s %d %.6f %.6f %.6f\n" % (key, name, fr, *off))
    print("0x59 runs: (beach, state/mode before, entered by a WRITTEN record, any record at node2) -> runs")
    for k, v in sorted(segs.items()):
        if k[0] == "TRE" or k[3]:
            print("  %s: %d" % (k, v))
    print("0x59 records: beach, clip 0x210, clip2 0x216, 0x461 -> count, rider node offset in node2 frame")
    for key, v in sorted(groups.items()):
        zero = sum(1 for _, _, o in v if max(abs(x) for x in o) < 1e-4)
        ys = sorted(o[1] for _, _, o in v)
        print("%s %-5s clip %#x clip2 %#x 461=%d: %5d records, %5d at node2 (|off|<1e-4), offset.y median %.5f" % (
            "", key[0], key[1] & 0xffff, key[2] & 0xffff, key[3], len(v), zero, ys[len(ys) // 2]))


if __name__ == "__main__":
    main()
