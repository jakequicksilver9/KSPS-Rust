//! The landing tests, as `tools/compare/LANDING.md` reads them. Lane B.
//!
//! - The landing branch of the board update `FUN_004b2480`
//!   (`0x4b2f15..0x4b2fdf`, LANDING.md 2 steps 5-8) for states `0xc`,
//!   `0xb`, `0x59` and 1: the test, then a clean landing (`momentum.y *=
//!   0.25`) or a crash. `ride.rs`'s `board_update` calls it on contact with
//!   the body's velocity y below 0, after this frame's first query and the
//!   heading copy, so the rows are this frame's after the arm,
//!   `FUN_004d5bc0` and the spin controller (LANDING.md 1).
//! - `FUN_004b19e0` (LANDING.md 3), the test when `0x460` is clear.
//! - `FUN_004b11f0` (LANDING.md 4), the test when `0x460` is set and `0x45f`
//!   clear.
//! - `FUN_004b1520` (LANDING.md 5), the trick-crash code 0..7.
//! - `FUN_004b0c10(0x140, 0x141)` (LANDING.md 6.2), the crash with `0x462`
//!   set; `FUN_004b0520(code, 0)` is limits.rs's [`Sim::crash`].
//!
//! Every x87 step is an f32 operation in the binary's order (LANDING.md 10,
//! "Precision": the `ref` rewrite is bit-equal only that way).
//!
//! Not ported, as no snapshot field changes: `FUN_004aeed0(0, 1)`'s
//! half-turn credit on the score object, the hint messages
//! `FUN_00447100(9 / 5)`, the splash effects, `FUN_004d8b20`'s cue, and
//! `FUN_004b0c10`'s camera, feedback and broadcast calls.
//!
//! ORACLE-FED reads in this file: none. Zone, `surface_point` and
//! `water_velocity` are this frame's first query's (the board update's, with
//! its own oracle accounting); the rows and heading are the port's own; the
//! node is record N's.

use crate::engine::limits::q;
use crate::engine::ride::{BTN_F, Sim, V, b, dot, note, p, rb, rv, sub, wb, wf, wu, wv};

/// Player-object offsets the landing tests read and write (LANDING.md 8;
/// names from `field_map.d/landing.json`).
mod o {
    pub const P45C: usize = 0x45c;
    pub const P45D: usize = 0x45d;
    /// Byte `air_pull_line`.
    pub const P45E: usize = 0x45e;
    pub const P45F: usize = 0x45f;
    pub const P460: usize = 0x460;
    /// Byte `air_from_ride`.
    pub const P461: usize = 0x461;
    /// Byte `air_assist`.
    pub const P462: usize = 0x462;
    /// u32 `landing_grade` (`M+0xa30`).
    pub const GRADE: usize = 0xd9c;
    /// vec3 `landing_ref_dir` (`M+0xa5c`).
    pub const REF: usize = 0xdc8;
    /// i32: -1, or a tube id (`FUN_004db420`).
    pub const W1924: usize = 0x1924;
    /// Byte `trick_pending`; u32 `trick_current`, `0x1818`, `trick_request`
    /// (`FUN_004c8f10`).
    pub const TRICK_PENDING: usize = 0x1827;
    pub const TRICK_CURRENT: usize = 0x1814;
    pub const P1818: usize = 0x1818;
    pub const TRICK_REQUEST: usize = 0x181c;
    /// `prop_hit_0..2`, `prop_hit_count`, `prop_hit_b_0..2`,
    /// `prop_hit_b_count`: `0x19d0..=0x19ec`, eight dwords.
    pub const PROP_HIT: usize = 0x19d0;
    pub const PROP_HIT_END: usize = 0x19f0;
    /// The body's word at `+0x94`, zeroed by `FUN_004d8c20`.
    pub const BODY_94: usize = 0x94;
}

