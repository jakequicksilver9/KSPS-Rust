//! Mode 6's upside-down and landing arms (`0x58`, `0x59`, `0xb`, `0xc`,
//! `1`), as `tools/compare/FLIP.md` reads them. Lane B.
//!
//! - `0x58` (`0x4d4976`): two passes, the launch `FUN_004af8d0` and then
//!   the clip and the hand-over to `0x59` (FLIP.md 3.1).
//! - `0x59` (`0x4d4a1e`): the board settles upright in the air by the
//!   game's slerp `FUN_0049ef10` towards a fixed target (FLIP.md 3.2).
//! - `0xb` and `0xc` (`FUN_004d6380`): one function with no side; the clip,
//!   the landing exit, the steering in the air `FUN_004cdb30` and the trick
//!   exit (FLIP.md 3.3).
//! - `1` (`FUN_004d6620`): the trick, read from the binary only (FLIP.md
//!   3.4); its trick-table pieces are not ported (notes below).
//!
//! Not arms here: state 2 is a mode-2 state whose mode-6 arm would hang the
//! game (FLIP.md 1); `0x5e` has no writer (FLIP.md 3.5) and stays unported.
//!
//! The airborne branch of the board update these states take (FLIP.md 4:
//! the pull `FUN_004b5d40`, the landing, `0xd6c += h`, the `0x462` force) is
//! `ride.rs`'s `board_update`, a shared file; the landing test
//! (`FUN_004b19e0` / `FUN_004b11f0`, LANDING.md) is a later task's.
//!
//! ORACLE-FED reads in this file: none. The arms read record N and the
//! step's own inputs only (FLIP.md 8); the clip-end restart of `0xb`/`0xc`
//! asks the carried controller with no recording fallback
//! (`Fallback::None`).

use super::super::limits::q::{SETTLE_CLOCK, SETTLE_TIME};
use super::super::limits::{Fallback, norm_quat, quat_rows, rows_quat, slerp_raw};
use super::super::ride::{V, add, b, deg, mul, note, p, rb, sub, wb, wv};
use super::super::ride::Sim;

/// Player-object offsets the flip arms read and write (FLIP.md 7; names
/// from `field_map.d/flip.json` where it has them).
mod o {
    /// Byte `air_lip_launch`.
    pub const P45C: usize = 0x45c;
    pub const P45D: usize = 0x45d;
    /// Byte `air_pull_line`.
    pub const P45E: usize = 0x45e;
    pub const P45F: usize = 0x45f;
    /// Byte `air_from_ride`.
    pub const P461: usize = 0x461;
    /// Byte `air_assist`.
    pub const P462: usize = 0x462;
    /// f32 `lean_max_mode6`, `turn_scale_mode6`.
    pub const LEAN_MAX6: usize = 0x430;
    pub const TURN_SCALE6: usize = 0x434;
    /// f32 `air_clock`, `air_time_est`.
    pub const AIR_CLOCK: usize = 0xd6c;
    pub const AIR_TIME_EST: usize = 0xd70;
    /// f32 `air_spin` (`M+0xa50`, `FUN_004aeed0`).
    pub const AIR_SPIN: usize = 0xdbc;
    /// Byte `stat_bonus_on`, f32 `stat_air_turn` (`FUN_004c8d20(2)`).
    pub const STAT_BONUS_ON: usize = 0x1574;
    pub const STAT_AIR_TURN: usize = 0x19fc;
    pub const P15B0: usize = 0x15b0;
    /// u32 `trick_current`, `trick_event_last`, `trick_request`.
    pub const TRICK_CURRENT: usize = 0x1814;
    pub const TRICK_REQUEST: usize = 0x181c;
    pub const P1820: usize = 0x1820;
    pub const P1825: usize = 0x1825;
    pub const P1826: usize = 0x1826;
    /// Byte `trick_pending`.
    pub const TRICK_PENDING: usize = 0x1827;
    /// u32 `spin_count`, `spin_type`; byte `spin_active` (the spin
    /// controller at `P+0x184c`, lane A's).
    pub const SPIN_COUNT: usize = 0x184c;
    pub const SPIN_TYPE: usize = 0x1858;
    pub const SPIN_ACTIVE: usize = 0x1878;
    /// f32 `trick_clock`.
    pub const TRICK_CLOCK: usize = 0x19b4;
    pub const P19C8: usize = 0x19c8;
    pub const P1E4: usize = 0x1e4;
    pub const P1E8: usize = 0x1e8;
    /// Byte `trick_start`.
    pub const TRICK_START: usize = 0x1f0;
}

