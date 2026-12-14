//! Mode 6's launch and flight arms (`0x11`, `0x12`, `0x25`), the launch
//! `FUN_004af8d0`, the air turn `FUN_004cdb30` -> `FUN_004aefb0` (maneuver
//! `0x12`) and the rotation object at `P+0x184c` (set-up `FUN_004c8070`,
//! per frame `FUN_004c7e90`), as `tools/compare/AIR.md` reads them. Lane A.
//!
//! Arithmetic is f32 in the binary's order where the account (and its
//! checker `tools/compare/checks/air/air_model.py`) gives it.
//!
//! `ORACLE-FED` (counted, [`super::ORACLE_READS`]): `clip_blend_done`, the
//! `0x12` -> `0xb` test (`FUN_004cd150`) in a recording with no `timers`
//! region, read as "record N+1 left `0x12`". The `0x25` and `0x11` clip
//! ends without the region use the limits' `clip_finished` read (record
//! N+1 left `0x25`; record N+1 standing in mode 2). Play time: the session
//! carries the controller the first pass started (`Sim::set_clip`), so no
//! read is made. State `0x11`'s board update is the general path, whose
//! query outputs are the ride family's reads (play time: the port's own
//! wave query).

use super::super::limits::{acos_table, q};
use super::super::ride::{Sim, V, add, b, cross, dot, mul, normalize, note, p, rb, rv, sub, wb, wv};
use super::super::state::RiderState;
use super::super::takeoff::{TAKEOFF_MARKERS, t};
use super::{BTN_SPIN_LEFT, BTN_SPIN_RIGHT};

/// Offsets of the words these arms read and write (AIR.md 12).
mod a {
    /// vec3 `landing_ref_dir` (`M+0xa5c`, `P+0xdc8`): the launch heading
    /// `FUN_004b19e0` mirrors and grades the landing against.
    pub const LANDING_REF: usize = 0xdc8;
    /// `P+0xfc` / `P+0x100`: `FUN_004d6110(1)`'s word and its previous value.
    pub const PFC: usize = 0xfc;
    pub const P100: usize = 0x100;
    /// `P+0x1e0`: the flight time; `P+0x1e4`.
    pub const FLIGHT_TIME: usize = 0x1e0;
    pub const P1E4: usize = 0x1e4;
    /// `P+0x200`: the stick clock of the stick block.
    pub const STICK_CLOCK: usize = 0x200;
    /// `M+0xc4`, `M+0xc8`: the mode-6 lean set.
    pub const AIR_LEAN_MAX: usize = 0x430;
    pub const AIR_TURN_SCALE: usize = 0x434;
    /// Launch bytes `M+0xf0..0xf6`.
    pub const B45C: usize = 0x45c;
    pub const B45D: usize = 0x45d;
    pub const B45E: usize = 0x45e;
    /// `M+0xa00` (`air_clock`), `M+0xa04` (`air_time_est`), `M+0xa50`
    /// (`air_spin`).
    pub const AIR_CLOCK: usize = 0xd6c;
    pub const AIR_TIME_EST: usize = 0xd70;
    pub const AIR_SPIN: usize = 0xdbc;
    /// `P+0xd9c`: the grade; mask 4 picks the `0x11` clip.
    pub const D9C: usize = 0xd9c;
    /// The jump axis `e` (`P+0xe0c`).
    pub const JUMP_AXIS: usize = 0xe0c;
    /// Byte `P+0x1574`: the stats' bonus.
    pub const B1574: usize = 0x1574;
    /// `FUN_004c8f10`'s words.
    pub const P1814: usize = 0x1814;
    pub const P1818: usize = 0x1818;
    pub const P181C: usize = 0x181c;
    /// Byte `P+0x19c8`: the air push request.
    pub const B19C8: usize = 0x19c8;
    /// `P+0x1920`, `P+0x1924`.
    pub const W1920: usize = 0x1920;
    pub const W1924: usize = 0x1924;
    /// The rider stats `FUN_004c8d20(i)` reads: `P+0x19f4 + 4 i`.
    pub const STATS: usize = 0x19f4;

    /// The rotation object `o` at `P+0x184c` (AIR.md 6.2).
    pub const ROT_COUNT: usize = 0x184c;
    pub const ROT_CLOCK: usize = 0x1850;
    pub const ROT_BUTTON_CLOCK: usize = 0x1854;
    pub const ROT_TYPE: usize = 0x1858;
    pub const ROT_RATE: usize = 0x185c;
    /// `o[5..10]`: the duration of each type 0..5.
    pub const ROT_DURATIONS: usize = 0x1860;
    /// Byte: the rotation runs.
    pub const ROT_ACTIVE: usize = 0x1878;
    pub const ROT_SIGN: usize = 0x187c;
    pub const ROT_AXIS: usize = 0x1880;
}

