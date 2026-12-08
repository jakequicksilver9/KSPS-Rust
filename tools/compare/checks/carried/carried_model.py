"""The settle FUN_004d5bc0 and its slerp FUN_0049ef10 as the binary does them,
every operation rounded to f32 in the binary's operand order (WAVE_QUERY.md,
"Precision": the FPU runs at 24-bit precision). Used by check_carried.py.

Addresses (CARRIED.md section 1):
- FUN_0059b0d0: the rows scaled by 1 / |row 0|, then FUN_0049ece0;
- FUN_0049ece0: matrix -> quaternion (w, x, y, z), trace branch first;
- FUN_0049ef10: dot in the order 0, 3, 2, 1 (0x49efb2..0x49efcc), dead zone
  d > 0.999999 (0x632f84) -> start; flip; index trunc((d + 1) * -8192)
  (0x62e2d0) into the table 0x6d21c8 built by FUN_004a35a0 as
  acos((i - 8192) / 8192); |angle| < 1e-7 (0x632f80) -> start; sin/cos by
  FUN_004a3580 (fsin); no renormalisation here;
- FUN_004d6000: renormalise when |q|^2 > 1e-10, summed q0..q3 in order,
  called by FUN_004d5bc0 (0x4d5f63) on every slerp result;
- FUN_0049ee20: quaternion -> rows.
"""
import math

import numpy as np

f = np.float32
DEAD = f(0.999999)          # 0x632f84
MIN_ANGLE = f(1e-7)         # 0x632f80
TURN = f(0.991445)          # 0x4d5bc0 body, the 7.5 degree restart
_TABLE = None


def table():
    """0x6d21c8, FUN_004a35a0: table[i] = acos((i - 0x2000) * (1/8192)),
    i = 0..0x4000 (FILD, FMUL 0x633004, CRT acos, FSTP f32)."""
    global _TABLE
    if _TABLE is None:
        _TABLE = np.array([f(math.acos(float(f(i - 0x2000) * f(1.0 / 8192.0)))) for i in range(0x4001)],
                          dtype=np.float32)
    return _TABLE


def quat_game(rows):
    """FUN_0059b0d0 then FUN_0049ece0 on 3x3 rows (row vectors), f32."""
    m = np.asarray(rows, dtype=np.float32)
    ln = f(math.sqrt(float(f(f(f(m[0, 0] * m[0, 0]) + f(m[0, 1] * m[0, 1])) + f(m[0, 2] * m[0, 2])))))
    inv = f(1.0) if ln == 0 else f(f(1.0) / ln)
    p = [f(0)] * 16
    for r in range(3):
        for c in range(3):
            p[4 * r + c] = f(m[r, c] * inv)
    tr = f(f(p[5] + p[0]) + p[10])
    if tr > 0:
        s = f(math.sqrt(float(f(tr + f(1.0)))))
        w = f(s * f(0.5))
        s = f(f(0.5) / s)
        return np.array([w, f(f(p[9] - p[6]) * s), f(f(p[2] - p[8]) * s), f(f(p[4] - p[1]) * s)],
                        dtype=np.float32)
    i6, i4, u = 1, 2, 0
    if p[0] < p[5]:
        i6, i4, u = 2, 0, 1
    if p[u * 5] < p[10]:
        u, i6, i4 = 2, 0, 1
    s = f(math.sqrt(float(f(f(f(p[u * 5] - p[i6 * 5]) - p[i4 * 5]) + f(1.0)))))
    c = [f(0)] * 3
    c[u] = f(s * f(0.5))
    if s != 0:
        s = f(f(0.5) / s)
    a1, a2 = p[i6 + i4 * 4], p[i4 + i6 * 4]
    c[i6] = f(f(p[u + i6 * 4] + p[i6 + u * 4]) * s)
    c[i4] = f(f(p[u + i4 * 4] + p[i4 + u * 4]) * s)
    return np.array([f(f(a1 - a2) * s), c[0], c[1], c[2]], dtype=np.float32)


def rows_game(q):
    """FUN_0049ee20: quaternion (w, x, y, z) -> 3x3 rows, f32."""
    w, x, y, z = [f(v) for v in q]
    x2, y2, z2 = f(x + x), f(y + y), f(z + z)
    wx2 = f(x2 * w); xx2 = f(x2 * x)
    return np.array([
        [f(1) - f(f(z2 * z) + f(y2 * y)), f(f(y2 * x) - f(z2 * w)), f(f(z2 * x) + f(y2 * w))],
        [f(f(y2 * x) + f(z2 * w)), f(1) - f(f(z2 * z) + xx2), f(f(z2 * y) - wx2)],
        [f(f(z2 * x) - f(y2 * w)), f(f(z2 * y) + wx2), f(1) - f(f(y2 * y) + xx2)],
    ], dtype=np.float32)


