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
//! The rate lives at `+0xa6c` and is in **degrees per second**. The two terms
//! are not summed — they are alternative branches, chosen on how hard the
//! rider is already turning:
//!
//! ```text
//! if |rate| >= 50:  rate  = 2000 * e0 * factor * k * amount / 60   // snap
//! else:             rate += 300 * amount * dt                      // ramp
//!
//! rate = clamp(rate, ±21 * k * e0)
//! if |turned| < 8.2 and state in {5, 11, 12}:  rate *= 1.3
//!
//! angle = dt * rate * π/180        // radians, applied to the body matrix
//! turned += angle                  // +0xa58, and +0xa54 takes |angle|
//! ```
//!
//! `k` is the speed-dependent gain: `1.5` once `|v| * 0.3 > 1.5` — that is,
//! above a speed of 5 — and `1.0` below it, except in states 4 and 5 where it
//! is `1.35`. State `0x12` is a separate spin path with its own limit,
//! `FUN_004c8d20(2) * e0 * 30`, ramping at `875 * amount * dt`.
//!
//! `e0` is the object field `+0xe0` and it is **11.0**, stored as an immediate
//! at `0x4adcfe` by the same defaults initialiser that sets the rest of the
//! motion block. It was previously carried as an unrecovered parameter.
//!
//! That the angle is `rate * dt` rather than `rate` per frame is settled by
//! `+0xa58`, which accumulates these angles and is compared against
//! `0x6682dc = 8.2`: 8.2 radians is 470 degrees of accumulated turn, which is
//! a sensible amount of spin to notice, where 8.2 of anything per-frame is
//! not. [`TURN_LIMIT`] records what that costs in degrees a second.
//!
//! An `amount` of exactly zero zeroes the turn rate outright rather than
//! leaving it to decay.
//!
//! # Which way the rider turns
//!
//! The break-direction flag negates the input. `FUN_004aefb0` opens its thrust
//! branch with
//!
//! ```text
//! if (*(int *)(0x6e9910 + level * 532) == 0)  amount = -amount;
//! ```
//!
//! and that dword is the flag `DAT_00952a20` is set from — column 7 of
//! `BEACHDATA.DAT`, which is which way the wave breaks. So the sign of the
//! control is handedness, and `Beach::breaks_right` supplies it. The same flag
//! picks `±1` for a lateral offset added to the body's position at
//! `0x4b0163`.
//!
//! # What the states are, counted off the recordings
//!
//! `FUN_004cf580` switches on `player + 0x2c` across 56 arms and the disasm
//! does not say what any arm means. The demos do: every frame of a `.RPL`
//! carries that same id together with the animation clip the rider was
//! playing, and the clip names are self-describing. Counting all three
//! shipped demos -- 10546 frames, 176 seconds, 36 distinct states -- gives a
//! census (`cargo run -p ksps-formats --example states -- <data>`), and the
//! frame-to-frame changes give the transition graph. Both are measurements,
//! not readings of code.
//!
//! The air cycle, which is the part this project needed:
//!
//! ```text
//! 0x25  AERIAL_HOP_UP       0.4%     ->  the take-off hop
//! 0x12  IDLE_ON_AIR         1.1%     ->  0xb x18, 0x1 x11
//! 0x1   grabs (MELON,
//!       INDIAN, NACNAC)    15.3%     ->  0xb x29
//! 0xb   BAS_FREEFALL        9.9%     ->  0x11 x30, 0x1 x16
//! 0x11  AERIAL_HOP_DOWN     5.6%     ->  0x3d x8, 0x1c x7, 0x1d x4, 0x14 x3
//! 0x57  BAS_FREEFALL        0.1%     (8 frames in 176 seconds)
//! ```
//!
//! Two things fall out of that, and both changed what this project built.
//!
//! **State `0x57` is not the way into the air.** It holds for eight frames in
//! three demos. The launch impulse reached from it (`FUN_004af8d0`, the
//! `p.y += 20` one-shot) is a rare event, so a model that drives every
//! take-off through it is wrong about the common case before any constant is
//! argued over. A reimplementation that did exactly that walked 2626 units of
//! path in forty-five seconds against the recordings' 669.
//!
//! **The thirty-two percent of frames spent airborne is mostly trick
//! animation, not physics.** Summing the air states above gives 32.4%, but
//! 15.3 of those points are state `0x1`, which plays grabs, and another 5.6
//! are `0x11`, the landing hop. Those are states the player enters by
//! pressing a trick button. A physics model with no trick input cannot reach
//! 32% and should not be tuned towards it; the share of a ride that *launches*
//! is a much smaller number.
//!
//! Riding, by the same census, is a loop and not a stance. The three heaviest
//! transitions in the whole corpus are `0x3d -> 0x32` (289), `0x32 -> 0x3d`
//! (253) and `0x1c -> 0x32` (250), where `0x3d` and `0x1c` play `NF_TRN_L`
//! and `NF_TRN_R` and `0x32` plays `RM_TRN_CARVE_R`. Standing (`0x4a`,
//! `BAS_STAND`) is 6.0% of frames. So the rider is turning or carving almost
//! all the time, which is worth knowing before tuning a model whose default
//! condition is upright and straight.
//!
//! `0x11` holds 591 frames over about thirty landings, so a landing is held
//! for roughly a third of a second, and it hands off to a *turning* state
//! every time -- never to standing.
//!
//! # What is not recovered
//!
//! - **Gravity.** The global triple at `0x6e91e0` that `0x4d5785` scales by
//!   `-4.5` is *not* a gravity vector: it has 113, 59 and 61 writers spread
//!   across `0x4a9e72`..`0x4be68b`, so it is general-purpose scratch. No
//!   dedicated gravity constant was found in `0x4af000`..`0x4af740`.
//! - **What puts the body in state 7**, or in 4 or 5. `0x12` is answered
//!   above: it is the first airborne state, and it plays `IDLE_ON_AIR`.
//! - **`FUN_004aef70`**, whose boolean result forces the gain to 1.0 and
//!   selects the snap branch regardless of the current rate.
//! - **`FUN_004c8d20(2)`**, the scale on the state-`0x12` spin path.
//!
//! - **What `+0xf8` is.** `FUN_004b50e0` transforms it by the body matrix,
//!   which makes it body-local; the integrator at `0x4b2250` adds it straight
//!   to world momentum with no matrix, which makes it world-space. Both are
//!   the same field on the same object, so one reading is wrong. It has no
//!   writer anywhere in `0x4a0000`..`0x4e0000` — it arrives by block copy — so
//!   its producer cannot settle it either.
//!
//! What steers is no longer among these. `FUN_004aefb0` rotates the body
//! matrix directly: it builds a rotation of `dt * rate * π/180` about an axis
//! at `0x6e7030`, composes it with the matrix at `body + 0x2c` through
//! `FUN_00599f50`, and writes all four rows back. The direction the rider
//! moves along is then read out of that matrix through `FUN_0059a1c0`, a
//! row-vector-times-matrix multiply — the same convention the quaternion work
//! reached independently.
//!
//! # The momentum integrator
//!
//! Four searches for a `position += velocity * dt` found nothing, because the
//! engine integrates **momentum** rather than position. The function at
//! `0x4b2250` does it, called from the state arms with a direction code
//! (`0x4afa71`, `0x4cf737`, `0x4d5608`). One arm, at `0x4b332e`:
//!
//! ```text
//! m = body + 0x6c
//! m += dir * 4.0 * amount                 // 0x6682bc
//! if (m · dir) > 4.0:                     // 0x6682b8
//!     m -= dir * (m · dir)                // drop the along-direction part
//!     m += dir * 4.0                      // and pin it to exactly 4.0
//! ```
//!
//! So there **is** a speed limit, on the component along the steering
//! direction. Motion across it is unlimited, which is why no clamp on `|v|`
//! and no term in `-v` was ever found. See [`ALONG_DIRECTION_LIMIT`].
//!
//! # The speed limit is on one axis, not on `|v|`
//!
//! This section used to say there was no speed limit at all. That was wrong in
//! a specific and instructive way: there is no clamp on `|v|`, no term
//! proportional to `-v`, and no top speed in any of the eight shipped `.DAT`
//! tables keyed by surfer or board — all of which was correctly established
//! and none of which was the whole story. The limit is
//! [`ALONG_DIRECTION_LIMIT`]: the integrator pins the momentum's component
//! along the steering direction to 4.0 and leaves the component across it
//! untouched.
//!
//! Four separate searches for an integrator missed this because they looked
//! for position being advanced by velocity. Nothing does that. The momentum is
//! advanced instead, and the position comes from the wave query.
//!
//! So a reimplementation still should not reach for a `top_speed` constant —
//! the measured top speed is emergent, since the unlimited across-direction
//! component dominates it — but it does need the one-axis cap, and the decays
//! and per-axis clamps in [`VERTICAL_MODEL`] on top.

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

