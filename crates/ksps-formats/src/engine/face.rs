//! The face family: mode 2's face and lip tricks in `kspsOLD.exe`, as
//! `tools/compare/FACETRICK.md` reads them out of `FUN_004cf580`: the
//! request check `FUN_004cf440` the mode-2 prologue calls at `0x4cfb05`
//! (section 2), the pick state `0x2e` (`0x4d1c50`, section 3), the twelve
//! face-trick arms `0x14`, `0x17..0x1b`, `0x35`, `0x38..0x3c` (section 4),
//! the ride-away arms `0x42..0x44`, `0x46` (section 5) and the three-key arm
//! `0x5f` (section 6).
//!
//! A double tap is a matcher row (`trick.rs`, TRICK.md 2): the queue hands
//! out request `0x181c` with `0x1827` and, for rows with flag `0x20`,
//! `0x15d8`. The prologue (`ride.rs`) calls [`Sim::cf440`] after the
//! F-release jump test; it takes the request into `0x2e`, which picks the
//! face state in the same pass, and that state runs in the next pass of
//! the same frame. `0x2e` never ends a frame (`chain_only`). Every exit of
//! a face arm clears `0x15d8`, so the queue and the jump test run again.
//!
//! Reads outside record N: none. Zone, body z, the node's rows, the axes
//! `P+0xe00`/`P+0xe0c`, the momentum and the clip's controller are record
//! N's (as the previous frame left them), marker `0x2b` is the step's own
//! wave (`wave2` of the frame the wave ticked into, PRIMER), and the clip
//! lengths come from the install (`Sim::set_clip`). The family adds no
//! field to `oracle_reads`.
//!
//! Not modelled (no rider word): the sounds and the generator draws
//! `FUN_004d4890` (FACETRICK.md 10), the foot effect of `0x14`/`0x35`,
//! `FUN_005aeaa0`, `FUN_00505620`. The score calls `FUN_004f3fc0` (inside
//! [`Sim::c8ec0`]) and `FUN_004f4300` (the zone-9 event) go to the score
//! object (`points.rs`). Deferred (the
//! review's ruling): the `0x47` request-`0x15` rule of the prologue
//! (`0x4cfb0a`, it sets `0x48`, which no family steps yet). Not ported: the
//! dead arms `0x15`, `0x16`, `0x36`, `0x37` and `0x45` (no store of their
//! ids in the exe, FACETRICK.md 4).

use super::limits::Fallback;
use super::ride::{Sim, V, b, note, p, rb, rv, wb, wv};
use super::step::{Family, Handler};
use super::takeoff::t;

#[cfg(test)]
mod tests;

/// The states this module steps (FACETRICK.md 8, item 3).
pub const STATES: [u32; 17] = [
    0x14, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x35, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x42, 0x43, 0x44, 0x46,
    0x5f,
];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "face",
    states: &STATES,
    by_mode: &[],
    // `0x2e` sets no done: the picked state runs in the same frame, so a
    // record never shows it.
    chain_only: &[0x2e],
    oracle_reads: &[],
    chain,
};

/// The chain handlers (mode 2's switch, `0x4cfe81`).
fn chain(state: u32) -> Option<Handler> {
    let h: Handler = match state {
        0x2e => |s| s.face_pick(),
        0x42 | 0x43 | 0x44 | 0x46 => |s| s.ride_away(),
        0x5f => |s| s.arm_5f(),
        _ if Arm::of(state).is_some() => |s| s.face_arm(),
        _ => return None,
    };
    Some(h)
}

/// Player-object offsets this family reads and writes
/// (`field_map.d/facetrick.json`, TRICK.md 4.2).
mod q {
    /// `face_entry_zone`: the zone at the arm's first pass.
    pub const ENTRY_ZONE: usize = 0x50;
    /// `face_saved_base`: `0x1a`/`0x3b` keep the base they came from.
    pub const SAVED_BASE: usize = 0x3c;
    /// `face_heading`: the node's row 2 at the arm's first pass.
    pub const HEADING: usize = 0x1968;
    /// `pick_back_axis` (`M+0xa74`): minus the node's row 2, from `0x2e`.
    pub const BACK_AXIS: usize = 0xde0;
    /// `jump_axis` `e` (TAKEOFF.md 5.3).
    pub const E: usize = 0xe0c;
    /// The trick words (TRICK.md 4.2).
    pub const CURRENT: usize = 0x1814;
    pub const EVENT_LAST: usize = 0x1818;
    pub const REQUEST: usize = 0x181c;
}

