//! The rider's physics, as far as it is recovered.
//!
//! # The rider's frame, in full
//!
//! `FUN_004b50e0(dt)` is the per-frame update on the motion object
//! (`player + 0x36c`), and reading it settles what everything else had only
//! bounded. In order:
//!
//! 1. A direction at `+0xc` is rebuilt from `+0xf8` through a rotation.
//! 2. **The body's own position is the query point.** `FUN_00406ba0` copies
//!    `body + 0x20` into the request record — so the rider projects *itself*
//!    onto the wave, rather than aiming a query somewhere else.
//! 3. The solver's search scale is `1 + |movement since last frame|`, from the
//!    previous solved point cached at `+0x990..+0x998`.
//! 4. `FUN_005c25d0` solves the closest point on the wave.
//! 5. If the solved x falls inside a range table at `DAT_0090cd38`,
//!    `FUN_005c22b0` replaces that point with the **marker-1 line's** point —
//!    the authored ride line. Otherwise the same call runs against a
//!    stack-local query record instead of the object's.
//! 6. The 540-byte query record at `+0x338` is copied to `+0x11c`, which is
//!    therefore the previous frame's.
//! 7. `+0xa84` decays by `0.6 * DAT_006682c4 * dt` and is capped at **7.0**,
//!    and the momentum is then **assigned**: `momentum = direction * +0xa84 *
//!    mass`. A perpendicular correction, built from how far the target moved,
//!    is accumulated on top.
//! 8. The body's matrix and position are mirrored into the scene node.
//! 9. **`body + 0x20` is assigned the solved point.**
//!
//! Step 9 is the one that matters, and it sharpens the earlier reading rather
//! than overturning it. The dominant path does not spring the rider toward the
//! wave at all — **it places them on it**. The `4.0`-per-second approach in
//! `FUN_004b5d40` is a separate, gated path (`this[0xf0] && this[0xf2] &&
//! !this[0xf6]`), so it is an adjustment layered on placement, not the main
//! mechanism.
//!
//! Step 7 matters nearly as much: the momentum is *assigned* from a direction
//! and a decaying scalar, not accumulated from forces. So the rider's velocity
//! is an output of where the wave put them, which is why no integrator was
//! ever going to turn up.
//!
//! # The board is a point constrained to the wave
//!
//! This is the structural fact everything else hangs off, and it was reached
//! the long way round: by failing, four times with four different methods, to
//! find a `position += velocity * dt` anywhere in the image. There is none,
//! because the rider is not integrated.
//!
//! What happens instead, each frame, at `0x4b5e17`:
//!
//! ```text
//! body.position.x -= (body.position.x - target.x) * dt * 4.0
//! body.position.y -= 0.0                // deliberate: DAT_0062e2b0 is 0.0
//! body.position.z -= (body.position.z - target.z) * dt * 4.0
//! ```
//!
//! — a linearised approach at **4.0 per second**, with no velocity term. At a
//! 1/60 tick that is 6.7% of the gap per frame, giving a **time constant of
//! 0.25 seconds**: the board is always about a quarter-second behind the wave,
//! and that lag is most of how the ride reads.
//!
//! Note the axes. The constraint is **horizontal only** — the y line is a
//! deliberate no-op the compiler kept as a multiply by zero. Vertical position
//! is not sprung at all; it comes entirely from the state-gated one-shots in
//! [`VERTICAL_MODEL`]. The two halves of the motion model are separate: **x
//! and z sprung to the wave, y driven by events.**
//!
//! And the target, at `player + 0x36c + 0xa88`, is a
//! **point on the wave surface**: its only three writers all pass it as the
//! output argument of `FUN_005c22b0`, which binary-searches a knot array,
//! evaluates a cubic `((D*dt + C)*dt + B)*dt + A` — the same
//! `a + b*dt + c*dt^2 + d*dt^3` layout as [`crate::spline`] — and then calls
//! `FUN_005c1c60`, the 128-float surface evaluator.
//!
//! So the chain is **input -> turn rate -> orientation -> query point ->
//! surface target -> position**, and the momentum at `body + 0x6c` is not what
//! moves the rider. It is a faithful record of the motion — the demos show it
//! equals each node's frame-to-frame velocity — but the position does not come
//! from it.
//!
//! The practical consequence for a reimplementation is large: reproducing how
//! this game feels means reproducing **the target computation and the gain**,
//! not tuning an integrator. A board that is integrated and then pushed around
//! by forces will not feel like this one however the forces are tuned, which
//! is the most useful negative result in this module.
//!
//! The step is `dt`-scaled, so it is frame-rate independent to first order.
//! It is linearised rather than exponential and nothing clamps it, so a frame
//! longer than 0.25 s would overshoot; in normal play it never does.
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
//! and the body itself, which is a **generic rigid body**: mass at `+0x00`,
//! position at `+0x20`, a 4x4 orientation at `+0x2c`, momentum at `+0x6c`.
//! The scene node is a pure mirror of it — `0x4b035e` copies the body's matrix
//! into the node and its position into the matrix's translation row, then
//! calls the node's vtable slot `+0x1c`, which takes no arguments and is a
//! "world transform is dirty" notification rather than a setter.
//!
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
//! demos put the mass at 1, and it is **exactly 1.0**: `FUN_004adb50`, slot 4 of the motion object's
//! vtable, stores `0x3f800000` into the body's `+0x00`. It was a measurement
//! first — the demos give 0.9866 to 1.0199 — and the two agreeing is why the
//! momentum-versus-velocity question could never have been settled from the
//! data alone.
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
//! - **What steers.** The query point is the body's own position, so steering
//!   has to enter through the direction at `+0xc`/`+0xf8` or through `+0xa84`,
//!   and neither has been traced to an input.
//! - **The `+0xe0` turn gain.**
//! - **What puts the body in state 7**, or in 4, 5 or `0x12`.
//!
//! # There is no speed limit
//!
//! Not as a constant, anyway. No clamp on `|v|` and no term proportional to
//! `-v` has been found anywhere read so far, and the rider's top speed is not
//! in any shipped `.DAT` table keyed by surfer or board — all eight were
//! swept. What exists instead is thrust against a collection of state-gated
//! multiplicative decays and per-axis clamps, listed in [`VERTICAL_MODEL`]. On
//! current evidence the limit is **emergent**, and a reimplementation that
//! reaches for a `top_speed` constant is reaching for something the original
//! does not have.

