//! The rider's physics, as far as it is recovered.
//!
//! This module is **deliberately incomplete**, and says so rather than filling
//! the gaps with plausible numbers. What is here came out of the binary; what
//! is not here is listed at the end so a caller knows what it is still
//! responsible for inventing.
//!
//! # Where the rider's state lives
//!
//! Found through replay playback, which has to put a recorded rider back
//! together and therefore names the fields ([`crate::replay`]):
//!
//! ```text
//! player + 0x08     the surfer's rigged node
//! player + 0xe18    the board's rigged node
//! player + 0xd54    the wave's phase rate, cached
//! player + 0xd58    two scalars, unattributed
//! player + 0xd5c
//! player + 0x36c    the motion sub-object
//! player + 0x374      -> the rigid body
//! ```
//!
//! and the body itself:
//!
//! ```text
//! body + 0x00       mass
//! body + 0x6c       momentum x   (mass * velocity)
//! body + 0x70       momentum y
//! body + 0x74       momentum z
//! ```
//!
//! `FUN_004aefb0` divides the triple at `+0x6c` by `+0x00` to get a velocity,
//! which is what establishes that the stored quantity is momentum. The shipped
//! demos are consistent with a **mass of 1**: regressing the recorded triple
//! against a finite difference of the recorded positions gives a scale of
//! 0.9866 to 1.0199 on the one demo whose frame pacing is clean. The field
//! that sets the mass has not been found, so [`MASS`] is that measurement and
//! not a read value.
//!
//! # The integrator
//!
//! `FUN_004aefb0(dir, amount, dt, tag)`, in its `state == 7` branch, is
//! **explicit Euler on velocity**:
//!
//! ```text
//! inv = 1 / mass
//! dv  = dt * 20.0 * 2.0 * amount          // 0x6682cc = 2.0
//! v   = inv * momentum_z  ±dv             // '-' when dir == 5, else '+'
//! momentum_z = mass * v
//! ```
//!
//! Three things about that are worth stating plainly, because each one is a
//! choice a reimplementation has to match rather than guess:
//!
//! - It converts momentum to velocity, integrates, and converts back. With
//!   unit mass that is a no-op, which is exactly why the demos could not
//!   distinguish momentum from velocity and reading the code was necessary.
//! - It is **explicit** Euler: the new velocity is the old velocity plus
//!   `a·dt`. Ordering matters to feel, so it is recorded.
//! - It touches **one axis only**, and does not touch position. This is a
//!   force stage, not a full step.
//!
//! The acceleration is therefore `40 * amount` units per second squared, where
//! `amount` is the caller's analog magnitude — zero short-circuits, which is
//! the shape of a stick or trigger feed. See [`ACCEL_PER_UNIT`].
//!
//! # The turn rate
//!
//! Also in `FUN_004aefb0`, and more completely recovered than the linear part:
//!
//! ```text
//! turn  = 2000 * gain * 0.6 * k * amount * (1/60)
//! turn += 300 * amount * dt                      // the integrating path
//! turn  = clamp(turn, ±21.0 * (1/mass) * gain)
//! ```
//!
//! with `k` a speed-dependent gain: `1.5` once `|v| * 0.3 > 1.5` — that is,
//! above a speed of 5 — and `1.0` below it, except in states 4 and 5 where it
//! is `1.35`. State `0x12` uses its own limit of `±30 * gain` and integrates
//! at `875 * amount * dt`.
//!
//! `gain` is the object field `+0xe0`, whose source has not been found, so it
//! is a parameter here rather than a constant.
//!
//! An `amount` of exactly zero zeroes the turn rate outright rather than
//! leaving it to decay.
//!
//! # What is not recovered
//!
//! - **Gravity.** The global triple at `0x6e91e0` that `0x4d5785` scales by
//!   `-4.5` is *not* a gravity vector: it has 113, 59 and 61 writers spread
//!   across `0x4a9e72`..`0x4be68b`, so it is general-purpose scratch. No
//!   dedicated gravity constant was found in `0x4af000`..`0x4af740`.
//! - **Drag, and any limit on speed.** There is no term proportional to `-v`
//!   and no clamp on `|v|` in the function that integrates it. The rider's top
//!   speed comes from somewhere else, and it is not in any shipped `.DAT`
//!   table keyed by surfer or board — all eight were swept.
//! - **The position step.** `FUN_004aefb0` does not write position.
//! - **The mass setter**, and the `+0xe0` turn gain.
//! - **What puts the body in state 7**, or in 4, 5 or `0x12`.