/// `0x6338ec`: the snap test of `0x2e`.
const SNAP_COS: f32 = 0.342;
/// `0x633664`: the push test of `0x17`/`0x38`/`0x18`/`0x39`.
const PUSH_COS: f32 = 0.866;
/// `FUN_00402630`: no normalisation at or below this squared length.
const NORM_MIN: f32 = 9.999_999_4e-11;
/// `FUN_004aefb0(dir, 1.0, h, 4.5)`'s rate (`0x40900000`).
const RATE_K: f32 = 4.5;
/// The clip blends `0x3e4ccccd`, `0x3dcccccd`, `0x3e99999a`.
const BLEND_SNAP: f32 = 0.2;
const BLEND_ARM: f32 = 0.1;
const BLEND_AWAY: f32 = 0.3;
/// The push and momentum scales (`0x42000000`, `0xc1a80000`,
/// `0x40a00000`, `0xc0c00000`, `0xc1200000`).
const FAN: f32 = 32.0;
const CUT_BACK: f32 = -21.0;
const CUT_UP: f32 = 5.0;
const SNAP_KICK: f32 = 5.0;
const DROP: f32 = -6.0;
const DROP_EXIT: f32 = -10.0;
/// `0x669f2c` (0.5) and its multipliers `0x62f8b0` (1.5), `0x62e328` (4.0):
/// the thrust factors of `0x1a`/`0x3b` (`FUN_004d4730`).
const THRUST_BASE: f32 = 0.5;
const THRUST_FIRST: f32 = 1.5;
const THRUST_SECOND: f32 = 4.0;
/// `X = (1, 0, 0)` (`0x6e6814`), `Z = (0, 0, 1)` (`0x6e91e0`).
const Z: V = [0.0, 0.0, 1.0];

/// `FUN_004026c0`: `a.x b.x + a.y b.y + a.z b.z`, in that order (the x87
/// at 24-bit precision: each step an f32 operation).
fn dot3(a: V, c: V) -> f32 {
    a[0] * c[0] + a[1] * c[1] + a[2] * c[2]
}

/// The clip `a + alt` (`sign` +1) or `a - alt` (`sign` -1).
fn clip_of(sign: i32, a: i32, alt: i32) -> i32 {
    if sign > 0 {
        a + alt
    } else {
        a - alt
    }
}

/// What a face arm does while its clip plays (FACETRICK.md 4 step 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Push {
    /// `0x14`, `0x35`.
    None,
    /// `0x17`, `0x38`: extra force `32 F` when `F . A > 0.866`.
    Fan,
    /// `0x18`, `0x39`: extra force `-21 F + 5 N2` when `F . A > 0.866`.
    Cut,
    /// `0x19`, `0x3a`: momentum `:= 0`.
    Stall,
    /// `0x1a`, `0x3b`: the thrust, by clip.
    Thrust,
    /// `0x1b`, `0x3c`: momentum `:= -6 Z`.
    Drop,
}

/// Where a face arm goes when its clip ends (FACETRICK.md 4 step 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exit {
    /// `0x14`, `0x35`: momentum `+= 5 N2`, `0x4a`, maneuver 1.
    Snap,
    /// `0x17`, `0x38`: `0x42` when `v . N2 < 0`, else `0x4a`.
    Rebound,
    /// `0x18`, `0x39` -> `0x43`; `0x19`, `0x3a` -> `0x44`.
    To(u32),
    /// `0x1a`, `0x3b`: the second clip, then `0x4a`.
    Second { clip: i32, clip2: i32 },
    /// `0x1b`, `0x3c`: momentum `:= -10 Z`, then `0x46`.
    Drop,
}

/// One row of FACETRICK.md section 4's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Arm {
    /// `FUN_004aefb0`'s direction: 5 (the `0x1x` arms), 4 (the `0x3x`).
    dir: u32,
    maneuver: u32,
    /// `+1`: the clips are `a + alt`; `-1`: `a - alt`.
    sign: i32,
    clip: i32,
    clip2: i32,
    /// `0x14`/`0x35`: blend 0.2, no `0x1828`, no `F` (the others 0.1).
    snap: bool,
    /// `FUN_004c8ec0`'s id.
    event: u32,
    push: Push,
    exit: Exit,
}