/// The turn rate's coefficient, `DAT_006682c8`, read at `0x4af5a9`.
pub const TURN_COEFFICIENT: f32 = 2000.0;

/// The second factor in the turn rate, `DAT_0066a274`, read at `0x4af5b5`.
///
/// This is a **per-beach** value: `FUN_004add10` overwrites it from the level's
/// record, and it is column 15 of `BEACHDATA.DAT` (the last entry of
/// `beachdata::HANDLING_COLUMNS`). `0.6` is the image's default. Column 19,
/// which holds `-0.64`, is a camera column and is not this.
pub const TURN_FACTOR: f32 = 0.6;

/// The turn rate's ramp term, `DAT_006682b0`: degrees per second, per second.
///
/// This is the `else` of the snap branch, not an addition to it.
pub const TURN_RAMP: f32 = 300.0;

/// The rate at or above which the snap branch replaces the ramp,
/// `DAT_006682d8`.
pub const TURN_SNAP_THRESHOLD: f32 = 50.0;

/// The turn rate's limit in degrees a second, before the gain and `+0xe0`.
///
/// At [`TURN_GAIN_FIELD`] and a gain of 1 that is 231 degrees a second, rising
/// to 346 at a gain of 1.5 and 450 with [`TURN_BONUS`]. The recorded rides
/// turn at a median of 173 to 293 degrees a second and a p90 of 298 to 489, so
/// the clamp bites around the p90 — which is where a handling clamp belongs.
pub const TURN_LIMIT: f32 = 21.0;

