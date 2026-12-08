"""LANDING.md as executable Python: the landing branch of the board update
FUN_004b2480 (0x4b2ea8..0x4b2fee) and the tests it calls, FUN_004b19e0,
FUN_004b11f0, the trick-crash code FUN_004b1520, and the choice between
the crash FUN_004b0520(code, 0) and the assisted crash FUN_004b0c10(0x140, 0x141).

Every function takes a plain namespace `t` of the values the code reads at
the moment of the landing test; the checker (check_landing.py) says which
come from record N, which from the step's own inputs, and which from record
N+1 (ORACLE-FED). Constants are read from kspsOLD.exe (addresses below).

It is a checker, not the port.
"""
import math

import numpy as np

f32 = np.float32

# Image constants (float32 in .rdata; read with limits_model.exe_bytes)
LEVEL_COS = float(f32(0.9063))      # 0x63365c: |row1 . up| above this skips the heading grade
G_COS12 = float(f32(0.9781476))     # 0x63312c: cos 12 deg
G_COS30 = float(f32(0.866))         # 0x633130: cos 30 deg
G_COS60 = float(f32(0.5))           # 0x633134: cos 60 deg
C_COS22 = float(f32(0.924))         # 0x633650: FUN_004b1520's bands
C_COS67 = float(f32(0.383))         # 0x63364c (and -0.383 at 0x633648)
C_COS22N = float(f32(-0.924))       # 0x633644
EPS = float(f32(1e-5))              # 0x6330e0, squared at each use (x87, unrounded)
BISECT = float(f32(0.70710677))     # 0x633640
WATER_K = float(f32(0.3))           # 0x6682f8: FUN_004b1520's drift term
SPIN_NEAR = float(f32(0.35))        # 0x6682d0: FUN_004aeed0(0, 1)'s half-turn slack
PI = float(f32(math.pi))            # 0x6330e4
DAMP = 0.25                         # 0x62e40c: a clean landing's momentum.y factor
LAND_STATES = (0xc, 0xb, 0x59, 1)   # 0x4b2ed3..0x4b2eee
NO_GRADE_ZONES = (7, 8, 0)          # 0x4b1ada..0x4b1aee
ABLATE = set()   # check_landing --ablate: drop or invert one gate (evidence for each)
UP = np.array([0.0, 1.0, 0.0])      # 0x6e7030 (.bss, (0,1,0) at run time)
ZAX = np.array([0.0, 0.0, 1.0])     # 0x6e91e0


def r32(v):
    """Round to float32 (a store), keeping float64 for the arithmetic."""
    return np.asarray(v, np.float64).astype(f32).astype(np.float64)


# The x87 runs at 24-bit precision in the game (every step of FLIP.md's air
# turn is bit-equal only when each operation is rounded to float32), so the
# arithmetic below is float32, one rounding per instruction, in the
# instructions' order.

def _sq3(x, y, z):
    """((x x + y y) + z z) in float32."""
    x, y, z = f32(x), f32(y), f32(z)
    return f32(f32(f32(x * x) + f32(y * y)) + f32(z * z))


def _normalize(v, q):
    """v * (1 / sqrt q) per component when q > 1e-5^2 (float32), else v."""
    v = [f32(c) for c in v]
    if q > f32(f32(EPS) * f32(EPS)):
        inv = f32(f32(1.0) / f32(np.sqrt(f32(q))))
        return np.array([float(f32(c * inv)) for c in v]), True
    return np.array([float(c) for c in v]), False


def _dot3(a, b):
    """((a.z b.z + a.y b.y) + a.x b.x) in float32: the order every test here uses."""
    a = [f32(c) for c in a]; b = [f32(c) for c in b]
    return f32(f32(f32(a[2] * b[2]) + f32(a[1] * b[1])) + f32(a[0] * b[0]))


def b5f60(t):
    """FUN_004b5f60 (on M): the board node's world position (record N's node2
    translation: the node is mirrored after the test) within sqrt(0.4) of the
    surface point M+0xa88 (P+0xdf4); y ignored when M+0xf2 (P+0x45e) is set."""
    d = np.asarray(t.node_t, float) - np.asarray(t.surface_point, float)
    if t.b45e:
        d[1] = 0.0
    return float(d @ d) < 0.4


def db420(t):
    """FUN_004db420 (on P): 1 when (P+0x1924 != -1 or control 0xcf, F, is
    held) and (P+0x45f or FUN_004b5f60)."""
    if t.i1924 == -1 and not t.f_held:
        return False
    return bool(t.b45f or b5f60(t))


