//! The fturn family: the F-turn `0x29`/`0x2a` and the rail grab
//! `0x2b`/`0x2c` (the G+F copies), as `tools/compare/FTURN.md` section 2.3
//! reads them out of `kspsOLD.exe` (`FUN_004cf580`'s arms `0x4d1427`,
//! `0x4d12a2`, `0x4d16cb`, `0x4d15b0`), with the rail grab's differences
//! from lane D's `EXTRA.md` section 3.
//!
//! The four arms are one shape: one handler ([`Sim::fturn`]) with a side
//! (`+1` for `0x2a`/`0x2c`, stick right, turn direction 4; `-1` for
//! `0x29`/`0x2b`, stick left, direction 5) and a grab flag (no sound, no
//! clip swap, event `0x5b` instead of `0x53`). The pick states that enter
//! them, `0x30` and `0x31`, stay in `ride.rs` (`Sim::pick`).
//!
//! No read from record N+1: every exit depends on the step's inputs, record
//! N's fields and the board update the port already runs (FTURN.md section
//! 7). The clip end reads the controller (`World::timers` in replay, the
//! session's own in play) and never the recording. Not modelled, with no
//! effect on the state: the F-turn sound (`0x15a8`, `FUN_0058b220`), the
//! crash's sound gate (`FUN_004db4b0`, `FUN_00447100`), the trick event's
//! and the score object's calls (`FUN_004f3fc0`, `FUN_004f46a0`).

use super::limits::Fallback;
use super::ride::{BTN_J, Sim, p, rb, wb};
use super::step::{Family, Handler};

/// The states this module adds to the step.
pub const STATES: [u32; 4] = [0x29, 0x2a, 0x2b, 0x2c];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "fturn",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain handlers of [`STATES`]: one handler for all four.
fn chain(state: u32) -> Option<Handler> {
    Turn::of(state)?;
    Some(|s| s.fturn())
}

/// Player-object offsets this family adds (`field_map.d/fturn.json`).
mod q {
    /// Byte: the stance (FTURN.md 2.3 step 4; name *inference*).
    pub const STANCE: usize = 0x1dc;
    /// The trick event playing (`FUN_004c8ec0` compares with it).
    pub const EVENT_CUR: usize = 0x1814;
    /// The last trick event raised.
    pub const EVENT_LAST: usize = 0x1818;
    /// Byte: an event was raised.
    pub const EVENT_RAISED: usize = 0x1824;
    /// `clip_alt`: the clip id offset.
    pub const CLIP_ALT: usize = 0x190c;
    /// Byte `fturn_spin_latch`.
    pub const SPIN_LATCH: usize = 0x1a05;
}

/// `[0x6330e4]`: pi as the image holds it (f32).
const PI: f32 = std::f32::consts::PI;
/// `[0x6338f4]`: the spin crash's half-turn factor.
const CRASH_TURNS: f32 = 4.6;
/// `[0x6338f0]`: the spin score's factor.
const SCORE_TURNS: f32 = 0.33333;
/// The turn's `rate_k` push (`0x40900000`).
const RATE_K: f32 = 4.5;
/// The looped clip's blend (`0x4d1368` / `0x4d1518`).
const LOOP_BLEND: f32 = 0.3;

/// `A > [0x6330e4] * [0x6338f4]` (`0x4d1314` / `0x4d1499`): the product is
/// formed on the x87 from the two f32 constants and compared with the f32
/// `A` without rounding to f32, so the port compares in f64.
pub(crate) fn spin_crash(turned_abs: f32) -> bool {
    f64::from(turned_abs) > f64::from(PI) * f64::from(CRASH_TURNS)
}

/// `A > [0x6330e4] * [0x6338f0]` (`0x4d13a5` / `0x4d1552`), as
/// [`spin_crash`].
fn spin_scores(turned_abs: f32) -> bool {
    f64::from(turned_abs) > f64::from(PI) * f64::from(SCORE_TURNS)
}

/// What separates the four arms (FTURN.md 2.3, "the two copies differ only
/// in"; EXTRA.md section 3's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn {
    /// `+1`: `0x2a`/`0x2c` (stick right); `-1`: `0x29`/`0x2b`.
    pub side: i32,
    /// The rail grab `0x2b`/`0x2c`: no sound, no clip swap, event `0x5b`.
    pub grab: bool,
    /// `FUN_004aefb0`'s direction: 4 right, 5 left.
    pub dir: u32,
    /// The J exit's state (mode 5).
    pub j_target: u32,
    /// The trick event of the first award.
    pub event: u32,
}

