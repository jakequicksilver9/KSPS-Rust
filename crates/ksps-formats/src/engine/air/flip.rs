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
//! - `1` (`FUN_004d6620`): the trick the matcher requested (TRICK.md 6;
//!   the matcher and the table are `trick.rs`'s).
//!
//! Not arms here: state 2 is a mode-2 state whose mode-6 arm would hang the
//! game (FLIP.md 1); `0x5e` has no writer (FLIP.md 3.5) and stays unported.
//!
//! The airborne branch of the board update these states take (FLIP.md 4:
//! the pull `FUN_004b5d40`, the landing, `0xd6c += h`, the `0x462` force) is
//! `ride.rs`'s `board_update`, a shared file; it calls the landing test
//! (`FUN_004b19e0` / `FUN_004b11f0`, LANDING.md) in `air/landing.rs`.
//!
//! ORACLE-FED reads in this file: none. The arms read record N and the
//! step's own inputs only (FLIP.md 8); the clip-end restart of `0xb`/`0xc`
//! asks the carried controller with no recording fallback
//! (`Fallback::None`).

use super::super::limits::q::{SETTLE_CLOCK, SETTLE_TIME};
use super::super::limits::{Fallback, norm_quat, quat_rows, rows_quat, slerp_raw};
use super::super::ride::{V, add, b, mul, note, p, rb, sub, wb, wv};
use super::{BTN_SPIN_LEFT, BTN_SPIN_RIGHT};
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
    /// f32 `air_clock`, `air_time_est`.
    pub const AIR_CLOCK: usize = 0xd6c;
    pub const AIR_TIME_EST: usize = 0xd70;
    /// f32 `air_spin` (`M+0xa50`, `FUN_004aeed0`).
    pub const AIR_SPIN: usize = 0xdbc;
    pub const P15B0: usize = 0x15b0;
    /// u32 `trick_current`, `trick_event_last`, `trick_request`.
    pub const TRICK_CURRENT: usize = 0x1814;
    pub const TRICK_EVENT_LAST: usize = 0x1818;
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
    /// Byte: the stance (`0x1dc`).
    pub const STANCE: usize = 0x1dc;
    /// Byte `trick_hold_key` (`T+0x1c8`, `P+0xff4`).
    pub const HOLD_KEY: usize = 0xff4;
}