/// `0x63365c`: the tilt gate's level cosine (cos 25 degrees).
const LEVEL_COS: f32 = 0.9063;
/// `0x63312c`, `0x633130`, `0x633134`: the grade bands (cos 12, 30, 60).
const G_COS12: f32 = 0.978_147_6;
const G_COS30: f32 = 0.866;
const G_COS60: f32 = 0.5;
/// `0x633650`, `0x63364c`, `0x633648`, `0x633644`: `FUN_004b1520`'s bands.
const C_COS22: f32 = 0.924;
const C_COS67: f32 = 0.383;
const C_COS67N: f32 = -0.383;
const C_COS22N: f32 = -0.924;
/// `0x6682f8`: `FUN_004b1520`'s drift term.
const WATER_K: f32 = 0.3;
/// `0x633640`: `FUN_004b11f0`'s bisector.
const BISECT: f32 = 0.707_106_77;
/// `0x6330e0` squared: every normalisation's small-length test.
const TINY2: f32 = 1.0e-5 * 1.0e-5;
/// `0x62e40c`: a clean landing's momentum.y factor.
const LANDING_DAMP: f32 = 0.25;
/// `DAT_006ecfdc`, the debug toggle "No Wipeouts": no store in the image,
/// 0 in play (LANDING.md 3). Kept so the branches read as the binary's.
const NO_WIPEOUTS: bool = false;
/// `FUN_004b0c10(0x140, 0x141)`: the assisted crash's wipe clips 4 and 5.
const ASSIST_CLIPS: (i32, i32) = (0x140, 0x141);
/// `FUN_004d8c20`: the pelvis floor below the pelvis point, and the settle
/// time (`0x1964`).
const ASSIST_FLOOR: f32 = 1.5;
const ASSIST_SETTLE: f32 = 0.3;

/// `v * (1 / sqrt q)` per component when `q > 0x6330e0^2`, else `v`.
fn normalize_q(v: V, q2: f32) -> V {
    if q2 > TINY2 {
        let inv = 1.0 / q2.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        v
    }
}

/// `((x x + y y) + z z)`.
fn sq3(v: V) -> f32 {
    (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]
}

/// `((a.z b.z + a.y b.y) + a.x b.x)`: the order every test here uses.
fn dot3(a: V, c: V) -> f32 {
    (a[2] * c[2] + a[1] * c[1]) + a[0] * c[0]
}

/// The bands of `FUN_004b19e0` (`0x4b1d65..0x4b1e2b`): the grade, or `None`
/// for the crash band `[-0.5, 0.5]`.
pub(super) fn grade_19e0(d: f32) -> Option<u32> {
    if d > G_COS12 {
        Some(1)
    } else if d > G_COS30 {
        Some(0)
    } else if d > G_COS60 {
        Some(2)
    } else if d < -G_COS12 {
        Some(0x11)
    } else if d < -G_COS30 {
        Some(0x10)
    } else if d < -G_COS60 {
        Some(0x12)
    } else {
        None
    }
}

/// The bands of `FUN_004b11f0` (LANDING.md 4 step 4).
pub(super) fn grade_11f0(d: f32) -> Option<u32> {
    if d > G_COS12 {
        Some(1)
    } else if d > G_COS60 {
        Some(0)
    } else if d < -G_COS12 {
        Some(0x11)
    } else if d < -G_COS60 {
        Some(0x10)
    } else {
        None
    }
}

/// `FUN_004b19e0`'s rewrite of `landing_ref_dir` (`0x4b1b2b..0x4b1d47`):
/// `x := |x|`, negated on a break-flag beach; the larger of `|y|`, `|z|`
/// negated and the other zeroed (z zeroed on a tie or a NaN); normalised.
/// The flag says which: true when z was zeroed.
pub(super) fn mirror_ref(r: V, breaks: bool) -> (V, bool) {
    let mut x = r[0].abs();
    if breaks {
        x = -x;
    }
    let z0 = !(r[1].abs() < r[2].abs());
    let v = if z0 { [x, -r[1], 0.0] } else { [x, 0.0, -r[2]] };
    (normalize_q(v, sq3(v)), z0)
}