impl Turn {
    pub(crate) fn of(state: u32) -> Option<Turn> {
        let (side, grab) = match state {
            0x2a => (1, false),
            0x29 => (-1, false),
            0x2c => (1, true),
            0x2b => (-1, true),
            _ => return None,
        };
        Some(Turn {
            side,
            grab,
            dir: if side > 0 { 4 } else { 5 },
            j_target: if side > 0 { 0x3e } else { 0x1d },
            event: if grab { 0x5b } else { 0x53 },
        })
    }

    /// The spin crash's code: `0x13 + (stance != 0)` on the right
    /// (`0x4d132b`), `0x14 - (stance != 0)` on the left (`0x4d14b0`).
    pub(crate) fn crash_code(&self, stance: bool) -> u32 {
        if self.side > 0 {
            0x13 + u32::from(stance)
        } else {
            0x14 - u32::from(stance)
        }
    }

    /// The F-turn's start clip (set by `0x30`) and the looped clip that
    /// replaces it when it ends: `0x10b - alt` -> `0x10d - alt` on the
    /// right, `0x10a + alt` -> `0x10c + alt` on the left. `None` for the
    /// rail grab (no swap).
    pub(crate) fn clips(&self, alt: i32) -> Option<(i32, i32)> {
        if self.grab {
            None
        } else if self.side > 0 {
            Some((0x10b - alt, 0x10d - alt))
        } else {
            Some((0x10a + alt, 0x10c + alt))
        }
    }
}

impl Sim<'_> {
    /// States `0x2a`, `0x29`, `0x2c`, `0x2b` (FTURN.md 2.3 steps 1-8;
    /// EXTRA.md section 3).
    pub(super) fn fturn(&mut self) {
        let me = self.state();
        let t = Turn::of(me).expect("fturn runs only its own states");
        // 1. Entry. The F-turn's sound (`0x15a8`) is not modelled.
        if self.u(p::BASE_STATE) != me {
            wb(&mut self.pl, q::SPIN_LATCH, 0);
            self.set_f(p::TURNED, 0.0);
            self.set_f(p::TURNED_ABS, 0.0);
        }
        // 2. `A` after the entry reset.
        let a = self.f(p::TURNED_ABS);
        self.set_u(p::BASE_STATE, me);
        if self.held(BTN_J) {
            // 3. J: mode 5; the frame still swaps, awards, turns and ends.
            self.set_u(p::STATE, t.j_target);
            self.set_u(p::MODE, 5);
        } else {
            // 4. The spin crash: the crash state runs in the same frame.
            if spin_crash(a) {
                let stance = rb(&self.pl, q::STANCE) != 0;
                // A launch sets steer_mode 8: the board update then takes
                // the flight branch and returns before the node mirror.
                if self.crash(t.crash_code(stance)) {
                    self.node_kept = true;
                }
                self.done = false;
                return;
            }
            // 5. Record N's cached stick (`0x15c8`) on the wrong side or
            // released, else the classifier's change (which has already
            // reset maneuver, lean_max and turn_scale for steps 8 and the
            // board update).
            let bucket = Sim::bucket(self.f(p::STEER_CACHED));
            if bucket * t.side <= 0 {
                self.set_u(p::STATE, 0x32);
            } else {
                self.classify();
                if self.u(p::CLASS_CHANGED) != 0 {
                    self.set_u(p::STATE, 0x32);
                }
            }
        }
        // 6. The clip swap (F-turn only). The J path jumps here too
        // (0x4d1312 `JMP 0x4d1368` for 0x2a, 0x4d1497 `JMP 0x4d1518` for
        // 0x29; FTURN.md 2.3 step 3 "Go to 6").
        let alt = self.u(q::CLIP_ALT) as i32;
        if let Some((start, looped)) = t.clips(alt) {
            if self.clip_finished(Fallback::None) && self.clip() == start {
                match u16::try_from(looped) {
                    Ok(c) => self.set_clip(c, LOOP_BLEND, true),
                    Err(_) => super::ride::note("unported:clip -1 played"),
                }
            }
        }
        // 7. The spin award, from `A`.
        if spin_scores(a) {
            if rb(&self.pl, q::SPIN_LATCH) == 0 {
                wb(&mut self.pl, q::SPIN_LATCH, 1);
                // FUN_004c8ec0(event).
                if self.u(q::EVENT_CUR) != t.event {
                    wb(&mut self.pl, q::EVENT_RAISED, 1);
                    self.set_u(q::EVENT_LAST, t.event);
                }
            }
            // Latch set: FUN_004f46a0 on the score object, not modelled.
        }
        // 8. The steer cache `FUN_004cd8a0`, the turn, done.
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        let amount = st.abs();
        self.set_f(p::STEER_ABS, amount);
        self.turn(t.dir, amount, RATE_K);
        self.done = true;
    }
}

#[cfg(test)]
mod tests;