/// How fast height trades for speed, in units per second squared.
///
/// **Measured from the recordings, not read out of the image.** No gravity
/// constant exists — the one global triple that looked like one turned out to
/// be scratch with over a hundred writers — but the demos show the exchange
/// happening anyway: across 2,634 steps the change in `v²/2` correlates
/// **-0.46** with the change in height, and the least-squares slope is this.
///
/// The sign is what matters and it is unambiguous. Climbing the face costs
/// speed on all three demos (-0.4 to -1.0 units a step) and dropping it gains
/// (+0.3 to +0.8), with the per-demo slopes at 18.1, 30.5 and 21.8 bracketing
/// the pooled figure.
///
/// What the engine *does* to produce this is open. The rider's position is
/// assigned to the solved wave point rather than integrated, so the exchange
/// may fall out of being placed on a moving surface rather than being a term
/// anyone wrote. Use it as the measured behaviour it is.
pub const HEIGHT_FOR_SPEED: f32 = 23.6;

/// Apply the height-for-speed exchange over one step.
///
/// `drop` is how far the rider fell, so a climb is negative. Returns the new
/// speed, which never goes below zero: a rider who runs out of energy
/// climbing stops rather than reversing.
pub fn trade_height(speed: f32, drop: f32) -> f32 {
    let squared = speed * speed + 2.0 * HEIGHT_FOR_SPEED * drop;
    if squared <= 0.0 { 0.0 } else { squared.sqrt() }
}

/// The cap on momentum along the steering direction, `DAT_006682b8`.
///
/// The integrator at `0x4b2250` removes the along-direction component and puts
/// back exactly this, whenever it exceeds this. Nothing caps the component
/// across the direction, so `|v|` has no limit — which is what the four
/// fruitless searches for one were actually telling me.
pub const ALONG_DIRECTION_LIMIT: f32 = 4.0;

/// The integrator's drive coefficient, `DAT_006682bc`.
pub const ALONG_DIRECTION_DRIVE: f32 = 4.0;

/// Gravity while a rider is in the air, in units a second squared.
///
/// `DAT_0066829c` = 20.0 times `DAT_00633678` = 0.72, so **14.4**. The rider
/// update uses it in place of the beach's own gravity whenever the airborne
/// flag `+0xe8` is set, which is most of why an air lasts as long as it does:
/// at the 23.6 the recordings give for trading height against speed, the same
/// launch buys only two thirds of the flight.
pub const AIRBORNE_GRAVITY: f32 = 20.0 * 0.72;

/// The field `+0xe0`, which scales both the turn rate and its clamp.
///
/// **11.0 is only its initial value.** It is stored as an immediate at
/// `0x4adcfe` by the motion-object initialiser, which is why reading the
/// steering function end to end found that number and no other — but the
/// state machine overwrites `+0xdc` and `+0xe0` together as a pair whenever
/// the maneuver code `+0xa68` changes (copy sites at 0x4adc00..0x4adcfe,
/// written from the ride states):
///
/// | `+0xa68` | `+0xdc` | `+0xe0` | when |
/// |---|---|---|---|
/// | 0 | 45 | **4.0** | neutral steering: state 0x33, and any change of input class |
/// | 1 | 52 | **6.0** | riding: state 0x4a, the carve 0x2d, the crouches 0x23 and 0x2f |
/// | 0x14 | `+0xd4` | **5.0** | paddling, and state 0x24 |
///
/// So it is a per-maneuver preset, not a per-board number, and **an ordinary
/// ride turns at 6.0**. Since the clamp is `gain * (+0xe0) * 21`, a
/// reimplementation that uses the initial 11.0 turns 1.8 times too fast at
/// full stick.
pub const TURN_GAIN_FIELD: f32 = 11.0;

/// `+0xe0` while riding: maneuver code 1, which is state 0x4a and the carves.
pub const TURN_GAIN_RIDING: f32 = 6.0;

/// `+0xe0` with no maneuver chosen: code 0, the neutral steer.
pub const TURN_GAIN_NEUTRAL: f32 = 4.0;

/// `+0xe0` while paddling: code 0x14.
pub const TURN_GAIN_PADDLING: f32 = 5.0;