def code_1520(t, detail=False):
    """FUN_004b1520: the trick-crash code 0..7 into M+0xa34 (crash_code
    P+0xda0). f = node row 2 (Z through record N's board node), flattened and
    normalised; m = momentum with x - 0.3 * water_velocity.x, flattened and
    normalised; c = f . m; s = (f x m) . up; stance = P+0x1dc."""
    fx, fz = f32(t.node_rows[2][0]), f32(t.node_rows[2][2])
    f, _ = _normalize([fx, 0.0, fz], f32(f32(fz * fz) + f32(fx * fx)))        # 0x4b153e..0x4b1581
    mx = f32(f32(t.mom[0]) - f32(f32(WATER_K) * f32(t.water_x)))              # 0x4b15e6..0x4b15fe
    mz = f32(t.mom[2])
    m, _ = _normalize([mx, 0.0, mz], f32(f32(mz * mz) + f32(mx * mx)))        # 0x4b1602..0x4b163d
    c = float(f32(f32(f32(m[2] * f[2]) + f32(f[0] * m[0])) + f32(m[1] * f[1])))
    cr = np.array([f[1] * m[2] - f[2] * m[1], f[2] * m[0] - f[0] * m[2], f[0] * m[1] - f[1] * m[0]])
    s = float(_dot3(UP, cr))
    same = (s >= 0.0) == bool(t.stance)
    if c >= C_COS22:
        code = 0
    elif c >= C_COS67:
        code = 5 if same else 4
    elif c >= -C_COS67:
        code = 3 if same else 2
    elif c >= C_COS22N:
        code = 7 if same else 6
    else:
        code = 1
    return (code, c, s, f, m) if detail else code


def mirror_ref(ref, breaks):
    """FUN_004b19e0 0x4b1b2b..0x4b1d47: x := |x|, negated on a break-flag
    beach; the larger of |y|, |z| is negated, the other zeroed (z zeroed on a
    tie); the result normalised when |.|^2 > 1e-10. Returns (ref', which)
    with which = 'z0' or 'y0'."""
    x = abs(float(f32(ref[0])))
    if breaks:
        x = -x
    y, z = float(f32(ref[1])), float(f32(ref[2]))
    if abs(y) >= abs(z):             # 0x4b1b77 JP: |y| >= |z| (or unordered) -> 0x4b1c75
        v = [x, -y, 0.0]; which = "z0"
    else:
        v = [x, 0.0, -z]; which = "y0"
    v, _ = _normalize(v, _sq3(v[0], v[1], v[2]))
    return v, which


def grade_19e0(dot):
    """The bands of 0x4b1d65..0x4b1e2b. Returns the grade, or None for the
    crash band [-0.5, 0.5]."""
    if dot > G_COS12:
        return 1
    if dot > G_COS30:
        return 0
    if dot > G_COS60:
        return 2
    if dot < -G_COS12:
        return 0x11
    if dot < -G_COS30:
        return 0x10
    if dot < -G_COS60:
        return 0x12
    return None


def test_19e0(t):
    """FUN_004b19e0 on M. Returns a dict: ret (the AL result), grade (written
    to M+0xa30 = P+0xd9c, or None when not written), ref (P+0xdc8 after),
    zero19d0 (P+0x19d0..0x19ec zeroed), code (M+0xa34 from FUN_004b1520, or
    None), hint (FUN_00447100's id or None), branch (a label)."""
    out = dict(ret=0, grade=None, ref=r32(t.ref), zero19d0=False, code=None, hint=None, branch="")
    # FUN_004aeed0(0, 1) first: a score event only (no field the checker reads).
    if t.state == 0x59 and "0x59" not in ABLATE:         # 0x4b1a13
        out.update(grade=0, branch="0x59")
        return out
    if t.b1828 or t.b15d8:                               # 0x4b1a1d / 0x4b1a25
        out["zero19d0"] = True                           # 0x4b1a31..0x4b1a5b
        if not t.ecfdc:                                  # 0x4b1a61
            out["code"] = code_1520(t)
            if not t.player2 and not t.b462:             # 0x4b1a76..0x4b1a94
                out["hint"] = 9
            out.update(ret=1, branch="trick")
            return out
    elif t.b462:                                         # 0x4b1aa3: neither flag, 0x462 set
        out.update(ret=1, branch="assist")
        return out
    # 0x4b1ab5: the gate. Any of these -> grade 0, clean.
    if t.db420:
        out.update(grade=0, branch="tube")
        return out
    if t.b461 and "0x461" not in ABLATE:
        out.update(grade=0, branch="0x461")
        return out
    if t.zone in NO_GRADE_ZONES and "zone" not in ABLATE:
        out.update(grade=0, branch="zone")
        return out
    tilt = abs(float(_dot3(UP, t.row1)))                # 0x4b1af4..0x4b1b16
    level = tilt > LEVEL_COS                             # 0x4b1b18
    if "tilt" in ABLATE:
        level = False
    elif "tilt reversed" in ABLATE:
        level = not level
    if level:
        out.update(grade=0, branch="level")
        return out
    ref, which = mirror_ref(t.ref, t.breaks)             # 0x4b1b2b..
    out["ref"] = ref
    hx, hy, hz = (f32(c) for c in t.heading)
    if which == "z0":                                    # (x, y) of the heading, 0x4b1cfe..
        hv, _ = _normalize([hx, hy, 0.0], f32(f32(hx * hx) + f32(hy * hy)))
    else:                                                # (x, z), 0x4b1c13..
        hv, _ = _normalize([hx, 0.0, hz], f32(f32(hx * hx) + f32(hz * hz)))
    dot = float(_dot3(hv, ref))
    out["dot"] = dot
    g = grade_19e0(dot)
    if g is not None:
        out.update(grade=g, branch="graded")
        return out
    out["zero19d0"] = True                               # 0x4b1e41..0x4b1e75
    if t.ecfdc:                                          # 0x4b1e7b: returns 0, grade unwritten
        out.update(branch="crash band, 0x6ecfdc")
        return out
    out["code"] = code_1520(t)
    if not t.player2:
        out["hint"] = 5
    out.update(ret=1, branch="crash band")
    return out


