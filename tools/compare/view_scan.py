#!/usr/bin/env python3
"""Find the real game's view and projection matrices in memory (read-only).

Runs inside WSL as root while a ride is on screen. Scans writable mappings for

- **projection** matrices in D3D's layout: m01..m03, m10, m12, m13, m20, m21,
  m30, m31, m33 zero, m00 and m11 nonzero, m23 = +1 (D3DXMatrixPerspectiveLH:
  view-space +z goes into the screen) or -1 (the RH form: -z into the screen);
- **view** matrices: rows 0..2 of the upper 3x3 orthonormal, column 3 =
  (0,0,0,1), and the eye they imply, E = -t R^T (row-vector convention, as
  the engine multiplies, demo.rs), within 15 units of the rider.

For each view matrix it prints the eye relative to the rider and the world
directions of view-space +x (column 0), +y (column 1) and +z (column 2). With
a LH projection the camera looks along +z and +x is screen right.

    python3 view_scan.py
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive_real as dr  # noqa: E402


def main():
    import lease
    lease.guard("view_scan")
    pid = dr.find_pid()
    m = dr.Mem(pid)
    pl = m.u32(m.u32(dr.G_GAME) + 0x140)
    mat = m.floats(m.u32(pl + 8) + 0xC, 16)
    P = mat[12:15]
    print("rider", tuple(round(v, 2) for v in P), "yaw %.2f" % math.atan2(-mat[2], -mat[0]),
          "state %x" % m.u32(pl + 0x2C))
    f = open("/proc/%d/mem" % pid, "rb", 0)
    nproj = nview = 0
    for line in open("/proc/%d/maps" % pid):
        parts = line.split()
        lo, hi = (int(v, 16) for v in parts[0].split("-"))
        if "rw" not in parts[1] or hi - lo > 256 << 20 or lo >= 0x80000000:
            continue
        try:
            f.seek(lo)
            b = f.read(hi - lo)
        except OSError:
            continue
        n = len(b) // 4
        fl = struct.unpack("<%df" % n, b[:4 * n])
        for i in range(0, n - 16):
            # cheap filters first
            if fl[i + 15] == 1.0 and fl[i + 3] == 0.0 and fl[i + 7] == 0.0 and fl[i + 11] == 0.0:
                r = [fl[i:i + 3], fl[i + 4:i + 7], fl[i + 8:i + 11]]
                ok = all(abs(sum(c * c for c in row) - 1) < 1e-3 for row in r) and \
                    abs(sum(a * c for a, c in zip(r[0], r[1]))) < 1e-3 and \
                    abs(sum(a * c for a, c in zip(r[0], r[2]))) < 1e-3
                if not ok:
                    continue
                t = fl[i + 12:i + 15]
                # E = -t R^T : E_j = -sum_k t_k R[j][k]
                E = [-sum(t[k] * r[j][k] for k in range(3)) for j in range(3)]
                o = [E[j] - P[j] for j in range(3)]
                d = math.sqrt(sum(v * v for v in o))
                if d < 15:
                    col = lambda c: tuple(round(r[j][c], 3) for j in range(3))
                    det = (r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
                           - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
                           + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]))
                    print("VIEW %#x eye-rider (%.2f, %.2f, %.2f) |d| %.2f  view+x %s view+y %s "
                          "view+z %s det %+.2f" % (lo + 4 * i, *o, d, col(0), col(1), col(2), det))
                    nview += 1
            if (fl[i + 15] == 0.0 and abs(fl[i + 11]) == 1.0 and fl[i + 1] == 0.0 and
                    fl[i + 2] == 0.0 and fl[i + 3] == 0.0 and fl[i + 4] == 0.0 and
                    fl[i + 6] == 0.0 and fl[i + 7] == 0.0 and fl[i + 8] == 0.0 and
                    fl[i + 9] == 0.0 and fl[i + 12] == 0.0 and fl[i + 13] == 0.0 and
                    fl[i] != 0.0 and fl[i + 5] != 0.0 and fl[i + 10] != 0.0):
                print("PROJ %#x m00 %.4f m11 %.4f m22 %.4f m23 %+.0f m32 %.4f" % (
                    lo + 4 * i, fl[i], fl[i + 5], fl[i + 10], fl[i + 11], fl[i + 14]))
                nproj += 1
    print("%d view, %d projection candidates" % (nview, nproj))


if __name__ == "__main__":
    main()