/// The rider's mass, as measured rather than read.
///
/// The field it comes from is `*(float *)*(player + 0x374)`, and nothing found
/// so far writes it. The shipped demos put it within about 1.5% of 1.0; see
/// the module docs. A reimplementation that needs a different value should
/// pass it explicitly rather than changing this.
pub const MASS: f32 = 1.0;

/// Acceleration per unit of the caller's `amount`, in units per second
/// squared.
///
/// `20.0 * DAT_006682cc`, and `0x6682cc` is `2.0`.
pub const ACCEL_PER_UNIT: f32 = 40.0;

/// The turn rate's per-frame coefficient, `DAT_006682c8`.
pub const TURN_COEFFICIENT: f32 = 2000.0;

/// The second factor in the turn rate, `DAT_0066a274`.
///
/// This is the one value in the block at `0x66a270` whose use is confirmed: it
/// appears directly in the turn-rate expression.
pub const TURN_FACTOR: f32 = 0.6;

/// The turn rate's integrating term, per unit of `amount` per second.
pub const TURN_RAMP: f32 = 300.0;

/// The turn rate's limit, before the mass and gain factors.
pub const TURN_LIMIT: f32 = 21.0;

/// The speed above which the turn gain rises, and what it rises to.
///
/// From `|v| * 0.3 > 1.5`, so the threshold is a speed of 5.
pub const TURN_GAIN_SPEED: f32 = 5.0;

/// The turn gain above [`TURN_GAIN_SPEED`].
pub const TURN_GAIN_FAST: f32 = 1.5;

/// The turn gain in states 4 and 5.
pub const TURN_GAIN_STATES_4_5: f32 = 1.35;

/// The frame step the per-frame turn term is written against, `1/60`.
pub const FRAME_STEP: f32 = 1.0 / 60.0;

/// The block of handling constants at `0x6682a4`, as read out of the image.
///
/// `FUN_004add10` overwrites five of these per index from a 532-byte-stride
/// table at `0x6e991c`, so they are defaults rather than fixed values. The
/// five it overwrites are marked.
///
/// Only two are attributed: `0x6682c8` and `0x6682cc` appear in the
/// expressions above. The rest are recorded because a block of handling
/// defaults is worth having written down, not because their uses are known.
pub const HANDLING_DEFAULTS: [(u32, f32, bool); 12] = [
    (0x6682a4, 0.1, true),
    (0x6682a8, 4.0, true),
    (0x6682ac, 2.5, true),
    (0x6682b0, 300.0, false),
    (0x6682c0, 0.6, false),
    (0x6682c8, 2000.0, false),
    (0x6682cc, 2.0, false),
    (0x6682d4, 100.0, false),
    (0x6682d8, 50.0, false),
    (0x6682dc, 8.2, false),
    (0x66a270, 1.0, true),
    (0x66a274, 0.6, true),
];

/// One application of the linear force stage, `FUN_004aefb0`'s `state == 7`
/// branch.
///
/// Returns the new momentum along the affected axis. `amount` is the caller's
/// analog magnitude and `backwards` is the `dir == 5` case.
///
/// Explicit Euler, through velocity and back, exactly as the engine writes it
/// — including the round trip, which is a no-op at unit mass but is kept so
/// the arithmetic matches at any other.
pub fn apply_thrust(momentum: f32, mass: f32, amount: f32, dt: f32, backwards: bool) -> f32 {
    if mass == 0.0 {
        return momentum;
    }
    let inv = 1.0 / mass;
    let dv = dt * ACCEL_PER_UNIT * amount;
    let v = inv * momentum + if backwards { -dv } else { dv };
    mass * v
}

/// The turn gain for a speed, and a state.
///
/// `states_4_or_5` selects the 1.35 the engine uses there in place of the
/// speed test.
pub fn turn_gain(speed: f32, states_4_or_5: bool) -> f32 {
    if states_4_or_5 {
        TURN_GAIN_STATES_4_5
    } else if speed.abs() * 0.3 > 1.5 {
        TURN_GAIN_FAST
    } else {
        1.0
    }
}