/// `0x6682e4`, `0x6682e8` (1.0 each) times `0x633630` / `0x62f98c`
/// (-3.5 / 3.5): the `0x58` launch's momentum z and y (FLIP.md 3.1, 12).
const LAUNCH_Z: (f32, f32) = (1.0, -3.5);
const LAUNCH_Y: (f32, f32) = (1.0, 3.5);
/// `0x62e3b4`: the launch's momentum x factor.
const LAUNCH_X: f32 = 0.5;
/// `0x66829c` and `0x633680`: `FUN_004b5e80`'s air gravity, 20 * -0.72.
const AIR_G: f32 = 20.0;
const AIR_K: f32 = -0.72;
/// `0x3e99999a` / `0x3dcccccd`: the clip blends pushed by these arms.
const BLEND: f32 = 0.3;
const BLEND_461: f32 = 0.1;
/// `0x633618`, `0x62f8c8`: the air turn's ramp and limit (FLIP.md 3.3).
const AIR_RAMP: f32 = 875.0;
const AIR_LIMIT: f32 = 30.0;
/// `FUN_004cdb30`'s lean rate argument to `FUN_004aefb0`.
const AIR_LEAN_RATE: f32 = 4.5;
/// `0x669f5c`, `0x669f60`: `FUN_004c8d20(2)`'s bonus `(1 - 0.39) * 0.1`.
const BONUS_A: f32 = 0.39;
const BONUS_B: f32 = 0.1;
/// `0x6330e4`: pi, `FUN_004aeed0`'s wrap.
const PI: f32 = std::f32::consts::PI;
/// `0x6330e0` squared: the normalisations' small-length test.
const TINY2: f32 = 1.0e-5 * 1.0e-5;
/// `0x669fe8`: the flight orientation switch (1.0 in the image).
const SETTLE_ON: f32 = 1.0;