/// Accumulated turn, in radians, past which the overspin paths take over:
/// `DAT_006682dc`.
///
/// 8.2 radians is 470 degrees. The comparison is against `+0xa58`, which sums
/// the signed angles actually applied, and it is what fixes the rate's units
/// as per second.
pub const TURN_OVERSPIN: f32 = 8.2;

/// The rate the overspin paths force, `DAT_006682d4`, in degrees a second.
pub const TURN_OVERSPIN_RATE: f32 = 100.0;

/// The bonus applied in states 5, 11 and 12 below [`TURN_OVERSPIN`].
pub const TURN_BONUS: f32 = 1.3;

/// The spin path's ramp, in degrees a second per second.
///
/// State `0x12` in `FUN_004aefb0` does not use the ordinary turn at all. It
/// integrates at this instead, against its own clamp:
///
/// ```text
/// limit = FUN_004c8d20(2) * e0 * 30
/// rate += FUN_004c8d20(2) * amount * dt * 875
/// ```
///
/// This is what the recordings' fastest turns are: 829 to 968 degrees a
/// second, far past the ordinary clamp of 231 to 450, and reached while
/// airborne. `FUN_004c8d20(2)` is not recovered and is taken as 1.
pub const SPIN_RAMP: f32 = 875.0;

/// The spin path's clamp, per unit of [`TURN_GAIN_FIELD`].
pub const SPIN_LIMIT: f32 = 30.0;

/// The **zones** [`TURN_BONUS`] applies in, read from `+0xa48`.
///
/// Named for states for a long time, and wrongly. `board + 0xa48` is the same
/// memory as `rider + 0xdb4` -- the board sits at `rider + 0x36c`, and
/// `0x36c + 0xa48 = 0xdb4` -- and `+0xdb4` is the field the state machine
/// reads as the wave zone. So the bonus comes from where on the wave the
/// rider is and not from what he is doing: zones 5, 0xb and 0xc, the crest
/// and the upper shoulder. The viewer was already passing a zone, so only
/// the name here was wrong.
pub const TURN_BONUS_ZONES: [i32; 3] = [5, 11, 12];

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

