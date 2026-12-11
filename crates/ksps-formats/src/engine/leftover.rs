//! The leftover family: two arms of mode 2's handler `FUN_004cf580` in
//! `kspsOLD.exe`, as `tools/compare/LEFTOVER.md` reads them: state `0x57`
//! (over the back, `0x4d0b8b..0x4d0d0b`) and state `0xf` (the kick out of
//! the tube, `0x4d0993..0x4d0b86`), with the level-out rotation both set up
//! (`FUN_004c8070` type 5, `0x4c83ec..0x4c86d3`).
//!
//! The state machine (`ride.rs`, `FUN_004d6f30`) runs mode 2's prologue
//! (`ride.rs` `prologue`, the gate `FUN_004cdc80` included) and then the
//! state's arm from this family through the chain switch. The board
//! update's branches these states take (LEFTOVER.md 6) are `ride.rs`'s
//! `forces`.
//!
//! Reads outside record N (LEFTOVER.md 8): the board update's query outputs
//! are `ride.rs`'s reads (play time: the port's own query); the exit test of
//! `0x57` reads record N's normal and zone, which the previous frame's board
//! update stored (no new read); `0xf`'s clip test reads the controller the
//! step carries (record N's `timers`, or the one a first pass started),
//! and only without a controller the limits' `clip_finished` read of record
//! N+1 (play time: the session always carries the controller). The family
//! adds no field to `oracle_reads`.
//!
//! The event `FUN_004f4300` goes to the score object (`points.rs`). Left
//! out (animation only): the
//! node refresh `FUN_00406490` (vtable `+0x1c`) of `0x57`.

use super::ride::{Sim, V, mul, normalize, p, rv, wb, wv};
use super::limits::{Fallback, acos_table};
use super::step::{Family, Handler};
use super::takeoff::t;

#[cfg(test)]
mod tests;