impl Sim<'_> {
    /// The arm of `state` in `FUN_004d48d0`, if this file ports it. True
    /// when it ran (the pass is over for [`Sim::mode6`]); false leaves the
    /// state not ported.
    pub(super) fn air_flip_arm(&mut self, state: u32) -> bool {
        match state {
            0x58 => self.upside_down(),
            0x59 => self.settle_upright(),
            0xb | 0xc => self.air_after_jump(),
            1 => self.air_trick(),
            2 => {
                // FLIP.md 1: the dispatch sends 2 to `0x4d5b17`, a return
                // with done clear, so the driver would call mode 6 forever.
                // Not an arm: end the chain here, as unreachable.
                note("unreachable:mode 6 state 0x2 (the game hangs)");
                self.done = true;
            }
            _ => return false,
        }
        true
    }

    fn flag(&self, off: usize) -> bool {
        rb(&self.pl, off) != 0
    }

    fn set_flag(&mut self, off: usize, v: bool) {
        wb(&mut self.pl, off, u8::from(v));
    }

    // -----------------------------------------------------------------------
    // 0x58
    // -----------------------------------------------------------------------

    /// `0x58` (`0x4d4976`, FLIP.md 3.1): the launch on the first pass (the
    /// entry frame, state != base), the clip and `0x59` on the second.
    fn upside_down(&mut self) {
        if self.state() == self.u(p::BASE_STATE) {
            // 0x4d497f: FUN_004f4300(0x3d) on P+0x1008, a score event
            // (*inference*), not ported.
            if self.flag(o::P461) {
                self.play_clip(0x10e, BLEND_461, false);
                self.set_clip2(0x68);
            } else {
                self.play_clip(0x105, BLEND, true);
                self.set_clip2(0x61);
            }
            self.set_u(p::STATE, 0x59);
            self.set_f(SETTLE_CLOCK, 0.0);
            self.set_f(SETTLE_TIME, 1.0);
            self.set_u(p::BASE_STATE, 0x59);
            self.done = true;
            return;
        }
        // 0x4d4a00: FUN_004af8d0 on M, then done and base.
        self.launch58();
        self.done = true;
        let st = self.state();
        self.set_u(p::BASE_STATE, st);
    }

    /// `FUN_004af8d0`'s `0x58` branch (`0x4af9e2`) and its tail
    /// `0x4b00e5`.
    fn launch58(&mut self) {
        for off in [o::P462, o::P45E, o::P45F, o::P45C, o::P45D] {
            self.set_flag(off, false);
        }
        if self.flag(o::P461) {
            // `0x4afece`: not taken from mode 2, whose prologue clears
            // 0x461 on every pass (FLIP.md 3.1).
            note("unported:0x58 launch with 0x461 set");
        } else {
            let m = self.momentum();
            let mo = [m[0] * LAUNCH_X, LAUNCH_Y.0 * LAUNCH_Y.1, LAUNCH_Z.0 * LAUNCH_Z.1];
            wv(&mut self.bd, b::MOMENTUM, mo);
        }
        // 0x4b00e5.
        self.set_f(o::AIR_CLOCK, 0.0);
        let t = self.air_time();
        self.set_f(o::AIR_TIME_EST, t + t);
        self.set_u(p::STEER_MODE, 0);
        self.set_f(o::AIR_SPIN, 0.0);
    }

    /// `FUN_004b5e80` (`0x4b5e80..0x4b5ec4`), every x87 step rounded to
    /// f32: `inv = 1 / mass`, `g = (20 inv) -0.72`, then
    /// `(inv mom.y) (-1 / g)`, 0 when `g` is 0.
    fn air_time(&self) -> f32 {
        let inv = 1.0 / self.mass();
        let g = (AIR_G * inv) * AIR_K;
        if g == 0.0 {
            return 0.0;
        }
        (inv * self.momentum()[1]) * (-1.0 / g)
    }

    /// `FUN_004ccc70(id, blend, looped, 0, 0)`.
    fn play_clip(&mut self, id: u16, blend: f32, looped: bool) {
        self.set_clip(id, blend, looped);
    }

    // -----------------------------------------------------------------------
    // 0x59
    // -----------------------------------------------------------------------

    /// `0x59` (`0x4d4a1e`, FLIP.md 3.2): the settle clock, the slerp of the
    /// body's rows towards the fixed target, the exit to `0x11` when record
    /// N's airborne is clear.
    fn settle_upright(&mut self) {
        // 0x4d4a1e: FLD h, FADD 0x1960, FST 0x1960, clamped to 0x1964.
        let c = self.h + self.f(SETTLE_CLOCK);
        self.set_f(SETTLE_CLOCK, c);
        let time = self.f(SETTLE_TIME);
        if c > time {
            self.set_f(SETTLE_CLOCK, time);
        }
        let st = self.state();
        self.set_u(p::BASE_STATE, st);
        self.done = true;
        // 0x4d4cc5..0x4d4e26: q(R), q(T), FUN_0049ef10, the inline
        // normalisation, FUN_0049ee20, written to the body rows.
        let target = self.upright_target();
        let qa = rows_quat(self.rows());
        let qb = rows_quat(target);
        let t = self.f(SETTLE_CLOCK) / self.f(SETTLE_TIME);
        // 0x4d4d08..0x4d4d76: ((q0 q0 + q1 q1) + q2 q2) + q3 q3 against
        // `0x6330e0`^2, then `q *= 1 / sqrt(s)`: `FUN_004d6000`'s formula.
        let q = norm_quat(slerp_raw(qa, qb, t));
        self.set_rows(quat_rows(q));
        // 0x4d4e2b: record N's airborne (the board update has not run).
        if !self.airborne() {
            self.set_u(p::STATE, 0x11);
            wb(&mut self.pl, p::B15D8, 0);
            self.done = false;
        }
    }

    /// The fixed target `(F x v, F, v)` of `0x4d4a9c..0x4d4c12`, f32:
    /// `F = (0,1,0)` (`0x6e7030`), `v = -Z + X` (`Z` = `0x6e91e0`, `X` =
    /// `0x6e6814`), `-Z - X` with the level's break flag (`0x6e9910`), `-Z`
    /// with `0x461` set, scaled by `1 / |v|` when `|v|^2 > 0x6330e0^2`.
    fn upright_target(&self) -> [V; 3] {
        let up: V = [0.0, 1.0, 0.0];
        let x: V = [1.0, 0.0, 0.0];
        let z: V = [0.0, 0.0, 1.0];
        let mut v: V = [-z[0], -z[1], -z[2]];
        if !self.flag(o::P461) {
            v = if self.beach.breaks_right {
                sub(v, x)
            } else {
                add(v, x)
            };
        }
        // 0x4d4b71: (x x + z z) + y y.
        let n2 = (v[0] * v[0] + v[2] * v[2]) + v[1] * v[1];
        if n2 > TINY2 {
            v = mul(v, 1.0 / n2.sqrt());
        }
        // 0x4d4bbf..0x4d4c12.
        let r0 = [
            v[2] * up[1] - v[1] * up[2],
            v[0] * up[2] - v[2] * up[0],
            v[1] * up[0] - v[0] * up[1],
        ];
        [r0, up, v]
    }

    // -----------------------------------------------------------------------
    // 0xb / 0xc
    // -----------------------------------------------------------------------

    /// `FUN_004d6380(h)`, the arm of both `0xb` and `0xc` (FLIP.md 3.3): it
    /// never reads which of the two it is in, only `state == base`.
    fn air_after_jump(&mut self) {
        self.done = true;
        wb(&mut self.pl, o::P15B0, 1);
        if self.flag(o::P19C8) {
            self.set_flag(o::P462, true);
            self.set_f(SETTLE_CLOCK, 0.0);
        }
        self.jump_clip();
        let st = self.state();
        self.set_u(p::BASE_STATE, st);
        if self.airborne() {
            self.air_controls();
            // 0x4d659e: the trick exit.
            if self.flag(o::TRICK_PENDING) && !self.flag(o::P461) {
                self.set_f(o::TRICK_CLOCK, 0.0);
                self.set_u(p::STATE, 1);
                self.set_flag(o::TRICK_START, true);
                self.done = false;
            }
        } else {
            // 0x4d65c4: the landing exit; the 0x11 arm runs in this frame.
            self.set_u(p::STATE, 0x11);
            wb(&mut self.pl, p::B15D8, 0);
            self.done = false;
        }
        self.air_orientation();
    }

    /// `0x4d63af..0x4d64a0`: the clip by the vertical velocity, then the
    /// restart of an ended clip.
    fn jump_clip(&mut self) {
        let vy = 1.0 / self.mass() * self.momentum()[1];
        if self.state() == self.u(p::BASE_STATE) {
            if self.clip() == 0x10e && vy < 0.0 {
                self.play_clip(0x10f, BLEND, true);
                self.set_clip2(0x69);
            }
        } else if vy < 0.0 {
            self.play_clip(0x10f, BLEND, false);
            self.set_clip2(0x69);
        } else if self.clip() != 0x10e {
            self.play_clip(0x10e, BLEND, false);
            self.set_clip2(0x68);
        }
        // FUN_004cd070: record N's carried controller; no recording
        // fallback (FLIP.md 8: it changes no state, word or position).
        if self.clip_finished(Fallback::None) {
            let c = self.clip();
            let c2 = self
                .pl
                .get(0x216..0x218)
                .map_or(0, |s| i16::from_le_bytes([s[0], s[1]]));
            match (u16::try_from(c), u16::try_from(c2)) {
                (Ok(c), Ok(c2)) => {
                    self.play_clip(c, BLEND, false);
                    self.set_clip2(c2);
                }
                _ => note("unported:clip -1 played"),
            }
        }
    }

    /// `0x4d64b8..0x4d659e`, airborne: the spin cancel, the spin inputs and
    /// the steering (which a `0xbc` spin start would skip, never on the PC).
    fn air_controls(&mut self) {
        // 0x4d64b8: control 0xcb (stick_x) nonzero with spin_type 4 stops
        // the spin controller (lane A's FUN_004c7e90 / FUN_004c8070).
        if self.sx != 0.0 && self.u(o::SPIN_TYPE) == 4 {
            self.set_flag(o::SPIN_ACTIVE, false);
            self.set_u(o::SPIN_COUNT, 0);
        }
        // 0x4d64e6, 0x4d6539: controls 0xbf and 0xbc start a spin on a
        // press edge. Neither is bound on the PC (REAL_TAP.md, "The input
        // path"): both read 0, so neither starts one.
        if !self.flag(o::SPIN_ACTIVE) {
            self.air_steer();
        }
    }

    /// `0x4d65d7..0x4d660e`: `FUN_004d5bc0(0x462, h, [0x669f48])` when the
    /// switch `0x669fe8` is on and (`0x45e` clear or `0x462` set). The
    /// settle is limits.rs's (`flight_settle`, `which` = 1).
    fn air_orientation(&mut self) {
        let up = self.flag(o::P462);
        if SETTLE_ON != 0.0 && (!self.flag(o::P45E) || up) {
            self.flight_settle(up);
        }
    }

    // -----------------------------------------------------------------------
    // The steering in the air
    // -----------------------------------------------------------------------

    /// `FUN_004cdb30(h)`: maneuver `0x12`, the mode-6 lean set, then
    /// `FUN_004aefb0(dir, amount, h, 4.5)` (FLIP.md 3.3). The `0x12` and
    /// `0x25` arms call it too (AIR.md).
    pub(super) fn air_steer(&mut self) {
        self.set_u(p::MANEUVER, 0x12);
        let (lm, ts) = (self.f(o::LEAN_MAX6), self.f(o::TURN_SCALE6));
        self.set_f(p::LEAN_MAX, lm);
        self.set_f(p::TURN_SCALE, ts);
        if self.sx == 0.0 {
            self.air_turn(4, 0.0);
            return;
        }
        let c = self.clamp_stick();
        self.set_f(p::STEER_CACHED, c);
        let a = c.abs();
        self.set_f(p::STEER_ABS, a);
        self.air_turn(if c > 0.0 { 4 } else { 5 }, a);
    }

    /// `FUN_004aefb0(dir, amount, h, 4.5)` with maneuver `0x12`
    /// (`0x4af270..0x4af3c8`), every x87 step rounded to f32 in the game's
    /// order (FLIP.md 3.3): `rate = clamp(((s a) h) 875 + rate, +-(s e0) 30)`,
    /// the rows turned by `h rate` degrees about the up axis, the angle
    /// into `0xdbc` (`FUN_004aeed0`). `0xdc4` / `0xdc0` are only reset.
    fn air_turn(&mut self, dir: u32, amount: f32) {
        if self.wiped() {
            return;
        }
        let h = self.h;
        let stored = if self.airborne() { 0.0 } else { amount };
        self.set_f(p::STEER_AMOUNT, stored);
        self.set_f(p::LEAN_RATE, AIR_LEAN_RATE);
        if self.u(p::STEER_MODE) != dir {
            self.set_f(p::TURNED, 0.0);
            self.set_f(p::TURNED_ABS, 0.0);
        }
        if amount == 0.0 {
            self.set_u(p::STEER_MODE, 0);
            self.set_f(p::TURN_RATE, 0.0);
            return;
        }
        // 0x4af279: `[0x62e2a0]` = -1 for dir 4.
        let a = if dir == 4 { amount * -1.0 } else { amount };
        let s = self.stat_air_turn();
        let lim = (s * self.f(p::TURN_SCALE)) * AIR_LIMIT;
        let mut rate = ((s * a) * h) * AIR_RAMP + self.f(p::TURN_RATE);
        if rate > lim {
            rate = lim;
        }
        if rate < -lim {
            rate = -lim;
        }
        self.set_f(p::TURN_RATE, rate);
        // 0x4af315..0x4af33b: (pi [0x62e41c]) (h rate).
        let rad = deg() * (h * rate);
        let r = self.rows();
        let (c, sn) = (rad.cos(), rad.sin());
        self.set_rows([
            add(mul(r[0], c), mul(r[2], sn)),
            r[1],
            sub(mul(r[2], c), mul(r[0], sn)),
        ]);
        self.set_u(p::STEER_MODE, dir);
        // FUN_004aeed0(rad, 0): add, then wrap by pi once.
        let mut spin = rad + self.f(o::AIR_SPIN);
        if spin > PI {
            spin -= PI;
        } else if spin < -PI {
            spin += PI;
        }
        self.set_f(o::AIR_SPIN, spin);
    }

    /// `FUN_004c8d20(2)`: `0x19fc`, plus `(1 - 0.39) 0.1` when
    /// `FUN_004f6e00(P+0x1568)` (byte `0x1574`) is set.
    fn stat_air_turn(&self) -> f32 {
        let s = self.f(o::STAT_AIR_TURN);
        if self.flag(o::STAT_BONUS_ON) {
            (1.0 - BONUS_A) * BONUS_B + s
        } else {
            s
        }
    }

    // -----------------------------------------------------------------------
    // State 1
    // -----------------------------------------------------------------------

    /// State 1, `FUN_004d6620(h)` (FLIP.md 3.4), never recorded. The trick
    /// table (`0x66c8e4`) and the trick and clip queries it needs
    /// (`FUN_004f1370`, `FUN_004cd150`, `FUN_004cd020`, `FUN_004c8e80`,
    /// `FUN_004f4570`) are not ported: each such step is a note and is
    /// skipped. The trick inputs that raise `0x1827` (`FUN_004f1c30`) are
    /// not ported either, so play never reaches this state.
    fn air_trick(&mut self) {
        let h = self.h;
        self.done = true;
        self.set_u(p::BASE_STATE, 1);
        wb(&mut self.pl, p::B1828, 1);
        let tc = self.f(o::TRICK_CLOCK) + h;
        self.set_f(o::TRICK_CLOCK, tc);
        if self.flag(o::P19C8) {
            self.set_f(SETTLE_CLOCK, 0.0);
            self.set_flag(o::P462, true);
        }
        // 2. Starting the trick clip.
        let e8 = self.f(o::P1E8);
        if self.flag(o::TRICK_PENDING) && (self.flag(o::TRICK_START) || e8 > 0.5 || e8 < 0.07) {
            self.set_flag(o::TRICK_START, false);
            note("unported:state-1 trick clip (table 0x66c8e4)");
            let held = rb(&self.pl, o::P1825);
            wb(&mut self.pl, o::P1826, held);
            let req = self.u(o::TRICK_REQUEST);
            self.set_u(o::P1820, req);
            // FUN_004c8ef0.
            self.set_u(o::TRICK_CURRENT, req);
            self.set_flag(o::TRICK_PENDING, false);
            self.set_f(o::P1E8, 0.0);
        }
        // 3. The blend exit to 0xb needs *(P+0xff4), FUN_004f1370 and
        // FUN_004cd150.
        if self.flag(o::P1826) {
            note("unported:state-1 blend exit");
        }
        if !self.airborne() {
            // 4.
            self.set_u(p::STATE, 0x11);
            self.done = false;
            wb(&mut self.pl, p::B15D8, 0);
        } else {
            // 5. The spin cancel and the steering as in 0xb; the clip-end
            // exits need the table's `+0x14` (held trick).
            self.air_controls();
            if !self.flag(o::P1826) && self.clip_finished(Fallback::None) {
                note("unported:state-1 clip end (table 0x66c8e4)");
            }
        }
        // 6.
        let e4 = self.f(o::P1E4) + h;
        self.set_f(o::P1E4, e4);
        let e8 = self.f(o::P1E8) + h;
        self.set_f(o::P1E8, e8);
        let up = self.flag(o::P462);
        if !self.flag(o::P45E) || up {
            self.flight_settle(up);
        }
    }
}

#[cfg(test)]
#[path = "flip_tests.rs"]
mod flip_tests;
