//! What happens between a ride ending and the next one starting.
//!
//! The rider does not reappear where a ride begins; he is thrown, lands,
//! tumbles and drifts, and only then is placed back out the back. This module
//! is that sequence. It matters for more than looks: a fall holds him out of
//! play for about four seconds, and a model without one lets him go places on
//! the wave the real game never would, because the real game would have taken
//! the wave away from him by then.
//!
//! # The table
//!
//! `FUN_004b0520(type, flag)` is the bail, and the fall type it is given
//! indexes a table of **21 rows of 0x4c bytes at `0x66fa38`**. Each row holds
//! nine animation ids -- five rider stages and three board channels, plus one
//! slot that is `-1` in every row -- then a flag word and four floats for the
//! rider's launch velocity, then the same again for the board.
//!
//! The flags pick how that velocity is built, the first part in the world
//! frame and the rest in the board's:
//!
//! ```text
//! bit 0    v  = (X, Y, Z) from the row
//! bit 1    v += mag * R(Z)
//! bit 2    v += mag * side * R(X)
//! bit 3    v += mag * normalize(boardVelocity)
//! bit 4    v  = boardVelocity + v, with v.y left as it was
//! bit 5    the fall starts on the board rather than in the air
//! bit 6    with bit 2, the diagonal the other way
//! ```
//!
//! and then `dot(v, n)` is raised to `0.3` if it is under it, so a fall always
//! leaves the surface.
//!
//! # The stages
//!
//! Driven by the clips ending rather than by any stored duration, which is why
//! an earlier pass's "about 3.7 seconds" is a sum and not a constant. The
//! lengths are the ANMX header float at `+0x10`.
//!
//! ```text
//! DIS   0.333   thrown clear       gravity only
//! FRF   held    free fall          gravity only, until the impact test
//! IMP   0.133   hitting the water  drift toward the water, tangential gravity
//! TUM   2.467   tumbling           drift, and pinned to the water
//! SWIM  0.733   swimming           the same; the clip does no work
//! EOS   0.133   up on the board    replaced at once by the respawn
//! ```
//!
//! The impact is the one boundary that is physics rather than a clip ending:
//! the rider is in the water once he is moving down and either below the
//! surface with its normal against him, or below the wave's trough marker.
//!
//! # What this does not reproduce
//!
//! The animation. The clips are named here and their lengths are what sets the
//! timing, but the rider is not posed through them, so a fall reads as someone
//! who stops and drifts rather than someone who tumbles. The stage lengths are
//! right; the body is not.
//!
//! # Where the respawn puts him, recovered and not built
//!
//! `FUN_004b0110` places the rider through `FUN_005157f0`, from a wave marker
//! rather than from anything about the break:
//!
//! ```text
//! M   = marker 0x33 = (9.2, 4.0)        // (11.0, 4.0) in head-to-head
//! s   = beachFlag == 0 ? -1 : +1
//! pos = M + (-3.5) * (s * rec[4], 0, -rec[5])
//! pos.x += (flag ? -1 : +1) * 5.0
//! boardVelocity = 0;  zone = 4
//! orientation = a half turn about Y, signed by the beach flag
//! ```
//!
//! and the rider goes to mode 4 state 5, lying on the board, with take-off on
//! input `0xba`.
//!
//! This is **not** built, and the reason is `rec`, which is a row of the table
//! at `0x92c6e8` indexed by a profile from `0x90e42c` -- not `WAVEDATA.DAT`.
//! Its slots 4 and 5 are described as the wave's speed duplicates, and if they
//! held the raw 12 and -7 the offset would be `-3.5 * (12, 0, 7)`, which is 48
//! units of travel and far off the grid. So either that table holds a
//! normalised direction or the slots are not what they look like, and placing
//! a rider on a guess about it would be worse than the marker-free placement
//! this uses now. The marker itself is readable -- `(9.2, 4.0)` is a grid
//! column and row like the ones the shoulder brake already measures from --
//! so this needs the one table resolved and nothing else.
//!
//! # Two things that end a ride and are not built
//!
//! **The wave runs out.** The riding handler's prologue, at `0x4cfe11`, bails
//! with type `0xC` every frame that
//!
//! ```text
//! waveDuration - elapsedInThisWave < 2.5        // DAT_00669fe0
//! ```
//!
//! so a ride is taken away two and a half seconds before the wave's scripted
//! length is up, measured against that wave and not the session clock. The
//! duration is `0x90e424[stage * 0x14]`, raised to a floor of 15 seconds
//! (`DAT_006840e8`) when the table reads lower. This project does not have
//! that stage table plumbed through, so the bail is recorded here rather than
//! built -- and until it is, a ride here can outlast its wave, which no ride
//! in the real game does.
//!
//! **A wipeout costs ten seconds of heat time**, `DAT_0071c07c += 10.0` at
//! `0x633128`, in single player only; a duck dive costs five. There is no heat
//! clock here to charge.
//!
//! Also left out: the 50-second timeout that ends a fall however it is going,
//! the button that skips the tumble (`0xcd`, during `TUM` or `SWIM`), the
//! bounce off region 7, and the board, which is thrown on its own velocity
//! built from the second half of each row.