/// `0x6682e4`, `0x6682e8` (1.0 each) times `0x633630` / `0x62f98c`
/// (-3.5 / 3.5): the `0x58` launch's momentum z and y (FLIP.md 3.1, 12).
pub(super) const LAUNCH_Z: (f32, f32) = (1.0, -3.5);
pub(super) const LAUNCH_Y: (f32, f32) = (1.0, 3.5);
/// `0x62e3b4`: the launch's momentum x factor.
pub(super) const LAUNCH_X: f32 = 0.5;
/// `0x66829c` and `0x633680`: `FUN_004b5e80`'s air gravity, 20 * -0.72.
const AIR_G: f32 = 20.0;
const AIR_K: f32 = -0.72;
/// `0x3e99999a` / `0x3dcccccd`: the clip blends pushed by these arms.
const BLEND: f32 = 0.3;
const BLEND_461: f32 = 0.1;
/// `0x6330e0` squared: the normalisations' small-length test.
const TINY2: f32 = 1.0e-5 * 1.0e-5;
/// `0x669fe8`: the flight orientation switch (1.0 in the image).
const SETTLE_ON: f32 = 1.0;
/// `0x669ff4`: state 1's restart bound on `0x1e8` and release bound on
/// `0x19b4`.
const TRICK_RESTART: f32 = 0.5;
/// `0x669ffc`: state 1's restart bound on `0x1e8` and `FUN_004c8e80`'s
/// delay.
const TRICK_DELAY: f32 = 0.07;
/// `0x62e344`: the `FUN_004cd020` bound of a trick that ends with its clip.
const TRICK_EVENT_AT: f32 = 0.1;
/// `0x3e4ccccd`: the trick clip's blend.
const TRICK_BLEND: f32 = 0.2;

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
            // 0x4d497f: FUN_004f4300(0x3d) on P+0x1008, a score event.
            super::super::points::with(self, |s| s.event(0x3d));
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
            // `0x4af9e8`: with 0x461 set the 0x58 branch falls through to
            // the launch's general path `LAB_004afece` (its slide test, then
            // the 0x461 arm) and the same tail: the whole launch
            // (air/flight.rs). Mode 2's prologue clears 0x461 on every pass
            // (FLIP.md 3.1), so this needs a 0x58 entry from mode 6.
            self.air_launch();
            return;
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

    /// `0x4d64b8..0x4d659e`, airborne: the spin cancel, the spin inputs
    /// (Spin Left / Right, [`BTN_SPIN_LEFT`] / [`BTN_SPIN_RIGHT`]) and the
    /// steering (which a Spin Left start skips).
    fn air_controls(&mut self) {
        // 0x4d64b8: control 0xcb (stick_x) nonzero with spin_type 4 stops
        // the spin controller (lane A's FUN_004c7e90 / FUN_004c8070).
        if self.sx != 0.0 && self.u(o::SPIN_TYPE) == 4 {
            self.set_flag(o::SPIN_ACTIVE, false);
            self.set_u(o::SPIN_COUNT, 0);
        }
        // 0x4d64e6: control 0xbf (Spin Right) on a press edge starts a
        // half spin, FUN_004c8070(o, 0, -1) (lane A's `spin_start`); the
        // steering test below still runs on 0x1878. Nothing else gates it:
        // not 0x1878, not the type (AIRFIX.md (a)).
        if self.held(BTN_SPIN_RIGHT) && self.pressed(BTN_SPIN_RIGHT) {
            self.spin_start(0, -1.0);
        }
        // 0x4d6539: control 0xbc (Spin Left), FUN_004c8070(o, 0, 1); a
        // start skips the steering this pass (`0x4d658c`).
        if self.held(BTN_SPIN_LEFT) && self.pressed(BTN_SPIN_LEFT) {
            self.spin_start(0, 1.0);
            return;
        }
        // FUN_004cdb30, lane A's (`air/flight.rs`).
        if !self.flag(o::SPIN_ACTIVE) {
            self.air_turn();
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
    // State 1
    // -----------------------------------------------------------------------

    /// State 1, `FUN_004d6620(h)` (`0x4d6620..0x4d6ad7`, TRICK.md 6): the
    /// trick requested through the matcher (`trick.rs`). The trick table's
    /// exe columns (clip `+4`, clip2 `+8`, flags, type `+0x18`) come from
    /// the install ([`Sim::trick_row`]). The score calls `FUN_004f3fc0` and
    /// `FUN_004f4570` go to the score object (`points.rs`).
    fn air_trick(&mut self) {
        let h = self.h;
        // 1.
        self.done = true;
        self.set_u(p::BASE_STATE, 1);
        wb(&mut self.pl, p::B1828, 1);
        let tc = h + self.f(o::TRICK_CLOCK);
        self.set_f(o::TRICK_CLOCK, tc);
        if self.flag(o::P19C8) {
            self.set_f(SETTLE_CLOCK, 0.0);
            self.set_flag(o::P462, true);
        }
        // 2. Start the trick clip (`0x4d6667..0x4d66a5`).
        let e8 = self.f(o::P1E8);
        if self.flag(o::TRICK_PENDING) && (self.flag(o::TRICK_START) || e8 > TRICK_RESTART || e8 < TRICK_DELAY) {
            self.set_flag(o::TRICK_START, false);
            let req = self.u(o::TRICK_REQUEST);
            let looped = self.flag(o::P1825);
            match self.trick_row(req) {
                Some(r) => {
                    let (mut clip, mut clip2) = (r.clip, r.clip2);
                    if rb(&self.pl, o::STANCE) != 0 {
                        clip = match clip {
                            0xb7 => 0xb8,
                            0xb8 => 0xb7,
                            c => c,
                        };
                        clip2 = match clip2 {
                            9 => 0x1e,
                            0x1e => 9,
                            c => c,
                        };
                    }
                    // FUN_004ccc70(clip, 0.2, 0x1825, 0, 0), FUN_004ccdf0(clip2, ..).
                    match (u16::try_from(clip), u16::try_from(clip2)) {
                        (Ok(c), Ok(c2)) => {
                            self.play_clip(c, TRICK_BLEND, looped);
                            self.set_clip2(c2);
                        }
                        _ => note("unported:trick clip -1 played"),
                    }
                }
                None => note("unported:state-1 trick clip (no trick table)"),
            }
            wb(&mut self.pl, o::P1826, u8::from(looped));
            self.set_u(o::P1820, req);
            // FUN_004c8ef0.
            self.set_u(o::TRICK_CURRENT, req);
            self.set_flag(o::TRICK_PENDING, false);
            self.set_f(o::P1E8, 0.0);
        }
        // 3. The release exit (`0x4d6767..0x4d67b9`); the pass goes on.
        if self.flag(o::P1826)
            && rb(&self.pl, o::HOLD_KEY) != 0
            && !self.trick_held()
            && self.trick_blend_done()
            && self.f(o::TRICK_CLOCK) >= TRICK_RESTART
        {
            self.set_u(p::STATE, 0xb);
            self.c8f00();
            self.done = false;
        }
        if !self.airborne() {
            // 4.
            self.set_u(p::STATE, 0x11);
            self.done = false;
            wb(&mut self.pl, p::B15D8, 0);
        } else {
            // 5. `held`: the type of row `0x1814` is 6. After the release
            // exit `0x1814` is -1: the dword before the table (`0x66c8a0`,
            // 1.0f in the image), not 6.
            let cur = self.u(o::TRICK_CURRENT);
            let row = self.trick_row(cur);
            if row.is_none() && cur != u32::MAX {
                note("unported:state-1 trick type (row outside the table)");
            }
            let held = row.is_some_and(|r| r.ty == 6);
            if held {
                self.set_flag(o::SPIN_ACTIVE, false);
                self.set_u(o::SPIN_COUNT, 0);
            } else {
                // The spin cancel, the spin inputs and the steering as in
                // `0xb` (`0x4d67ce..`).
                self.air_controls();
            }
            if !self.flag(o::P1826) {
                if self.clip_finished(Fallback::None) {
                    if held {
                        self.trick_loop_clip(row);
                    } else {
                        self.set_u(p::STATE, 0xb);
                        self.c8f00();
                        self.done = false;
                        wb(&mut self.pl, p::B15D8, 0);
                    }
                } else if self.trick_clip_ratio() > TRICK_EVENT_AT {
                    self.c8e80();
                    // FUN_004c8ef0.
                    let req = self.u(o::TRICK_REQUEST);
                    self.set_u(o::TRICK_CURRENT, req);
                }
            } else if self.f(o::P1E8) > TRICK_DELAY {
                // FUN_004c8e80, then FUN_004f4570(3, h, 0) on the score
                // object when `0x1814 == 0x1818` (`0x4d6a34..0x4d6a53`).
                self.c8e80();
                if self.u(o::TRICK_CURRENT) == self.u(o::TRICK_EVENT_LAST) {
                    super::super::points::with(self, |s| s.entry_word(3, h, 0));
                }
            }
        }
        // 6.
        let e4 = h + self.f(o::P1E4);
        self.set_f(o::P1E4, e4);
        let e8 = h + self.f(o::P1E8);
        self.set_f(o::P1E8, e8);
        let up = self.flag(o::P462);
        if SETTLE_ON != 0.0 && (!self.flag(o::P45E) || up) {
            self.flight_settle(up);
        }
    }

    /// A held (type 6) trick's clip end: its loop clips (TRICK.md 6 step 5).
    fn trick_loop_clip(&mut self, row: Option<super::super::trick::TrickRow>) {
        let Some(r) = row else { return };
        let special = matches!(r.id, 0x29 | 0x2c | 0x2f);
        let (clip, clip2, looped) = if self.clip() == r.clip + 1 && special {
            (r.clip + 2, r.clip2 + 2, true)
        } else {
            (r.clip + 1, r.clip2 + 1, !special)
        };
        match (u16::try_from(clip), u16::try_from(clip2)) {
            (Ok(c), Ok(c2)) => {
                self.play_clip(c, BLEND, looped);
                self.set_clip2(c2);
            }
            _ => note("unported:trick loop clip -1 played"),
        }
    }

    /// `FUN_004c8e80`: when `0x1818 != 0x1814`, the score's trick entry
    /// `FUN_004f3fc0(0x1814)` (`points.rs`), `0x1824 := 1`,
    /// `0x1818 := 0x1814`.
    fn c8e80(&mut self) {
        let cur = self.u(o::TRICK_CURRENT);
        if self.u(o::TRICK_EVENT_LAST) != cur {
            super::super::points::with(self, |s| s.trick(cur as i32));
            wb(&mut self.pl, p::TRICK_EVENT, 1);
            self.set_u(o::TRICK_EVENT_LAST, cur);
        }
    }

    /// `FUN_004cd150` (`0x4cd150..0x4cd179`): 0 only while track 0's flag
    /// `0x800` is set and its blend exceeds its elapsed time. The carried
    /// controller (record N's, or the clip set this frame); with none, done.
    fn trick_blend_done(&self) -> bool {
        self.track.is_none_or(|tr| !(tr.flags & 0x800 != 0 && tr.blend > tr.elapsed))
    }

    /// `FUN_004cd020`: time / end on track 0, at most 1 (1 with no
    /// controller or end 0).
    fn trick_clip_ratio(&self) -> f32 {
        match self.track {
            Some(tr) if tr.end != 0.0 => (tr.time / tr.end).min(1.0),
            _ => 1.0,
        }
    }
}

#[path = "landing.rs"]
mod landing;

#[cfg(test)]
#[path = "flip_tests.rs"]
mod flip_tests;