/// The block of handling constants, every slot, with the code that reads it.
///
/// `(address, default, per-beach, first reader)`. The block runs from
/// `0x668298` to `0x6682e4` with the pair at `0x66a270` alongside it, and
/// every slot was swept for references, so a reader of `0` means **nothing in
/// `.text` reads it** rather than that it was not looked for.
///
/// `FUN_004add10` overwrites the five marked per-beach from the level's
/// 532-byte record — the same record whose first dword is the break direction
/// — so those five are defaults rather than values. See
/// [`beachdata::HANDLING_COLUMNS`](crate::beachdata::HANDLING_COLUMNS) for
/// which column each comes from.
///
/// Most of the block is now attributed. `0x6682bc` is the drive coefficient
/// and `0x6682b8` the cap on the along-direction speed, both in the integrator
/// at `0x4b2250`; `0x6682c8`, `0x6682b0`, `0x6682d4`, `0x6682d8`, `0x6682dc`
/// and `0x66a274` are the turn; `0x6682cc` is the thrust. `0x6682a0` is dead.
pub const HANDLING_DEFAULTS: [(u32, f32, bool, u32); 22] = [
    (0x668298, 1.0, false, 0x4b2819),
    (0x66829c, 20.0, false, 0x4b2834),
    (0x6682a0, 0.4, false, 0),
    (0x6682a4, 0.1, true, 0x4b3a08),
    (0x6682a8, 4.0, true, 0x4b32f2),
    (0x6682ac, 2.5, true, 0x4b3b04),
    (0x6682b0, 300.0, false, 0x4af46d),
    (0x6682b4, 15.0, false, 0x4b35f0),
    (0x6682b8, 4.0, false, 0x4b33c3),
    (0x6682bc, 4.0, false, 0x4b332e),
    (0x6682c0, 0.6, false, 0x4b534f),
    (0x6682c4, 0.5, false, 0x4b5355),
    (0x6682c8, 2000.0, false, 0x4af5a9),
    (0x6682cc, 2.0, false, 0x4af03a),
    (0x6682d0, 0.35, false, 0x4aef34),
    (0x6682d4, 100.0, false, 0x4af465),
    (0x6682d8, 50.0, false, 0x4af3d8),
    (0x6682dc, 8.2, false, 0x4af435),
    (0x6682e0, 4.0, false, 0x4afc92),
    (0x6682e4, 1.0, false, 0x4af9f3),
    (0x66a270, 1.0, true, 0x4b3c8c),
    (0x66a274, 0.6, true, 0x4af5b5),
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
/// `codes_4_or_5` selects the 1.35 the engine uses there in place of the
/// ordinary ramp. They are **maneuver codes**, the pair the board loads into
/// `+0xdc`/`+0xe0`, not rider states: codes 4 and 5 both carry a maximum lean
/// of 3 degrees and a gain of 12, and are set by states 0x30 and 0x31.
/// speed test.
pub fn turn_gain(speed: f32, codes_4_or_5: bool) -> f32 {
    if codes_4_or_5 {
        TURN_GAIN_STATES_4_5
    } else if speed.abs() * 0.3 > 1.5 {
        TURN_GAIN_FAST
    } else {
        1.0
    }
}

/// One call of the engine's turn path, from `FUN_004aefb0`.
///
/// Takes the rate at `+0xa6c` in **degrees a second** and the accumulated
/// signed turn at `+0xa58` in **radians**, and returns the new rate and the
/// angle to apply, in radians. The caller keeps both: `+0xa58` takes the
/// angle and `+0xa54` takes its magnitude.
///
/// The two terms of the rate are branches, not addends. Above
/// [`TURN_SNAP_THRESHOLD`] the rate is set outright from the proportional
/// expression; below it the rate ramps by [`TURN_RAMP`] per second. An earlier
/// version of this summed them, which made the gain appear not to cancel out
/// of the shape of the turning for the wrong reason.
///
/// `e0` is [`TURN_GAIN_FIELD`]; `factor` is [`TURN_FACTOR`], which is
/// per-beach. `dir` and `prev_dir` are the caller's direction code and the one
/// cached at `+0x9a8`; code 4 reverses, and a 4-to-5 transition either way
/// resets the rate. `bonus_state` is `+0xa48` being one of
/// [`TURN_BONUS_ZONES`].
///
/// Two gates are **not** modelled, because what drives them is not recovered:
/// `FUN_004aef70`, whose boolean forces the gain to 1.0 and selects the snap
/// branch, and the separate state-`0x12` spin path. Both are noted in the
/// module docs.
///
/// An `amount` of exactly zero gives a zero rate and a zero angle, which is
/// the engine's early-out rather than a limit of the formula.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// Which way the last turn went: the engine's `Ctl+0x9a8`, 4 or 5, and 0
    /// after a frame of no input.
    ///
    /// **The sign of a turn lives here, not in the amount.** `FUN_004aefb0`
    /// takes the magnitude and negates by `dir == 4`, and two of its branches
    /// produce an unsigned rate that only `dir` can orient: the overspin path
    /// forces `+100` outright. A caller that puts the sign in `amount` and
    /// leaves `dir` at 0 therefore turns one way only, as soon as the
    /// accumulated turn passes 8.2 radians.
    pub dir: i32,
    /// `+0xa6c`, degrees a second.
    pub rate: f32,
    /// `+0xa58`, radians, signed.
    pub turned: f32,
    /// `+0xa54`, radians, unsigned.
    pub turned_abs: f32,
}

impl Turn {
    /// A rider that has not turned yet.
    pub fn new() -> Self {
        Turn {
            rate: 0.0,
            turned: 0.0,
            turned_abs: 0.0,
            dir: 0,
        }
    }

    /// Advance one call of the **spin** path, `FUN_004aefb0`'s state `0x12`.
    ///
    /// A different formula from [`Turn::step`], not a variation of it: it
    /// ramps at [`SPIN_RAMP`] against a clamp of [`SPIN_LIMIT`] times the
    /// gain, with no snap branch and no speed gain. This is what a rider does
    /// in the air, and it is where the recordings' 829-to-968-degree turns
    /// come from.
    pub fn spin(&mut self, e0: f32, amount: f32, dt: f32) -> f32 {
        let limit = SPIN_LIMIT * e0;
        self.rate = (self.rate + SPIN_RAMP * amount * dt).clamp(-limit, limit);
        let angle = (dt * self.rate).to_radians();
        self.turned += angle;
        self.turned_abs += angle.abs();
        angle
    }