use bevy::prelude::*;

/// Gravity during a fall, `DAT_0062f8c8`. Not the rider's own 14.4: the fall
/// is its own integrator and uses 30.
pub const FALL_GRAVITY: f32 = 30.0;

/// How fast the rider's velocity closes on the water's, `DAT_0066a00c`.
pub const DRIFT_RATE: f32 = 2.5;

/// The factor on that rate once he is tumbling, `DAT_0062e2fc`, giving 7.5.
pub const TUMBLE_FACTOR: f32 = 3.0;

/// The multiplier on gravity's tangential part during the impact,
/// `DAT_0066a010`, giving 60.
pub const IMPACT_GRAVITY: f32 = 2.0;

/// The least a fall may leave the surface at, `DAT_0062fc18`.
pub const LEAST_OFF_SURFACE: f32 = 0.3;

/// How long the thrown stage lasts: `ALL_AIR_F`, from table row 0, the
/// forward fall that most wipeouts use.
pub const THROWN_SECONDS: f32 = 0.333;
/// The impact, `ALL_AIR_F` again at 0.133.
pub const IMPACT_SECONDS: f32 = 0.133;
/// The tumble, `ALL_F_TUM`.
pub const TUMBLE_SECONDS: f32 = 2.467;
/// The swim, `ALL_L_SWIM`.
pub const SWIM_SECONDS: f32 = 0.733;

/// Which part of the fall the rider is in, the engine's `rider+0x18c8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Thrown clear, `DIS`. Gravity only.
    Thrown,
    /// Free fall, `FRF`. Gravity only, until the water.
    Falling,
    /// Hitting it, `IMP`.
    Impact,
    /// Tumbling, `TUM`.
    Tumble,
    /// Swimming, `SWIM`.
    Swim,
}

impl Stage {
    /// How long this stage lasts, or `None` for the one that is not timed.
    pub fn seconds(self) -> Option<f32> {
        match self {
            Stage::Thrown => Some(THROWN_SECONDS),
            Stage::Falling => None,
            Stage::Impact => Some(IMPACT_SECONDS),
            Stage::Tumble => Some(TUMBLE_SECONDS),
            Stage::Swim => Some(SWIM_SECONDS),
        }
    }

    /// What follows it, or `None` when the fall is over.
    pub fn next(self) -> Option<Stage> {
        match self {
            Stage::Thrown => Some(Stage::Falling),
            Stage::Falling => Some(Stage::Impact),
            Stage::Impact => Some(Stage::Tumble),
            Stage::Tumble => Some(Stage::Swim),
            Stage::Swim => None,
        }
    }

    /// Whether the rider is still in the air in this stage.
    pub fn airborne(self) -> bool {
        matches!(self, Stage::Thrown | Stage::Falling)
    }
}

/// A fall in progress.
#[derive(Debug, Clone, Copy)]
pub struct Fall {
    /// Which stage it is in.
    pub stage: Stage,
    /// How long the current stage has run, in seconds.
    pub elapsed: f32,
    /// Where the rider is.
    pub at: Vec3,
    /// How fast he is going.
    pub vel: Vec3,
    /// The lowest he has been placed at, the engine's `+0x18d0`. Once
    /// tumbling he may sink but never bob back up.
    pub floor: f32,
}

impl Fall {
    /// Throw the rider, from where the ride ended.
    ///
    /// `row` is the table row's launch velocity in the world frame and `board`
    /// is what he was going. The forward fall's flags are `0x11`: the row
    /// supplies all three components, and then the board's velocity replaces
    /// the horizontal part while the row keeps the vertical.
    pub fn begin(at: Vec3, board: Vec3, row: Vec3, normal: Vec3) -> Fall {
        let mut vel = Vec3::new(board.x + row.x, row.y, board.z + row.z);
        // Off the surface by at least this much, however the row and the
        // board's own motion happened to add up.
        let into = vel.dot(normal);
        if into <= LEAST_OFF_SURFACE {
            vel = vel - normal * into + normal * LEAST_OFF_SURFACE;
        }
        Fall {
            stage: Stage::Thrown,
            elapsed: 0.0,
            at,
            vel,
            floor: at.y,
        }
    }