def test_11f0(t):
    """FUN_004b11f0 on M (taken instead when P+0x460 is set and P+0x45f
    clear). The reference becomes the bisector of A = (A.x, 0, A.z)
    (M+0xa94/0xa9c = P+0xe00/0xe08) and -Z made perpendicular to A,
    normalised; the heading's (x, 0, z) is graded against it."""
    out = dict(ret=0, grade=None, ref=r32(t.ref), zero19d0=False, code=None, hint=None, branch="")
    if t.b1828 or t.b15d8:                               # 0x4b1205..0x4b1217
        out["zero19d0"] = True
        if not t.ecfdc:
            out["code"] = code_1520(t)
            out.update(ret=1, branch="trick")
            return out
    ax, az = f32(t.A[0]), f32(t.A[2])
    nz = [f32(-ZAX[0]), f32(-ZAX[1]), f32(-ZAX[2])]
    d = f32(f32(f32(az * nz[2]) + f32(nz[0] * ax)) + f32(nz[1] * f32(0.0)))  # 0x4b128a..0x4b12a6
    v = [f32(nz[0] - f32(ax * d)), f32(nz[1] - f32(f32(0.0) * d)), f32(nz[2] - f32(az * d))]
    v, _ = _normalize(v, _sq3(*v))                       # FUN_004025e0, 0x4b12e4..
    w = [f32(f32(v[0]) + ax), f32(v[1]), f32(az + f32(v[2]))]
    ref = np.array([float(f32(c * f32(BISECT))) for c in w])
    out["ref"] = ref
    hx, hz = f32(t.heading[0]), f32(t.heading[2])
    hv, _ = _normalize([hx, 0.0, hz], _sq3(hx, 0.0, hz))
    dot = float(_dot3(hv, ref))
    out["dot"] = dot
    if dot > G_COS12:
        out.update(grade=1, branch="graded")
    elif dot > G_COS60:
        out.update(grade=0, branch="graded")
    elif dot < -G_COS12:
        out.update(grade=0x11, branch="graded")
    elif dot < -G_COS60:
        out.update(grade=0x10, branch="graded")
    else:
        out["zero19d0"] = True                           # FUN_004b14e0
        if t.ecfdc:
            out.update(branch="crash band, 0x6ecfdc")
            return out
        out["code"] = code_1520(t)
        out.update(ret=1, branch="crash band")
    return out


def landing(t):
    """The landing branch (0x4b2ea8..0x4b2fee), entered on contact (height <
    0.05). Returns a dict with 'outcome' in
      'no landing'  body velocity y >= 0 (0x4b2eab): nothing below runs;
      'not graded'  state not in 0xc/0xb/0x59/1: airborne etc. cleared only;
      'clean'       momentum.y *= 0.25 (0x4b2fdf), then the clears;
      'crash'       FUN_004b0520(code, 0): state 0x54, mode 3 (LIMITS.md 3.1);
      'assist crash' FUN_004b0c10(0x140, 0x141): state 0x54, mode 3, no code;
    plus 'test' (the test's dict, or None), 'a70' (0xddc := 1.0 when airborne)
    and 'early_return': the board update returns at once (0x4b2fb6: a
    FUN_004b19e0 crash through FUN_004b0520, whose codes 0..7 all launch and
    set steer_mode 8). A FUN_004b11f0 crash jumps to the clears instead."""
    out = dict(outcome=None, test=None, a70=bool(t.air), turn_rate_zero=False, early_return=False)
    if not t.vel_y < 0.0:
        out["outcome"] = "no landing"
        return out
    if t.state not in LAND_STATES:
        out["outcome"] = "not graded"
        return out
    out["turn_rate_zero"] = True                         # 0x4b2f1b: P+0xdd8 := 0
    if t.b460:
        if t.b45f:                                       # 0x4b2f25: no test
            out["outcome"] = "clean"
            return out
        r = test_11f0(t)
        out["test"] = r
        out["outcome"] = "crash" if r["ret"] else "clean"
        return out
    r = test_19e0(t)
    out["test"] = r
    if not r["ret"]:
        out["outcome"] = "clean"
    elif t.b462:                                         # 0x4b2f76
        out["outcome"] = "assist crash"
    else:
        out["outcome"] = "crash"
        out["early_return"] = True
    return out
