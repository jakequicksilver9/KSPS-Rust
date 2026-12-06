//! The jturn family: mode 5's handler `FUN_004ce8a0` (`0x4ce8a0..0x4cf402`)
//! whole, as `tools/compare/JTURN.md` and `tools/compare/SETTLE.md` read it
//! out of `kspsOLD.exe`: the J-turn states `0x1d` (stick left) and `0x3e`
//! (stick right), the J re-pick `0x2f` and the crouch `0x23`.
//!
//! The state machine (`ride.rs`, `FUN_004d6f30`) dispatches mode 5 here by
//! mode, as it does modes 3 and 4: one prologue on every pass (JTURN.md 2),
//! then the arm of the state. So the four states are this family's
//! `by_mode` states and its chain dispatches none.
//!
//! The handler reads nothing from record N+1 but the step's own inputs
//! (JTURN.md 9, SETTLE.md 6): it adds no `ORACLE-FED` read. The board update
//! after it is `ride.rs`'s, with that module's reads.
//!
//! Exits into mode 6 (`0x25`, `0x12`) hand over to `FUN_004d48d0` in the
//! same frame; mode 6 is not ported, so the step ends there as unported
//! (`unported:chain to 0x25` / `0x12`) and a session holds the rider in the
//! "not ported" path from the next tick.
//!
//! Left out (animation only, no state or motion effect): the clip calls
//! (`FUN_004ccc70`, `FUN_004ccdf0`, `FUN_004cd020`), as `ride.rs` leaves out
//! the riding states' clips; `FUN_004c8f00` on the `0x57` exit; zone 9's
//! score/sound flags in `FUN_004d9790` (not read in either account).

use super::ride::{BTN_J, Sim, V, b, dot, normalize, note, p, rb, rv, wb, wv};
use super::step::{Family, Handler};
use super::takeoff::{TAKEOFF_MARKERS, t};

#[cfg(test)]
mod tests;

/// The states this module steps: the J-turn pair, the re-pick and the
/// crouch, every state with an arm in `FUN_004ce8a0`.
pub const STATES: [u32; 4] = [0x1d, 0x3e, 0x2f, 0x23];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
/// Mode 5's handler reaches all four by mode, not by the chain's switch.
pub const FAMILY: Family = Family {
    name: "jturn",
    states: &STATES,
    by_mode: &STATES,
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain dispatches none of [`STATES`]: mode 5 does ([`Sim::mode5`]).
fn chain(_: u32) -> Option<Handler> {
    None
}

/// Player-object offsets only this handler touches (JTURN.md 8).
mod j {
    /// f32 `jturn_clock`: `+= h` on each pass while `>= 0`.
    pub const CLOCK: usize = 0x1950;
    /// i32 words set to -1 on every pass.
    pub const W1920: usize = 0x1920;
    pub const W1924: usize = 0x1924;
    /// Bytes `FUN_004d9790` clears outside zone 9.
    pub const B19A2: usize = 0x19a2;
    pub const B19A3: usize = 0x19a3;
    /// Byte `0x15b0`, set by the `0x23` arm (SETTLE.md 2.2 item 2).
    pub const B15B0: usize = 0x15b0;
    /// f32 jump axis `0xe0c..0xe14`.
    pub const JUMP_AXIS: usize = 0xe0c;
}

/// `0x633634` (f32): the nose-up threshold of the J release.
const NOSE_UP: f32 = 0.174;
/// `0x6338e0` (f64): stick_y at most this is Up held.
const UP_HELD: f64 = -0.95;
/// `0x669f34`.
const HALF: f32 = 0.5;
/// `0x62e5ac`.
const PUSH_BIAS: f32 = 0.05;
/// `0x6322bc`: the prone timer's floor.
const PRONE_FLOOR: f32 = -0.5;
/// `0x669fa8`: the kick's impulse `-2 (0,0,1) mass`.
const KICK: f32 = -2.0;
/// The turn's lean rate `4.5` (`FUN_004aefb0`'s last argument).
const RATE_K: f32 = 4.5;

/// Which J-turn arm: the side `d` it turns to (JTURN.md 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// `0x1d`, stick left, `turn(5, ...)`.
    Left,
    /// `0x3e`, stick right, `turn(4, ...)`.
    Right,
}

impl Side {
    fn state(self) -> u32 {
        match self {
            Side::Left => 0x1d,
            Side::Right => 0x3e,
        }
    }
    fn dir(self) -> u32 {
        match self {
            Side::Left => 5,
            Side::Right => 4,
        }
    }
    /// The cached stick is on the wrong side (`0x4cf0e5` JGE / `0x4cf37e`
    /// JLE).
    fn wrong_side(self, bucket: i32) -> bool {
        match self {
            Side::Left => bucket >= 0,
            Side::Right => bucket <= 0,
        }
    }
}