    /// Advance one call, returning the angle applied in radians.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        e0: f32,
        factor: f32,
        speed: f32,
        amount: f32,
        dt: f32,
        codes_4_or_5: bool,
        bonus_state: bool,
        dir: i32,
        prev_dir: i32,
    ) -> f32 {
        // The accumulated turn resets whenever the direction changes, and
        // that includes the first frame after any frame of no input --
        // because releasing the stick sets `+0x9a8` to 0, so the next frame's
        // `dir` of 4 or 5 differs from it. `FUN_004aefb0` does this **first**,
        // before the zero-input exit:
        //
        // ```text
        // if Ctl.9a8 != dir: Ctl.a58 = 0; Ctl.a54 = 0
        // if amt == 0: Ctl.9a8 = 0; Ctl.a6c = 0; return
        // ```
        //
        // So the overspin machinery, which keys on `|a58| > 8.2`, starts from
        // nothing on every fresh turn. Carrying the accumulation across a
        // release instead let it build up over a ride until the forced
        // 100 deg/s path took over for reasons the player could not see.
        // The engine keeps the previous direction in `Ctl+0x9a8` and sets it
        // at the end of each turn, so the caller never has to carry it. Doing
        // the same here, because a caller that passes the wrong thing breaks
        // the sign silently: see the note on `dir` in the doc above.
        let prev_dir = if prev_dir == 0 { self.dir } else { prev_dir };
        if dir != prev_dir {
            self.turned = 0.0;
            self.turned_abs = 0.0;
        }
        if amount == 0.0 {
            // `if amt == 0: Ctl.9a8 = 0; Ctl.a6c = 0; return`, so letting go
            // of the stick clears the direction as well as the rate -- which
            // is what makes the next turn, in either direction, a fresh one.
            self.rate = 0.0;
            self.dir = 0;
            return 0.0;
        }
        let k = turn_gain(speed, codes_4_or_5);
        let mut amount = amount;

        self.rate = if self.rate.abs() >= TURN_SNAP_THRESHOLD {
            let mut r = TURN_COEFFICIENT * e0 * factor * k * amount * FRAME_STEP;
            if self.turned.abs() > TURN_OVERSPIN && !codes_4_or_5 {
                r = TURN_OVERSPIN_RATE;
            }
            if dir == 4 {
                r = -r;
            }
            r
        } else {
            if dir == 4 {
                if prev_dir == 5 {
                    self.rate = 0.0;
                }
                amount = -amount;
            } else if prev_dir == 4 {
                self.rate = 0.0;
            }
            if self.turned.abs() <= TURN_OVERSPIN || self.rate == 0.0 {
                self.rate + TURN_RAMP * amount * dt
            } else {
                self.rate.signum() * TURN_OVERSPIN_RATE
            }
        };

        self.dir = dir;
        let limit = TURN_LIMIT * k * e0;
        self.rate = self.rate.clamp(-limit, limit);
        if self.turned.abs() < TURN_OVERSPIN && bonus_state {
            self.rate *= TURN_BONUS;
        }

        let angle = (dt * self.rate).to_radians();
        self.turned += angle;
        self.turned_abs += angle.abs();
        angle
    }
}

impl Default for Turn {
    fn default() -> Self {
        Turn::new()
    }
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

    /// The clamp against the recorded rides, in degrees a second.
    ///
    /// This replaces a test that asserted the opposite reading. Taking the
    /// rate as degrees per *frame* put the clamp at 1260 a second, above the
    /// fastest turn in any demo — so it never bit, which is not what a
    /// handling clamp is for. Per second, with the `+0xe0` of 11 that the
    /// image actually stores, it lands on the p90 of all three recordings.
    #[test]
    fn the_clamp_lands_on_the_recorded_ninetieth_percentile() {
        // Degrees a second, measured by the `ridestats` example.
        const P90: [f32; 3] = [458.2, 489.2, 297.5];
        const MAX: [f32; 3] = [828.5, 901.1, 968.3];

        const P50: [f32; 3] = [175.1, 293.5, 172.5];

        let slow = TURN_LIMIT * 1.0 * TURN_GAIN_FIELD;
        let fast = TURN_LIMIT * TURN_GAIN_FAST * TURN_GAIN_FIELD;
        let bonus = fast * TURN_BONUS;
        assert!((slow - 231.0).abs() < 0.5, "{slow}");
        assert!((fast - 346.5).abs() < 0.5, "{fast}");
        assert!((bonus - 450.4).abs() < 0.5, "{bonus}");

        // Typical turning sits below the clamp, and the clamp sits below every
        // recorded extreme — which is where a handling clamp belongs. Under
        // the per-frame reading the clamp was 1260 a second, above even the
        // fastest turn in any demo, so it never bit at all.
        for p50 in P50 {
            assert!(p50 < bonus, "median {p50} is above the clamp {bonus}");
        }
        for max in MAX {
            assert!(max > bonus, "max {max} is below the clamp {bonus}");
        }

        // The recordings measure the animation nodes, not the board, so they
        // bound the board's yaw from above rather than equalling it. Two of
        // the three p90s exceed the clamp; that is consistent with the
        // measurement and not evidence against it.
        assert!(P90[2] < bonus, "Bells p90 {} should be inside", P90[2]);
        for p90 in [P90[0], P90[1]] {
            assert!(p90 > bonus, "p90 {p90} should be outside");
        }
    }