/// The states this module steps.
pub const STATES: [u32; 2] = [0x57, 0xf];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "leftover",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain handlers of [`STATES`] (mode 2's switch, `0x4cfe81`: byte
/// table `0x4d46c8`, dword table `0x4d45e4`).
fn chain(state: u32) -> Option<Handler> {
    let h: Handler = match state {
        0x57 => |s| s.over_the_back(),
        0xf => |s| s.kick_out(),
        _ => return None,
    };
    Some(h)
}

/// Offsets of the rotation object `o = P+0x184c` (AIR.md 6.2) and the
/// other words these arms write.
mod o {
    pub const ROT_COUNT: usize = 0x184c;
    pub const ROT_CLOCK: usize = 0x1850;
    pub const ROT_BUTTON_CLOCK: usize = 0x1854;
    pub const ROT_TYPE: usize = 0x1858;
    pub const ROT_RATE: usize = 0x185c;
    /// `o[10]`: type 5's duration (`spin_dur_5`).
    pub const ROT_DUR5: usize = 0x1874;
    pub const ROT_ACTIVE: usize = 0x1878;
    pub const ROT_SIGN: usize = 0x187c;
    pub const ROT_AXIS: usize = 0x1880;
    /// `FUN_004c8f00`'s words.
    pub const P1814: usize = 0x1814;
    pub const P1818: usize = 0x1818;
}

/// `0x633878`: type 5's duration per radian, the f32 bits `0x3df47645`
/// (0.119366206), not `f32(0.11936621)` (LEFTOVER.md 5).
const LEVEL_K: f32 = f32::from_bits(0x3df4_7645);
/// `0x633020`: `0x57`'s exit tilt, `-(Z . normal) > 0.65`.
const EXIT_TILT: f32 = 0.65;
/// `0x6322bc`: `0xf` levels out only when `Z . nose > -0.5`.
const FACE_BACK: f32 = -0.5;
/// The clips: `0x57` plays `0x10f` (blend 0.3, looped) and `0x69` on the
/// second channel; `0xf` plays `0x15` (blend 0.3, not looped) and 0.
const CLIP_BACK: u16 = 0x10f;
const CLIP2_BACK: u16 = 0x69;
const CLIP_KICK: u16 = 0x15;
const CLIP_BLEND: f32 = 0.3;
/// `FUN_004aefb0(4, 0, h, 4.5)`'s lean rate.
const TURN_K: f32 = 4.5;
/// The level-out's last argument `k`: the duration is `|theta| K k`.
const BACK_K: f32 = 1.5;
const KICK_K: f32 = 1.0;
/// `X = (1, 0, 0)` (`0x6e6814`), `Z = (0, 0, 1)` (`0x6e91e0`).
const X: V = [1.0, 0.0, 0.0];
const Z: V = [0.0, 0.0, 1.0];

/// Entry `i` of the acos table `0x6d21c8` (`limits::acos_table`, built at
/// 24-bit precision).
fn acos_at(i: i32) -> f32 {
    acos_table()[i.clamp(0, 0x4000) as usize]
}

impl Sim<'_> {
    /// `FUN_004c8f00`: `0x1814`, `0x1818` := -1.
    pub(super) fn c8f00(&mut self) {
        self.set_u(o::P1814, u32::MAX);
        self.set_u(o::P1818, u32::MAX);
    }

    /// State `0x57` (`0x4d0b8b..0x4d0d0b`, LEFTOVER.md 3).
    fn over_the_back(&mut self) {
        if self.u(p::BASE_STATE) != 0x57 {
            // 3.1: the event `FUN_004f4300` (points.rs), the clips, the
            // turn helper, steer_mode 0, the level-out toward -Z, the
            // settle words.
            self.over_the_back_event();
            self.set_clip(CLIP_BACK, CLIP_BLEND, true);
            self.set_clip2(CLIP2_BACK);
            self.turn(4, 0.0, TURN_K);
            self.set_u(p::STEER_MODE, 0);
            // `FUN_00417480`: -Z.
            self.level_out(mul(Z, -1.0), BACK_K);
            self.set_f(super::limits::q::SETTLE_CLOCK, 0.0);
            self.set_f(super::limits::q::SETTLE_TIME, 1.0);
        }
        self.set_u(p::BASE_STATE, 0x57);
        // `0x4d0c42`: the tilt, or zones 2, 0xf, 0x10 (`0x4d0c8f..0x4d0c9c`):
        // record N's normal and zone, as the previous board update stored
        // them.
        let n = rv(&self.pl, p::NORMAL);
        let tilt = -((Z[0] * n[0] + Z[1] * n[1]) + Z[2] * n[2]);
        if tilt > EXIT_TILT || matches!(self.zone(), 2 | 0xf | 0x10) {
            self.set_u(p::STATE, 0x12);
            self.set_u(p::MODE, 6);
            wb(&mut self.pl, t::B461, 1);
            // `0x4d0cba`: the launch `FUN_004af8d0` (air/flight.rs).
            self.air_launch();
        }
        self.done = true;
        // `FUN_004d5bc0(1, h, 1 | 4)`: the settle toward level, then the
        // body rows copied into the board node (bit 4, `0x4d5fd9`). It runs
        // after an exit too, on the launched body.
        self.settle_into_node();
    }

    /// State `0xf` (`0x4d0993..0x4d0b86`, LEFTOVER.md 4).
    fn kick_out(&mut self) {
        if self.u(p::BASE_STATE) != 0xf {
            self.set_clip(CLIP_KICK, CLIP_BLEND, false);
            self.set_clip2(0);
            // The nose: node2's forward (record N's node).
            let f = self.node_rows[2];
            if (Z[0] * f[0] + Z[2] * f[2]) + Z[1] * f[1] > FACE_BACK {
                let x = if (f[0] * X[0] + X[1] * f[1]) + X[2] * f[2] > 0.0 {
                    X
                } else {
                    mul(X, -1.0)
                };
                let tgt = normalize([x[0] - Z[0], x[1] - Z[1], x[2] - Z[2]]);
                self.level_out(tgt, KICK_K);
            }
        }
        self.set_u(p::BASE_STATE, 0xf);
        // `FUN_004cd070` on the controller this frame reads; without one,
        // record N+1 left 0xf (the limits' read, ORACLE-FED: clip_finished,
        // counted there; play time: the session's controller).
        if self.clip_finished(Fallback::StateLeft(0xf)) {
            // `0x4a`'s arm runs next in this frame (ride.rs), done clear.
            self.c8f00();
            self.set_u(p::STATE, 0x4a);
            return;
        }
        self.done = true;
    }

    /// `FUN_004c8070(P+0x184c, 5, a, T, k)` (`0x4c83ec..0x4c86d3`): turn the
    /// nose (node2's forward made horizontal) round to the horizontal `T`
    /// at `480 / k` degrees per second. `a` is not read by type 5. The FPU
    /// runs at 24-bit precision: every step is an f32 operation.
    fn level_out(&mut self, tgt: V, k: f32) {
        // 1-2. The node is node2 (`P+0xd24`); f_h = its forward less its
        // part along up.
        let f = self.node_rows[2];
        let d = (f[2] * 0.0 + f[1] * 1.0) + f[0] * 0.0;
        let fh = normalize([f[0] - 0.0 * d, f[1] - 1.0 * d, f[2] - 0.0 * d]);
        // 3. theta from the table.
        let c = ((tgt[2] * fh[2] + tgt[1] * fh[1]) + tgt[0] * fh[0]).clamp(-1.0, 1.0);
        let theta = acos_at(((c + 1.0) * 8192.0) as i32);
        // 4. The axis: node2's up, signed.
        let u = self.node_rows[1];
        let cr = [
            tgt[2] * fh[1] - tgt[1] * fh[2],
            fh[2] * tgt[0] - tgt[2] * fh[0],
            tgt[1] * fh[0] - fh[1] * tgt[0],
        ];
        let sign: f32 = if (cr[2] * u[2] + cr[1] * u[1]) + cr[0] * u[0] <= 0.0 {
            1.0
        } else {
            -1.0
        };
        // 5-6. The duration and the rate.
        let dur = theta.abs() * LEVEL_K * k;
        let rate = if theta == 0.0 {
            0.0
        } else {
            theta / dur * (180.0 / std::f32::consts::PI)
        };
        self.set_f(o::ROT_DUR5, dur);
        self.set_f(o::ROT_RATE, rate);
        self.set_f(o::ROT_SIGN, sign);
        wv(&mut self.pl, o::ROT_AXIS, mul(u, sign));
        // 7.
        self.set_u(o::ROT_TYPE, 5);
        self.set_u(o::ROT_COUNT, 0);
        self.set_f(o::ROT_CLOCK, 0.0);
        self.set_f(o::ROT_BUTTON_CLOCK, 0.0);
        wb(&mut self.pl, o::ROT_ACTIVE, 1);
        // `FUN_004af740(0)`: a turn by 0 degrees (no effect).
    }
}
