"""AIRFIX.md (b): FUN_004c8070's prologue (0x4c8073..0x4c8097) writes the
axis o+0x34 (P+0x1880..0x1888) := the zero vector 0x6e9768 on every call,
before any branch; the type-4 set-up's early return (v.z < 0, 0x4c81cf)
keeps that zero. Here: every first pass of 0x12 (record N not 0x12,
record N+1 0x12, consecutive), split by whether the auto-yaw started
(0x1878 set with type 4 at N+1) and whether N+1's axis is zero.
Measured from the records only. Prints at most 40 lines.

    python tools/compare/checks/airfix/axis.py [SNAP ...]
"""
import collections
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import collide  # noqa: E402
import snapshot  # noqa: E402


def main():
    c = collections.Counter()
    for path in collide.files(sys.argv[1:]):
        try:
            hdr, recs = snapshot.read(path)
        except Exception:
            continue
        prev = None
        for r in recs:
            pl = r.regions.get("player")
            if pl and prev and r.frame == prev[0] + 1:
                a, b = prev[1], pl
                sa, sb = struct.unpack_from("<I", a, 0x2c)[0], struct.unpack_from("<I", b, 0x2c)[0]
                if sb == 0x12 and sa != 0x12:
                    yaw = b[0x1878] != 0 and struct.unpack_from("<I", b, 0x1858)[0] == 4
                    ax_a = struct.unpack_from("<3f", a, 0x1880)
                    ax_b = struct.unpack_from("<3f", b, 0x1880)
                    gate = a[0x461] == 0 and a[0x45f] == 0
                    c[(yaw, gate, any(ax_a), any(ax_b))] += 1
            prev = (r.frame, pl) if pl else None
    print("0x12 first passes: (auto-yaw started, 0x461 and 0x45f clear at N, axis nonzero at N, axis nonzero at N+1) -> count")
    for k, v in sorted(c.items()):
        print("  %s: %d" % (k, v))


if __name__ == "__main__":
    main()