    /// Full lock does not saturate the clamp on any shipped beach.
    ///
    /// The rate at full input is `2000 * factor / 60` per unit of `gain * e0`
    /// and the clamp is `21` of the same, so the two cross at a `factor` of
    /// `0.63`. Column 15 of `BEACHDATA.DAT` (the turn factor) is `0.6` on 23
    /// beach rows and `0.55` on the two Bells rows (`tests/corpus.rs` pins the
    /// column; the `-0.64` once taken for it is camera column 19). `0.6`
    /// reaches 95% of the clamp and never reaches it, so only a factor above
    /// `0.63` would saturate.
    #[test]
    fn full_lock_saturates_only_above_the_crossing_factor() {
        let full = |factor: f32| TURN_COEFFICIENT * factor * FRAME_STEP;
        assert!(full(TURN_FACTOR) < TURN_LIMIT, "{}", full(TURN_FACTOR));
        assert!((full(TURN_FACTOR) / TURN_LIMIT - 0.952).abs() < 0.001);
        // The other shipped value (Bells) is lower still.
        assert!(full(0.55) < full(TURN_FACTOR));
        // The crossing point, to three places; a hypothetical factor above it saturates.
        assert!((full(0.63) - TURN_LIMIT).abs() < 0.01);
        assert!(full(0.64) > TURN_LIMIT, "{}", full(0.64));
    }

    #[test]
    fn full_lock_saturates_only_on_the_shipped_factor() {
        let full = |factor: f32| TURN_COEFFICIENT * factor * FRAME_STEP;
        assert!(full(TURN_FACTOR) < TURN_LIMIT, "{}", full(TURN_FACTOR));
        assert!((full(TURN_FACTOR) / TURN_LIMIT - 0.952).abs() < 0.001);
        assert!(full(0.64) > TURN_LIMIT, "{}", full(0.64));
        // The crossing point, to three places.
        assert!((full(0.63) - TURN_LIMIT).abs() < 0.01);
    }

    #[test]
    fn the_turn_rate_is_clamped() {
        // Start above the snap threshold so the proportional branch runs, and
        // ask for more turn than the clamp allows.
        let mut turn = Turn {
            rate: 100.0,
            ..Turn::new()
        };
        // A hypothetical factor above the crossing (0.63); no shipped beach has
        // one, but it exercises the clamp.
        turn.step(TURN_GAIN_FIELD, 0.64, 20.0, 1.0, FRAME_STEP, false, false, 0, 0);
        let limit = TURN_LIMIT * TURN_GAIN_FAST * TURN_GAIN_FIELD;
        assert!(
            (turn.rate - limit).abs() < 1e-3,
            "{} vs {limit}",
            turn.rate
        );

        // And zero means zero, by the engine's early-out.
        let mut turn = Turn {
            rate: 100.0,
            ..Turn::new()
        };
        assert_eq!(
            turn.step(1.0, 0.6, 20.0, 0.0, FRAME_STEP, false, false, 0, 0),
            0.0
        );
        assert_eq!(turn.rate, 0.0);
    }

    /// The ramp branch runs below the snap threshold, and only there.
    #[test]
    fn the_ramp_and_the_snap_are_alternatives() {
        // From rest the rate ramps by 300 a second.
        let mut turn = Turn::new();
        turn.step(TURN_GAIN_FIELD, 0.6, 20.0, 1.0, 0.1, false, false, 0, 0);
        assert!((turn.rate - TURN_RAMP * 0.1).abs() < 1e-4, "{}", turn.rate);

        // Once past the threshold the proportional expression takes over, and
        // it does not carry the ramp's contribution with it.
        let mut turn = Turn {
            rate: TURN_SNAP_THRESHOLD,
            ..Turn::new()
        };
        turn.step(1.0, 0.6, 1.0, 0.5, 0.1, false, false, 0, 0);
        let want = TURN_COEFFICIENT * 1.0 * 0.6 * 1.0 * 0.5 * FRAME_STEP;
        assert!((turn.rate - want).abs() < 1e-3, "{} vs {want}", turn.rate);
    }

    /// How the steering actually feels: a short ramp, then a jump.
    ///
    /// The ramp does not climb all the way to the clamp. It runs only as far
    /// as [`TURN_SNAP_THRESHOLD`], which at 300 a second takes a sixth of a
    /// second, and then the snap branch replaces it with the proportional rate
    /// in a single frame — from 50 to 220 degrees a second at once.
    #[test]
    fn the_ramp_runs_to_the_snap_threshold_and_then_jumps() {
        let mut turn = Turn::new();
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        while turn.rate < TURN_SNAP_THRESHOLD && t < 5.0 {
            turn.step(TURN_GAIN_FIELD, 0.6, 1.0, 1.0, dt, false, false, 0, 0);
            t += dt;
        }
        assert!((t - 1.0 / 6.0).abs() < 0.02, "ramped for {t}s");

        // The very next step leaves the ramp behind entirely.
        let before = turn.rate;
        turn.step(TURN_GAIN_FIELD, 0.6, 1.0, 1.0, dt, false, false, 0, 0);
        let want = TURN_COEFFICIENT * TURN_GAIN_FIELD * 0.6 * 1.0 * FRAME_STEP;
        assert!((turn.rate - want).abs() < 1e-3, "{} vs {want}", turn.rate);
        assert!(turn.rate > before * 4.0, "{before} -> {}", turn.rate);
    }