    /// One frame. `surface` is the water's height under him, `normal` its
    /// normal there, `water` the wave's own velocity, and `trough` the height
    /// of the wave's trough marker.
    ///
    /// False once the fall is over and the rider should be placed back out the
    /// back.
    pub fn step(&mut self, dt: f32, surface: f32, normal: Vec3, water: Vec3, trough: f32) -> bool {
        self.elapsed += dt;
        match self.stage {
            Stage::Thrown | Stage::Falling => {
                self.vel.y -= FALL_GRAVITY * dt;
                self.at += self.vel * dt;
            }
            Stage::Impact => {
                // Gravity along the surface rather than through it, and hard:
                // twice the 30 makes 60. His velocity is pulled toward the
                // water's at the same time, then flattened onto the surface.
                let tangent = Vec3::Y - normal * Vec3::Y.dot(normal);
                self.vel += ((water - self.vel) * DRIFT_RATE
                    + tangent * -(IMPACT_GRAVITY * FALL_GRAVITY))
                    * dt;
                self.vel -= normal * self.vel.dot(normal);
                self.at += self.vel * dt;
                self.at.y = surface;
            }
            Stage::Tumble | Stage::Swim => {
                // Carried, and that is all. The wave's flow is the target and
                // the swim clip does no work: a fallen rider goes where the
                // water goes.
                let flow = Vec3::new(water.x, 0.0, water.z);
                self.vel += (flow - self.vel) * (DRIFT_RATE * TUMBLE_FACTOR) * dt;
                self.at += self.vel * dt;
                // He may sink but never rise, which is what keeps a tumbling
                // rider from being lifted back out by the wave passing under.
                self.at.y = surface.min(self.floor);
                self.floor = self.at.y;
            }
        }
        // The one stage boundary that is physics rather than a clip ending.
        if self.stage == Stage::Falling {
            let under = self.at.y < surface && normal.y > 0.0 && self.vel.dot(normal) < 0.0;
            if self.vel.y < 0.0 && (under || self.at.y < trough) {
                self.stage = Stage::Impact;
                self.elapsed = 0.0;
                self.at.y = surface;
                self.floor = surface;
            }
            return true;
        }
        if let Some(limit) = self.stage.seconds() {
            if self.elapsed >= limit {
                match self.stage.next() {
                    Some(next) => {
                        self.stage = next;
                        self.elapsed = 0.0;
                    }
                    None => return false,
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fall_leaves_the_surface_even_when_the_board_was_going_down() {
        let f = Fall::begin(Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, -9.0, 0.0), Vec3::Y);
        assert!(
            f.vel.dot(Vec3::Y) >= LEAST_OFF_SURFACE - 1e-5,
            "pushed into the water at {}",
            f.vel.y
        );
    }

    #[test]
    fn the_forward_fall_keeps_the_rows_vertical_and_the_boards_horizontal() {
        let f = Fall::begin(
            Vec3::ZERO,
            Vec3::new(7.0, -2.0, 3.0),
            Vec3::new(0.0, 6.0, -5.0),
            Vec3::Y,
        );
        assert_eq!(f.vel.y, 6.0);
        assert_eq!(f.vel.x, 7.0);
        assert_eq!(f.vel.z, -2.0);
    }

    #[test]
    fn a_fall_runs_about_four_seconds_and_then_ends() {
        let dt = 1.0 / 60.0;
        let mut f = Fall::begin(
            Vec3::new(0.0, 4.0, 0.0),
            Vec3::ZERO,
            Vec3::new(0.0, 6.0, -5.0),
            Vec3::Y,
        );
        let mut t = 0.0;
        while f.step(dt, 0.0, Vec3::Y, Vec3::ZERO, -3.0) {
            t += dt;
            assert!(t < 10.0, "a fall that never ended");
        }
        assert!(
            (3.0..5.5).contains(&t),
            "a fall of {t} seconds, expected about four"
        );
    }

    #[test]
    fn a_tumbling_rider_sinks_but_never_rises() {
        let dt = 1.0 / 60.0;
        let mut f = Fall::begin(Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, 6.0, 0.0), Vec3::Y);
        f.stage = Stage::Tumble;
        f.elapsed = 0.0;
        f.at.y = 0.0;
        f.floor = 0.0;
        f.step(dt, -1.0, Vec3::Y, Vec3::ZERO, -5.0);
        assert!(f.at.y <= 0.0);
        let sunk = f.at.y;
        f.step(dt, 3.0, Vec3::Y, Vec3::ZERO, -5.0);
        assert!(f.at.y <= sunk, "the wave lifted a fallen rider back out");
    }
}