impl Arm {
    fn of(state: u32) -> Option<Arm> {
        let (dir, maneuver, sign, clip, clip2, event, push, exit) = match state {
            0x14 => (5, 7, 1, 0xe1, 0x3b, 3, Push::None, Exit::Snap),
            0x35 => (4, 7, -1, 0xe2, 0x3c, 3, Push::None, Exit::Snap),
            0x17 => (5, 0xd, 1, 0xe7, 0x41, 4, Push::Fan, Exit::Rebound),
            0x38 => (4, 0xd, -1, 0xe8, 0x42, 4, Push::Fan, Exit::Rebound),
            0x18 => (5, 0xa, 1, 0xe3, 0x3d, 5, Push::Cut, Exit::To(0x43)),
            0x39 => (4, 0xa, -1, 0xe4, 0x3e, 5, Push::Cut, Exit::To(0x43)),
            0x19 => (5, 9, 1, 0xeb, 0x45, 6, Push::Stall, Exit::To(0x44)),
            0x3a => (4, 9, -1, 0xec, 0x46, 6, Push::Stall, Exit::To(0x44)),
            0x1a => (5, 0xc, 1, 0xef, 0x49, 7, Push::Thrust, Exit::Second { clip: 0xf1, clip2: 0x4b }),
            0x3b => (4, 0xc, -1, 0xf0, 0x4a, 7, Push::Thrust, Exit::Second { clip: 0xf2, clip2: 0x4c }),
            0x1b => (5, 0xb, 1, 0xf3, 0x4d, 8, Push::Drop, Exit::Drop),
            0x3c => (4, 0xb, -1, 0xf4, 0x4e, 8, Push::Drop, Exit::Drop),
            _ => return None,
        };
        Some(Arm {
            dir,
            maneuver,
            sign,
            clip,
            clip2,
            snap: matches!(state, 0x14 | 0x35),
            event,
            push,
            exit,
        })
    }

    fn blend(&self) -> f32 {
        if self.snap { BLEND_SNAP } else { BLEND_ARM }
    }
}

/// FACETRICK.md section 5's table: the face state whose base takes the
/// `+ alt` clips, those clips, and the `- alt` ones.
fn away_clips(state: u32) -> Option<(u32, (i32, i32), (i32, i32))> {
    Some(match state {
        0x42 => (0x17, (0xe9, 0x43), (0xea, 0x44)),
        0x43 => (0x18, (0xe5, 0x3f), (0xe6, 0x40)),
        0x44 => (0x19, (0xed, 0x47), (0xee, 0x48)),
        0x46 => (0x1b, (0xf5, 0x4f), (0xf6, 0x50)),
        _ => return None,
    })
}