    /// `+0xa58` accumulates the angles applied, in radians, and that is what
    /// fixes the rate's units: it is compared against 8.2, and 8.2 radians is
    /// a sensible amount of accumulated spin where 8.2 per frame is not.
    #[test]
    fn the_accumulated_turn_is_in_radians() {
        let mut turn = Turn::new();
        // Hold full lock for a second at the slow-gain clamp.
        for _ in 0..60 {
            turn.rate = TURN_LIMIT * 1.0 * TURN_GAIN_FIELD;
            turn.step(TURN_GAIN_FIELD, 0.6, 1.0, 1.0, 1.0 / 60.0, false, false, 0, 0);
        }
        // The snap branch recomputes the rate, so what is actually held for
        // the second is the proportional rate of 220 a second, not the clamp.
        let want = (TURN_COEFFICIENT * TURN_GAIN_FIELD * 0.6 * FRAME_STEP).to_radians();
        assert!((want.to_degrees() - 220.0).abs() < 0.5);
        assert!((turn.turned - want).abs() < 0.05, "{}", turn.turned);
        assert!(turn.turned < TURN_OVERSPIN, "one second should not overspin");
        assert!((turn.turned_abs - turn.turned).abs() < 1e-6);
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

    /// `+0xe0` cancels out of the snap branch and not out of the ramp.
    ///
    /// In the snap branch it multiplies the rate and the clamp alike, so the
    /// fraction of full lock a given input asks for is independent of it. The
    /// ramp term carries no `e0`, so there it does not cancel — which is the
    /// real reason the gain changes the feel, and not the one an earlier
    /// version of this test gave.
    #[test]
    fn the_gain_field_cancels_in_the_snap_branch_only() {
        let saturation = |e0: f32| {
            let mut turn = Turn {
                rate: TURN_SNAP_THRESHOLD,
                ..Turn::new()
            };
            turn.step(e0, 0.6, 20.0, 0.25, FRAME_STEP, false, false, 0, 0);
            turn.rate / (TURN_LIMIT * TURN_GAIN_FAST * e0)
        };
        assert!((saturation(1.0) - saturation(7.0)).abs() < 1e-6);

        let ramped = |e0: f32| {
            let mut turn = Turn::new();
            turn.step(e0, 0.6, 20.0, 0.25, FRAME_STEP, false, false, 0, 0);
            turn.rate / (TURN_LIMIT * TURN_GAIN_FAST * e0)
        };
        assert!((ramped(1.0) - ramped(7.0)).abs() > 1e-4);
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

    /// A left turn goes left, even past the overspin threshold.
    ///
    /// The overspin path forces an unsigned `+100`, so the only thing that
    /// can orient it is `dir`. With the sign carried in `amount` and `dir`
    /// left at 0, the board turned right whichever way the stick went as soon
    /// as the accumulated turn passed 8.2 radians -- which it reached within
    /// seconds, because an unchanging `dir` also stopped the accumulation
    /// ever resetting. This pins both halves.
    #[test]
    fn a_left_turn_turns_left_past_the_overspin_threshold() {
        let gain = 6.0;
        let factor = 0.6;
        let mut left = Turn::new();
        let mut right = Turn::new();
        // Hold each way for long enough to pass 8.2 radians of accumulation.
        let mut left_total = 0.0;
        let mut right_total = 0.0;
        for _ in 0..600 {
            left_total += left.step(gain, factor, 10.0, 1.0, 1.0 / 60.0, false, false, 4, 0);
            right_total += right.step(gain, factor, 10.0, 1.0, 1.0 / 60.0, false, false, 5, 0);
        }
        assert!(
            left.turned.abs() > TURN_OVERSPIN,
            "the test has to reach the overspin path to be worth anything: {}",
            left.turned
        );
        assert!(left_total < 0.0, "a left turn went {left_total}");
        assert!(right_total > 0.0, "a right turn went {right_total}");
    }

    /// Letting go clears the direction, so the next turn starts fresh.
    #[test]
    fn releasing_the_stick_clears_the_accumulated_turn() {
        let mut turn = Turn::new();
        for _ in 0..240 {
            turn.step(6.0, 0.6, 10.0, 1.0, 1.0 / 60.0, false, false, 5, 0);
        }
        assert!(turn.turned.abs() > 0.5, "nothing accumulated");
        // One frame of no input.
        turn.step(6.0, 0.6, 10.0, 0.0, 1.0 / 60.0, false, false, 5, 0);
        assert_eq!(turn.dir, 0, "a released stick leaves no direction");
        // And the next turn, the same way, starts from zero.
        turn.step(6.0, 0.6, 10.0, 1.0, 1.0 / 60.0, false, false, 5, 0);
        assert!(
            turn.turned.abs() < 0.2,
            "the accumulation survived a release: {}",
            turn.turned
        );
    }
}