def normalise(q):
    """FUN_004d6000 (0x4d6000..): s = ((q0 q0 + q1 q1) + q2 q2) + q3 q3; when
    s > 9.9999994e-11, q *= 1 / sqrt(s). FUN_004d5bc0 calls it on every
    slerp result (0x4d5f63), the slerp's early returns included."""
    q = np.asarray(q, np.float32)
    n2 = f(f(f(f(q[0] * q[0]) + f(q[1] * q[1])) + f(q[2] * q[2])) + f(q[3] * q[3]))
    if n2 > f(9.9999994e-11):
        k = f(f(1.0) / f(math.sqrt(float(n2))))
        q = np.array([f(k * v) for v in q], dtype=np.float32)
    return q


def slerp_game(a, b, u, dot64=False, plain_acos=False):
    """FUN_0049ef10(out, a, b, u) then FUN_004d6000 (normalise, on every
    path). dot64: the dot in f64
    (EXTRA.md 1.6's choice) instead of the f32 chain. plain_acos: acos(d)
    instead of the table (to see whether the recordings tell them apart)."""
    a = np.asarray(a, np.float32); b = np.asarray(b, np.float32); u = f(u)
    if dot64:
        d = ((float(a[0]) * float(b[0]) + float(a[3]) * float(b[3])) + float(a[2]) * float(b[2])) \
            + float(a[1]) * float(b[1])
        dead = d > float(DEAD)
        d = f(d)
    else:
        d = f(f(f(f(a[0] * b[0]) + f(b[3] * a[3])) + f(b[2] * a[2])) + f(b[1] * a[1]))
        dead = d > DEAD
    if dead:
        return normalise(a)
    if not d >= 0:      # 0x49efe5..0x49eff4: JP taken when d >= 0
        d = f(-d)
        if d > 1:
            d = f(1.0)
        b = -b
    i = int(f(f(d + f(1.0)) * f(-8192.0)))      # __ftol truncates
    th = f(math.acos(float(d))) if plain_acos else table()[-i]
    if abs(th) < MIN_ANGLE:
        return normalise(a)
    s = f(math.sin(float(th)))
    inv = f(f(1.0) / s)
    k0 = f(f(math.sin(float(f(f(f(1.0) - u) * th)))) * inv)
    k1 = f(f(math.sin(float(f(th * u)))) * inv)
    r = np.array([f(f(b[j] * k1) + f(k0 * a[j])) for j in range(4)], dtype=np.float32)
    return normalise(r)


def slerp_plain(a, b, u):
    """crates/ksps-formats/src/engine/limits.rs `slerp` (no dead zone, acos,
    lerp above 0.9999, renormalised), in f32."""
    a = np.asarray(a, np.float32); b = np.asarray(b, np.float32); u = f(u)
    d = f(np.dot(a, b))
    if d < 0:
        b = -b; d = -d
    if d > f(0.9999):
        k0, k1 = f(1) - u, u
    else:
        th = f(math.acos(float(d))); s = f(math.sin(float(th)))
        k0 = f(math.sin(float((f(1) - u) * th)) / s); k1 = f(math.sin(float(u * th)) / s)
    r = (k0 * a + k1 * b).astype(np.float32)
    return (r / f(np.sqrt(np.dot(r, r)))).astype(np.float32)


def settle(rows, clock, time, h, up, normal=None, p1838=None, slerp=slerp_game):
    """FUN_004d5bc0(up, h, which) on rows: returns (new rows, new clock).
    t = world up (0x6e7030, taken as (0,1,0)) when up, else normalize(0xd60);
    f' = row 2 less its part along t; target rows [t x f', t, f']; when not
    up and t . 0x1838 < 0.991445 the clock restarts at h."""
    R = np.asarray(rows, np.float32)
    clock = f(f(clock) + f(h))
    if clock > f(time):
        clock = f(time)
    if up:
        t = np.array([0, 1, 0], np.float32)
    else:
        n = np.asarray(normal, np.float32)
        t = (n / f(np.sqrt(np.dot(n, n)))).astype(np.float32)
    fr = R[2]
    fp = (fr - t * f(np.dot(fr, t))).astype(np.float32)
    l2 = f(np.dot(fp, fp))
    if l2 > f(1e-10):
        fp = (fp * f(f(1.0) / f(math.sqrt(float(l2))))).astype(np.float32)
    if not up:
        d = f(np.dot(t, np.asarray(p1838, np.float32)))
        if d <= 1.0 and (d < -1.0 or d < TURN):
            clock = f(h)
    T = np.stack([np.cross(t, fp), t, fp]).astype(np.float32)
    u = f(clock / f(time)) if time > 0 else f(1.0)
    q = slerp(quat_game(R), quat_game(T), u)
    return rows_game(q).astype(np.float64), float(clock)