/// The scalar the rider's momentum is assigned from, capped at this.
///
/// `FUN_004b50e0` decays `+0xa84` by `0.6 * DAT_006682c4 * dt`, caps it here,
/// and then writes `momentum = direction * +0xa84 * mass`. So this is a limit
/// on the *assignment*, not a clamp on an accumulated velocity — which is why
/// searching for a `|v|` clamp found nothing.
///
/// It is also not a speed limit in world units: the shipped demos record
/// speeds up to 30, four times this. The direction it multiplies is not a
/// unit vector.
pub const SPEED_SCALAR_CAP: f32 = 7.0;

/// How fast the body's horizontal position closes on its wave-surface target,
/// per second, on the **gated** path. `DAT_0062e328`.
///
/// Not the main mechanism: `FUN_004b50e0` assigns the body's position to the
/// solved wave point outright. This approach runs in `FUN_004b5d40`, behind
/// two flags, as an adjustment on top of that.
///
/// The step is `pos -= (pos - target) * dt * CONSTRAINT_RATE`, on x and z only
/// — the y line is a multiply by `DAT_0062e2b0` = 0.0 that the compiler kept,
/// so vertical position is not sprung at all.
///
/// At a 1/60 tick this closes 6.7% of the gap per frame: a time constant of
/// **0.25 seconds**. The board is always about a quarter-second behind the
/// wave, and that lag is most of how the ride reads.
///
/// The form is linearised rather than exponential and nothing clamps it, so a
/// frame longer than 0.25 s would overshoot. In normal play it never does, and
/// a reimplementation should keep the linear form rather than "improving" it.
pub const CONSTRAINT_RATE: f32 = 4.0;