/// `0x3dcccccd`: the blend every clip set in these arms pushes.
const CLIP_BLEND: f32 = 0.1;
/// The stand clip's blend at `0x11`'s clip-ended exit (AIR.md 7 item 4).
const STAND_BLEND: f32 = 0.3;
/// `0x669fec`: the prologue's `air_clock` gate for `0x19c8`.
const AIR_T_GATE: f32 = 0.4;
/// `0x62e40c`: the stick clock past which the rotation is cancelled.
const STICK_CANCEL: f32 = 0.25;
/// `0x633908`: `0x12`'s pitch test on `Z . row 1`.
const PITCH_FLOOR: f32 = -0.996;
/// `0x633634`: the nose-up threshold.
const NOSE_UP: f32 = 0.174;
/// `0x633904`: `0x11`'s clip-ended kick, `momentum += -4.5 m (0, 0, 1)`.
const KICK_LAND: f32 = -4.5;
/// `0x4af2c0`, `0x4af2b0`: the maneuver-`0x12` turn's rate gain and limit.
const TURN_K: f32 = 875.0;
const TURN_HI: f32 = 30.0;
/// `FUN_004aefb0`'s lean rate in the air turn and in `0x11`.
const LEAN_RATE: f32 = 4.5;
/// `0x669f44`: the share of the water's x speed the `0x12` launch drops.
const WATER_SHARE: f32 = 0.28;
/// `0x66829c`: the `0x12` launch's lift (25 in the tube).
const LIFT: f32 = 20.0;
const LIFT_TUBE: f32 = 25.0;
/// `0x6682e0`: `M+0xf2`'s squared distance to the surface point.
const NEAR_SP: f32 = 4.0;
/// `0x6682ec`: the over-the-back launch's `mom.z` add.
const BACK_Z: f32 = -2.5;
/// `.bss 0x6ecee0`, the over-the-back launch's `mom.y` add: no writer in
/// the binary; read 0 live on 102 rows (AIR.md 13). Play time: 0.
const D6ECEE0: f32 = 0.0;
/// `0x669f54..0x669f5c` and `0x669f60`: the stats' bonus `(1 - k_i) 0.1`.
const STAT_K: [f32; 3] = [0.5, 0.85, 0.39];
const STAT_BONUS: f32 = 0.1;
/// `FUN_004b5e80`'s factor: the flight time divides by `20 * 0.72 / m`.
const FALL_K: f32 = -0.72;
/// The `0x12` launch's projection: the squared-length guard of its normalise.
const PROJ_GUARD: f32 = 9.999_999_4e-11;
/// The spin-button hold after which a release ends a spin (`FUN_004c7e90`).
const SPIN_HOLD: f32 = 0.2;
/// `0x62e2d0`: the acos table's index scale (`0x6d21c8`, EXTRA.md 1.6;
/// the table is limits.rs's `acos_table`).
const ACOS_INDEX: f32 = -8192.0;

/// `FUN_0059a5d0(axis, angle)` as stored (row-major; AIR.md 6.1).
fn rot(axis: V, rad: f32) -> [V; 3] {
    let [x, y, z] = normalize(axis);
    let (c, s) = (crate::math::cosf(rad), crate::math::sinf(rad));
    let k = 1.0 - c;
    [
        [x * x * k + c, x * y * k - z * s, y * s + x * z * k],
        [z * s + x * y * k, y * y * k + c, y * z * k - x * s],
        [x * z * k - y * s, x * s + y * z * k, z * z * k + c],
    ]
}

/// `rows := rot @ rows` (`FUN_00599f50`; the checker's `turn_rows`): each
/// new row mixes the old rows, a turn about the body's own axis.
fn turn_rows(r: [V; 3], m: [V; 3]) -> [V; 3] {
    r.map(|k| add(add(mul(m[0], k[0]), mul(m[1], k[1])), mul(m[2], k[2])))
}

/// `pi / 180` as the game forms it for these turns.
fn rad_of(deg: f32) -> f32 {
    std::f32::consts::PI * (1.0 / 180.0) * deg
}