impl Sim<'_> {
    fn lflag(&self, off: usize) -> bool {
        rb(&self.pl, off) != 0
    }

    /// The landing branch's steps 5-8 (`0x4b2f15..0x4b2fdf`, LANDING.md 2),
    /// in states `0xc`, `0xb`, `0x59` and 1, on contact with the body's
    /// velocity y below 0. True when the board update returns at once
    /// (`0x4b2fb6`: a `FUN_004b19e0` crash whose `FUN_004b0520` launched,
    /// steer_mode 8; `0x45c`/`0x45d` cleared, airborne kept). False goes on
    /// to `0x4b2fee` (the clears, the placement and the grounded path).
    pub(in crate::engine) fn landing_branch(&mut self) -> bool {
        // 0x4b2ef4..0x4b2f10: the splash effect (not in the snapshot).
        self.set_f(p::TURN_RATE, 0.0);
        if self.lflag(o::P460) {
            if self.lflag(o::P45F) {
                // 0x4b2f2d: no test; the grade keeps its value.
                self.land_clean();
            } else if self.test_11f0() {
                // 0x4b2f4e: FUN_004b0520, then straight to 0x4b2fee with
                // no steer_mode test.
                let code = self.u(p::CRASH_CODE);
                self.crash(code);
            } else {
                self.land_clean();
            }
            return false;
        }
        if !self.test_19e0() {
            self.land_clean();
            return false;
        }
        if self.lflag(o::P462) {
            // 0x4b2f8c; then FUN_005b41b0(P+0x1594), whose effect is not
            // read (*inference*: a sound or effect object).
            self.assist_crash();
        } else {
            // 0x4b2fb1.
            let code = self.u(p::CRASH_CODE);
            self.crash(code);
        }
        if self.u(p::STEER_MODE) == 8 {
            wb(&mut self.pl, o::P45C, 0);
            wb(&mut self.pl, o::P45D, 0);
            return true;
        }
        false
    }

    /// `0x4b2fdf`: a clean landing, `momentum.y *= 0.25`.
    fn land_clean(&mut self) {
        let mut mo = self.momentum();
        mo[1] *= LANDING_DAMP;
        wv(&mut self.bd, b::MOMENTUM, mo);
    }

    /// `0x19d0..0x19ec` := 0 (`FUN_004b14e0` and the inline stores).
    fn zero_prop_hits(&mut self) {
        if let Some(s) = self.pl.get_mut(o::PROP_HIT..o::PROP_HIT_END) {
            s.fill(0);
        }
    }

    /// `FUN_004db420` on `P`: (`0x1924 != -1` or F held) and (`0x45f` or
    /// `FUN_004b5f60`).
    fn tube_landing(&self) -> bool {
        if self.u(o::W1924) == u32::MAX && !self.held(BTN_F) {
            return false;
        }
        self.lflag(o::P45F) || self.node_near_surface()
    }

    /// `FUN_004b5f60` on `M`: record N's board node within `sqrt(0.4)` of
    /// `surface_point`, y ignored when `0x45e` is set. The same formula as
    /// `air/flight.rs`'s `near_surface_point` (lane A's, private there).
    fn node_near_surface(&self) -> bool {
        let mut d = sub(self.node_t, rv(&self.pl, p::SURFACE_POINT));
        if self.lflag(o::P45E) {
            d[1] = 0.0;
        }
        dot(d, d) < 0.4
    }

    /// `FUN_004b19e0` (LANDING.md 3): true for a crash. A crash writes no
    /// grade.
    fn test_19e0(&mut self) -> bool {
        // 1. FUN_004aeed0(0, 1): the score object's half-turn credit only.
        // 2. 0x4b1a13.
        if self.state() == 0x59 {
            self.set_u(o::GRADE, 0);
            return false;
        }
        // 3. 0x4b1a1d / 0x4b1a25.
        if self.lflag(p::B1828) || self.lflag(p::B15D8) {
            self.zero_prop_hits();
            if !NO_WIPEOUTS {
                // FUN_004b1520, then the hint FUN_00447100(9) unless
                // `0x462` (not in the snapshot).
                self.trick_code();
                return true;
            }
        } else if self.lflag(o::P462) {
            // 4. 0x4b1aa3: nothing written.
            return true;
        }
        // 5. The gate (0x4b1ab5..0x4b1b25).
        let row1 = self.rows()[1];
        let level = dot3([0.0, 1.0, 0.0], row1).abs() > LEVEL_COS;
        if self.tube_landing()
            || self.lflag(o::P461)
            || matches!(self.zone(), 7 | 8 | 0)
            || level
        {
            self.set_u(o::GRADE, 0);
            return false;
        }
        // 6. The launch-heading rewrite, stored back.
        let (r, z0) = mirror_ref(rv(&self.pl, o::REF), self.beach.breaks_right);
        wv(&mut self.pl, o::REF, r);
        let h = rv(&self.pl, p::HEADING);
        let hv = if z0 {
            normalize_q([h[0], h[1], 0.0], h[0] * h[0] + h[1] * h[1])
        } else {
            normalize_q([h[0], 0.0, h[2]], h[0] * h[0] + h[2] * h[2])
        };
        // 7. The bands.
        if let Some(g) = grade_19e0(dot3(hv, r)) {
            self.set_u(o::GRADE, g);
            return false;
        }
        // 0x4b1e41: the crash band.
        self.zero_prop_hits();
        if NO_WIPEOUTS {
            return false;
        }
        // FUN_004b1520, then the hint FUN_00447100(5) (not in the snapshot).
        self.trick_code();
        true
    }

    /// `FUN_004b11f0` (LANDING.md 4): true for a crash.
    fn test_11f0(&mut self) -> bool {
        // 1. FUN_004aeed0(0, 1), as in FUN_004b19e0.
        // 2. 0x4b1205..0x4b1217.
        if self.lflag(p::B1828) || self.lflag(p::B15D8) {
            self.zero_prop_hits();
            if !NO_WIPEOUTS {
                self.trick_code();
                return true;
            }
        }
        // 3. The reference from the wave axis A (x and z only): the
        // bisector of A and -Z made perpendicular to A.
        let a = rv(&self.pl, p::AXIS_A);
        let (ax, az) = (a[0], a[2]);
        let nz: V = [-0.0, -0.0, -1.0];
        let d = (az * nz[2] + nz[0] * ax) + nz[1] * 0.0;
        let v = [nz[0] - ax * d, nz[1] - 0.0 * d, nz[2] - az * d];
        let v = normalize_q(v, sq3(v));
        let w = [v[0] + ax, v[1], az + v[2]];
        let r = [w[0] * BISECT, w[1] * BISECT, w[2] * BISECT];
        wv(&mut self.pl, o::REF, r);
        // 4. The heading's (x, 0, z), normalised, against it.
        let h = rv(&self.pl, p::HEADING);
        let hf = [h[0], 0.0, h[2]];
        let hv = normalize_q(hf, sq3(hf));
        if let Some(g) = grade_11f0(dot3(hv, r)) {
            self.set_u(o::GRADE, g);
            return false;
        }
        // FUN_004b14e0.
        self.zero_prop_hits();
        if NO_WIPEOUTS {
            return false;
        }
        self.trick_code();
        true
    }

    /// `FUN_004b1520` (LANDING.md 5): the trick-crash code into
    /// `crash_code`, from record N's board node row 2 (the node is mirrored
    /// after the test) and the momentum less 0.3 of the water's x speed,
    /// both flattened and normalised.
    fn trick_code(&mut self) {
        let n2 = self.node_rows[2];
        let (fx, fz) = (n2[0], n2[2]);
        let f = normalize_q([fx, 0.0, fz], fz * fz + fx * fx);
        let mo = self.momentum();
        let wx = rv(&self.pl, p::WATER_VELOCITY)[0];
        let mx = mo[0] - WATER_K * wx;
        let mz = mo[2];
        let m = normalize_q([mx, 0.0, mz], mz * mz + mx * mx);
        let c = (m[2] * f[2] + f[0] * m[0]) + m[1] * f[1];
        // s = (f x m) . (0,1,0), dotted in the tests' order.
        let cr = [
            f[1] * m[2] - f[2] * m[1],
            f[2] * m[0] - f[0] * m[2],
            f[0] * m[1] - f[1] * m[0],
        ];
        let s = dot3([0.0, 1.0, 0.0], cr);
        let same = (s >= 0.0) == (rb(&self.pl, q::STANCE) != 0);
        let code = if c >= C_COS22 {
            0
        } else if c >= C_COS67 {
            if same { 5 } else { 4 }
        } else if c >= C_COS67N {
            if same { 3 } else { 2 }
        } else if c >= C_COS22N {
            if same { 7 } else { 6 }
        } else {
            1
        };
        self.set_u(p::CRASH_CODE, code);
    }

    /// `FUN_004b0c10(0x140, 0x141)` (LANDING.md 6.2), read from the binary
    /// only: wiped, no code, no impulse, no launch; wipe phase 4 with clips
    /// `0x140`/`0x141`. The board update goes on, now wiped.
    fn assist_crash(&mut self) {
        self.crashed_now = true;
        // 1. FUN_004d6f00: a camera hand-over (not in the snapshot).
        // 2.-4.
        wb(&mut self.pl, p::WIPED, 1);
        let (a, n) = (p::RECORD, q::RECORD_LEN);
        if self.pl.len() >= q::RECORD_COPY + n && self.pl.len() >= a + n {
            let rec = self.pl[a..a + n].to_vec();
            self.pl[q::RECORD_COPY..q::RECORD_COPY + n].copy_from_slice(&rec);
        }
        self.set_f(p::WIPE_LIMIT, 50.0);
        // 5. FUN_004f6d80(0), FUN_004db7a0(): feedback.
        // 6.
        self.zero_prop_hits();
        // 7. FUN_004c8f10.
        wb(&mut self.pl, p::B15D8, 0);
        wb(&mut self.pl, o::TRICK_PENDING, 0);
        for off in [o::TRICK_REQUEST, o::TRICK_CURRENT, o::P1818] {
            self.set_u(off, u32::MAX);
        }
        // 8. FUN_004d8c20(0x140, 0x141); FUN_004f4990(1) is a score call.
        wv(&mut self.pl, q::PELVIS_VELOCITY, [0.0; 3]);
        let tp = match self.pelvis_bone() {
            Some(bone) => bone,
            None => {
                note("unported:pelvis bone (no pose; the rider node stands in)");
                self.now_node
            }
        };
        wv(&mut self.pl, q::PELVIS_POINT, tp);
        self.set_u(p::STATE, 0x54);
        self.set_u(p::MODE, 3);
        let clips = [ASSIST_CLIPS.0, ASSIST_CLIPS.1, -1];
        for (i, c) in clips.iter().enumerate() {
            wu(&mut self.pl, q::WIPE_CLIPS + 4 * (4 + i), *c as u32);
        }
        wf(&mut self.pl, q::PELVIS_FLOOR, tp[1] - ASSIST_FLOOR);
        wf(&mut self.pl, q::SETTLE_CLOCK, 0.0);
        wf(&mut self.pl, q::SETTLE_TIME, ASSIST_SETTLE);
        let nrm = rv(&self.pl, p::NORMAL);
        wv(&mut self.pl, q::WIPE_NORMAL, nrm);
        wu(&mut self.pl, q::WIPE_PHASE, 4);
        wb(&mut self.pl, q::PELVIS_IN_AIR, 0);
        wb(&mut self.pl, q::PELVIS_WARM, 0);
        let zone = self.zone();
        wu(&mut self.pl, q::WIPE_ZONE, zone);
        let w = rv(&self.pl, p::WATER_VELOCITY);
        wv(&mut self.pl, q::WIPE_WATER, w);
        // Single player: body +0x94 := 0.
        if self.bd.len() >= o::BODY_94 + 4 {
            wu(&mut self.bd, o::BODY_94, 0);
        }
        // 9. Camera calls and FUN_0059b810(1, player, 1): not in the
        // snapshot.
    }
}

#[cfg(test)]
#[path = "landing_tests.rs"]
mod landing_tests;