/// The rider's mass, read out of the binary.
///
/// `FUN_004adb50` is slot 4 of the motion object's vtable at `0x6335ec`, and
/// it opens by storing `0x3f800000` — exactly 1.0 — into the body's `+0x00`
/// and `+0x04`.
///
/// It was a measurement first: regressing the demos' recorded momentum against
/// a finite difference of their recorded positions gives 0.9866 to 1.0199 on
/// the one demo with clean frame pacing. Finding the store turned that into an
/// exact fact, and the agreement between the two is worth keeping — it is the
/// reason the momentum-versus-velocity question could not be settled from data
/// alone.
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

/// The rider's vertical motion, which is not a gravity term.
///
/// No per-frame gravity was found: the only global triple that looked like one
/// turned out to be general-purpose scratch with over a hundred writers. What
/// `FUN_004af8d0` does instead is apply **state-gated one-shots** to the
/// body's velocity, none of them scaled by `dt`, and all of them in units of
/// 12 to 25 — which is velocity-sized, and independent support for the mass
/// being 1.
///
/// Gated on `*(int *)(*(this + 0x9c0) + 0x2c)`:
///
/// | state | effect |
/// | --- | --- |
/// | `0x58`, `this[0xf5] == 0` | `z = -3.5`, `y = +3.5`, `x *= 0.5` |
/// | `0x12`, dot ≤ 0.93 or `FUN_004b2250()` false | `x -= 0.28 * this[0x9e8]`, `z = 0`, `y += 20.0`, `y = FUN_004c8d20(0) * y * 0.59`, `x *= 0.85`, then re-orthogonalise preserving `|v|` |
/// | `0x12`, otherwise | the same but `y += 25.0`, then `z = -4.5` (or 0 under a further test) |
/// | fallthrough, `this + 0x9a8` in {1, 2} or `this[0xf4]` | `y += 12.0`, `z -= 4.5`, `y *= 0.8` |
/// | fallthrough, `this[0xf5] == 0`, and a state or up-dot test | add a rotated `(0, 7.5, 0)`; else `y = 9.5`, `z = -1.4`; then `z = min(z, 0)`, `y *= 0.75` |
/// | fallthrough, `this[0xf5] != 0` | `z *= 0.65`, `y += DAT_006ecee0`, `z += -2.5`, `z = min(z, 0)`, then `y` into `[0.9, 5.0]`, `x *= 0.6` |
///
/// Recorded as a table rather than as code because the gates reference object
/// fields whose meanings are unknown, and writing it as a function would imply
/// those are understood.
pub const VERTICAL_MODEL: &str = "see the module docs: FUN_004af8d0, state-gated one-shots";

/// The decay factors the vertical model applies, for reference.
pub const DECAYS: [f32; 7] = [0.5, 0.59, 0.6, 0.65, 0.75, 0.8, 0.85];

/// The one term found anywhere that reduces forward speed, `DAT_00669f44`.
///
/// `x -= 0.28 * this[0x9e8]`, inside the `0x12` branch — so not a per-frame
/// drag.
pub const SPEED_REDUCTION: f32 = 0.28;

