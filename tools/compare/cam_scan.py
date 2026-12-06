#!/usr/bin/env python3
"""Find the in-ride camera's eye position in the real game's memory.

Runs inside WSL as root, read-only. Scans the process's writable mappings
for float triples E with 2 < |E - P| < 12 (P = the rider's position), then
re-checks the survivors at later moments (the rider having moved) and keeps
the addresses that stay within that shell every time. Prints survivors with
their offsets from the rider. Used to settle which way the camera looks
(PROBES.md / REAL_TAP.md, "Is the picture mirrored?").

    python3 cam_scan.py [--passes 6] [--gap 1.5]
"""
import argparse
import math
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive_real as dr  # noqa: E402


def rider(m):
    pl = m.u32(m.u32(dr.G_GAME) + 0x140)
    mat = m.floats(m.u32(pl + 8) + 0xC, 16)
    return mat[12:15], math.atan2(-mat[2], -mat[0])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--passes", type=int, default=6)
    ap.add_argument("--gap", type=float, default=1.5)
    a = ap.parse_args()
    import lease
    lease.guard("cam_scan")
    pid = dr.find_pid()
    m = dr.Mem(pid)
    regions = []
    for line in open("/proc/%d/maps" % pid):
        parts = line.split()
        lo, hi = (int(v, 16) for v in parts[0].split("-"))
        if "rw" in parts[1] and hi - lo < 256 << 20 and lo < 0x80000000:
            regions.append((lo, hi))
    P, _ = rider(m)
    cands = []
    f = open("/proc/%d/mem" % pid, "rb", 0)
    for lo, hi in regions:
        try:
            f.seek(lo)
            b = f.read(hi - lo)
        except OSError:
            continue
        n = len(b) // 4
        fl = struct.unpack("<%df" % n, b[:4 * n])
        for i in range(n - 2):
            x = fl[i] - P[0]
            if -12 < x < 12:
                y = fl[i + 1] - P[1]
                if 0.2 < y < 6:
                    z = fl[i + 2] - P[2]
                    if -12 < z < 12:
                        d = math.sqrt(x * x + y * y + z * z)
                        if 2 < d < 12:
                            cands.append(lo + 4 * i)
    print("pass 0: %d candidates, rider %s" % (len(cands), P), flush=True)
    for k in range(a.passes):
        time.sleep(a.gap)
        P, yaw = rider(m)
        keep = []
        for ad in cands:
            try:
                e = m.floats(ad, 3)
            except (OSError, struct.error):
                continue
            o = [e[j] - P[j] for j in range(3)]
            d = math.sqrt(sum(v * v for v in o))
            if 1 < d < 20 and -1 < o[1] < 8:
                keep.append(ad)
        cands = keep
        print("pass %d: %d candidates, rider %s yaw %.2f" % (k + 1, len(cands), P, yaw), flush=True)
    P, yaw = rider(m)
    for ad in cands[:40]:
        e = m.floats(ad, 3)
        o = [e[j] - P[j] for j in range(3)]
        print("%#x eye-rider (%.2f, %.2f, %.2f) |xz| %.2f bearing atan2(z,x) %.1f deg" % (
            ad, o[0], o[1], o[2], math.hypot(o[0], o[2]), math.degrees(math.atan2(o[2], o[0]))))


if __name__ == "__main__":
    main()