/// The turn rate, clamped the way the engine clamps it.
///
/// `gain` is the object field `+0xe0`, which is not recovered — see the module
/// docs. An `amount` of exactly zero gives exactly zero, which is the engine's
/// early-out rather than a limit of the formula.
pub fn turn_rate(gain: f32, speed: f32, amount: f32, dt: f32, states_4_or_5: bool) -> f32 {
    if amount == 0.0 {
        return 0.0;
    }
    let k = turn_gain(speed, states_4_or_5);
    let mut turn = TURN_COEFFICIENT * gain * TURN_FACTOR * k * amount * FRAME_STEP;
    turn += TURN_RAMP * amount * dt;
    let limit = TURN_LIMIT * gain / MASS;
    turn.clamp(-limit, limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thrust_is_explicit_euler_at_forty_per_unit() {
        // One second at full amount adds exactly the acceleration.
        let p = apply_thrust(0.0, 1.0, 1.0, 1.0, false);
        assert_eq!(p, ACCEL_PER_UNIT);
        // Half the amount, a sixtieth of a second.
        let p = apply_thrust(0.0, 1.0, 0.5, FRAME_STEP, false);
        assert!((p - 40.0 * 0.5 / 60.0).abs() < 1e-6, "{p}");
    }

    /// The round trip through velocity is a no-op at unit mass and is not at
    /// any other, which is the whole reason it is written out.
    #[test]
    fn thrust_scales_with_mass() {
        let one = apply_thrust(10.0, 1.0, 1.0, FRAME_STEP, false);
        let three = apply_thrust(30.0, 3.0, 1.0, FRAME_STEP, false);
        // Same starting velocity of 10, so the same resulting velocity.
        assert!((one / 1.0 - three / 3.0).abs() < 1e-4, "{one} {three}");
        assert_eq!(apply_thrust(5.0, 0.0, 1.0, 1.0, false), 5.0);
    }

    #[test]
    fn backwards_subtracts() {
        let f = apply_thrust(0.0, 1.0, 1.0, FRAME_STEP, false);
        let b = apply_thrust(0.0, 1.0, 1.0, FRAME_STEP, true);
        assert_eq!(f, -b);
    }

    #[test]
    fn the_turn_gain_steps_at_a_speed_of_five() {
        assert_eq!(turn_gain(4.9, false), 1.0);
        assert_eq!(turn_gain(5.1, false), TURN_GAIN_FAST);
        // States 4 and 5 ignore the speed entirely.
        assert_eq!(turn_gain(0.0, true), TURN_GAIN_STATES_4_5);
        assert_eq!(turn_gain(50.0, true), TURN_GAIN_STATES_4_5);
    }

    #[test]
    fn the_turn_rate_is_clamped() {
        // A large amount saturates at the limit, scaled by the gain.
        let t = turn_rate(2.0, 20.0, 1.0, FRAME_STEP, false);
        assert_eq!(t, TURN_LIMIT * 2.0);
        let t = turn_rate(2.0, 20.0, -1.0, FRAME_STEP, false);
        assert_eq!(t, -TURN_LIMIT * 2.0);
        // And zero means zero, by the engine's early-out.
        assert_eq!(turn_rate(2.0, 20.0, 0.0, FRAME_STEP, false), 0.0);
    }

    #[test]
    fn the_handling_block_is_recorded_in_address_order() {
        for w in HANDLING_DEFAULTS.windows(2) {
            assert!(w[0].0 < w[1].0, "{:#x} then {:#x}", w[0].0, w[1].0);
        }
        // The five FUN_004add10 overwrites per index.
        assert_eq!(HANDLING_DEFAULTS.iter().filter(|e| e.2).count(), 5);
        // The two whose use is confirmed appear in the formulas above.
        assert_eq!(
            HANDLING_DEFAULTS
                .iter()
                .find(|e| e.0 == 0x6682c8)
                .map(|e| e.1),
            Some(TURN_COEFFICIENT)
        );
        assert_eq!(
            HANDLING_DEFAULTS
                .iter()
                .find(|e| e.0 == 0x6682cc)
                .map(|e| e.1 * 20.0),
            Some(ACCEL_PER_UNIT)
        );
    }
}