/// The motion object's own tuning block, from `FUN_004adb50`.
///
/// Slot 4 of the vtable at `0x6335ec`, so these are fields of
/// `player + 0x36c`, written as immediates at construction. The same function
/// sets the body's mass to 1.0 and the object's `+0x04` to 17.0.
///
/// `(offset, value)`. None of the fields is attributed; the block is recorded
/// because a constructor full of float immediates on the rider's motion object
/// is where handling constants live, and knowing where they are is most of
/// finding out what they do.
pub const MOTION_DEFAULTS: [(u32, f32); 21] = [
    (0x34, 45.0),
    (0x38, 4.0),
    (0x3c, 52.0),
    (0x40, 6.0),
    (0x44, 50.0),
    (0x48, 9.5),
    (0x4c, 60.0),
    (0x50, 6.5),
    (0x58, 12.0),
    (0x60, 12.0),
    (0x68, 8.0),
    (0x74, 65.0),
    (0x78, 12.0),
    (0x80, 13.0),
    (0x90, 11.0),
    (0x98, 11.0),
    (0xac, 59.0),
    (0xb8, 2.5),
    (0xc4, 16.5),
    (0xcc, 33.0),
    (0xd4, 20.0),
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
/// **The result is an angle per frame, not per second.** The engine's
/// proportional term carries a hardcoded `1/60` ([`FRAME_STEP`]) while only
/// its ramp term takes `dt`, so a caller advancing a heading should scale this
/// by `dt / FRAME_STEP` rather than by `dt`.
///
/// The units were settled against the demos. At unity gain the clamp is 21
/// degrees per frame, or 1260 a second; the recorded rides turn at a median of
/// 170 to 290 degrees a second and a maximum of 968, which sits just inside
/// that and nowhere near it at typical input. Reading the result as degrees
/// per *second* instead would put the clamp at 21 a second, which the shipped
/// recordings exceed by a factor of forty.
///
/// `gain` is the object field `+0xe0`, whose source is not recovered. The same
/// comparison bounds it to about 1.0: much higher and the clamp is beyond
/// anything a rider does, much lower and the fastest recorded turns become
/// impossible.
///
/// An `amount` of exactly zero gives exactly zero, which is the engine's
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

    /// The units, pinned against the recorded rides so the reading cannot
    /// quietly drift back to degrees per second.
    #[test]
    fn the_clamp_brackets_the_fastest_recorded_turn() {
        // The fastest turn in any shipped demo, in degrees per second.
        const FASTEST_RECORDED: f32 = 968.0;
        let clamp_per_second = TURN_LIMIT * 1.0 / FRAME_STEP;
        assert!(
            clamp_per_second > FASTEST_RECORDED,
            "the clamp {clamp_per_second} is below a turn the game actually made"
        );
        // And not absurdly above it: within a factor of two.
        assert!(clamp_per_second < FASTEST_RECORDED * 2.0);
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

    /// The quarter-second time constant is the number that matters, so it is
    /// asserted rather than left in prose.
    #[test]
    fn the_constraint_has_a_quarter_second_time_constant() {
        let mut gap = 1.0f32;
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        while gap > 1.0 / std::f32::consts::E {
            gap -= gap * dt * CONSTRAINT_RATE;
            t += dt;
        }
        assert!((t - 0.25).abs() < 0.02, "time constant {t}");
    }

    /// The unrecovered `+0xe0` scales the proportional term and the clamp
    /// together, but **not** the `TURN_RAMP` term, so it does not cancel out
    /// of the shape of the turning. Asserting that rather than the convenient
    /// opposite, which an earlier version of this comment claimed.
    #[test]
    fn the_unknown_gain_does_not_cancel() {
        let a = turn_rate(1.0, 20.0, 0.25, FRAME_STEP, false) / TURN_LIMIT;
        let b = turn_rate(7.0, 20.0, 0.25, FRAME_STEP, false) / (TURN_LIMIT * 7.0);
        assert!((a - b).abs() > 1e-4, "{a} vs {b}");
        // With the ramp term removed it would cancel, which is what makes the
        // ramp the reason it does not.
        let bare = |g: f32| TURN_COEFFICIENT * g * TURN_FACTOR * 0.25 * FRAME_STEP / (TURN_LIMIT * g);
        assert!((bare(1.0) - bare(7.0)).abs() < 1e-6);
    }


    #[test]
    fn the_motion_defaults_are_in_offset_order() {
        for w in MOTION_DEFAULTS.windows(2) {
            assert!(w[0].0 < w[1].0, "{:#x} then {:#x}", w[0].0, w[1].0);
        }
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