impl Sim<'_> {
    /// One pass of `FUN_004ce8a0`: the prologue, then the state's arm.
    pub(super) fn mode5(&mut self) {
        if self.mode5_prologue() {
            return;
        }
        match self.state() {
            0x1d => self.jturn(Side::Left),
            0x3e => self.jturn(Side::Right),
            0x2f => self.jpick(),
            0x23 => self.crouch(),
            s => {
                // `0x4cf3fa`: returns without done (never recorded).
                note(&format!("unported:mode 5 state {s:#x}"));
                self.done = true;
                return;
            }
        }
        if self.mode() == 6 {
            // Mode 6 (`FUN_004d48d0`) runs next in the frame: not ported.
            note(&format!("unported:chain to {:#x}", self.state()));
            self.done = true;
        }
    }

    /// The mode-5 prologue (`0x4ce8a0..0x4ce946`, JTURN.md 2). True when it
    /// left mode 5 (the `0x57` exit; the chain goes on in mode 2). No
    /// upside-down, zone-exit, wave-end or jump test, no `sm_pass_timer`.
    fn mode5_prologue(&mut self) -> bool {
        // 1. `0x4ce8a8`: jturn_clock `+= h` while `>= 0` (a NaN clock is
        // skipped: AND 0x100 tests C0, set on unordered).
        let c = self.f(j::CLOCK);
        if c >= 0.0 {
            self.set_f(j::CLOCK, c + self.h);
        }
        // 2. Entering mode 5 (`0x4ce8cd`).
        if self.u(p::MODE_COPY) != 5 {
            let v = if matches!(self.u(p::STEER_MODE), 1 | 2) {
                0.0
            } else {
                -1.0
            };
            self.set_f(j::CLOCK, v);
            for o in [t::B460, t::B45F, t::B461, t::B1827, p::B15D8] {
                wb(&mut self.pl, o, 0);
            }
        }
        // 3.
        self.set_u(j::W1924, u32::MAX);
        self.set_u(j::W1920, u32::MAX);
        // 4. FUN_004d9790 outside zone 9, or when FUN_004da5c0 is false.
        if self.zone() != 9 || !self.marker28_below() {
            wb(&mut self.pl, j::B19A2, 0);
            wb(&mut self.pl, j::B19A3, 0);
        }
        // 5.
        let m = self.mode();
        self.set_u(p::MODE_COPY, m);
        // 6. FUN_004cdc80.
        let zone = self.zone();
        if !self.airborne() && matches!(zone, 7 | 0x10 | 8 | 2 | 0xf) {
            let broke =
                rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5);
            if !(broke && self.state() == 0xe) {
                self.set_u(p::STATE, 0x57);
                wb(&mut self.pl, p::B15D8, 0);
                wb(&mut self.pl, t::B1827, 0);
                self.set_u(p::MODE, 2);
                return true;
            }
        }
        false
    }

    /// The J release's nose-up test (`0x4cef35..0x4cf07c`,
    /// `0x4cf19b..0x4cf315`, `0x4ceaa2..0x4ceb4a`): the board node's forward
    /// axis (row 2, record N's node) tipped up. Zones 5, `0xc`, `0xb`, 3, 0;
    /// the jump-axis test in zones 0, 5, `0xc` only.
    fn nose_up(&self) -> bool {
        let zone = self.zone();
        if !matches!(zone, 5 | 0xc | 0xb | 3 | 0) {
            return false;
        }
        let r = self.node_rows[2];
        // `(r.x, r.y, 0)` normalised, dotted with `(0, 1, 0)`.
        let a = normalize([r[0], r[1], 0.0]);
        if a[1] > NOSE_UP {
            return true;
        }
        if !matches!(zone, 0 | 5 | 0xc) {
            return false;
        }
        let e: V = rv(&self.pl, j::JUMP_AXIS);
        dot(normalize([r[0], 0.0, r[2]]), e) > NOSE_UP
    }

    /// `FUN_004c8c80(0xcc) <= -0.95` (compared as a double).
    fn up_held(&self) -> bool {
        f64::from(self.sy) <= UP_HELD
    }

    /// Hand over to mode 6: `FUN_004cd020()` (result discarded),
    /// thrust `:= M+4 * 0`, state, mode 6, done cleared.
    fn to_mode6(&mut self, state: u32) {
        let push = self.f(p::M4) * 0.0;
        self.set_f(p::THRUST, push);
        self.set_u(p::STATE, state);
        self.set_u(p::MODE, 6);
        self.done = false;
    }

    /// States `0x1d` (`0x4ceee2`) and `0x3e` (`0x4cf148`): one arm with a
    /// side (JTURN.md 5, 6).
    fn jturn(&mut self, side: Side) {
        let me = side.state();
        self.set_u(p::BASE_STATE, me);
        self.done = true;
        let push = HALF * self.f(p::M4);
        self.set_f(p::THRUST, push);
        if !self.held(BTN_J) {
            // The release.
            if self.nose_up() {
                self.to_mode6(0x12);
            } else if self.up_held() {
                self.set_u(p::STATE, 0x32);
                self.set_u(p::MODE, 2);
            } else {
                self.to_mode6(0x25);
            }
        } else if side.wrong_side(Self::bucket(self.f(p::STEER_CACHED))) {
            // The field as it stands: in a pass chained from `0x2f` it is
            // this frame's stick (JTURN.md 5 item 4).
            self.set_u(p::STATE, 0x2f);
        } else if self.lean_step() != self.u(p::LEAN_STEP) as i32 {
            self.set_u(p::STATE, 0x2f);
        } else {
            self.classify();
            if self.u(p::CLASS_CHANGED) != 0 {
                match side {
                    // `0x4cf112`.
                    Side::Left => self.set_u(p::STATE, 0x2f),
                    // `0x4cf3ab`, `0x4cf3b7`: the one asymmetry.
                    Side::Right => {
                        self.set_u(p::STATE, 0x32);
                        self.set_u(p::MODE, 2);
                    }
                }
            }
        }
        // FUN_004cd8a0, then the turn, on every path.
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        self.set_f(p::STEER_ABS, st.abs());
        self.turn(side.dir(), st.abs(), RATE_K);
    }

    /// State `0x2f` (`0x4ced9e`): the J re-pick. Chains.
    fn jpick(&mut self) {
        self.set_u(p::BASE_STATE, 0x2f);
        if self.sx == 0.0 {
            // `0x4cedba`: the crouch's arm runs next.
            self.set_u(p::STATE, 0x23);
            return;
        }
        self.set_u(p::MANEUVER, 1);
        let (a, c) = (self.f(p::M3C), self.f(p::M40));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        let ls = self.lean_step();
        self.set_u(p::LEAN_STEP, ls as u32);
        let next = if Self::bucket(st) < 0 { 0x1d } else { 0x3e };
        self.set_u(p::STATE, next);
    }

    /// State `0x23` (`0x4ce96a`): the crouch (SETTLE.md 2.2, 2.3).
    fn crouch(&mut self) {
        // 1. The push, from record N's board node row 2.
        let f = if self.zone() == 0xa {
            HALF
        } else {
            HALF * self.node_rows[2][2] + PUSH_BIAS
        };
        let push = f * self.f(p::M4);
        self.set_f(p::THRUST, push);
        // 2.
        wb(&mut self.pl, j::B15B0, 1);
        self.set_u(p::MANEUVER, 1);
        let (a, c) = (self.f(p::M3C), self.f(p::M40));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
        // 3. (clip 7 on the first pass: animation only.) 4.
        self.set_u(p::BASE_STATE, 0x23);
        let prone = matches!(self.u(p::STEER_MODE), 1 | 2);
        if self.held(BTN_J) {
            if !prone {
                if self.sx != 0.0 {
                    // `0x4cebf7`: the re-pick runs next.
                    self.set_u(p::STATE, 0x2f);
                    return;
                }
                self.turn(5, 0.0, RATE_K);
                self.done = true;
                return;
            }
            // Prone (`0x4cec3c`): the timer, then the kick.
            if self.f(t::JUMP_TIME) < PRONE_FLOOR {
                self.kick();
                return;
            }
            let broke =
                rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5);
            if !broke {
                let left = self.f(t::JUMP_TIME) - self.h;
                self.set_f(t::JUMP_TIME, left);
            }
            if self.past_marker_d_j() {
                self.kick();
            } else {
                self.done = true;
            }
            return;
        }
        // The release.
        let target = if !prone && self.nose_up() { 0x12 } else { 0x25 };
        if target == 0x25 && self.up_held() {
            // `0x4cebb6`: the push stays.
            self.set_u(p::STATE, 0x4a);
            self.set_u(p::MODE, 2);
            self.done = true;
            return;
        }
        if prone {
            wb(&mut self.pl, t::B460, 1);
            wb(&mut self.pl, t::B45F, 1);
        }
        self.to_mode6(target);
    }

    /// The prone crouch's kick (`0x4cec53`, `0x4ced15`): state `0xf`,
    /// mode 2, momentum `+= -2 (0,0,1) mass`, steer_mode 0, done.
    fn kick(&mut self) {
        self.set_u(p::STATE, 0xf);
        self.set_u(p::MODE, 2);
        let m = self.mass();
        let mut mo = self.momentum();
        mo[0] += (0.0 * KICK) * m;
        mo[1] += (0.0 * KICK) * m;
        mo[2] += (1.0 * KICK) * m;
        wv(&mut self.bd, b::MOMENTUM, mo);
        self.set_u(p::STEER_MODE, 0);
        self.done = true;
    }

    /// `FUN_004cd410`: the body is past marker `0xd` along the direction
    /// from marker `0xd` to `0xe` (as takeoff.rs reads it).
    fn past_marker_d_j(&self) -> bool {
        let at = |i: usize| {
            let m = TAKEOFF_MARKERS.iter().find(|m| m.0 == i).copied();
            self.marker(m.expect("a take-off marker"))
        };
        let (md, me) = (at(0xd), at(0xe));
        let a = [me[0] - md[0], me[1] - md[1], me[2] - md[2]];
        let pos = self.pos();
        let d = [pos[0] - md[0], pos[1] - md[1], pos[2] - md[2]];
        (a[2] * d[2] + a[1] * d[1]) + a[0] * d[0] > 0.0
    }
}