impl Sim<'_> {
    /// The arm of `state` in `FUN_004d48d0`, if this file ports it. True
    /// when it ran (the pass is over for [`Sim::mode6`]); false hands the
    /// state on to the flip arms.
    pub(super) fn air_flight_arm(&mut self, state: u32) -> bool {
        match state {
            0x25 => self.hop_up(),
            0x12 => self.launch_arm(),
            0x11 => self.hop_down(),
            _ => return false,
        }
        true
    }

    /// The mode-6 prologue (`0x4d48d0..0x4d4958`, AIR.md 2).
    pub(super) fn air_prologue_steps(&mut self) {
        let m = self.mode();
        self.set_u(p::MODE_COPY, m);
        // FUN_004d6110(1): a change sends event 3 to the score object,
        // which banks the combo, or with the meter full starts a chain
        // (`points.rs`).
        let fc = self.u(a::PFC);
        self.set_u(a::P100, fc);
        self.set_u(a::PFC, 1);
        if fc != 1 {
            super::super::points::with(self, |s| s.surface_event());
        }
        wb(&mut self.pl, q::P15B0, 1);
        wb(&mut self.pl, a::B19C8, 0);
        if rb(&self.pl, t::B1827) != 0 && self.u(a::P181C) == 0x27 {
            if self.f(a::AIR_CLOCK) < AIR_T_GATE
                && rb(&self.pl, t::B461) == 0
                && rb(&self.pl, a::B45D) != 0
                && rb(&self.pl, t::B460) == 0
            {
                wb(&mut self.pl, a::B19C8, 1);
            }
            wb(&mut self.pl, t::B1827, 0);
        }
    }

    /// `FUN_004c8d20(i)`: the stat, with the `0x1574` bonus. The cheat
    /// flags `0x6e28b7..0x6e28bd` are taken clear (play: clear).
    fn stat(&self, i: usize) -> f32 {
        let v = self.f(a::STATS + 4 * i);
        if rb(&self.pl, a::B1574) != 0 {
            let k = STAT_K.get(i).copied().unwrap_or(0.0);
            return v + (1.0 - k) * STAT_BONUS;
        }
        v
    }

    /// The mode-6 lean set and maneuver `0x12` (`M+0xc4`, `M+0xc8`).
    fn air_lean_set(&mut self) {
        self.set_u(p::MANEUVER, 0x12);
        let (lm, ts) = (self.f(a::AIR_LEAN_MAX), self.f(a::AIR_TURN_SCALE));
        self.set_f(p::LEAN_MAX, lm);
        self.set_f(p::TURN_SCALE, ts);
    }

    /// `FUN_004c8f10`: `0x15d8`, `0x1827` := 0; `0x181c`, `0x1814`,
    /// `0x1818` := -1.
    fn c8f10(&mut self) {
        wb(&mut self.pl, p::B15D8, 0);
        wb(&mut self.pl, t::B1827, 0);
        for o in [a::P181C, a::P1814, a::P1818] {
            self.set_u(o, u32::MAX);
        }
    }

    /// The rotation off: `0x1878`, `0x184c` := 0.
    fn rotation_off(&mut self) {
        wb(&mut self.pl, a::ROT_ACTIVE, 0);
        self.set_u(a::ROT_COUNT, 0);
    }

    // -----------------------------------------------------------------------
    // The clip tests (AIR.md 10)
    // -----------------------------------------------------------------------

    /// A clip test on channel 0: the controller this frame reads (record
    /// N's, or the one a first pass started); without one, record N+1's
    /// answer (`key` names the ORACLE-FED read); with neither, false.
    fn air_clip_test(
        &self,
        test: fn(&super::super::limits::Track) -> bool,
        key: &str,
        oracle: fn(&RiderState) -> bool,
    ) -> bool {
        if self.world.timers.is_some() || self.track.is_some() {
            return self.track.is_none_or(|tr| test(&tr));
        }
        match self.world.oracle {
            Some(o) => {
                note(&format!("oracle:{key}"));
                oracle(o) // ORACLE-FED: clip_blend_done / clip_finished
            }
            None => {
                note("unported:clip end (no controller)");
                false
            }
        }
    }

    /// `FUN_004cd070`: the clip ended.
    fn air_clip_ended(&self, oracle: fn(&RiderState) -> bool) -> bool {
        if self.clip_set {
            // A clip set this frame is at time 0.
            return self.track.is_some_and(|tr| tr.finished());
        }
        self.air_clip_test(|tr| tr.finished(), "clip_finished", oracle)
    }

    /// `FUN_004cd150`: the clip no longer blends in (not flag `0x800` with
    /// blend > elapsed).
    fn air_blend_done(&self, oracle: fn(&RiderState) -> bool) -> bool {
        let test = |tr: &super::super::limits::Track| !(tr.flags & 0x800 != 0 && tr.blend > tr.elapsed);
        if self.clip_set {
            return self.track.is_some_and(|tr| test(&tr));
        }
        self.air_clip_test(test, "clip_blend_done", oracle)
    }

    // -----------------------------------------------------------------------
    // The arms
    // -----------------------------------------------------------------------

    /// State `0x25` (`0x4d528e..0x4d53ce`, AIR.md 3): the hop up.
    fn hop_up(&mut self) {
        self.set_f(q::SETTLE_CLOCK, 0.0);
        self.set_f(q::SETTLE_TIME, 0.5);
        self.air_lean_set();
        if self.u(p::BASE_STATE) != 0x25 {
            self.c8f10();
            // 0x4d52db: FUN_004f10a0(P+0xe2c), the trick matcher's flush.
            self.trick_flush();
            self.set_clip(0x113, CLIP_BLEND, false);
            self.set_clip2(0x6d);
            self.air_launch();
            self.set_f(a::STICK_CLOCK, 0.0);
        }
        self.set_u(p::BASE_STATE, 0x25);
        // 0x4d5356: the clip's end (its length from the install).
        if self.air_clip_ended(|o| o.state != 0x25) {
            // FUN_004f48a0(6, 1) on P+0x1008: chain flag 4 (an air with no
            // trick).
            super::super::points::with(self, |s| s.tail_flag(6, true));
            self.set_f(a::P1E4, 0.0);
            self.set_u(p::STATE, 0xc);
            let ft = 2.0 * self.flight_time();
            self.set_f(a::FLIGHT_TIME, ft);
        } else {
            self.done = true;
        }
        // On the exit frame too (0x4d5363 -> 0x4d536c): the air turn then
        // runs again in 0xc's arm.
        self.stick_block();
    }

    /// State `0x12` (`0x4d4e4f..0x4d5289`, AIR.md 4): the launch off the
    /// lip.
    fn launch_arm(&mut self) {
        self.set_f(q::SETTLE_CLOCK, 0.0);
        self.set_f(q::SETTLE_TIME, 1.0);
        self.air_lean_set();
        if rb(&self.pl, a::B19C8) != 0 {
            wb(&mut self.pl, q::P462, 1);
            self.set_f(q::SETTLE_CLOCK, 0.0);
        }
        if self.u(p::BASE_STATE) != 0x12 {
            self.set_clip(0x10e, CLIP_BLEND, false);
            self.set_clip2(0x68);
            self.air_launch();
            // 0x4d4ede: FUN_004f10a0(P+0xe2c).
            self.trick_flush();
            let tt = self.f(a::AIR_TIME_EST);
            self.set_f(a::FLIGHT_TIME, tt);
            self.set_f(a::P1E4, 0.0);
            self.set_f(a::STICK_CLOCK, 0.0);
            if rb(&self.pl, t::B460) == 0 && rb(&self.pl, t::B45F) == 0 {
                self.auto_yaw(tt);
            }
            // Sound 0x29 (not modelled).
            self.c8f10();
            // The foot splash when 0x461 is clear: FX (not modelled).
        }
        self.set_u(p::BASE_STATE, 0x12);
        // 0x4d4fde: done blending in (the fixed 0.1 s blend).
        if self.air_blend_done(|o| o.state != 0x12) {
            self.set_u(p::STATE, 0xb);
            self.done = false;
            return;
        }
        if matches!(self.zone(), 5 | 0xc | 0xb | 3 | 0) {
            let r = self.rows();
            // `Z . row 1` with Z = (0, 0, 1) (`0x6e91e0`).
            if r[1][2] > PITCH_FLOOR {
                let axis = cross(r[1], [0.0, 0.0, 1.0]);
                if dot(axis, axis) > 0.0 {
                    let ang = rad_of(self.h * 180.0);
                    self.set_rows(turn_rows(rot(axis, ang), r));
                }
            }
        }
        self.stick_block();
        self.done = true;
    }

    /// State `0x11` (`0x4d540f..0x4d57de`, AIR.md 7): the hop down.
    fn hop_down(&mut self) {
        // 1. FUN_004aefb0(4, 0, h, 4.5) (`0x4d5427`), before the first
        // pass: the steer_mode it compares is the one the flight left.
        self.turn(4, 0.0, LEAN_RATE);
        if self.u(p::BASE_STATE) != 0x11 {
            // The first pass (in the frame lane B's arm hands over; read,
            // not scored).
            let clip = if self.u(a::D9C) & 4 == 0 { 0x13 } else { 0x14 };
            self.set_clip(clip, CLIP_BLEND, false);
            self.set_clip2(0);
            self.set_u(p::STEER_MODE, 0);
            // `m * (0, 0, 0)` (`0x6e9768`).
            let m = self.mass();
            wv(&mut self.bd, b::MOMENTUM, mul([0.0; 3], m));
            // 0x4d54bc..0x4d54e9: FUN_004f48a0(5, 1) when 0x460 (chain
            // flag 1), then FUN_0059b810(0, player, grade 0xd9c): the
            // landing grade to the score object and the meter. Sound 0x2a
            // is not modelled.
            let floater = rb(&self.pl, t::B460) != 0;
            let grade = self.u(a::D9C);
            super::super::points::with(self, |s| {
                if floater {
                    s.tail_flag(5, true);
                }
                s.landing(grade);
            });
            self.set_f(q::SETTLE_TIME, 0.4);
            self.set_f(q::SETTLE_CLOCK, 0.0);
        }
        wb(&mut self.pl, q::P15B0, 1);
        // 2.
        self.set_u(p::BASE_STATE, 0x11);
        // 3. The trick request (0x4d5537).
        if rb(&self.pl, t::B1827) != 0 && self.cf440() {
            wb(&mut self.pl, t::B1827, 1);
            self.set_u(p::STATE, 0x4a);
            self.set_u(p::MODE, 2);
            self.zero_prop_hits();
            self.rotation_off();
            self.set_u(a::W1924, u32::MAX);
            self.set_u(a::W1920, u32::MAX);
            wb(&mut self.pl, t::B45F, 0);
            return;
        }
        // 4. The clip's end (0x4d559f): mode 2's 0x4a arm runs next.
        let ended = self.air_clip_ended(|o| {
            super::super::ride::ru(&o.raw_player, p::MODE) == 2 && matches!(o.state, 0x4a | 0x1c | 0x3d)
        });
        if ended {
            self.set_u(a::W1924, u32::MAX);
            self.set_u(a::W1920, u32::MAX);
            wb(&mut self.pl, t::B45F, 0);
            // FUN_004db360 with blend 0.3 (looped: as at 0x24's exit,
            // *inference*).
            let c = self.stand_clip();
            self.set_clip(c, STAND_BLEND, true);
            self.set_u(p::MODE, 2);
            self.set_u(p::STATE, 0x4a);
            self.set_u(p::BASE_STATE, 0x4a);
            self.rotation_off();
            self.zero_prop_hits();
            let m = self.mass();
            let mut mo = self.momentum();
            mo[2] += KICK_LAND * m;
            wv(&mut self.bd, b::MOMENTUM, mo);
            return;
        }
        // 5.
        self.done = true;
        let mut zone_test = true;
        if rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5) {
            let f_released = self.pressed(super::super::ride::BTN_F) && !self.held(super::super::ride::BTN_F);
            if f_released && self.in_tube_window() && (rb(&self.pl, t::B45F) != 0 || self.near_surface_point()) {
                // The tube entry (FUN_004cd4a0 at 0x4d5681 and its calls).
                note("unported:0x11 tube entry");
                return;
            }
            zone_test = rb(&self.pl, a::B45E) == 0;
        }
        let zone = self.zone();
        if zone_test && matches!(zone, 7 | 0) {
            self.rotation_off();
            self.set_u(p::STATE, 0x57);
            self.set_u(p::MODE, 2);
            self.done = false;
        }
        if zone == 7 {
            // FUN_004d5bc0(1, h, 1) (0x4d56eb): lane C's port.
            self.flight_settle(true);
        }
    }

    /// A take-off marker's point (`TAKEOFF_MARKERS`). `FUN_004cf440`
    /// (`face.rs`, `Sim::cf440`) reads marker `0x2b` through it.
    pub(in crate::engine) fn air_marker(&self, idx: usize) -> V {
        let m = TAKEOFF_MARKERS
            .iter()
            .find(|m| m.0 == idx)
            .copied()
            .expect("a take-off marker");
        self.marker(m)
    }

    /// `FUN_004b2250` on `M`: the board node between markers `0x17`/`0x1c`
    /// and `0x14` along the axis `P+0xe00`.
    fn in_tube_window(&self) -> bool {
        let (m17, m1c, m14) = (self.air_marker(0x17), self.air_marker(0x1c), self.air_marker(0x14));
        // `[0x668304]` is 1.0.
        let at = add(m17, mul(sub(m1c, m17), 1.0));
        let ax = rv(&self.pl, p::AXIS_A);
        let node = self.node_t;
        dot(sub(node, at), ax) < 0.0 && dot(sub(node, m14), ax) > 0.0
    }

    /// `FUN_004b5f60` on `M`: the board node within `sqrt(0.4)` of the
    /// surface point, y ignored when `M+0xf2` is set.
    pub(in crate::engine) fn near_surface_point(&self) -> bool {
        let mut d = sub(self.node_t, rv(&self.pl, p::SURFACE_POINT));
        if rb(&self.pl, a::B45E) != 0 {
            d[1] = 0.0;
        }
        dot(d, d) < 0.4
    }

    // -----------------------------------------------------------------------
    // The stick block and the air turn (AIR.md 3 step 5, 6.1)
    // -----------------------------------------------------------------------

    /// `0x4d5385..`: the stick clock, the rotation's cancel, then the air
    /// turn when no rotation runs.
    fn stick_block(&mut self) {
        if self.sx != 0.0 {
            let c = self.h + self.f(a::STICK_CLOCK);
            self.set_f(a::STICK_CLOCK, c);
            if c > STICK_CANCEL {
                self.rotation_off();
            }
        }
        if rb(&self.pl, a::ROT_ACTIVE) == 0 {
            self.air_turn();
        }
    }

    /// `FUN_004cdb30(h)`: maneuver `0x12`, the mode-6 lean set, the stick
    /// (`FUN_004cd8a0`), then `FUN_004aefb0(d, sa, h, 4.5)`.
    pub(super) fn air_turn(&mut self) {
        self.air_lean_set();
        if self.sx == 0.0 {
            self.turn12(4, 0.0);
            return;
        }
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        self.set_f(p::STEER_ABS, st.abs());
        self.turn12(if st > 0.0 { 4 } else { 5 }, st.abs());
    }

    /// `FUN_004aefb0(d, amount, h, 4.5)` in maneuver `0x12` (`0x4af280..`).
    fn turn12(&mut self, d: u32, amount: f32) {
        if self.wiped() {
            return;
        }
        let h = self.h;
        let stored = if self.airborne() { 0.0 } else { amount };
        self.set_f(p::STEER_AMOUNT, stored);
        self.set_f(p::LEAN_RATE, LEAN_RATE);
        if self.u(p::STEER_MODE) != d {
            self.set_f(p::TURNED, 0.0);
            self.set_f(p::TURNED_ABS, 0.0);
        }
        if amount == 0.0 {
            self.set_u(p::STEER_MODE, 0);
            self.set_f(p::TURN_RATE, 0.0);
            return;
        }
        let am = if d == 4 { -amount } else { amount };
        let st = self.stat(2);
        let hi = st * self.f(p::TURN_SCALE) * TURN_HI;
        let mut rate = st * am * h * TURN_K + self.f(p::TURN_RATE);
        if hi < rate {
            rate = hi;
        }
        if rate < -hi {
            rate = -hi;
        }
        self.set_f(p::TURN_RATE, rate);
        let rad = rad_of(h * rate);
        let r = self.rows();
        self.set_rows(turn_rows(rot([0.0, 1.0, 0.0], rad), r));
        self.set_u(p::STEER_MODE, d);
        self.spin_add(rad);
    }

    /// `FUN_004aeed0(rad, 0)`: `air_spin += rad`, wrapped by pi; each wrap
    /// is a half turn, `FUN_004f4790(9, 1)` on the score object
    /// (`0x4aef43..0x4aef5f`).
    fn spin_add(&mut self, rad: f32) {
        let pi = std::f32::consts::PI;
        let mut v = rad + self.f(a::AIR_SPIN);
        let mut wrapped = false;
        if v > pi {
            v -= pi;
            wrapped = true;
        } else if v < -pi {
            v += pi;
            wrapped = true;
        }
        self.set_f(a::AIR_SPIN, v);
        if wrapped {
            self.half_turn();
        }
    }

    // -----------------------------------------------------------------------
    // The launch FUN_004af8d0(0) on M (AIR.md 5)
    // -----------------------------------------------------------------------

    /// `FUN_004b5e80`: `mom_y / (0.72 * 20)` for the body's mass, the time
    /// to the top of the arc.
    fn flight_time(&self) -> f32 {
        let m = self.mass();
        let k = 20.0 * (1.0 / m) * FALL_K;
        if k == 0.0 {
            return 0.0;
        }
        // `((1/m) mom_y) (-1/k)`, each product rounded to f32 (the x87 at
        // 24-bit precision; LEFTOVER.md errata, lane B). AIR.md 5 writes
        // `(-1/k)(1/m) mom_y`; the 137 recorded launches do not tell the
        // two apart (`flight_time_order_matches_account`).
        (1.0 / m) * self.momentum()[1] * (-1.0 / k)
    }

    pub(in crate::engine) fn air_launch(&mut self) {
        for o in [q::P462, a::B45E, t::B45F, a::B45C, a::B45D] {
            wb(&mut self.pl, o, 0);
        }
        let v = self.node_rows[2];
        let e = rv(&self.pl, a::JUMP_AXIS);
        let zone = self.zone();
        let mut nose = normalize([v[0], v[1], 0.0])[1] > NOSE_UP;
        if !nose && matches!(zone, 0 | 5 | 0xc) {
            nose = dot(normalize([v[0], 0.0, v[2]]), e) > NOSE_UP;
        }
        let b7 = matches!(zone, 5 | 0xc | 0xb | 3 | 0);
        let mut mo = self.momentum();
        let steer = self.u(p::STEER_MODE);
        let b460 = rb(&self.pl, t::B460) != 0;
        let b461 = rb(&self.pl, t::B461) != 0;
        let mut generic = true;
        match self.state() {
            0x58 if !b461 => {
                // `0x4af9e2`: as air/flip.rs `launch58` (FLIP.md 3.1).
                use super::flip::{LAUNCH_X, LAUNCH_Y, LAUNCH_Z};
                generic = false;
                mo = [mo[0] * LAUNCH_X, LAUNCH_Y.0 * LAUNCH_Y.1, LAUNCH_Z.0 * LAUNCH_Z.1];
            }
            // `0x58` with 0x461 set: `LAB_004afece`, the general path.
            0x58 => {}
            0x12 => {
                let n = rv(&self.pl, p::NORMAL);
                let tube = n[1] > 0.93 && self.in_tube_window();
                if tube || !(matches!(steer, 1 | 2) || b461) {
                    generic = false;
                    // landing_ref_dir := the heading `M+0xc` (`P+0x378`,
                    // record N's: the board update's heading copy comes
                    // later). The field map's "face branches" (FLIP.md 4);
                    // measured on every recorded 0x12 launch with 0x461
                    // clear (95 of 95: record N+1's 0xdc8 is record N's
                    // 0x378, bit for bit). No other recorded launch writes
                    // it (0 of 728 0x25, 0x58 and 0x57-arm launches; the
                    // slide branch below writes it too, from `0x1934`).
                    let hd = rv(&self.pl, p::HEADING);
                    wv(&mut self.pl, a::LANDING_REF, hd);
                    let w = rv(&self.pl, p::WATER_VELOCITY);
                    mo[0] -= WATER_SHARE * w[0];
                    mo[2] = 0.0;
                    mo[1] += if tube { LIFT_TUBE } else { LIFT };
                    mo[1] = self.stat(0) * mo[1] * 0.59;
                    mo[0] *= 0.85;
                    let y = mo[1];
                    mo[1] = 0.0;
                    let speed = dot(mo, mo).sqrt();
                    let pe = dot(mo, e);
                    let mut perp = sub(mo, mul(e, pe));
                    let q2 = dot(perp, perp);
                    if q2 > PROJ_GUARD {
                        perp = mul(perp, 1.0 / q2.sqrt());
                    }
                    mo = mul(perp, speed);
                    mo[1] = y;
                    if tube {
                        let broke = rb(&self.pl, p::BREAK_ACTIVE) != 0
                            && matches!(self.u(p::BREAK_MODE), 4 | 5);
                        mo[2] = if broke { 0.0 } else { -4.5 };
                        wb(&mut self.pl, a::B45C, 1);
                    } else {
                        wb(&mut self.pl, a::B45C, 1);
                        wb(&mut self.pl, a::B45D, 1);
                    }
                    let d = sub(rv(&self.pl, p::SURFACE_POINT), self.pos());
                    if dot(d, d) < NEAR_SP {
                        wb(&mut self.pl, a::B45E, 1);
                    }
                }
            }
            _ => {}
        }
        if generic {
            if matches!(steer, 1 | 2) || b460 {
                // The slide branch (`LAB_004afece`, decomp of FUN_004af8d0
                // lines 186-199): landing_ref_dir `M+0xa5c..0xa64`
                // (`P+0xdc8`) := `P+0x1934..0x193c` (the jump axis
                // `FUN_004cd4a0` writes), read before the momentum changes.
                // Recorded: `plan6_land_seb_sm2b` (six `0x23` releases with
                // `steer_mode` 2 written), whose `0x1934` is zero, so the
                // copy is seen only as `0xdc8` staying zero; pinned by
                // `slide_launch_sets_landing_ref`.
                let ax = rv(&self.pl, t::JUMP_AXIS);
                wv(&mut self.pl, a::LANDING_REF, ax);
                mo[1] += 12.0;
                mo[2] -= 4.5;
                self.set_u(p::STEER_MODE, 0);
                mo[1] *= 0.8;
            } else if !b461 {
                if (b7 && !nose) || matches!(zone, 3 | 6 | 0xd) {
                    mo = add(mo, mul(self.rows()[1], 7.5));
                } else {
                    mo[1] = 9.5;
                    mo[2] = -1.4;
                }
                if mo[2] > 0.0 {
                    mo[2] = 0.0;
                }
                mo[1] *= 0.75;
            } else {
                mo[2] *= 0.65;
                mo[1] += D6ECEE0;
                mo[2] += BACK_Z;
                if mo[2] > 0.0 {
                    mo[2] = 0.0;
                }
                mo[1] = mo[1].clamp(0.9, 5.0);
                mo[0] *= 0.6;
            }
        }
        wv(&mut self.bd, b::MOMENTUM, mo);
        self.set_f(a::AIR_CLOCK, 0.0);
        let est = 2.0 * self.flight_time();
        self.set_f(a::AIR_TIME_EST, est);
        self.set_u(p::STEER_MODE, 0);
        self.set_f(a::AIR_SPIN, 0.0);
    }

    // -----------------------------------------------------------------------
    // The rotation object P+0x184c (AIR.md 6.2)
    // -----------------------------------------------------------------------

    /// `FUN_004c8070(o, 4, T)` (`0x4c817f..0x4c83e7`): the `0x12` auto-yaw,
    /// bringing the nose round to the mirror of its launch heading over the
    /// flight time `T`.
    fn auto_yaw(&mut self, tt: f32) {
        // The prologue `0x4c8073..0x4c8097`, every call: the axis
        // `o+0x34` (`P+0x1880`) := `*0x6e9768`, the zero vector (AIRFIX.md
        // (b)), before the `v.z < 0` return (`0x4c81cf`).
        wv(&mut self.pl, a::ROT_AXIS, [0.0; 3]);
        let v = self.node_rows[2];
        let u = self.node_rows[1];
        if v[2] < 0.0 {
            return;
        }
        let d = (v[0] * v[0] - v[1] * v[1] - v[2] * v[2]).clamp(-1.0, 1.0);
        // The acos table 0x6d21c8 (EXTRA.md 1.6), read at
        // `-__ftol((d + 1) * -8192)`.
        let i = -(((d + 1.0) * ACOS_INDEX) as i32);
        let th = acos_table()[i.clamp(0, 0x4000) as usize];
        let w = [v[0], -v[1], -v[2]];
        let sign = if dot(cross(v, w), u) > 0.0 { -1.0 } else { 1.0 };
        self.set_f(a::ROT_SIGN, sign);
        self.set_f(a::ROT_DURATIONS + 4 * 4, tt);
        let rate = if tt == 0.0 {
            0.0
        } else {
            th / tt * (180.0 / std::f32::consts::PI)
        };
        self.set_f(a::ROT_RATE, rate);
        self.set_u(a::ROT_TYPE, 4);
        wv(&mut self.pl, a::ROT_AXIS, mul(u, sign));
        self.set_u(a::ROT_COUNT, 0);
        self.set_f(a::ROT_CLOCK, 0.0);
        self.set_f(a::ROT_BUTTON_CLOCK, 0.0);
        wb(&mut self.pl, a::ROT_ACTIVE, 1);
    }

    /// `FUN_004c8070(o, t, a)` for the spins, types 0..3 (`0x4c8070..
    /// 0x4c8148`): started by the flip arms (lane B) on Spin Left/Right.
    /// `a == 0` sets nothing but the zeroed axis. Type `t` is `t + 1` half turns over its
    /// duration `o[t + 5]` (`FUN_004c7e50`: 0.4, 0.96, 1.44, 1.92 s).
    /// The tail `0x4c8148` also zeroes the button clock (`MOV [ESI+8], 0`,
    /// `0x4c8162`).
    pub(in crate::engine) fn spin_start(&mut self, ty: u32, amount: f32) {
        // The prologue `0x4c8073..0x4c8097` zeroes the axis on every call,
        // `a == 0` (`0x4c80b1`) included (AIRFIX.md (b)).
        wv(&mut self.pl, a::ROT_AXIS, [0.0; 3]);
        if amount == 0.0 || ty > 3 {
            return;
        }
        self.set_u(a::ROT_TYPE, ty);
        wb(&mut self.pl, a::ROT_ACTIVE, 1);
        let sign = amount / amount.abs();
        self.set_f(a::ROT_SIGN, sign);
        self.set_f(a::ROT_CLOCK, 0.0);
        let dur = self.f(a::ROT_DURATIONS + 4 * ty as usize);
        self.set_f(a::ROT_RATE, (ty as f32 + 1.0) * 180.0 / dur);
        // `sign * (M up)` through FUN_0059a1c0: up turned by the rider's
        // matrix, taken as the node's row 1 as in the type-4 set-up
        // (*inference*; the driver yaws about world up and never reads it).
        wv(&mut self.pl, a::ROT_AXIS, mul(self.node_rows[1], sign));
        let c = self.u(a::ROT_COUNT).wrapping_add(1);
        self.set_u(a::ROT_COUNT, c);
        self.set_f(a::ROT_BUTTON_CLOCK, 0.0);
    }

    /// `FUN_004c7e90(P+0x184c, h)` (`0x4c7e90..0x4c8064`): the rotation
    /// driver, run by the player update between the state machine and the
    /// body's RK4 (`0x4cc4f2`). Its controls `0xbc`/`0xbf` are Spin Left/Right
    /// ([`BTN_SPIN_LEFT`], [`BTN_SPIN_RIGHT`]).
    pub(in crate::engine) fn rotation_driver(&mut self) {
        if rb(&self.pl, a::ROT_ACTIVE) == 0 {
            return;
        }
        let h = self.h;
        let held = self.buttons & (BTN_SPIN_LEFT | BTN_SPIN_RIGHT) != 0;
        let ty = self.u(a::ROT_TYPE) as i32;
        // 1. The button clock.
        if ty < 4 && !held && SPIN_HOLD < self.f(a::ROT_BUTTON_CLOCK) {
            self.rotation_off();
            return;
        }
        let bc = if held {
            h + self.f(a::ROT_BUTTON_CLOCK)
        } else {
            0.0
        };
        self.set_f(a::ROT_BUTTON_CLOCK, bc);
        // 2.
        let mut dur = if (0..=5).contains(&ty) {
            self.f(a::ROT_DURATIONS + 4 * ty as usize)
        } else {
            0.0
        };
        let mut rate = self.f(a::ROT_RATE);
        if ty < 4 {
            let st = self.stat(2);
            if st > 0.0 {
                dur /= st;
                rate *= st;
            }
        }
        // 3.
        if dur < self.f(a::ROT_CLOCK) {
            let c = self.u(a::ROT_COUNT) as i32 - 1;
            self.set_u(a::ROT_COUNT, c as u32);
            if c == 0 {
                if ty > 3 || !held {
                    self.rotation_off();
                    return;
                }
                self.set_u(a::ROT_COUNT, 1);
            } else if ty > 3 {
                self.rotation_off();
                return;
            }
            self.set_f(a::ROT_CLOCK, 0.0);
        }
        // 4.
        let clock = h + self.f(a::ROT_CLOCK);
        self.set_f(a::ROT_CLOCK, clock);
        let mut step = h;
        if dur < clock && ty < 4 && (self.u(a::ROT_COUNT) as i32) > 1 {
            step = dur - (clock - h);
        }
        // 5.
        let deg = rate * self.f(a::ROT_SIGN) * step;
        let rad = rad_of(deg);
        if ty < 5 {
            self.spin_add(rad);
        }
        // FUN_004af740(deg): about world up; nothing when wiped.
        if !self.wiped() {
            let r = self.rows();
            self.set_rows(turn_rows(rot([0.0, 1.0, 0.0], rad), r));
        }
    }
}