impl Sim<'_> {
    /// `FUN_004c8ec0(id)`: when `id` is not the trick playing (`0x1814`),
    /// the score's trick entry (`FUN_004f3fc0`, `points.rs`), `0x1824 := 1`,
    /// `0x1818 := id` (FACETRICK.md 7).
    pub(super) fn c8ec0(&mut self, id: u32) {
        if id != self.u(q::CURRENT) {
            super::points::with(self, |s| s.trick(id as i32));
            wb(&mut self.pl, p::TRICK_EVENT, 1);
            self.set_u(q::EVENT_LAST, id);
        }
    }

    /// The face-trick exits' zone-9 event (FACETRICK.md 4, 6): when the
    /// arm started outside zone 9 (`0x50`) and the rider is now in it,
    /// `FUN_004f4300(0x3f)` on the score object.
    fn zone9_event(&mut self) {
        if self.u(q::ENTRY_ZONE) != 9 && self.zone() == 9 {
            super::points::with(self, |s| s.event(0x3f));
        }
    }

    /// `FUN_004c8ef0`: `0x1814 := 0x181c`.
    pub(super) fn c8ef0(&mut self) {
        let r = self.u(q::REQUEST);
        self.set_u(q::CURRENT, r);
    }

    /// `FUN_004d4840(k)`: maneuver `k` and its lean pair `M+0x34+8k`,
    /// `M+0x38+8k`.
    fn set_maneuver(&mut self, k: u32) {
        self.set_u(p::MANEUVER, k);
        let o = 8 * k as usize;
        let (a, c) = (self.f(p::M34 + o), self.f(p::M38 + o));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
    }

    /// `FUN_004ccc70(id, blend, 0, 0, 0)` and `FUN_004ccdf0(id2)`.
    fn face_clips(&mut self, id: i32, id2: i32, blend: f32) {
        match u16::try_from(id) {
            Ok(c) => self.set_clip(c, blend, false),
            Err(_) => note("unported:clip -1 played"),
        }
        self.set_clip2(u16::try_from(id2).unwrap_or(0));
    }

    /// `FUN_004cf440` (`0x4cf440..0x4cf576`, FACETRICK.md 2): the
    /// trick-request check, called by the mode-2 prologue at `0x4cfb05`
    /// and by the `0x11` arm (`air/flight.rs`). True when it picked a state.
    pub(super) fn cf440(&mut self) -> bool {
        // The mode-2 prologue's FUN_004d6110(0) (`0x4cf5bd`), run here at
        // the prologue's first call this family owns: between the two the
        // prologue (`takeoff.rs`) touches no score word. Only the
        // prologue's call finds `mode_copy` 2 (the `0x11` arm's finds 6).
        if self.u(p::MODE_COPY) == 2 {
            self.set_surface(0);
        }
        // 1. The body's z above marker `0x2b`'s z (the step's own wave),
        // and the zone.
        let m2b = self.air_marker(0x2b);
        let ok = !(self.pos()[2] <= m2b[2])
            && matches!(self.zone(), 3 | 5 | 0xc | 0xb | 6 | 9 | 0xe | 10 | 0xd);
        let st = self.state();
        let ok = ok && !matches!(st, 0x56 | 2);
        // 2.
        if rb(&self.pl, t::B1827) == 0 {
            return false;
        }
        let c = self.u(q::REQUEST) as i32;
        // 3.
        if matches!(c, 3 | 4 | 6 | 7 | 8) && st != 2 {
            wb(&mut self.pl, t::B1827, 0);
            if ok {
                wb(&mut self.pl, p::B1913, 1);
                self.set_u(p::STATE, 0x2e);
                return true;
            }
            // The request is dropped.
            wb(&mut self.pl, p::B15D8, 0);
            return false;
        }
        // 4. The three-key rows, any state, no zone test.
        if (9..=0x10).contains(&c) {
            wb(&mut self.pl, t::B1827, 0);
            self.set_u(p::STATE, 0x5f);
            return true;
        }
        // 5.
        false
    }

    /// State `0x2e` (`0x4d1c50..0x4d20e8`, FACETRICK.md 3): the face state
    /// by the stick (or the board's heading) and the request. No done.
    fn face_pick(&mut self) {
        self.set_u(p::BASE_STATE, 0x2e);
        let sx = self.clamp_stick();
        self.set_f(p::STEER_CACHED, sx);
        let n2 = self.node_rows[2];
        wv(&mut self.pl, q::BACK_AXIS, [-n2[0], -n2[1], -n2[2]]);
        let e = rv(&self.pl, q::E);
        // Turn direction 4 (`0x3x` arms) or 5 (`0x1x`).
        let dir4 = if sx > 0.0 {
            true
        } else if sx < 0.0 {
            false
        } else {
            // `0x4d1e82..0x4d1ec3`: X through the node (its row 0) dot e,
            // summed x, z, y on the x87 with no store between
            // (`0x4d1e9a..0x4d1ec0`).
            let x = self.node_rows[0];
            x[0] * e[0] + x[2] * e[2] + x[1] * e[1] <= 0.0
        };
        let next = match (self.u(q::REQUEST), dir4) {
            (4, false) => 0x17,
            (4, true) => 0x38,
            (6, false) => 0x19,
            (6, true) => 0x3a,
            (7, false) => 0x1a,
            (7, true) => 0x3b,
            (8, false) => 0x1b,
            (8, true) => 0x3c,
            (_, d) => {
                let snap = self.snap_test(n2, e);
                match (d, snap) {
                    (false, true) => 0x14,
                    (false, false) => 0x18,
                    (true, true) => 0x35,
                    (true, false) => 0x39,
                }
            }
        };
        self.set_u(p::STATE, next);
    }

    /// The snap test of `0x2e` (`0x4d1dfb..0x4d1e68`): zone 5, `0xc`,
    /// `0xb`, 2 or 0, and the node's row 2 less its part along up
    /// (`0x6e7030`), normalised (`FUN_00402630`), dot `e` above 0.342.
    fn snap_test(&self, n2: V, e: V) -> bool {
        if !matches!(self.zone(), 5 | 0xc | 0xb | 2 | 0) {
            return false;
        }
        // `up . N2`, summed y, z, x (`0x4d1dfb`), then `N2 - up (up . N2)`.
        let up: V = [0.0, 1.0, 0.0];
        let d = up[1] * n2[1] + up[2] * n2[2] + n2[0] * up[0];
        let mut v = [n2[0] - up[0] * d, n2[1] - up[1] * d, n2[2] - up[2] * d];
        let l2 = v[2] * v[2] + v[1] * v[1] + v[0] * v[0];
        if NORM_MIN < l2 {
            let k = 1.0 / l2.sqrt();
            v = [k * v[0], k * v[1], k * v[2]];
        }
        dot3(v, e) > SNAP_COS
    }

    /// The twelve face-trick arms (FACETRICK.md 4).
    fn face_arm(&mut self) {
        let me = self.state();
        let arm = Arm::of(me).expect("face_arm runs only its own states");
        // 1.
        self.done = false;
        if !arm.snap {
            wb(&mut self.pl, p::B1828, 1);
        }
        let alt = self.u(p::CLIP_ALT) as i32;
        // 2. The first pass.
        if self.u(p::BASE_STATE) != me {
            if matches!(me, 0x1a | 0x3b) {
                // `0x4d357b`, `0x4d28bf`.
                let base = self.u(p::BASE_STATE);
                self.set_u(q::SAVED_BASE, base);
            }
            self.set_maneuver(arm.maneuver);
            self.face_clips(
                clip_of(arm.sign, arm.clip, alt),
                clip_of(arm.sign, arm.clip2, alt),
                arm.blend(),
            );
            if !arm.snap {
                // `FUN_00406ba0`: F := the node's row 2.
                let n2 = self.node_rows[2];
                wv(&mut self.pl, q::HEADING, n2);
            }
            let zone = self.zone();
            self.set_u(q::ENTRY_ZONE, zone);
            self.c8ec0(arm.event);
            self.c8ef0();
        }
        self.set_u(p::BASE_STATE, me);
        let first_clip = self.clip() == clip_of(arm.sign, arm.clip, alt);
        if !self.clip_finished(Fallback::None) {
            // 3. The push, the turn, done.
            let mut dir = arm.dir;
            let f = rv(&self.pl, q::HEADING);
            let a = rv(&self.pl, p::AXIS_A);
            let n2 = self.node_rows[2];
            match arm.push {
                Push::None => {}
                Push::Fan => {
                    if PUSH_COS < dot3(f, a) {
                        wv(&mut self.pl, p::EXTRA_FORCE, [FAN * f[0], FAN * f[1], FAN * f[2]]);
                    }
                }
                Push::Cut => {
                    if PUSH_COS < dot3(f, a) {
                        // `FUN_004d47f0` sets, `FUN_004d4810` adds.
                        let s = [CUT_BACK * f[0], CUT_BACK * f[1], CUT_BACK * f[2]];
                        let u = [CUT_UP * n2[0], CUT_UP * n2[1], CUT_UP * n2[2]];
                        wv(&mut self.pl, p::EXTRA_FORCE, [s[0] + u[0], s[1] + u[1], s[2] + u[2]]);
                    }
                }
                Push::Stall => wv(&mut self.bd, b::MOMENTUM, [0.0; 3]),
                Push::Thrust => {
                    // `0x1a` keeps 0.75 on both clips and turns 5 then 4;
                    // `0x3b` 0.75 then 2.0, turning 4 then 5.
                    let k = if me == 0x3b && !first_clip {
                        THRUST_BASE * THRUST_SECOND
                    } else {
                        THRUST_BASE * THRUST_FIRST
                    };
                    let th = k * self.f(p::M4);
                    self.set_f(p::THRUST, th);
                    if !first_clip {
                        dir = if arm.dir == 5 { 4 } else { 5 };
                    }
                }
                Push::Drop => wv(&mut self.bd, b::MOMENTUM, [Z[0] * DROP, Z[1] * DROP, Z[2] * DROP]),
            }
            self.turn(dir, 1.0, RATE_K);
            self.done = true;
            return;
        }
        // 4. The clip ended.
        if let Exit::Second { clip, clip2 } = arm.exit {
            if first_clip {
                self.face_clips(clip_of(arm.sign, clip, alt), clip_of(arm.sign, clip2, alt), BLEND_ARM);
                self.done = true;
                return;
            }
        }
        // `FUN_004d4870`, `0x15d8 := 0`, `FUN_004c8f00`, the zone-9 event.
        self.set_f(p::TURNED, 0.0);
        self.set_f(p::TURNED_ABS, 0.0);
        wb(&mut self.pl, p::B15D8, 0);
        self.c8f00();
        self.zone9_event();
        let n2 = self.node_rows[2];
        let next = match arm.exit {
            Exit::Snap => {
                // `FUN_0040f010` on the body's momentum: a plain add.
                let mut mo = self.momentum();
                let k = [SNAP_KICK * n2[0], SNAP_KICK * n2[1], SNAP_KICK * n2[2]];
                mo = [k[0] + mo[0], k[1] + mo[1], k[2] + mo[2]];
                wv(&mut self.bd, b::MOMENTUM, mo);
                self.set_u(p::STATE, 0x4a);
                self.set_maneuver(1);
                return;
            }
            Exit::Rebound => {
                // `FUN_004d4760`: `(1 / mass) momentum`.
                let inv = 1.0 / self.mass();
                let m = self.momentum();
                let v = [inv * m[0], inv * m[1], inv * m[2]];
                if dot3(n2, v) < 0.0 { 0x42 } else { 0x4a }
            }
            Exit::To(s) => s,
            Exit::Second { .. } => 0x4a,
            Exit::Drop => {
                wv(&mut self.bd, b::MOMENTUM, [Z[0] * DROP_EXIT, Z[1] * DROP_EXIT, Z[2] * DROP_EXIT]);
                0x46
            }
        };
        // The exit leaves done clear: the next state runs in this frame.
        self.set_u(p::STATE, next);
    }

    /// The ride-away arms `0x42`, `0x43`, `0x44`, `0x46` (`0x4d412b..`,
    /// tail `0x4d4488`, FACETRICK.md 5).
    fn ride_away(&mut self) {
        let me = self.state();
        let (owner, plus, minus) = away_clips(me).expect("ride_away runs only its own states");
        if self.u(p::BASE_STATE) != me {
            let alt = self.u(p::CLIP_ALT) as i32;
            let ((c, c2), sign) = if self.u(p::BASE_STATE) == owner { (plus, 1) } else { (minus, -1) };
            self.face_clips(clip_of(sign, c, alt), clip_of(sign, c2, alt), BLEND_AWAY);
        }
        self.set_u(p::BASE_STATE, me);
        // 1. The `0x4a` rule: the board faces the break, `FUN_004cd270`,
        // `stick_y > 0.85`: the duck dive runs next.
        let x_neg = self.node_rows[2][0] < 0.0;
        let facing = if self.beach.breaks_right { x_neg } else { !x_neg };
        if facing && self.face_can_duck() && self.sy > 0.85 {
            self.set_u(p::STATE, 0x47);
            return;
        }
        // 2. The re-pick runs next.
        if self.sx != 0.0 {
            self.set_u(p::STATE, 0x32);
            return;
        }
        // 3-4.
        if self.clip_finished(Fallback::None) {
            self.set_u(p::STATE, 0x4a);
            return;
        }
        self.done = true;
    }

    /// `FUN_004cd270` (`ride.rs` `can_duck`): not in zones `0xa`, 4; in
    /// zone 9 only with marker `0x28`'s z at most the node's z.
    fn face_can_duck(&self) -> bool {
        match self.zone() {
            0xa | 4 => false,
            9 => self.marker28_below(),
            _ => true,
        }
    }

    /// State `0x5f` (`0x4d44ae..0x4d45a0`, FACETRICK.md 6): a three-key
    /// row's clips. The L1 recordings reach it (`plan10_seb_a`, `seb_e`):
    /// `trick/tests/l1.rs` `special_row_gate_on_needs_full_meter` and
    /// `special_row_gate_off_always` free-run them through this arm.
    fn arm_5f(&mut self) {
        let req = self.u(q::REQUEST);
        if self.u(p::BASE_STATE) != 0x5f {
            match self.trick_row(req) {
                Some(r) => {
                    let c2 = if r.clip2 == -1 { 0 } else { r.clip2 };
                    self.face_clips(r.clip, c2, BLEND_AWAY);
                }
                None => note("unported:0x5f trick row outside the table"),
            }
            let zone = self.zone();
            self.set_u(q::ENTRY_ZONE, zone);
            self.c8ec0(req);
            self.c8ef0();
            self.set_u(p::BASE_STATE, 0x5f);
        }
        wb(&mut self.pl, p::B1828, 1);
        self.done = true;
        if self.clip_finished(Fallback::None) {
            self.set_u(p::STATE, 0x4a);
            self.done = false;
            wb(&mut self.pl, p::B15D8, 0);
            self.c8f00();
            // `FUN_004d47b0(0)`, the zone-9 event.
            self.set_u(p::STEER_MODE, 0);
            self.zone9_event();
        }
        self.turn(4, 0.0, RATE_K);
    }
}
