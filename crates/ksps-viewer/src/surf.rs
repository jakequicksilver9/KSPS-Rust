//! A surfboard you can ride on the recovered wave.
//!
//! The board lives in the wave's own coordinates rather than world space: `x`
//! along the crest and `row` up and down the face. That is how surfing works —
//! you trim along the wave and climb or drop on its face — and it avoids
//! having to invert the surface, which is parametric in exactly those two
//! things.
//!
//! # What this is and is not
//!
//! The wave underneath is recovered from the game. **This is not**: nothing in
//! the binary has been read for board handling yet, so the numbers here are a
//! playable first pass, chosen to feel reasonable rather than to match the
//! original. They are gathered in [`Handling`] so they are easy to find and
//! replace once the real physics is recovered.

use bevy::prelude::*;

use crate::wave::WaveSample;

/// How much larger than life to draw the board.
///
/// A board is about 2 units long against a wave 210 units wide, which is the
/// true ratio and nearly invisible. Drawn oversized until the camera work
/// makes true scale readable.
/// Which way `BOARD.XBMESH` points, and where its origin sits.
///
/// Measured from the shipped mesh: `x -1.39..0.58`, `y -0.14..0.10`,
/// `z -0.25..0.25`. So the board's **length is its local X** (1.97 units), its
/// width is Z (0.49) and its thickness Y (0.25) -- and the origin is a long
/// way off the middle, 1.39 towards one end and 0.58 towards the other.
///
/// Both facts were wrong in the transform. It mapped the direction of travel
/// to the model's **+Z**, which is the width, so the board rode rail-first;
/// and it seated the model at the rider's point, which with an origin that
/// far off centre put his feet off the middle of the deck.
///
/// The nose is taken to be -X, the longer side of the origin, since the rider
/// stands behind the middle of a surfboard.
pub const BOARD_NOSE_IS_MINUS_X: bool = true;

/// Half the model's length along X, for seating it on its middle.
pub const BOARD_CENTRE_X: f32 = (-1.39 + 0.58) * 0.5;

/// The scale the board is drawn at.
///
/// 1.0, because the board is now the game's own `BOARD.XBMESH` and the rider
/// is the game's own mesh, so both are already in the game's units. It was 3.0
/// while the board was a generated stand-in that had to read against the
/// water, and with a surfer standing on it that scale was visibly three times
/// his height.
pub const BOARD_SCALE: f32 = 1.0;

/// Marks the board.
#[derive(Component)]
pub struct Board;

/// What is still invented about the board.
///
/// The **mechanism** is no longer invented. The engine does not integrate the
/// rider at all; the chain, recovered end to end, is
///
/// ```text
/// input -> thrust      v += 40 * amount * dt
///       -> |v|         -> turn gain, 1.5 above a speed of 5, else 1.0
///       -> turn rate   snap: 2000 * 11 * 0.64 * gain * amount / 60  deg/s
///                      ramp: rate += 300 * amount * dt
///                      clamped to +-21 * gain * 11, i.e. 231 to 346 deg/s
///       -> orientation rotate the body matrix by rate * dt
///       -> wave query  direction = local axis * matrix
///       -> position    the solved surface point
/// ```
///
/// So **going faster lets you turn harder, and turning is the only thing that
/// moves you**: turning aims a query at the wave and the board springs to
/// wherever that query lands. [`drive`] follows that, with the engine's own
/// constants from [`ksps_formats::rider`].
///
/// Two quantities are still stand-ins:
///
/// - **`top_speed`** bounds the thrust. The engine has no `|v|` clamp and no
///   drag, and that is not an oversight in the reading — but it does gate the
///   thrust on **state 7**, the paddling state, so a rider who is up and
///   surfing is not accelerating at all. This viewer has no state machine, so
///   its thrust never stops and the board accelerates without limit until it
///   is unusable. The ceiling is sized from the recordings, not chosen: the
///   three demos peak at 23.9, 27.6 and 30.0. See [`Handling::top_speed`].
///
/// `carve` used to be the second. It stood in for "whatever moves the query
/// across the face", which turned out to be nothing missing at all: the
/// across-face term was being computed in grid rows while the along-crest term
/// was in world units, and `carve` was the fudge between the two scales. With
/// both components of the velocity in world units it has nothing left to do,
/// so it is deleted rather than retuned.
///
/// `turn_gain` used to be the second. It is the engine's `+0xe0`, and it turns
/// out to be stored in the image as an immediate — `11.0` at `0x4adcfe` — so
/// it is now [`ksps_formats::rider::TURN_GAIN_FIELD`] and not a tuning knob at
/// all. The 1.0 that stood here came from reading the turn rate as degrees
/// per frame; it is per second, and the factor that was missing was this.
///
/// Two things that used to be here are gone, deleted rather than retuned,
/// because the original turns out not to have them: a gravity constant (there
/// is no gravity term) and a drag coefficient.
///
/// `top_speed` went the same way, on the grounds that no `|v|` clamp and no
/// `-v` term exists. That is still true, but the engine does cap the
/// momentum's component **along** the steering direction at
/// [`ksps_formats::rider::ALONG_DIRECTION_LIMIT`], leaving the across-direction
/// component unlimited. The board does not model that yet — it tracks a scalar
/// speed rather than a momentum vector, so there is no along-axis to cap.
#[derive(Resource, Clone, Copy)]
pub struct Handling {
    /// A ceiling on speed, standing in for the thrust's state gate.
    ///
    /// Not the engine's: it has no clamp on `|v|` and no term in `-v`, which
    /// was checked four ways. What it has is a thrust that only runs while the
    /// rider is paddling, in state 7. Without that gate the thrust integrates
    /// forever at 40 a second squared.
    ///
    /// The engine does cap the momentum's component along `+0xf8` at 4.0, but
    /// that is not this: `+0xf8` is the field whose meaning is unresolved —
    /// body-local by one reading and world-space by another — so it cannot be
    /// claimed as the board's forward axis.
    ///
    /// 30.0 is the fastest moment in any shipped demo, so the board can reach
    /// anything a recorded ride reaches and no more.
    pub top_speed: f32,
    /// The per-beach second factor in the turn rate, column 19, **signed** as
    /// the table holds it.
    ///
    /// The engine takes this from `BEACHDATA.DAT` through the level's record;
    /// the shipped table holds `-0.64` on every beach but Sebastian Inlet,
    /// which holds `-0.93`. Its magnitude scales the snap branch of
    /// [`ksps_formats::rider::Turn::step`]; its sign is half of which way the
    /// board turns for a given stick (see [`Handling::turn_hand`]).
    pub turn_factor: f32,
    /// `BEACHDATA.DAT` column 7, the engine's `DAT_00952a20`: the other half
    /// of the turn's sign, since `FUN_004aefb0` negates the input when it is
    /// clear.
    pub breaks_right: bool,
}

impl Handling {
    /// The beach's own row: column 19 and column 7.
    pub fn for_beach(turn_factor: f32, breaks_right: bool) -> Self {
        Handling {
            turn_factor,
            breaks_right,
            ..Handling::default()
        }
    }

    /// Which way this beach turns the board for a stick, as a factor on the
    /// stick: the model's heading (and with it the grid's
    /// `yaw = atan2(z, x)`, where the face rises with z) turns by
    /// `stick * turn_hand()`.
    ///
    /// The engine's own two signs: the input is negated when the
    /// break-direction flag is clear (`if flag == 0: amount = -amount` at
    /// the head of `FUN_004aefb0`), and the snap branch's rate is
    /// `2000 * e0 * factor * k * amount / 60`, with the factor negative on
    /// every shipped beach. So the turn goes as `stick * flag_sign *
    /// sign(factor)`. Which way that product turns the grid's yaw is the one
    /// fact taken from measurement rather than the code: at Sebastian
    /// (`flag` 1, factor -0.93) the Left key (stick -1) raises the yaw, at
    /// about 180 degrees a second, whichever way along the wave the rider is
    /// travelling (`REAL_TAP.md`, "Left and Right", and the replays). So a
    /// positive product raises the yaw, and so does a positive heading rate
    /// in this model.
    ///
    /// What each shipped beach works out to:
    ///
    /// - right-breaking (flag 1: Bells, Bells Night, Jaws, Kirra, Mavericks,
    ///   Trestles, Currens Point, Jeffreys Bay, Sebastian, ...): `-1`, Left
    ///   raises the yaw. Measured at Sebastian; Bells is the same pair of
    ///   signs.
    /// - left-breaking (flag 0: Pipeline, Mundaka, G-Land, Teahupoo, ...):
    ///   `+1`, Left lowers the yaw. Inferred from the code's flag test; no
    ///   recording of a stick on a left-breaking beach exists yet. The demos
    ///   do show that state `0x1c` raises the yaw on Mundaka and Pipeline as
    ///   on Bells, so the state follows this product, not the raw stick.
    pub fn turn_hand(&self) -> f32 {
        let flag = if self.breaks_right { 1.0 } else { -1.0 };
        let factor = if self.turn_factor < 0.0 { -1.0 } else { 1.0 };
        // A positive product is a rising yaw: at Sebastian stick -1 gives
        // (-1)(+1)(-1) = +1, and the yaw rises.
        flag * factor
    }
}

impl Default for Handling {
    /// Bells' row: factor -0.64, breaking right.
    fn default() -> Self {
        Handling {
            turn_factor: -0.64,
            breaks_right: true,
            top_speed: 30.0,
        }
    }
}

/// How far round a rider's board has to be from his travel to count as
/// sliding backwards. `DAT_00669f9c` = -0.96, about 165 degrees.
pub const BACKWARDS: f32 = -0.96;

/// How long that has to last before he loses it, in seconds: `1.3 * K` with
/// `K = DAT_0066a26c` = 1.0, with a stumble at 0.65 of it.
pub const BACKWARDS_SECONDS: f32 = 1.3;

/// How long a rider has to stay under the water for it to end his ride.
///
/// The burial test fired on a single frame, and the height he is placed at is
/// rate-limited on purpose, so a fast-rising surface puts him behind it
/// briefly by design. The test was reading that clamp as a drowning and
/// ending rides that were still going.
pub const BURIED_SECONDS: f32 = 0.4;

/// The zones a rider takes off from, measured rather than read.
///
/// `FUN_004cdc80`, called from the mode-2 handler at `0x4cfd39` and the
/// mode-5 one at `0x4ce93f`, forces state `0x57` whenever the board is not
/// airborne (`R+0x454 == 0`) and `R+0xdb4` is 7, 8, 16, 2 or 15. That field
/// was read as the wave zone, and it cannot be: an authored zone id runs 0 to
/// 14, so two of those five are out of range, and the recordings never sit in
/// any of them. Gating on it gave a state our rider could not enter.
///
/// These are the three zones `takeoff` finds the recordings leaving the water
/// from -- 0x0b, 0x03 and 0x06, which take 44.6%, 25.0% and 23.2% of 56
/// take-offs. Zone 0x0e is excluded deliberately: it holds 30.9% of their
/// on-water frames and yields one take-off in 56, because it is the trough.
pub const PRELAUNCH_ZONES: [u8; 3] = [0x0b, 3, 6];

/// How fast the board has to be rising for the pre-launch state to be
/// entered, in units a second.
///
/// `FUN_004cdc80` enters `0x57` when `R+0xdb4` is 7, 8, 15, 16 or 2, and that
/// field is not the authored zone: an authored zone id runs 0 to 14, and the
/// recordings never visit any of those values' worth of zones. Reading the
/// set as wave zones put our rider in a state he could never enter, so the
/// air cycle never ran once in a forty-five second ride.
///
/// So the gate is the take-off the recordings actually show. `takeoff`
/// measures the frame a rider stops being on the water: 56 of them across the
/// three demos, 39.2% of frames airborne. They come from zone 0x0b at 3.47
/// times its share of on-water frames, 0x03 at 1.50 and 0x06 at 0.84, and
/// from zone 0x0e -- the trough, where they spend the most time -- at 0.06.
/// In the frame he leaves he is rising at p50 10.21 units a second, p10 1.36,
/// and travelling at p50 20.81 against a cruising 10.5. He is climbing hard
/// off the upper face, which is what the engine's own bank test describes.
///
/// Swept, because it trades the air share against the ride:
///
/// |  this | airborne | launches | speed p50 | path turn p50 |
/// | --- | --- | --- | --- | --- |
/// |   6.0 |  9.4% |  4 | 12.98 |  91.5 |
/// |   3.0 | 16.5% |  8 |  9.01 |  49.6 |
/// |   2.0 | 21.6% | 11 |  7.79 |  95.2 |
/// |   1.4 | 29.1% | 15 |  6.64 | 100.5 |
/// | demos | 39.2% | 13.5 | 8.7-10.4 | 26-72 |
///
/// 3.0 is kept because it holds the three bands that are validated against
/// the recordings -- speed, path turn and path radius -- at the cost of the
/// air share.
///
/// That sweep was run while a landing still zeroed the rider's momentum,
/// which made more airs cost speed. It does not any more -- see the landing
/// -- and the trade reversed: at 2.0 the speed is 9.55, the middle of their
/// 8.7 to 10.4, with 30.4% of frames airborne and sixteen launches against
/// their thirteen and a half. So 2.0 is what is kept.
pub const CLIMB_TO_LAUNCH: f32 = 2.0;

/// How far the board has to be tipped past the surface to launch from
/// `0x57`: `-(Z . n) > 0.65`, `DAT_00633020`, tested at `0x4d0c7a`.
pub const LAUNCH_TIP: f32 = 0.65;

/// What a launch out of `0x57` keeps of the across-wave velocity, and what it
/// adds: `p.z *= 0.65` then `p.z += -2.5`, then `p.z = min(p.z, 0)`.
///
/// This is the **hop**, not the lip launch. `0x57` sets `R+0x461` (the board's
/// `+0xf5`) at `0x4d0cb3` immediately before calling `FUN_004af8d0`, and that
/// flag is exactly what makes the function skip its `p.y += 20` branch (the
/// check at `0x4afccd`) and fall through to the generic path at `0x4afef2`.
/// So the `+20` impulse is not how a rider leaves the face; it is reached
/// only on the lip, where `Y . n > 0.93` and the lip test both hold, and
/// there the flag is not consulted.
///
/// Getting this wrong is what made an earlier attempt unusable. Driving every
/// take-off through `p.y += 20` scaled by `0.70 * 0.59` gives 8.3 units a
/// second upward, a second of flight, and a rider who spends the ride in
/// orbit: forty-five seconds walked 2626 units of path against the
/// recordings' 669. The hop's vertical is **clamped into `[0.9, 5.0]` and
/// never added to**, which is a flight of at most a third of a second.
pub const HOP_ACROSS_KEEP: f32 = 0.65;
pub const HOP_ACROSS: f32 = -2.5;

/// The floor and ceiling the hop clamps the vertical to, `DAT_0062e428` and
/// `DAT_0062e410`. The `p.y +=` before them reads `DAT_006ecee0`, which lives
/// in `.bss` with no writer, so it is zero and the clamp is the whole effect.
pub const HOP_UP_FLOOR: f32 = 0.9;
pub const HOP_UP_CEILING: f32 = 5.0;

/// What entering the first airborne state `0x12` adds to the rider's rise,
/// and what it then keeps of it.
///
/// `VERTICAL_MODEL`'s table: the `0x12` branch does `y += 20.0` and then
/// `y = FUN_004c8d20(0) * y * 0.59`, with the unrecovered factor taken as 1.
/// There is a second form that adds 25.0 instead, gated on a dot product
/// against 0.93 and a test this project has not recovered; the 20.0 form is
/// the one used here because it is the branch the table marks as the
/// ordinary one.
///
/// 0.59 is `DECAYS[1]`.
pub const AIR_RISE: f32 = 20.0;
pub const AIR_RISE_DECAY: f32 = 0.59;

/// What a launch actually leaves with, from the row of `VERTICAL_MODEL` the
/// recordings pick out:
///
/// ```text
/// y = 9.5, z = -1.4; then z = min(z, 0), y *= 0.75
/// ```
///
/// so a **fixed** rise of 7.125 and 1.4 of across-wave velocity away from the
/// face, rather than anything built on the rise he arrived with.
///
/// `takeoff` measures each air two independent ways and asks what a parabola
/// at the airborne gravity of 14.4 would need to produce each. On Bells they
/// agree: an apex of 2.17 above the take-off needs a rise of **7.90**, and a
/// flight of 1.00 seconds needs **7.20**. Two measurements of the same thing
/// landing within ten per cent of each other, and of 7.125, is the row.
///
/// The `0x12` row -- `y += 20.0; y *= 0.59` -- was tried first and gives 13.6
/// from a rise of 3, which is a 1.89-second air. That is nearly twice the
/// Bells flight, and it is why our rider was airborne 48.8% of the time
/// against their 39.2% and covered 149 units of crest against their 78: the
/// airs carried him down the line with no steering for twice as long as they
/// should.
///
/// Mundaka and Pipeline want 12.1 to 13.0 by both readings, so they are a
/// different branch of the same row -- the "add a rotated (0, 7.5, 0)" arm,
/// most likely, which this does not implement because the test selecting it
/// is not recovered.
pub const AIR_LAUNCH_RISE: f32 = 9.5;
pub const AIR_LAUNCH_RISE_KEEP: f32 = 0.75;
pub const AIR_LAUNCH_ACROSS: f32 = -1.4;

/// What `0x12`'s entry keeps of the along-crest velocity: `x *= 0.85`.
pub const AIR_ALONG_KEEP: f32 = 0.85;

/// The highest row a take-off happens from.
///
/// `takeoff` measures where the recordings leave the water: row min 1.23,
/// p10 2.98, p50 4.46, p90 6.08, max 9.01 of fourteen. They go up to leave,
/// but from the face -- not from the crest, which on Bells is row 9. Launching
/// near the crest threw the rider above a wave that then rose under him and
/// ended three rides over the back in forty-five seconds.
pub const LAUNCH_ROW_CEILING: f32 = 6.5;

/// The lowest row a take-off happens from.
///
/// The same measurement gives the other end: their take-off rows run p10
/// 2.98, p50 4.46, p90 6.08, so a take-off is a thing that happens on the
/// face. Without a floor our rider hopped straight out of the trough, and his
/// water intervals became a second and a half of landing and re-launching
/// with the across-wave velocity zeroed by `0x12` every time -- so the
/// on-water crossing rate fell from 6.22, which matched their 6.48, to 2.21.
pub const LAUNCH_ROW_FLOOR: f32 = 3.0;

/// What the hop keeps of the along-crest velocity, `DAT_0062e478`.
pub const HOP_ALONG_KEEP: f32 = 0.6;

/// How long the landing state `0x11` is held, in seconds.
///
/// Measured, not read: the state census over the three shipped demos has
/// `0x11` holding 591 frames across about thirty landings, which is a third
/// of a second each. The animation it plays (`0x13` or `0x14`) sets the real
/// length and that length was not recovered from the binary.
pub const LANDING_SECONDS: f32 = 0.33;

/// The shove the rider gets when the landing state ends: `p.z -= 4.5`.
pub const LANDING_KICK: f32 = -4.5;

/// Where the ride actually goes wrong, as of the last measurement.
///
/// A forty-five second run on Bells spends **37.3% of its frames in zone
/// 0x0e and 6.9% in zone 0**, and the first commit to report that guessed the
/// cause wrong: it read those as the far end of the crest and blamed the
/// water for carrying the rider down the line. Bells' zone map says
/// otherwise. Zone 0x0e fills **rows 1 to 3** across almost every column --
/// the flat in front of the wave, where the authored heights are -0.34, -0.89
/// and 0.00 -- as well as the grid's far column. The rider's measured height
/// has a median of 0.13, which is row 3.
///
/// So he is not downwind of the wave. He is **sitting in the flat in front of
/// it**, which is the thing that has been complained about from the start, and
/// the numbers now say it plainly: against the Bells recording his height runs
/// 0.13 to 3.42 at the median and ninetieth percentile where the recording
/// runs 1.10 to 5.27, and he tops out at 4.5 against its 11.1. He cannot
/// climb, or cannot stay up.
///
/// That is one thing to find, not the several this was chasing. It also
/// explains the rest at a stroke: the lip zones 7 and 8 are authored at rows
/// 7 to 11, so a rider who lives at row 3 never reaches them, which is why
/// the launch never fires, the barrel reads 0.6% against 4.6%, and the height
/// never approaches a recording whose own 99th percentile is reached by airs.
///
/// What a measuring run wants to know about the ride, kept where a respawn
/// cannot clear it.
///
/// It lived on the [`Surfer`] first, which is replaced outright when a ride
/// ends -- so a forty-five second run reported the three hundred frames since
/// the last wipeout and I read "the rider never reaches the lip zones" off a
/// tenth of the evidence.
#[derive(Debug, Default)]
pub struct Watch {
    /// Rows the wave moved the rider through while he was barely moving
    /// across it, and frames counted. If the break's warp sweeps the
    /// cross-section past a stationary rider, this is where it shows.
    pub drift_rows: f32,
    pub drift_frames: u32,
    /// The same for a rider who *is* moving across, for scale.
    pub own_rows: f32,
    /// Last frame's row, kept here because the surfer's own `was` is
    /// refreshed before this point.
    pub prev_row: Option<f32>,
    /// The drag coefficient actually applied, summed, and how often the
    /// positional term lifts it above one. The engine's `cLin` is
    /// `1 + 15 * s`, so it can reach sixteen; if ours sits at one the rider
    /// has no brake at all.
    pub drag_sum: f32,
    pub drag_frames: u32,
    pub drag_engaged: u32,
    /// The work each force term does along the rider's own direction of
    /// travel, summed. Positive means it speeds him up. This is the budget
    /// that decides his speed, and nothing else needs to be guessed at once
    /// it is known.
    pub w_gravity: f32,
    pub w_thrust: f32,
    pub w_drag: f32,
    pub w_fin: f32,
    pub w_other: f32,
    /// Frames the carve thrust actually drove the board on.
    pub carving: u32,
    /// Frames the carve state was on but the clip-pick gate withheld it.
    pub carve_withheld: u32,
    /// Frames with no control at all.
    pub no_control: u32,
    /// Frames the rider was riding, for a denominator.
    pub riding: u32,
    /// Frames spent in the pre-launch.
    pub saw_prelaunch: u32,
    /// Launches taken out of it.
    pub saw_launch: u32,
    /// The most the board was ever tipped while waiting to launch.
    pub best_tip: f32,
    /// How much of the across-face motion the rider intends each frame, and
    /// how much of it the cross-section projection lets him keep, summed
    /// over the frames he is riding.
    ///
    /// The across-wave velocity runs at the recordings' own figure while the
    /// height it produces is a third of theirs, so something between the
    /// velocity and the position is eating it. These two say how much.
    pub want_across: f32,
    pub kept_across: f32,
    /// The kept motion split into its two axes, and the height the rider's
    /// own position actually took on, so a lag between the two is visible.
    pub kept_y: f32,
    pub kept_z: f32,
    pub moved_y: f32,
    /// Frames spent in each zone.
    pub zone_seen: [u32; 32],
}

/// How fast the board's lean chases the stick, per second.
///
/// The fourth argument to `FUN_004aefb0` -- 4.5, which this project read as a
/// tag for a long time -- is stored to `board+0x9b0` and is the rate the lean
/// at `board+0x9b4` closes on its target by, at `0x4b4c36`. The target is
/// `|stick| * LEAN_MAX`, so the lean is a first-order lag.
pub const LEAN_RATE: f32 = 4.5;

/// The board's maximum lean, in degrees: `board+0xdc` for maneuver code 1,
/// which is what riding loads. A held modifier loads a different one -- see
/// `pad::STEER_LEAN` for the whole table -- so this is only the default.
pub const LEAN_MAX: f32 = 52.0;

/// How many steps the lean is quantised into, each way: `FUN_004cd220`
/// computes `trunc(9 * lean / LEAN_MAX) +/- 1` clamped to +/-9, and that is
/// the `_1` to `_9` suffix on every turn clip's name.
pub const LEAN_STEPS: f32 = 9.0;

/// The stick thresholds `FUN_004cd180` buckets on: 0 only at exactly zero,
/// then 1, 2 and 3.
pub const STICK_BUCKETS: [f32; 2] = [0.25, 0.75];

/// How far under the water counts as a wipeout, in units.
///
/// The `warpprobe` example measures how often a *recorded* rider is under the
/// reconstructed surface: 0.3% to 1.7% of samples across the three demos,
/// with the median just above it and the deep tail absent. So a rider who is
/// well under the water is not surfing, and half a surfer's height is well
/// under.
pub const BURIED: f32 = 1.0;

/// The speed a carve will not take him below.
///
/// Turning costs speed -- that is the whole exchange a surf game runs on --
/// but a board that can be scrubbed to a standstill leaves the rider stalled
/// on the face with no way off it. He keeps enough to steer with.
pub const CARVE_FLOOR: f32 = 3.0;

/// How fast a rider's height may change, in units a second.
///
/// Taken from the recordings, whose fastest rate across three rides is 35.4
/// units a second; this sits just above it. It is a bound on the solve rather
/// than a rule about surfing -- it stops one frame moving him to a different
/// sheet of water where a z crosses the wave twice -- and it is stated in
/// height because that is what the recordings measure.
pub const RISE_LIMIT: f32 = 40.0;

/// How many rows of wave a rider may cross in a second.
///
/// A bound on the solve, not a rule about surfing: it stops one frame moving
/// him to a different sheet of water where a z crosses the wave twice. The
/// recordings cross the face at a median of 3.9 world units a second and a
/// ninetieth percentile of 11.6, which is a few rows a second on these waves,
/// so this is far above anything a rider does and far below a teleport.
pub const ROWS_PER_SECOND: f32 = 24.0;

/// How steep water has to be before a rider cannot ride across it.
///
/// Above this it is the pitching lip rather than the face: a surfer passes
/// under it or hits it for an air. Set from the recordings, whose
/// cross-section of Bells stops just below where the profile goes vertical.
pub const VERTICAL: f32 = 1.5;

/// How far the surface normal has to lean off the vertical for the freefall
/// to become a launch: `(-Z) . n > 0.65` (`DAT_00633020`).
pub const LAUNCH_NORMAL: f32 = 0.65;

/// Above this the launch is the harder one, 25 rather than 20:
/// `Y . n > 0.93` together with the lip test.
pub const LAUNCH_HIGH_NORMAL: f32 = 0.93;

/// The launch impulses, before the board's AIR stat scales them.
pub const LAUNCH_UP: f32 = 20.0;
pub const LAUNCH_UP_HIGH: f32 = 25.0;

/// What the launch multiplies the vertical by, with the stat:
/// `p.y *= stat[0] * 0.59` (`DAT_00633628`).
pub const LAUNCH_SCALE: f32 = 0.59;

/// The board's AIR stat, `stat[0] = 0.5 + 0.5*(board.air + surfer.air)/30`.
///
/// Kelly Slater on his first board is `0.5 + 0.5*12/30` = 0.70. Across every
/// shipped combination it runs about 0.65 to 0.80.
pub const AIR_STAT: f32 = 0.70;

/// What the launch keeps of the along-crest momentum, and the share of the
/// water's speed it takes off first: `p.x -= 0.28*W.x` then `p.x *= 0.85`.
pub const LAUNCH_KEEP: f32 = 0.85;
pub const LAUNCH_WATER: f32 = 0.28;

/// Where the harder launch sets the across-wave momentum: `p.z = -4.5`.
pub const LAUNCH_BACK: f32 = -4.5;

/// How near the lip, in rows, a rider has to be to leave the water.
///
/// Gating this at all is what the recordings ask for: ungated, with the wave
/// carrying him, he has the speed to trip the launch test anywhere on the
/// face and spends 48% of a ride in the air against their 32%. Widening it
/// from here to 2.5 rows did not raise the airborne share at all and cost
/// twice as much time off the face, so the launches that were being added
/// were not off the lip.
pub const LAUNCH_REACH: f32 = 1.2;

/// The turn rate, in radians a second, at which a carve costs its most.
///
/// The recordings' riders turn their boards at a median of 172 to 293 degrees
/// a second, so a few radians a second is a hard carve and this is where the
/// scrub saturates.
pub const CARVE_LOAD: f32 = 3.0;

/// What share of a rider's lean the **board** takes.
///
/// The engine's turn is pure yaw: `FUN_004aefb0` rotates the body about
/// `DAT_006e7030`, which the initialiser at 0x4a9e40 sets to (0, 1, 0). So no
/// part of the bank this project puts on the board comes from the turn, and
/// the water's normal already tilts it. Most of a surfer's lean is
/// presumably in his own animation; where the engine keeps it is not
/// established, so a quarter stays on the board.
pub const BOARD_BANK: f32 = 0.25;

/// Water's linear drag on a rider, per second.
///
/// `DAT_006682a4` is 0.1 and the engine's force build-up adds
/// `-0.1 * m60 * vrel` -- on the **whole** of his velocity relative to the
/// water, not just the part across his board. This is the dissipation this
/// model did without, which is why its median speed ran half again above the
/// recordings' however much else was tuned.
///
/// `m60` is 1.0 by default and rises to as much as sixteen through
/// `1 + 15 * d / ((P1d - P1b) . a)` as a rider passes a zone boundary, which
/// is not modelled here.
pub const DRAG: f32 = 0.1;

/// How much harder a prone rider's board grips: `5.0` (`DAT_00668310` and
/// `DAT_00668314`), doubled in the loose zones.
pub const PADDLE_GRIP: f32 = 5.0;

/// What the paddle stroke drives the board along itself at, and the speed it
/// is pinned to.
///
/// `DAT_006682bc` = 4 for the drive and `DAT_006682b8` = 4 for the cap, in
/// state 7, where both the fin and the drag multipliers are zero. Paddling is
/// a fixed crawl rather than an acceleration.
pub const PADDLE_DRIVE: f32 = 4.0;
pub const PADDLE_SPEED: f32 = 4.0;

/// How hard the fins resist being pushed sideways through the water.
///
/// `DAT_006682a8` is 4.0 and the engine's force build-up adds
/// `-4.0 * (vrel - (vrel . h) h)` -- the part of a rider's velocity relative
/// to the water that is not along his board. At unit mass that is an
/// acceleration, so sideways slip decays with a quarter-second time constant.
pub const FIN: f32 = 4.0;

/// The multiplier on both the fin and the drag while paddling.
///
/// The engine's `m74` and `m60` are 1.0 while riding and **0.22** in zones 9
/// and 0xa, and also when `+0xa68` is 4 or 5. A board that is not yet under
/// way skates instead of biting.
pub const FIN_LATERAL_PADDLING: f32 = 0.22;

/// How hard the thrust pushes along the board.
///
/// The build-up adds `k * thrust * h` with `k` = 3.0 normally and 4.5 in
/// state 0xf (`DAT_0066831c` and `DAT_00668318`).
pub const THRUST: f32 = 3.0;

/// How gentle the water under a rider has to be to count as off the face.
///
/// The same threshold the ride statistics have always used for "water with no
/// slope under him", so what is measured and what ends a ride agree.
pub const OFF_THE_FACE: f32 = 0.15;

/// What share of the wave's own speed carries a rider along.
///
/// Measured, and the tightest relation the recordings hold: a rider's median
/// speed is 0.70 of the magnitude of his beach's `(SpeedX, SpeedZ)` on all
/// three demos -- 0.72, 0.64, 0.75, a mean of 0.70 with a spread of 0.04 --
/// and the three beaches have different wave speeds, so this tracks the wave
/// rather than the rider.
///
/// It is why a surfer moves without being told to. Before this a rider who
/// was not holding the stick simply stopped, which is not what the wave he is
/// standing on does.
pub const CARRY_SHARE: f32 = 0.70;

/// How fast a rider's speed closes on what the wave is carrying him at.
///
/// Not instant: a rider who has just stood up is slower than the wave and
/// gathers its speed over a second or so.
pub const CARRY_RATE: f32 = 1.0;

/// How much of gravity pulls a rider down the face, as a share.
///
/// Not one. The recordings hold riders on the face at a median of 9 to 10
/// units a second, and climbing three units of Bells' face against the whole
/// of `g` would take 11.9 before they started -- so the engine cannot be
/// making them fall down it. It rails them across the face instead. This is
/// the remainder: enough for the water to lean on a rider, not enough to
/// take him off the wave.
pub const SLIDE: f32 = 0.12;

/// How much of his speed a fully sideways board scrubs away, per second.
///
/// Set against the recordings: with it the median comes out at 8.7 to 10.4
/// and the tenth percentile at 2 to 4, which is a rider who sometimes has to
/// work for his speed again. Without it nothing takes speed away except
/// climbing, and he never slows down at all.
pub const SCRUB: f32 = 0.85;

/// How much speed the wave's own rise gives a rider riding it.
///
/// Not recovered: the engine's rider is assigned a solved point rather than
/// accelerated, so whatever does this there is not a term anyone wrote. Set
/// against the recordings, whose speeds reach 23.9 to 30 -- well past the
/// 16 a drop down a 5.8-unit face is worth.
#[allow(dead_code)]
pub const PUMP_GAIN: f32 = 2.4;

/// What share of his falling speed a rider keeps on landing.
///
/// `DAT_0062e40c` = 0.25, applied as `p.y *= 0.25` at 0x4b2fdf when a rider
/// lands out of the air states 0xc, 0xb, 0x59 or 1 and no trick predicate
/// fires. This project had recorded that no landing penalty was found; it is
/// on the vertical rather than on the speed, which is why it was missed.
pub const LANDING_KEEP: f32 = 0.25;

/// The fastest a rider can get by working the board alone.
///
/// Past this the thrust does nothing and the speed has to come from the wave.
/// Sized at the recordings' own median, 8.7 to 10.4: that is what a rider
/// cruises at, and anything above it in the demos is bought by dropping down
/// the face rather than by pushing.
pub const PUMP_CEILING: f32 = 13.0;

/// How fast he has to be rising for the water leaving him to be an air.
///
/// Sized against the ride: a rider at a typical 9 units a second who is
/// climbing the face at a fifth of that is going somewhere, and anything
/// slower is the surface moving rather than him.
pub const LAUNCH_RISE: f32 = 1.8;

/// How fast the travel direction catches up with the heading, per second.
///
/// This is what decides the shape of a turn. It is **not** recovered -- the
/// engine's momentum is a vector and its direction comes from a field whose
/// meaning is still open -- so it is fitted to the recordings' own paths. The
/// figures it used to be fitted against, "26 to 72 degrees a second with a
/// radius of 4 to 7", were a hardcoded string from another example;
/// `docs/ride-reference.md` has the real ones, and on Bells the path turns at
/// p50 85.6 over every frame with a radius of 6.55.
///
/// Swept at 180 seconds against those:
///
/// | this | crossing (steering) | path radius | path turn | speed |
/// | --- | --- | --- | --- | --- |
/// | 1.3 | 1.31 | 5.23 | 56.6 |  5.65 |
/// | 1.8 | 5.88 | 5.88 | 75.9 | 12.04 |
/// | 2.2 | 5.06 | 5.29 | 76.4 | 12.00 |
/// | 3.0 | 4.45 | 4.86 | 87.2 | 12.00 |
/// | demo | 6.48 | 6.55 | 85.6 | 10.51 |
///
/// 1.8 is kept. It is much the closest on the two measures a turn's shape
/// actually is -- how fast he crosses the face and how wide the arc is -- and
/// it gives up ten degrees a second of path turn to get them. Below it the
/// board stops holding at all: at 1.3 the median speed falls to 5.65.
pub const GRIP: f32 = 1.8;

/// How long taking off lasts, in seconds.
///
/// The recordings spend 1.9% of their time in the take-off state against 1.1%
/// paddling, and a take-off clip runs about a second, so this is sized from
/// the recordings rather than chosen.
pub const TAKE_OFF_SECONDS: f32 = 1.0;

/// The speed at which a paddling rider is picked up by the wave.
///
/// **The engine does not do this.** Take-off is a button: `FUN_004cdd00`
/// moves a paddling rider to state 2 when input `0xba` is pressed, and
/// nothing about his speed enters into it. A speed threshold stands in here
/// until that input is plumbed through, because the scripted pilot has no
/// buttons to press.
///
/// It has to sit **below** the paddle's own pinned speed. The engine's paddle
/// stroke drives the board along itself and pins the along-board component at
/// exactly 4 (`DAT_006682b8`), so a threshold of 4 is one a paddling rider
/// can never cross: he paddled for ever at 4.0 and never stood up, which took
/// the measured median speed of a whole ride to 4.10.
pub const TAKE_OFF_SPEED: f32 = 3.0;

/// Why a ride ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wipeout {
    /// Buried in the wave.
    Buried,
    /// The wave went without him.
    LostIt,
    /// Over the back of the wave. The engine's fall type 0xC.
    OverTheBack,
    /// Caught under the lip. Types 0xD to 0x10, by which way he faced.
    UnderTheLip,
    /// Off the lip's tip. Type 0.
    OffTheLip,
    /// Slid backwards long enough to lose it. Type 9.
    Backwards,
}

/// Whether a zone ends a ride, and how.
///
/// `FUN_004b0dd0` switches on the zone, and this is its table:
///
/// ```text
/// zone 0          the back of the wave  -> type 0xC, unless state 0x57
/// zone 1          under the lip         -> types 0xD..0x10, by facing
/// zone 2          the lip's tip         -> type 0, unless state 0x57
/// zones 0xF/0x10  the tube override     -> type 8, unless state 0x57
/// any zone > 0x10                       -> type 0
/// zones 3, 5..0xD                       -> no fall
/// zones 4 and 0xE                       -> nothing at all
/// ```
///
/// Two entries matter most here. **The flat trough in front (0xE) and the
/// strip off the grid's front edge (4) are not falls**, so a rider who runs
/// out the front is left to paddle. And **the back of the wave is**.
/// How long the rider has to be behind the wave before it ends his ride.
///
/// Zone 0 ended a ride on the frame it was read, and that is what ended every
/// one of ours. The recordings say it is nearly right and not quite: on
/// Mundaka and Pipeline their rider is **never** in zone 0, and on Bells he
/// is there for 2.0% of his on-water frames in exactly two visits, of 0.13
/// and 0.73 seconds, neither of which ends his ride. So the back of the wave
/// is genuinely not ridden, but touching it is not a wipeout either.
///
/// 0.8 seconds, just past the longest visit any recording makes.
pub const BEHIND_SECONDS: f32 = 0.8;

pub fn zone_ends_a_ride(zone: u8, upside_down: bool, behind: f32) -> Option<Wipeout> {
    match zone {
        // The back of the wave, once he has been there long enough for it to
        // be a wipeout rather than a clip of the crest.
        0 if behind > BEHIND_SECONDS => Some(Wipeout::OverTheBack),
        0 => None,
        // The lip's tip, outright.
        2 => Some(Wipeout::OffTheLip),
        z if z > 16 => Some(Wipeout::OffTheLip),
        // Under the lip, in the pocket, and in the tube: only upside down.
        //
        // Zone 1 is the water under the lip -- the inside of the curl -- so an
        // unconditional fall there makes the barrel unrideable, and
        // `FUN_004cf580`'s preamble says what the real condition is: a
        // wipeout in zones {1, 9, 0xf, 0x10} needs the board's up vector and
        // the surface normal **both** pointing down. Taken unconditionally it
        // ended a ride within a tenth of a second of entering the curl.
        1 | 9 | 15 | 16 if upside_down => Some(Wipeout::UnderTheLip),
        _ => None,
    }
}

/// How tall the water has to be at him to count as still being on the wave.
pub const ON_THE_WAVE: f32 = 0.6;

/// How long he may be off it before the ride is over, in seconds.
///
/// Not instant: the wave passes through flat moments between breaks, and
/// ending a ride on one of those would end every ride within seconds.
pub const GRACE: f32 = 2.5;

/// The z range of the steep, rideable side of the wave at a crest position.
///
/// The engine does not let a rider find his own way across a wave: for x in
/// a range table `FUN_005c22b0` **replaces** the solved point with one on the
/// marker-1 line, which is a rail. This is the same idea by a different
/// route, and it is needed because the height field alone does not hold him
/// anywhere -- gravity takes him to the trough and leaves him there.
///
/// The face is the steep side, found by asking which side of the crest needs
/// less surface to fall half the wave's height.
pub fn face_z_band(sample: &WaveSample, x: f32) -> Option<(f32, f32)> {
    let (lo, hi) = face_rows(sample, x)?;
    let a = sample.at(x, lo).z;
    let b = sample.at(x, hi).z;
    Some((a.min(b), a.max(b)))
}

/// The same stretch of wave, as the rows that bound it.
///
/// Needed as rows as well as z because one z can cross the wave twice -- the
/// flat in front and the face above it, and rows either side of the crest --
/// so the search for the water under a rider has to be told which rows are
/// his. Without that it picked crossings on the back of the wave and
/// teleported him between sheets.
pub fn face_rows(sample: &WaveSample, x: f32) -> Option<(f32, f32)> {
    let rows = sample.rows();
    // The longest contiguous run of ridable rows at this x.
    let mut best: Option<(f32, f32)> = None;
    let mut run: Option<(f32, f32)> = None;
    let mut r = 0.0;
    while r <= rows {
        if rides(sample.zone(x, r)) {
            run = Some(match run {
                Some((lo, _)) => (lo, r),
                None => (r, r),
            });
        } else if let Some((lo, hi)) = run.take() {
            if best.is_none_or(|(a, b)| hi - lo > b - a) {
                best = Some((lo, hi));
            }
        }
        r += 1.0;
    }
    if let Some((lo, hi)) = run {
        if best.is_none_or(|(a, b)| hi - lo > b - a) {
            best = Some((lo, hi));
        }
    }
    best
}

/// Whether a rider can ride the water a zone marks.
///
/// Zone 0 is the back of the wave, 14 the flat trough in front of it, and 4
/// the strip off the front edge of the grid where the height comes from
/// `FUN_005b71b0` -- the flat sea. Everything else is some part of the wave:
/// 9 the pocket face, 1 under the lip, 2 the lip tip, 7 and 8 the lip's top
/// and the curl's throat, 3 and 11 the lower and upper shoulder, 5 and 12 the
/// crest, 6 the shoulder's base, 13 the dying face, 10 the broken-out end.
///
/// At Bells this makes rows 3 to 9 the face, 10 and 11 the lip, 12 to 14 the
/// back and 0 to 2 the flat -- which is what five separate inventions of this
/// project's were approximating, each one worse than reading the file.
pub fn rides(zone: u8) -> bool {
    !matches!(zone, 0 | 4 | 14)
}

/// Whether a zone turns a board more sharply.
///
/// The crest and the upper shoulder, where the engine multiplies the turn
/// rate by 1.3 (`DAT_00633610`).
pub fn turns_tighter(zone: u8) -> bool {
    matches!(zone, 5 | 11 | 12)
}

/// What every force is multiplied by before integration.
///
/// The engine's `stat[1]`, the SPEED rating:
/// `0.85 + 0.15 * (board.speed + surfer.speed) / 30`, built by
/// `FUN_004cb740` from `SURFERDATA` column 12 and the board's own rating,
/// then applied at 0x4b3c81 together with `DAT_00668328` and the beach's
/// column 18.
///
/// This is Kelly Slater on his first board: a speed rating of 12 and a board
/// of 4, so `0.85 + 0.15 * 16/30` = 0.93. Across every shipped combination
/// the figure runs 0.915 to 0.97, so no choice of surfer or board moves it
/// more than about three per cent -- which is worth knowing before building
/// a roster to carry it.
pub const FORCE_SCALE: f32 = 0.93;

/// How far the board's up vector leans towards the water's normal.
///
/// The frame rebuild uses `f = max(0.5, |roll| / a70)` and
/// `upB = f*n + (1-f)*Y`, so in ordinary riding it is exactly half way. The
/// support force is taken along that vector, which is why a face pulls a
/// rider down it as about `g*sin(theta/2)`.
pub const BOARD_PLANE: f32 = 0.5;

/// The shoreward push in the flat zones, in units a second squared.
///
/// `DAT_00668330` = 5, added as `F += 5*Z` when the zone is 4 or 0xE in board
/// modes 2 and 5. It is what moves a rider who has run out in front of the
/// wave back towards it.
pub const FLATS_PUSH: f32 = 5.0;

/// How flat the board has to be for the single-unit version of that push.
/// `DAT_00633670` = 0.966, which is a tilt of fifteen degrees.
pub const NEARLY_FLAT: f32 = 0.966;

/// What the up/down axis is worth along the board, in units a second squared.
///
/// `DAT_006682ac` = 2.5, as `F -= 2.5 * sign(axis 0xcc) * h`, and only while
/// the board's nose is below horizontal.
pub const NOSE_PUSH: f32 = 2.5;

/// How far short of the wave model's edge a rider is held, in units.
///
/// `FUN_005c2760` is called with 5.0 for both margins at 0x4b4231, and the
/// rider update clamps its solved position to the box it returns before
/// writing it to the body.
pub const ARENA_MARGIN: f32 = 5.0;

/// How much harder the water drags at the end of the shoulder.
///
/// `DAT_006682b4` = 15, as `m60 = 1 + 15 * d / span`, so the drag runs from
/// one to sixteen times.
pub const BRAKE_RAMP: f32 = 15.0;

/// The grid columns of the three marker records the brake is measured from.
///
/// `FUN_005c2470(n)` returns record n as `{column, row, position, ...}`, and
/// the three the braking ramp and its axis use are at row 9: column 11 for
/// record 0x17, 11.8 for 0x1b and 13 for 0x1d.
pub const BRAKE_FROM: f32 = 11.8;
pub const BRAKE_TO: f32 = 13.0;
pub const BRAKE_AXIS_FROM: f32 = 11.0;
/// The row those marker records sit on: the lip line.
pub const MARKER_ROW: f32 = 9.0;

/// The drag multiplier at a position, from one to sixteen.
pub fn shoulder_brake(sample: &WaveSample, at: Vec3) -> f32 {
    let p = |column: f32| {
        let x = sample.column_x(column);
        sample.at(x, MARKER_ROW)
    };
    let (p1b, p1d, p17) = (p(BRAKE_FROM), p(BRAKE_TO), p(BRAKE_AXIS_FROM));
    // The axis runs along the lip towards the shoulder's end, horizontally.
    let axis = Vec2::new(p1d.x - p17.x, p1d.z - p17.z);
    if axis.length_squared() < 1e-8 {
        return 1.0;
    }
    let axis = axis.normalize();
    let here = Vec2::new(at.x - p1b.x, at.z - p1b.z);
    let d = here.dot(axis);
    if d <= 0.0 {
        return 1.0;
    }
    let span = Vec2::new(p1d.x - p1b.x, p1d.z - p1b.z).dot(axis);
    if span <= 1e-4 {
        return 1.0;
    }
    1.0 + BRAKE_RAMP * (d / span)
}

/// What a carve adds along the board, in units a second squared.
///
/// `Ctl+0x18 = 0.5 * (Ctl+0x04)` in the carve and crouch states, with
/// `Ctl+0x04` = 17.0 from 0x4adb62, and the force term is `k * (Ctl+0x18) * h`
/// with `k` = 1.0 while riding. So a carve is worth 8.5 and needs no input of
/// its own beyond the stick that is already turning the board.
pub const CARVE_THRUST: f32 = 0.5 * 17.0;

/// The zone of the lip's top, which has its own force regime.
pub const ZONE_LIP_TOP: u8 = 7;

/// What share of the water's velocity drives a rider on the lip.
///
/// `DAT_0062e478` = 0.6. In zone 7 the fin and the drag are measured against
/// `0.6 * W` rather than against the rider's velocity relative to the water,
/// so they push him rather than resist him.
pub const LIP_WATER: f32 = 0.6;

/// What the thrust is multiplied by in the loose zones.
///
/// `DAT_0066831c` = 3.0, and `DAT_00668318` = 4.5 when the maneuver code is
/// 0xf. The gate is zones 9 and 0xa with the board not in paddle mode, so a
/// carve on the pocket face drives three times as hard as the same carve on
/// the shoulder.
pub const THRUST_LOOSE: f32 = 3.0;

/// How far the stick has to move before the engine calls it a carve.
///
/// `FUN_004cd180` buckets the steer axis at 0.25 and 0.75; the first bucket
/// is where the carve states begin.
pub const CARVE_BUCKET: f32 = 0.25;

/// The zone of the water under the lip, which is the barrel.
pub const ZONE_UNDER_THE_LIP: u8 = 1;

/// Whether a zone is loose underfoot.
///
/// The pocket face and the broken-out end, where the engine drops both the fin
/// and the drag multipliers to 0.22.
pub fn skates(zone: u8) -> bool {
    matches!(zone, 9 | 10)
}

/// Whether `KSPS_NO_SECTION_CLAMP=1` asks for the standing-section hold in
/// [`drive`] to be lifted. Read once.
pub fn no_section_clamp() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("KSPS_NO_SECTION_CLAMP").is_ok_and(|v| v.trim() == "1"))
}

/// The stretch of crest where the wave is standing up, as `(from, to)`.
///
/// The engine does not let a rider leave the wave: `FUN_004b50e0` assigns the
/// body whatever point its solver returns, so he is held to the surface
/// rather than free to wander off it. This is the viewer's equivalent, and it
/// is what keeps the ride playable -- a rider who steers wide meets the end
/// of the wave and is turned along it, instead of sailing on to flat water
/// and dying there.
pub fn standing_section(sample: &WaveSample) -> (f32, f32) {
    let (b4, b8) = (
        sample.surface.index_to_x.eval(0.0),
        sample
            .surface
            .index_to_x
            .eval((sample.surface.x_samples - 1) as f32),
    );
    let (mut from, mut to) = (f32::MAX, f32::MIN);
    let mut x = b4;
    while x <= b8 {
        if wave_height_at(sample, x) >= ON_THE_WAVE {
            from = from.min(x);
            to = to.max(x);
        }
        x += 2.0;
    }
    if from > to { (b4, b8) } else { (from, to) }
}

/// The crest position where the wave is standing up tallest right now.
///
/// This is where a ride has to start. The wave occupies only part of the
/// crest at any moment -- at Bells, about 98 units of a 176-unit sheet -- so
/// a rider dropped at a fixed fraction of it is as likely as not to be put on
/// flat water, which is exactly what was happening.
/// How tall the water has to be before it is worth stationing on.
///
/// The break's own position runs out to x 139 while a wave is building, with
/// the water only 1.0 to 3.6 tall against a crest of about 5, and both the
/// respawn and the pilot's station search took it: the rider was put out in
/// the flats at the start of every wave and rode there. His x reached a p90
/// of 105 and a max of 135 where the Bells recording's rider reaches 82 and
/// 96, and he was on flat water 27.1% of the time against their 0.0%.
///
/// Half the crest. Below that there is no wave to be on and holding station
/// is better than chasing one.
pub const RIDABLE_HEIGHT: f32 = 2.0;

/// How far inside the break a rider sits, in world units along the crest.
///
/// The Bells recording's rider runs x 21.9 to 96.1 with a median of 63.1
/// while the break stands at 95.6: his upper limit *is* the break, because
/// nobody rides past the part that is breaking, and he works the open face a
/// median of 32 units inside it.
///
/// Used by the pilot to station itself and by the respawn to place him. The
/// respawn used to put him on the break itself, and the break's own position
/// runs out to x 139 -- so two of four rides in a three-minute run ended over
/// the back within 1.2 seconds of respawning, out at x 131 to 135 where the
/// recordings never go at all.
pub const INSIDE_THE_BREAK: f32 = 32.0;

pub fn breaking_x(sample: &WaveSample) -> f32 {
    let (b4, b8) = (
        sample.surface.index_to_x.eval(0.0),
        sample
            .surface
            .index_to_x
            .eval((sample.surface.x_samples - 1) as f32),
    );
    let rows = sample.rows();
    let (mut best_x, mut best_y) = ((b4 + b8) * 0.5, f32::MIN);
    let mut x = b4;
    while x <= b8 {
        let mut top = f32::MIN;
        let mut r = 0.0;
        while r <= rows {
            top = top.max(sample.at(x, r).y);
            r += 1.0;
        }
        if top > best_y && top >= RIDABLE_HEIGHT {
            best_y = top;
            best_x = x;
        }
        x += 2.0;
    }
    best_x
}

/// How tall the wave is at a crest position.
pub fn wave_height_at(sample: &WaveSample, x: f32) -> f32 {
    let rows = sample.rows();
    let mut top = f32::MIN;
    let mut r = 0.0;
    while r <= rows {
        top = top.max(sample.at(x, r).y);
        r += 1.0;
    }
    top
}

/// What the rider is doing, as the engine's own state.
///
/// The ids and their meanings are `ksps_formats::state`, which reads them off
/// the recordings. **What moves between them is this viewer's**: the
/// recordings show which states follow which but not what triggers them, and
/// the dispatcher's 56 arms have not been read.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rider {
    /// The engine's state id, as recorded in a replay.
    pub state: u8,
    /// Frames spent in it, for the transitions that are timed.
    pub frames: u32,
}

impl Default for Rider {
    fn default() -> Self {
        // 0x06 is paddling, which is where a ride starts.
        Rider {
            state: 0x06,
            frames: 0,
        }
    }
}

impl Rider {
    /// What the state is for.
    pub fn activity(&self) -> Option<ksps_formats::state::Activity> {
        ksps_formats::state::activity(self.state)
    }

    /// Whether the thrust applies.
    ///
    /// On the water, prone or standing. It was gated to paddling alone on the
    /// reading that `FUN_004aefb0`'s thrust branch is one rider state -- but
    /// that gate is `*(this+0x9c0)->[0x34] == 7` on a **different object**,
    /// and it chooses thrust over turn rather than naming a rider state.
    ///
    /// The game's own tutorial settles it: *"HOLD UP OR @X TO GAIN SPEED.
    /// THIS WILL GET YOU OUT OF THE TUBE."* That is an instruction to a rider
    /// who is up and surfing, not to one lying down paddling. Gating it to
    /// paddling left a standing player with no control but the turn, his
    /// speed bleeding away until he dropped back to his stomach -- which is
    /// what made it unplayable.
    pub fn can_thrust(&self) -> bool {
        self.activity()
            .is_some_and(|a| a.is_prone() || a.is_surfing())
    }

    /// Whether the turn applies.
    pub fn can_turn(&self) -> bool {
        self.activity().is_some_and(|a| a.is_surfing())
    }

    /// Advance one frame, given what the rider is doing.
    ///
    /// `move_held` is the turn modifier down this frame, which picks a
    /// tighter turn's state. Returns true if the state changed.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        speed: f32,
        // No longer read: the turn states come from the stick, not from how
        // fast the board has come round. See `TURN_STATE_RATE`.
        _turn_rate: f32,
        // Which way he is turning: the stick times `Handling::turn_hand`,
        // positive raising the heading (and the grid's yaw).
        steer: f32,
        dt: f32,
        move_held: Option<crate::pad::Move>,
        airborne: bool,
        tubed: bool,
        rising: bool,
        on_the_lip: bool,
    ) -> bool {
        use ksps_formats::state::{Activity, Side};
        let was = self.state;
        self.frames += 1;
        let held = self.frames as f32 * dt;

        // Off the water, everything else waits. 0x01 is the air and 0x0b is
        // falling, and the recordings move between them that way round: 0x01
        // gives way to 0x0b twenty-nine times.
        if airborne {
            // 0x01 going up, 0x0b coming down. Falling means descending,
            // which needs no timer -- and a timer got the split badly wrong:
            // the recordings divide their air time 15.3% to 9.9% between the
            // two, and a fixed 0.4 seconds gave 24.9% to 1.5%.
            // A held modifier in the air is an aerial: 0x25 going up and
            // 0x11 coming down, which is the pair the recordings use and
            // which they spend 6% of their time in between them.
            let want = match (move_held.is_some(), rising) {
                (true, true) => 0x25,
                (true, false) => 0x11,
                (false, true) => 0x01,
                (false, false) => 0x0b,
            };
            if self.state != want {
                self.state = want;
                self.frames = 0;
                return true;
            }
            return false;
        }
        if self.activity().is_some_and(|a| a.is_airborne()) {
            // Landed.
            self.state = 0x4a;
            self.frames = 0;
            return true;
        }

        self.state = match self.activity() {
            // Paddling until the wave has him, then up.
            Some(a) if a.is_prone() => {
                if speed >= TAKE_OFF_SPEED {
                    0x02
                } else {
                    self.state
                }
            }
            // Taking off runs for about a clip, then he is standing.
            Some(Activity::TakeOff) => {
                if held >= TAKE_OFF_SECONDS {
                    0x4a
                } else {
                    self.state
                }
            }
            // Up and riding: the turn rate picks the state, and a held
            // modifier picks a tighter one. These are the ids the recordings
            // hold while doing each of these things.
            // In the barrel. 0x4c is the state the recordings hold most of
            // their tube time in, and it outranks a turn: being in there is
            // what the rider is doing.
            Some(a) if a.is_surfing() && tubed => 0x4c,
            // Riding along the breaking lip is a floater, 0x0e.
            Some(a) if a.is_surfing() && on_the_lip => 0x0e,
            Some(Activity::Floater) if !on_the_lip => 0x4a,
            Some(Activity::TubeTrick) if !tubed => 0x4a,
            Some(a) if a.is_surfing() => {
                // The turn's sign, and only that. See `TURN_STATE_RATE`.
                // `right` is a turn that raises the grid's yaw: the shipped
                // demos (`real_demos_extra.csv`, the tap's playback of all
                // three) hold 0x1c, 0x1d, 0x14, 0x29 while the yaw rises
                // (+165, +165, +134, +297 deg/s at Bells) and 0x3d, 0x3e,
                // 0x35, 0x2a while it falls (-158, -146, -145, -296), and
                // the same on Mundaka and Pipeline, which break the other
                // way. So the state follows the turn, not the raw stick.
                let right = steer > 0.0;
                let left = steer < 0.0;
                match (move_held, right, left) {
                    (Some(crate::pad::Move::TailSlide), true, _) => 0x29,
                    (Some(crate::pad::Move::TailSlide), _, true) => 0x2a,
                    (Some(crate::pad::Move::GrabTurn), true, _) => 0x14,
                    (Some(crate::pad::Move::GrabTurn), _, true) => 0x35,
                    // A carve has only a right-handed id in the recordings;
                    // left falls back to the plain turn rather than invent
                    // one.
                    (Some(crate::pad::Move::Carve), true, _) => 0x32,
                    // A rising yaw is 0x1c, a falling one 0x3d. At
                    // Sebastian that puts the Left key (stick -1, which
                    // `turn_hand` -1 makes a rising yaw) in 0x1c, as the
                    // live game does (`real_sebastian_live1.csv`, keys
                    // injected: Left held 0x1c on 871 rows and 0x3d on 21;
                    // Right 0x3d on 673 and 0x1c on 21).
                    (_, true, _) => 0x1c,
                    (_, _, true) => 0x3d,
                    _ => 0x4a,
                }
            }
            _ => self.state,
        };

        // Falling back off the wave returns him to paddling.
        if self.can_turn() && speed < 1.0 {
            self.state = 0x06;
        }
        let _ = Side::Left;

        if self.state != was {
            self.frames = 0;
            true
        } else {
            false
        }
    }
}

/// The turn rate that puts the rider into a turning state, degrees a second.
///
/// **No longer used, and it was invented.** It was a third of the slow-gain
/// clamp, chosen to match the pose, and the engine has no such test: the turn
/// states are entered from the **stick**, not from how fast the board has
/// come round. `FUN_004cd8c0` classes a deflected stick with no button as
/// class 1, state `0x32` sends class 1 to `0x2d`, and that chains to `0x1c` or
/// `0x3d` in the same frame by the sign of `FUN_004cd180`'s bucket -- which is
/// zero only when the stick is exactly centred.
///
/// Requiring 80 degrees a second first meant the rider counted as turning on
/// 16% of his frames where the recordings' turn and carve states cover about
/// 45%, and since the carve thrust is the model's main energy input and runs
/// only in those states, it drove the board on 13.2% of frames and his median
/// speed came out at 4.20 against the Bells recording's 10.4.
pub const TURN_STATE_RATE: f32 = 80.0;

/// Where the board is and how it is moving, in wave coordinates.
#[derive(Resource, Clone, Copy)]
pub struct Surfer {
    /// Position along the crest.
    pub x: f32,
    /// Position across the face, as a fractional grid row. Derived each frame
    /// from the ride line and [`Surfer::off_line`]; not set directly.
    pub row: f32,
    /// How far off the wave's ride line the rider has steered, in **world
    /// units** across the face.
    ///
    /// The engine holds the rider's target to the marker-1 path, so a rider is
    /// always somewhere relative to that line rather than at an absolute place
    /// on the face. Turning moves this; the line supplies the rest.
    ///
    /// World units, not rows, so that this and [`Surfer::x`] are the two
    /// components of one velocity at one scale. Row spacing varies across the
    /// face, so the conversion is done where it is used.
    pub off_line: f32,
    /// Speed, from the thrust stage. No limit: the engine has none.
    pub speed: f32,
    /// Which way the board is pointing, in radians about the wave's up axis.
    pub heading: f32,
    /// The rider's velocity in the plane, in world units a second.
    ///
    /// The wave is a height field -- the engine writes the water's height at
    /// the rider's own `(x, z)` -- so his motion is a plain velocity across
    /// it, with gravity pulling it down the slope he is on. Speed and travel
    /// are read off this rather than held separately.
    pub vel: Vec2,
    /// Whether the wave pushed him back from its edge this frame.
    ///
    /// Reported, not used: a ride that needs the redirect on most frames is
    /// being steered off the wave most of the time, and that is a fault in
    /// what drives him across it rather than in the redirect.
    pub redirected: bool,
    /// The fall in progress, if a ride has just ended.
    ///
    /// Held here rather than beside the camera because replacing the rider is
    /// what ends it: a fall runs, and then this whole struct is made anew.
    pub fall: Option<crate::fall::Fall>,
    /// The board's lean, in degrees, chasing the stick at [`LEAN_RATE`].
    ///
    /// `board+0x9b4`. It matters beyond the look: the clip the carve states
    /// play is picked from this, and a carve only drives the board on frames
    /// where the pick does not change.
    pub lean: f32,
    /// The lean step the current carve clip was picked at, `R+0x15c4`.
    pub lean_step: i32,
    /// The stick bucket the carve was entered on, `R+0x15c8` -- last frame's,
    /// which is where the engine's one frame of input latency comes from.
    pub bucket: i32,
    /// Whether he is in the engine's pre-launch state `0x57`.
    ///
    /// Entered from the zone alone and left through the air, it has no
    /// steering, is exempt from the zone falls, and clamps the across-wave
    /// velocity to zero or less.
    pub prelaunch: bool,
    /// How much of the landing state `0x11` is left, in seconds.
    ///
    /// While this runs the rider has no control, because the engine's `0x11`
    /// zeroes his momentum on entry and only kicks him along `-Z` when it
    /// ends.
    pub landing: f32,
    /// How long he has been sliding backwards, in seconds.
    pub sliding: f32,
    /// How fast he actually rose last frame, in units a second.
    ///
    /// Not the same as [`Surfer::vertical`], which on the water is the
    /// *smoothed* rate the surface is carrying him at, clamped to his speed.
    /// The launch gate read that, and the warped surface is rebuilt every
    /// frame from a sweeping break so it wobbles: `vertical` crossed the gate
    /// 46 times in three minutes while the rider's realized rise has a p90 of
    /// only 3.23, so most launches were a wobble rather than a climb. The
    /// recordings' take-off rise -- p10 1.36, p50 10.21 -- is a realized
    /// rise, so this is the quantity to compare against it.
    pub rose: f32,
    /// How long he has been behind the wave, in seconds. See
    /// [`BEHIND_SECONDS`]: a clip of the crest is not a wipeout.
    pub behind: f32,
    /// How long he has been under the water, in seconds.
    ///
    /// A single frame of it is not a wipeout. The height he is placed at is
    /// rate-limited, deliberately, so a fast-rising surface leaves him behind
    /// it for a frame or two by design -- and the burial test was reading its
    /// own clamp as a rider drowning.
    pub under: f32,
    /// Which way the board is actually **going**, in the same radians.
    ///
    /// Not the same as the heading, and the difference is the whole look of a
    /// carve: a board slides, and its velocity eases towards where it points
    /// rather than snapping to it. Measured from the recordings' paths, a
    /// real rider turns at a median of 26 to 72 degrees a second with a
    /// radius of 4 to 7 units; a board whose travel follows its heading
    /// exactly turns at the heading's own 100 to 346 and pivots on the spot.
    pub travel: f32,
    /// The engine's turn state: the rate at `+0xa6c` and the accumulated
    /// angle at `+0xa58`.
    ///
    /// Persistent because the engine's rate ramps and snaps rather than being
    /// a pure function of the input.
    pub turn: ksps_formats::rider::Turn,
    /// Where the board actually is, in world space.
    ///
    /// Not the same as the query point: the engine springs this toward the
    /// surface target rather than placing it there, so the board lags.
    pub at: Vec3,
    /// Whether [`Surfer::at`] has been placed yet.
    pub placed: bool,
    /// How fast the board is rising, in units a second.
    ///
    /// While on the water this is the rate the surface is carrying him at;
    /// in the air it is his own, falling at
    /// [`ksps_formats::rider::HEIGHT_FOR_SPEED`].
    pub vertical: f32,
    /// Whether the board has left the water.
    pub airborne: bool,
    /// Where he was last frame, as `(x, row)`, for the height he climbed.
    pub was: Vec2,
    /// How long this ride has lasted, in seconds.
    pub ridden: f32,
    /// Whether the wave is over his head.
    pub tubed: bool,
    /// Whether he is up on the breaking lip, which is a floater.
    pub on_the_lip: bool,
    /// How long he has been off the wave, in seconds.
    pub off_wave: f32,
    /// Which way the board points along the crest: +1 or -1.
    pub facing: f32,
    /// Smoothed world transform, so the board does not jitter on the mesh.
    pub up: Vec3,
}

impl Surfer {
    /// Start partway up the face, where the wave is steep enough to ride.
    pub fn new(x: f32, rows: f32) -> Surfer {
        Surfer {
            x,
            row: rows * 0.62,
            off_line: 0.0,
            speed: 0.0,
            heading: std::f32::consts::PI,
            travel: std::f32::consts::PI,
            redirected: false,
            fall: None,
            lean: 0.0,
            lean_step: 0,
            bucket: 0,
            prelaunch: false,
            landing: 0.0,
            under: 0.0,
            behind: 0.0,
            rose: 0.0,
            sliding: 0.0,
            vel: Vec2::ZERO,
            vertical: 0.0,
            airborne: false,
            was: Vec2::new(x, rows * 0.62),
            ridden: 0.0,
            tubed: false,
            on_the_lip: false,
            off_wave: 0.0,
            turn: ksps_formats::rider::Turn::new(),
            at: Vec3::ZERO,
            placed: false,
            facing: -1.0,
            up: Vec3::Y,
        }
    }
}

/// Build a simple board: a pointed, slightly rockered outline.
///
/// Generated rather than loaded, so a playable prototype does not wait on the
/// surfer and board meshes being wired up. It is a stand-in and looks like
/// one.
pub fn board_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    const LEN: f32 = 2.1;
    const WIDE: f32 = 0.52;
    const SEGS: usize = 14;

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Outline: widest just behind the middle, pointed at both ends, with a
    // little rocker lifting nose and tail.
    for i in 0..=SEGS {
        let t = i as f32 / SEGS as f32;
        let along = (t - 0.5) * LEN;
        let taper = (1.0 - (2.0 * (t - 0.45)).abs().powf(1.7)).max(0.0);
        let half = WIDE * 0.5 * taper;
        let rocker = ((t - 0.5) * 2.0).powi(2) * 0.10;
        for side in [-1.0f32, 1.0] {
            positions.push([side * half, rocker, along]);
            normals.push([0.0, 1.0, 0.0]);
        }
    }
    for i in 0..SEGS {
        let a = (i * 2) as u32;
        indices.extend_from_slice(&[a, a + 1, a + 3, a, a + 3, a + 2]);
        // and the underside, so it reads from below too
        indices.extend_from_slice(&[a, a + 3, a + 1, a, a + 2, a + 3]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// Advance the board the way the engine does.
///
/// Four stages, in the engine's order, with its constants:
///
/// 1. **Thrust.** `v += 40 * amount * dt`, from `FUN_004aefb0`'s `state == 7`
///    branch. Nothing limits it — there is no drag and no clamp in the
///    original, so the speed a rider reaches is emergent.
/// 2. **Turn.** The rate is `2000 * g * 0.6 * gain * amount / 60`, clamped to
///    `+-21 * g`, where `gain` is 1.5 once the speed passes 5 and 1.0 below.
///    This is the part that makes speed matter: you cannot turn hard until you
///    are moving.
/// 3. **Query.** The heading walks a point along the crest, and where across
///    the face it sits comes from the wave's **own ride line** — the marker-1
///    path, which `FUN_005c22b0` evaluates to find the rider's target. So the
///    authors' drawn line through each `.WAVE` is what holds the rider on the
///    wave, and steering only moves them relative to it. (In the engine the
///    query is a 540-byte record built from the body's orientation matrix;
///    using the heading directly is the one arrow in the chain not yet read.)
/// 4. **Constraint.** `pos += (target - pos) * 4.0 * dt`, on **x and z only**
///    — the engine's y line is a multiply by zero the compiler kept. About
///    6.7% of the gap per frame: a quarter-second time constant. That lag is
///    most of what gives the ride its weight, and it is why tuning forces
///    never produced anything that felt right.
///
/// The one departure: vertical position follows the target instead of the
/// engine's state-gated one-shot impulses, which are recorded in
/// [`ksps_formats::rider`] but need a state machine this viewer does not have.
/// Without them the board would never leave the water, which is a better
/// failure than inventing a gravity the original lacks.
#[allow(clippy::too_many_arguments)]
pub fn drive(
    surfer: &mut Surfer,
    handling: &Handling,
    sample: &WaveSample,
    // Kept: the marker line is the engine's own query path and still worth
    // having, but it is not where the rider sits -- at Bells it lies on the
    // gentle back of the wave.
    _ride_line: Option<&ksps_formats::spline::Spline>,
    // The turn input **in the model's sense**: the stick times
    // `Handling::turn_hand`, so that a positive value raises the heading.
    steer: f32,
    thrust: f32,
    // The wave's own velocity along the crest and across the profile, in
    // world units a second: SpeedX and SpeedZ from `WAVEDATA.DAT`, with
    // SpeedX's sign set by whether the wave is mirrored.
    wave_along: f32,
    wave_across: f32,
    dt: f32,
    paddling: bool,
    steering: bool,
    // Whether the rider is in one of the carve states, which is what carries
    // the engine's along-board thrust.
    carve_state: bool,
    // The `+0xe0` preset this frame's maneuver loads, which scales the turn's
    // ramp and its clamp.
    turn_gain: f32,
    // The `+0xdc` that comes with that gain: how far the board may bank. The
    // two are written as a pair, so a held modifier changes both.
    lean_max: f32,
    // Where a measuring run accumulates what it wants to know. `None` in play.
    mut watch: Option<&mut Watch>,
    // Whether he is lying on the board. **Not** the same as `paddling`, which
    // is this project's "thrust is allowed" and is true while riding as well:
    // the engine's paddle regime is board mode 4, which is prone only, and
    // using the wider flag for it put a prone board's five-times grip on
    // every ride and took the median speed to 3.77.
    prone: bool,
    // Whether the player is asking for an air: a held trick modifier. See
    // the launch below for why the climb alone does not throw him.
    asked_to_launch: bool,
) -> Option<Wipeout> {
    use ksps_formats::rider;

    // Two states take the controls away, and both were set last frame.
    //
    // `0x57`, the pre-launch, calls `FUN_004aefb0(4, 0, dt, 4.5)` on entry --
    // a turn of amount zero, which zeroes the rate -- and never steers again;
    // `0x11`, the landing, calls the same thing on **every** frame it holds.
    // Neither accepts thrust. So a hop off the lip and the landing that
    // follows it are both out of the rider's hands, which is a third of a
    // second each where the board does what the wave left it doing.
    // The grab rail, from the preset pair it loads. Maneuver codes 4 and 5
    // are the only ones that take a three-degree bank with a gain of 12, so
    // the pair names them without needing the code carried separately.
    let rail = lean_max <= 3.0 && turn_gain >= 12.0;
    let no_control = surfer.prelaunch || surfer.landing > 0.0;
    let thrust = if no_control { 0.0 } else { thrust };
    let steering = steering && !no_control;
    let steer = if no_control { 0.0 } else { steer };

    // 1. Thrust, which the engine gates on the rider's state: a surfer who
    // is up and riding is not accelerating by pushing. The ceiling stands in
    // for the rest of what the engine does -- see `Handling::top_speed`.
    // Pushing gets you going; it does not get you fast. The engine pins the
    // momentum's component along the steering direction at 4.0 -- the whole
    // speed limit it has -- so working the board can only ever supply a part
    // of a rider's speed and the wave has to supply the rest. Without a bound
    // here a player who simply holds the button sits at the ceiling for ever,
    // which is both a cheat and nothing like the recordings, whose median is
    // 8.7 to 10.4.
    if paddling && surfer.vel.length() < PUMP_CEILING {
        let pointing = Vec2::new(surfer.heading.cos(), surfer.heading.sin());
        surfer.vel += pointing * rider::ACCEL_PER_UNIT * thrust * dt;
    }
    surfer.speed = surfer.vel.length();
    surfer.speed = surfer.speed.clamp(-handling.top_speed, handling.top_speed);

    // 2. Turn, gated on speed through the engine's own gain.
    //
    // `Turn::step` keeps the engine's own state — the rate at `+0xa6c` in
    // degrees a second and the accumulated angle at `+0xa58` — and returns the
    // angle in radians, already scaled by `dt`. The rate ramps from rest and
    // snaps to the proportional expression once it is turning hard, so the
    // state has to persist between frames rather than be recomputed.
    let yawed = if surfer.airborne {
        // In the air the engine uses a different formula entirely -- state
        // 0x12's spin, which ramps far harder and clamps far higher. Being
        // unable to steer at all in the air is not what the recordings do:
        // their fastest turns happen there.
        surfer.turn.spin(rider::TURN_GAIN_FIELD, steer, dt)
    } else {
        // The 1.3x bonus is gated on the zone, which can now be asked for:
        // the engine applies it on the crest and the upper shoulder, zones 5,
        // 0xb and 0xc. Until the zones were read this flag was always false
        // and the bonus unreachable.
        // The maneuver's own `+0xe0`, not the initialiser's 11.0. Riding is
        // maneuver code 1 and carries 6.0, paddling is 0x14 and carries 5.0,
        // and a held modifier loads a different preset again -- which is what
        // `gain_field` is handed in as. Using 11.0 made the board turn 1.8
        // times too fast at full stick, because the clamp is
        // `21 * gain * (+0xe0)`.
        let gain_field = if prone {
            rider::TURN_GAIN_PADDLING
        } else {
            turn_gain
        };
        // **The sign goes in `dir`, not in the amount.** The engine calls
        // `FUN_004aefb0(dir, |amount|, ...)` with `dir` 4 or 5 and negates by
        // `dir == 4`; two of its branches produce an unsigned rate that only
        // `dir` can orient, and the overspin path forces `+100` outright.
        // Passing the signed amount with `dir` left at 0 therefore turned the
        // board one way whichever way the stick went, as soon as the
        // accumulated turn passed 8.2 radians -- which it did within a few
        // seconds, because `dir` never changing also meant the accumulation
        // never reset.
        let amount = if steering { steer } else { 0.0 };
        let dir = if amount < 0.0 { 4 } else { 5 };
        surfer.turn.step(
            gain_field,
            // The magnitude: the sign is already in `steer`, which the
            // caller has multiplied by `Handling::turn_hand`.
            handling.turn_factor.abs(),
            surfer.speed,
            amount.abs(),
            dt,
            false,
            turns_tighter(sample.zone(surfer.x, surfer.row)),
            dir,
            0,
        )
    };
    surfer.heading += yawed;

    // 3. The forces, as the engine's rider update builds them.
    //
    // Mass is exactly 1.0 -- the constructor at 0x4efcf0 sets both mass and
    // inverse mass to 1.0 -- so momentum and velocity are the same number and
    // a force is an acceleration.
    //
    // ```text
    // vrel = v - (0.5*W.x, W.y, W.z)          // W = water velocity, +0x9e8
    // h    = R_body * localdir(+0xf8)          // and +0xf8 is (0, 0, 1)
    // F += |n.y * -g| * n                      // normal support, if Y.n > 0
    // F += (0, -g, 0)                          // gravity
    // F += -4.0  * m74 * (vrel - (vrel.h)h)    // the fin, lateral only
    // F += -0.1  * m60 * vrel                  // linear drag, all of it
    // F += k * (+0x18) * h                     // thrust -- but +0x18 is 0
    // F *= stat                                // about 0.85 to 1.0
    // p += F * dt
    // ```
    //
    // Three of those are new here and each replaces an invention:
    //
    // The **support force** cancels gravity's component along the surface
    // normal, so what is left of gravity is its in-plane part. That is the
    // slope term this project had been applying as a share (`SLIDE`) of `g`
    // along the board, and it is the reason a rider accelerates down a face
    // without being dragged through it.
    //
    // The **linear drag** on the whole of `vrel` is the dissipation this model
    // never had. Its absence is why the median speed ran half again above the
    // recordings whatever else was tuned.
    //
    // And because the drag acts on velocity *relative to the water*, it pulls
    // a rider towards the water's own velocity. That is the carry -- as a
    // force, not as the attractor towards 0.70 of the wave's speed that this
    // project had fitted to the recordings.
    {
        // Where the wave says he is, which gates most of what follows.
        let zone = sample.zone(surfer.x, surfer.row);
        let pointing = Vec2::new(surfer.heading.cos(), surfer.heading.sin());
        // The water he is moving through, which the solver writes:
        //
        // ```text
        // W.x   = -948cc8  = -(+-SpeedX)        // +-12 at Bells, by mirror
        // W.y,z = 948cac * (Y', Z') / s'(u)     // SpeedZ = -7 along the
        //                                       // profile's own tangent
        // ```
        //
        // where `s(u)` is each profile point's **rest** z, so the across part
        // is the surface tangent scaled by how far the profile is stretched or
        // compressed against its rest spacing. At rest that ratio is one and
        // the across flow is simply SpeedZ.
        //
        // Two things this had wrong. The along-crest part was
        // `|(SpeedX, SpeedZ)| * 0.5` = 6.95, where it should be
        // `0.5 * SpeedX` = 6.0 -- the 0.5 applies to **x alone**, from
        // `vrel.x += 0.5*W.x` after `vrel = v - W`. And the across part was
        // **zero**, so the water had no flow across the face at all, when it
        // runs at about SpeedZ. That is the flow a rider's fin works against
        // when he holds a line up or down the wave.
        //
        // The rest-spacing ratio is not reproduced: it needs the spline
        // through each point's rest z, which this project does not fit. At
        // rest it is one, and on Bells' face it runs from about one to three,
        // so the across flow here is an underestimate where the profile is
        // most compressed -- near the lip.
        // **The across-profile flow is deliberately left out**, and that is
        // worth stating plainly because it is a term the solver definitely
        // writes.
        //
        // Three shapes for it were tried and each measurably broke the ride:
        // a constant -7 in world z took the rider into the trough and left
        // him off the face 76% of a ride; a constant +7 jammed him under the
        // lip until a forty-five second ride walked 7672 units of path
        // against the recordings' 669; and taking the direction from the
        // profile's tangent with a magnitude of 7 pinned him high on the
        // face at a median height of 4.40 and walked 7257.
        //
        // The reason is the factor none of them has. The real flow is
        // `SpeedZ * (Y', Z') / s'(u)`, where `s(u)` is a spline through each
        // profile point's **rest** z -- its position in the unbroken
        // cross-section -- so the magnitude is scaled by how far the profile
        // has been stretched or compressed against its rest spacing, which on
        // Bells' face runs from about one to three. This project does not fit
        // that spline, so the scale is unavailable, and a flow of the right
        // direction with the wrong magnitude is worse here than none: it is
        // multiplied by the fin's 4.0 and fights everything else.
        //
        // **The spline is now fitted, so the flow is back.**
        //
        // `s(u)` is the resting cross-section, which this project does have --
        // the profile with both oscillators neutral -- so `s'(u)` is a
        // difference of two rest points and the scale is available after all.
        // `WaveSample::across_flow` does it.
        //
        // The three failed attempts above are also no longer evidence against
        // it. Every one of them was measured while `Surface::zone` was being
        // handed a world x where it wanted a column index, so the rider was
        // in the wrong zone and therefore the wrong force regime for the
        // whole of each run. Those numbers say nothing about this term.
        //
        // The along-crest part is `0.5 * SpeedX`: the engine forms
        // `vrel = p - current` and then adds `0.5 * current.x` back on x
        // (`DAT_0062e3b4`), which halves the current on that axis alone.
        // **And it is still not applied**, on a measurement that is now
        // known to be sound. `demozones` runs the viewer's own off-the-face
        // test over the recordings: the tallest water anywhere in the
        // cross-section at the rider's x, against the same 0.6 threshold.
        // Real riders fail it **0.0% of the time**. Ours, with this flow in,
        // fail it 44.4% -- against 9.1% without. It carries him down the line
        // past where the wave is tall enough to ride, and the zone
        // distribution looking closer with it in is the right zone numbers at
        // the wrong end of them: those zones span columns 9 to 14, the
        // recordings sit at the tall end and we end up at the short one.
        //
        // So the shape is recovered, the spline is fitted, and the sign and
        // bound are settled -- but something still carries him too far along
        // the crest, and until that is found this makes it worse. The term is
        // `sample.across_flow(surfer.x, surfer.row, -wave_across)` when it is
        // wanted.
        // The water the rider is dragged toward. `FUN_005c0cd0` with bit 5
        // set gives it as `x = -0x948cc8` with the across part `0x948cac`
        // carried along the cross-section tangent, and the engine then forms
        // `vrel = p - W` with `+0.5 * W.x` added back on x -- so the x half
        // is halved and the across part is not.
        // **Correctly formed at last, and still out.** The surface query
        // gives the across part as `0x948cac` -- the eased `SpeedZ` in world
        // units -- carried along the cross-section tangent, with no
        // `1 / s'(u)`: that divisor belongs to `FUN_005c1db0`, which moves a
        // *floating object* in grid coordinates and needs `dz/ds` to turn a
        // world velocity into a rate in rows. `WaveSample::across_flow` now
        // does exactly that, and `wave_across` is eased by phase rather than
        // taken raw from the table.
        //
        // It halves the off-the-face share -- 8.4% without it, 4.2% with,
        // against the recordings' 0.0% -- and at half magnitude reaches 1.9%,
        // the best this project has measured. It also flattens the ride: the
        // path turn's median falls from 45.6, inside the recordings' 26 to
        // 72, to 18.4, and the path radius goes from 8.49 to 15.69 against
        // their 4 to 7. Lowering the pilot's commit threshold does not
        // recover it, so it is the flow dominating his velocity rather than
        // the pilot steering less.
        //
        // Something about how this interacts with the fin is still wrong: a
        // current the engine applies does not flatten the engine's riders.
        // Left out while the turning is the better-evidenced measure, with
        // the term one call away.
        //
        // **In now, measured against the real game.** Every finding above
        // was made with the board turning the wrong way for the stick and
        // against a pilot, not against the real rider. Replaying the real
        // game's inputs at Sebastian (six rides, `KSPS_REPLAY_RESEED=02>4a`):
        // the real rider stands up being carried up the face at 7 units a
        // second with his nose pointing down it, and keeps that speed; with
        // no across flow ours lost it within half a second (speed 2.3
        // against 5.6 in the first 1.5 s of coasting), and the rides parted
        // by 5 units at a median 1.66 s. With the flow, as the z part of
        // `wave_across` along the cross-section's tangent (`across_flow`),
        // the coasting speed is 5.63 against 5.62, the board slip 14.8
        // degrees against 14.5, and the 5-unit parting comes at a median
        // 4.55 s. Taken as the whole of `wave_across` along the arc instead
        // it parts at 4.35 s and throws more riders over the back.
        //
        // The sign is the real water's: the real game's wiped-out rider
        // floats at (5.50, 0, +5.00) in the grid at Sebastian, where SpeedZ
        // is -5.0, and the demos' prone riders drift at +7 in z on Bells.
        // And the along-crest part runs at +SpeedX on a right-breaking wave
        // (see `wave_along` in `main.rs`): a rider who stands up and touches
        // nothing drifts +x at half of it, 2.7-2.8 units a second.
        let water = Vec2::new(
            wave_along * 0.5,
            sample.across_flow(surfer.x, surfer.row, wave_across),
        );
        let vrel = surfer.vel - water;

        let mut force = Vec2::ZERO;

        // Gravity, and the support force that cancels the part of it along
        // the **board's** up -- which is not the surface normal.
        //
        // The rider update rebuilds the board's frame every grounded frame
        // (0x4b4231..0x4b4b18) and its up vector is only **halfway** to the
        // water's:
        //
        // ```text
        // f   = max(0.5, |roll| / a70)        // 0.5 in ordinary riding
        // upB = f*n + (1 - f)*Y               // half normal, half vertical
        // right = normalize(upB x fwd);  up = fwd x right
        // ```
        //
        // and the support is `F += |U.y * -g| * U` with that `U`, gated on
        // `n.y > 0`. So what is left of gravity is the tangent to a plane
        // tilted half as far as the water is: the pull down a face goes as
        // about `g*sin(theta/2)` rather than `g*sin(theta)`. A board planes;
        // it does not lie on the slope. This project's `PLANE` lerp was
        // guessing at the same thing for the board's *appearance* at 0.45,
        // and the figure is 0.5 and belongs in the physics too.
        let n = surfer.up.normalize_or(Vec3::Y);
        let board_up = (n * BOARD_PLANE + Vec3::Y * (1.0 - BOARD_PLANE))
            .normalize_or(Vec3::Y);
        let g = rider::HEIGHT_FOR_SPEED;
        let mut spatial = Vec3::new(0.0, -g, 0.0);
        if n.y > 0.0 {
            spatial += board_up * (board_up.y * -g).abs();
        }
        {
            let dir = surfer.vel.normalize_or_zero();
            let term = Vec2::new(spatial.x, spatial.z);
            if let Some(w) = watch.as_deref_mut() {
                w.w_gravity += term.dot(dir) * dt;
            }
        }
        force += Vec2::new(spatial.x, spatial.z);

        // Pushed shoreward off the flats. `F += 5*Z` when the zone is 4 or
        // 0xE -- the strip off the grid's front edge and the flat trough in
        // front of the wave -- in board modes 2 and 5 (`DAT_00668330` = 5).
        // World Z runs shoreward, so a rider who has ended up in front of the
        // wave is moved towards it rather than left sitting there. Otherwise,
        // when the board is very nearly flat (`R.up . Y > 0.966`), a single
        // unit of the same push applies.
        if matches!(zone, 4 | 14) {
            force += Vec2::new(0.0, FLATS_PUSH);
        }
        // The engine has a second, one-unit version of that push for when the
        // board is very nearly flat (`R.up . Y > 0.966`, `DAT_00633670`), and
        // it is **deliberately not implemented**. Its gate is the body
        // orientation's up row, orthonormalised against the board's forward
        // direction, which this model does not reproduce: the half-way vector
        // above is far closer to vertical, so gating on it fired the push
        // almost every frame (speed p90 27.75, max 42.00), and gating on the
        // water's own normal instead fired it all through the trough (p50
        // 17.67, max 47.23, with the rider sitting a unit lower). Both are
        // worse than leaving a known term out, and putting it in on a gate
        // this model gets wrong is not porting it.

        // The fin: the part of his motion through the water that is not along
        // the board. Clamped as the engine clamps it, so a frame cannot
        // over-correct.
        // The zone the wave itself declares he is on decides how much the
        // board bites. The engine drops both multipliers to 0.22 on the
        // pocket face and the broken-out end, and while paddling.
        // What the board bites with. The engine's `m74` and `m60`:
        //
        // ```text
        // state 7 (the paddle stroke): 0      -- no fin, no drag at all
        // paddle mode (s34 == 4):      5*b    -- b = 2 in the loose zones
        // zones 9 and 0xa:             0.22
        // a68 in {4,5} (grab rails):   0.22, the fin only
        // otherwise:                   1.0, with the drag's shoulder ramp
        // ```
        //
        // Paddling makes a board **stiffer**, not looser: five times the grip
        // holds it straight while a rider is prone. This had been giving it
        // the 0.22 of the pocket face instead, which is a twentieth of that,
        // so a paddling board skated when it should have tracked.
        let stroking = prone && thrust.abs() > 0.0;
        let grip = if stroking {
            0.0
        } else if prone {
            PADDLE_GRIP * if skates(zone) { 2.0 } else { 1.0 }
        } else if skates(zone) {
            FIN_LATERAL_PADDLING
        } else if rail {
            // **The grab rail lets the board slip.**
            //
            // `FUN_004b2480`'s grip chain at `0x4b34f2` takes a branch for
            // maneuver codes 4 and 5 that writes `0x3e6147ae` -- 0.22 -- into
            // the lateral coefficient and leaves the linear one at 1.0, and
            // skips the positional drag term with it. So the fin's damping
            // falls from 4.0 a second to 0.88 and nothing re-aims the velocity
            // at the heading: the board pivots and keeps going where it was
            // going.
            //
            // That is why a grab carve does not cost a rider his speed, and
            // why switching only the turn gain to the rail's 12 made this
            // model scrub itself to a halt -- the board pivoted at 378 degrees
            // a second into a fin still biting at full strength.
            //
            // It comes *after* the loose zones in the engine's chain, so a
            // rail turn in zone 9 or 0xa gets the zone's 0.22 on both
            // coefficients rather than this one on the fin alone.
            FIN_LATERAL_PADDLING
        } else {
            1.0
        };
        // **On the lip, the water drives him and his own motion drops out.**
        //
        // Zone 7 -- the lip's top -- takes a separate regime at 0x4b363e, and
        // it is the reason a rider does not sit up there:
        //
        // ```text
        // Wv  = 0.6 * W                     // DAT_0062e478
        // fin = -4 * (Wv - (Wv.h)h)         // the WATER's velocity, not his
        // G_t = (0,-g,0) - (U.y*-g)*U       // gravity's tangent to the board
        // if G_t . Z > 0: F -= 2*G_t        // reversed outright
        // if p.z > 0: p.z = 0               // momentum pinned non-positive
        // F  += fin - 0.1*Wv - 2.5*sgn*h
        // ```
        //
        // So the fin and the drag stop resisting him and start pushing him:
        // they act on the water's velocity alone, gravity's along-wave
        // component is turned around, and his momentum cannot carry him
        // further along +z. Without any of it he was in the ordinary regime
        // on the lip, where nothing at all takes him off it.
        // The board physics takes one branch for **either** `0x57` or zone 7
        // -- the water's velocity at 0.6, gravity's along-wave component
        // turned around, and the across-wave momentum held at zero or less.
        // So the pre-launch runs it too, which is the same arithmetic the
        // state does by itself and is why its own clamp is not repeated here.
        let on_the_lip = zone == ZONE_LIP_TOP || surfer.prelaunch;
        let against = if on_the_lip { water * LIP_WATER } else { vrel };
        if on_the_lip {
            // Gravity's tangent, reversed where it runs along the wave.
            let tangent = Vec2::new(spatial.x, spatial.z);
            if tangent.y > 0.0 {
                force -= tangent * 2.0;
            }
            if surfer.vel.y > 0.0 {
                surfer.vel.y = 0.0;
            }
        }
        let lateral = against - pointing * against.dot(pointing);
        let bite = if on_the_lip { 1.0 } else { grip };
        {
            let dir = surfer.vel.normalize_or_zero();
            let term = -(lateral * FIN * bite.min(0.95 / (FIN * dt.max(1e-4))));
            if let Some(w) = watch.as_deref_mut() {
                w.w_fin += term.dot(dir) * dt;
            }
        }
        force -= lateral * FIN * bite.min(0.95 / (FIN * dt.max(1e-4)));

        // Linear drag on all of it, with the same style of clamp -- and the
        // brake that rises along the end of the shoulder.
        //
        // The engine ramps `m60` from 1 to sixteen as a rider runs past the
        // shoulder's crest line: where `d = (pos - P1b) . a > 0`,
        //
        // ```text
        // m60 = 1 + 15 * d / ((P1d - P1b) . a)        // 15 at DAT_006682b4
        // ```
        //
        // with `P1b` and `P1d` the marker records at grid columns 11.8 and
        // 13, row 9, and `a` the horizontal direction from the record at
        // column 11 to the one at column 13 -- along the lip towards the
        // shoulder's end. So the far end of a wave brakes hard, which is what
        // stops a rider who keeps running down the line from accelerating
        // without limit. Without it the carve thrust had nothing to balance
        // it at the end of the crest and a scripted ride reached 60 units a
        // second against the recordings' 30.
        let brake = shoulder_brake(sample, surfer.at);
        let slow = if on_the_lip {
            1.0
        } else if prone {
            grip
        } else if rail {
            // The rail cuts the fin and not the drag: `cLin` stays at 1.0 and
            // the positional term is skipped, which is what `brake` stands in
            // for here.
            1.0
        } else {
            grip * brake
        };
        if let Some(w) = watch.as_deref_mut() {
            w.drag_sum += slow;
            w.drag_frames += 1;
            if slow > 1.1 {
                w.drag_engaged += 1;
            }
        }
        {
            let dir = surfer.vel.normalize_or_zero();
            let term = -(against * DRAG * slow.min(0.95 / (DRAG * dt.max(1e-4))));
            if let Some(w) = watch.as_deref_mut() {
                w.w_drag += term.dot(dir) * dt;
            }
        }
        force -= against * DRAG * slow.min(0.95 / (DRAG * dt.max(1e-4)));

        // The up/down axis as a brake and a push along the board.
        //
        // `F -= 2.5 * sign(axis 0xcc) * h` (`DAT_006682ac` = 2.5), and it is
        // zeroed when the board points upward (`Y . h > 0`) or while
        // paddling. So the stick's other axis does something only when the
        // nose is down the face: it is how a rider checks his drop or drives
        // it harder, and this project had no such control at all.
        // Gated on the **board's** forward, which has a vertical component.
        // `h = R*(0,0,1)` in the engine, and the gate is `Y . h <= 0`: the
        // nose below horizontal. This used to test a purely horizontal
        // heading, whose dot with Y is always exactly zero, so the gate
        // always passed and the brake applied whatever the board was doing.
        let nose = {
            let flat = Vec3::new(pointing.x, 0.0, pointing.y);
            (flat - n * flat.dot(n)).normalize_or(flat)
        };
        if !prone && nose.y <= 0.0 {
            let sgn = if thrust > 0.1 {
                1.0
            } else if thrust < -0.1 {
                -1.0
            } else {
                0.0
            };
            force -= pointing * (NOSE_PUSH * sgn);
        }

        // Thrust along the board -- and a carve is what supplies it.
        //
        // `Ctl+0x18` is zeroed at the top of every surfer pass (0x4d7339),
        // which is why it first read as always zero, but the riding states
        // rewrite it in the same frame. It is `factor * (Ctl+0x04)` with
        // `Ctl+0x04` = 17.0 (set at 0x4adb62), and the factor is 0.5 in the
        // carve states 0x1c and 0x3d and the crouch states 0x23, 0x1d and
        // 0x3e. So **carving accelerates a rider**: 8.5 units a second
        // squared along his board, with no separate input for it.
        //
        // That is the pump of the actual game, and it is why a rider who only
        // held a line had nothing driving him.
        // Gated on the rider being *in* a carve, not on the stick being
        // deflected. The engine's factor belongs to the carve animation
        // states 0x1c and 0x3d, which are entered and left through the state
        // machine; keying it on the stick alone made it continuous, because a
        // pilot holding a line holds the stick, and that was worth a median
        // speed of 17.81 and a maximum of 50.04.
        // **The carve drives him only on the frames the state holds.**
        //
        // This is the mechanism behind the riding loop, and the loop is most
        // of what the game feels like: across three demos the heaviest
        // transitions in the whole corpus are 0x1c -> 0x32 (250),
        // 0x32 -> 0x3d (253) and 0x3d -> 0x32 (289). It is not a timer and
        // not an animation ending. Each frame in a carve the rider stays put
        // only if the stick bucket still has the same sign, the button class
        // has not changed, **and the lean step is still the one the clip was
        // picked at** (`0x4d3c9b`..`0x4d3d6f`). Any of those failing drops him
        // to 0x32, which ends the frame; the next frame picks a fresh clip and
        // re-enters the carve.
        //
        // The thrust at `FUN_004d4730` runs only on the frames that hold, and
        // the dispatcher zeroes `board+0x18` on every pass (`0x4d7339`), so a
        // lean that is still moving drives the board on fewer frames than one
        // that has settled. Rolling into a turn is therefore slower than
        // holding it -- the lean passes about eight of its nine steps in
        // `ln 9 / 4.5` of a second, so roughly eight frames of the first half
        // second are spent re-picking -- and a reversal, which runs the lean
        // back through every step and changes sign, drives him hardly at all.
        // That is the difference between a carve and a scrub, and it came out
        // of the engine rather than being chosen here.
        // Signed, as the engine's is: the target at `0x4b4c36` is
        // `+/-|stick| * dc * pi/180` and the sign comes from the turn's own
        // direction, so a reversal drags the lean through zero rather than
        // jumping it.
        let most = if lean_max > 0.0 { lean_max } else { LEAN_MAX };
        let target = steer.clamp(-1.0, 1.0) * most;
        surfer.lean += (target - surfer.lean) * (dt * LEAN_RATE).min(1.0);
        let step = ((LEAN_STEPS * surfer.lean / most) as i32).clamp(-9, 9);
        let bucket = match steer.abs() {
            s if s == 0.0 => 0,
            s if s < STICK_BUCKETS[0] => 1,
            s if s < STICK_BUCKETS[1] => 2,
            _ => 3,
        } * steer.signum() as i32;
        let held = step == surfer.lean_step && bucket == surfer.bucket && bucket != 0;
        surfer.lean_step = step;
        surfer.bucket = bucket;
        let carving = carve_state && steer.abs() > CARVE_BUCKET && held;
        if let Some(w) = watch.as_deref_mut() {
            w.riding += 1;
            if carving {
                w.carving += 1;
            } else if carve_state && steer.abs() > CARVE_BUCKET {
                w.carve_withheld += 1;
            }
            if no_control {
                w.no_control += 1;
            }
        }
        if carving {
            // Multiplied by `k`, which the engine raises in the loose zones:
            // `k = 1.0` normally, and 3.0 -- or 4.5 when the maneuver is 0xf
            // -- in zones 9 and 0xa (`DAT_0066831c` and `DAT_00668318`). Those
            // are the pocket face and the broken-out end, which is where a
            // rider spends a ride, so a carve there drives three times as
            // hard. This had been applying the bare 8.5 everywhere.
            let k = if skates(zone) { THRUST_LOOSE } else { 1.0 };
        {
            let dir = surfer.vel.normalize_or_zero();
            let term = pointing * (CARVE_THRUST * k);
            if let Some(w) = watch.as_deref_mut() {
                w.w_thrust += term.dot(dir) * dt;
            }
        }
            force += pointing * (CARVE_THRUST * k);
        }
        // The paddle out, which is its own regime rather than a thrust.
        //
        // In state 7 the engine turns the fin and the drag **off** and drives
        // the board along its own forward, pinning the along-board speed at
        // 4:
        //
        // ```text
        // m74 = m60 = 0
        // p += 4*h*dt                      // DAT_006682bc
        // if p.h > 4: p += (4 - p.h)*h     // DAT_006682b8
        // ```
        //
        // So paddling is a fixed-speed crawl along the board, not an
        // accelerating push, and it cannot be paddled faster than 4 units a
        // second however long the button is held.
        if stroking {
            surfer.vel += pointing * (PADDLE_DRIVE * dt);
            let along = surfer.vel.dot(pointing);
            if along > PADDLE_SPEED {
                surfer.vel += pointing * (PADDLE_SPEED - along);
            }
        }

        // Every force is scaled by the board-and-surfer SPEED stat before it
        // is integrated: `F *= stat[1] * DAT_00668328 * (beach column 18)` at
        // 0x4b3c81, with
        //
        // ```text
        // stat[1] = 0.85 + 0.15 * (board.speed + surfer.speed) / 30
        // ```
        //
        // filled by `FUN_004cb740` from the surfer's `SURFERDATA` column 12
        // and the board's hard-coded rating in `FUN_0042e670`. Over every
        // shipped surfer and board it runs 0.915 to 0.97 -- about three per
        // cent either way -- so it matters less than its reach suggests, but
        // it is a real multiplier and this had none.
        surfer.vel += force * FORCE_SCALE * dt;

        // The engine turns momentum into the surface plane every frame on the
        // water -- take the speed, remove the component along the normal,
        // renormalise, give the speed back -- and that step is **not ported
        // here**, deliberately.
        //
        // It operates on a real three-dimensional momentum. This model carries
        // a horizontal velocity and derives the vertical from the surface it
        // is following, so building a 3-vector out of the two and rescaling
        // the horizontal remainder to its length converts vertical speed into
        // horizontal speed. On a steep face the derived vertical is large, so
        // pointing up the face sent the rider shooting backwards at a speed
        // that came out of nowhere. The constraint is already carried by the
        // projection of his position onto the cross-section; the velocity
        // does not need it in a model where the vertical is not free.

        surfer.speed = surfer.vel.length();
        if surfer.speed > 0.05 {
            surfer.travel = surfer.vel.y.atan2(surfer.vel.x);
        }
        if surfer.speed.abs() > 1.0 {
            surfer.facing = if surfer.heading.cos() < 0.0 { -1.0 } else { 1.0 };
        }
    }

    // Where he was, before the move: the exchange below is paid on what he
    // actually gained or lost in height.
    let was_y = surfer.at.y;
    // Kept, and unused: the only reader was the surface-jump launch, which
    // the engine does not have. The slope dot itself is right and is what a
    // relaunched version of the lip would want.
    let _climb;
    {
        let here = sample.height_at(surfer.at.x, surfer.at.z).0;
        let step = 1.0;
        let dzdx = (sample.height_at(surfer.at.x + step, surfer.at.z).0
            - sample.height_at(surfer.at.x - step, surfer.at.z).0)
            / (2.0 * step);
        let dzdz = (sample.height_at(surfer.at.x, surfer.at.z + step).0
            - sample.height_at(surfer.at.x, surfer.at.z - step).0)
            / (2.0 * step);
        let _ = here;
        // Downhill is the negative gradient, and the acceleration along it is
        // g times the slope -- the plain result for a body on an incline.
        let downhill = Vec2::new(-dzdx, -dzdz);
        // Not the whole of gravity. A rider at the speeds the recordings
        // hold -- a median of 9 to 10 units a second -- cannot climb three
        // units of Bells' face against 23.6 units a second squared: that
        // takes 11.9 before he starts. The recorded riders climb it all ride
        // long, so the engine is not making them fall down the face. It rails
        // them across it, which is what `FUN_005c22b0` does when it replaces
        // the solved point with the marker line's. What is left here is a
        // drift, so the water still leans on a rider without taking him off
        // the wave.
        // Gravity, split along the board and across it. A surfboard has
        // fins: it resists being pushed sideways and resists nothing at all
        // along its length. So the whole of `g` drives him down the face when
        // he points down it -- which is where the speed in a ride comes from,
        // a 5.8-unit drop at Bells being worth 16.5 units a second -- while
        // across the board only a drift gets through, which is what stops the
        // face dumping him into the trough however he is pointed.
        //
        // Holding the whole of gravity back to a drift left him no energy
        // source at all: the pump's ceiling of 13 became his top speed, and
        // the recordings reach 30.
        // Only the sideways drift. Gravity does **not** resist a rider's
        // climb here, and that is not a simplification -- it is what the
        // engine does and what the recordings require.
        //
        // The engine assigns the rider's position to the solved wave point
        // rather than integrating it against a force, and what the recordings
        // show is the *energy* exchange that follows from being carried over
        // a shape: `d(v^2/2) = -g dh` with `g` = 23.6, measured over 2,634
        // steps. Those are different claims. Integrating `g` down the face
        // makes climbing three units cost 11.9 units a second before a rider
        // starts, so a rider at the recorded median of 9 to 10 can never get
        // up the face at all -- and the recorded riders reach eleven units of
        // height. Paying for the climb *after* it, out of speed, is what lets
        // them.
        //
        // So he climbs where he points, and the exchange below bills him.
        let accel = downhill * rider::HEIGHT_FOR_SPEED;
        let pointing = Vec2::new(surfer.heading.cos(), surfer.heading.sin());
        let sideways = accel - pointing * accel.dot(pointing);
        surfer.vel += sideways * SLIDE * dt;
        // How fast his own motion is taking him up the water, which is what
        // he leaves the lip with. Not the same thing as how fast the surface
        // is rising under him.
        _climb = surfer.vel.dot(Vec2::new(dzdx, dzdz));
    }

    // The board turns the velocity it has. Grip rises with speed: a board
    // moving slowly skates and a board with speed bites.
    //
    // This rotation stands in for what the engine does to move a rider at
    // all -- turning aims a wave query and the board springs to where it
    // lands, so steering is the only thing that moves him -- and two attempts
    // to make it cost energy both measured worse:
    //
    // - Removing it entirely, leaving only the recovered fin force, collapses
    //   the ride. He holds a straight line and covers nine units across the
    //   face against the recordings' twenty-nine, because the fin does not
    //   aim him anywhere.
    // - Keeping only the **projection** of the old velocity onto the new
    //   direction -- the same quantity the fin's `-4.0 * (vrel - (vrel.h)h)`
    //   removes -- restores the across-face range to twenty-nine but takes
    //   the path turn's median to 7.70 against their 26 to 72, and barely
    //   moves the speed: 12.94 against 13.21.
    //
    // So the 26% overspeed is not this handing back what the fin takes,
    // which was the hypothesis. The drag is not the cause either: measured,
    // its coefficient averages 5.55 and the positional term lifts it above
    // one on 52% of frames, which is the engine's `1 + 15 * s` working.
    {
        let speed = surfer.vel.length();
        if speed > 0.01 {
            let pointing = Vec2::new(surfer.heading.cos(), surfer.heading.sin());
            let grip = (GRIP * (0.3 + speed / 12.0)).min(1.0 / dt.max(1e-4));
            let turned = surfer
                .vel
                .lerp(pointing * speed, (dt * grip).min(1.0));
            // What the board scrubs off sliding sideways.
            let drift = (turned.normalize_or_zero().dot(pointing)).clamp(-1.0, 1.0);
            let slip = (1.0 - drift.abs()).clamp(0.0, 1.0);
            let kept = (1.0 - slip * SCRUB * dt).clamp(0.0, 1.0);
            let scale = if speed * kept < CARVE_FLOOR {
                (CARVE_FLOOR / speed).min(1.0)
            } else {
                kept
            };
            surfer.vel = turned.normalize_or_zero() * speed * scale;
        }
        surfer.speed = surfer.vel.length();
        if surfer.speed > 0.05 {
            surfer.travel = surfer.vel.y.atan2(surfer.vel.x);
        }
    }

    // Move through the world; the water says how high that is.
    //
    // The engine reads the wave as a height field -- `FUN_005c25d0` writes
    // the water's height at the rider's own (x, z) straight back into his
    // position -- so he is not parametrised by anything and no rule is needed
    // about where he sits across the face. He goes where he is going, and the
    // wave answers.
    let rows = sample.rows();
    if !surfer.placed {
        surfer.at = sample.at(surfer.x, rows * 0.5);
        surfer.placed = true;
    }
    // Along the crest with x, and **along the water** with the across-wave
    // part. Pushing it straight through in z and letting the projection sort
    // it out loses most of the climb on a steep face: see
    // `WaveSample::across_tangent`. In the air there is no surface to run
    // along, so the velocity is taken as it is.
    let moved = if surfer.airborne {
        surfer.at + Vec3::new(surfer.vel.x, 0.0, surfer.vel.y) * dt
    } else {
        let across = sample.across_tangent(surfer.x, surfer.row);
        surfer.at
            + Vec3::new(surfer.vel.x * dt, 0.0, 0.0)
            + Vec3::new(0.0, across.y, across.x) * (surfer.vel.y * dt)
    };

    // Held to the stretch of crest the wave occupies. The sheet it sits on is
    // far wider, and sailing off the wave onto flat water is not a ride.
    // `KSPS_NO_SECTION_CLAMP=1` lifts this hold, for measurement only: the
    // section is this viewer's own rule (see `standing_section`), and while
    // the wave is building it excludes the stretch of crest the real game's
    // riders take off on, so a replay seeded there is moved along the crest
    // by 16 units on its first step and nothing after it can be compared.
    let (b4, b8) = if no_section_clamp() {
        (f32::MIN, f32::MAX)
    } else {
        standing_section(sample)
    };
    let x = moved.x.clamp(b4, b8);
    // And held inside the wave's own box, five units short of its edge. The
    // rider update clamps its solved position to `FUN_005c2760`'s box with a
    // margin of 5.0 before writing it to the body (0x4b4231), and without the
    // z side of that a rider could run right out to the edge of the wave
    // model in the flats -- which is what he was doing.
    let (lo, hi) = sample.arena(ARENA_MARGIN);
    let held_x = moved.x.clamp(lo.x, hi.x);
    let held_z = moved.z.clamp(lo.y, hi.y);
    // And redirected rather than stopped. Clamping the position alone leaves
    // the velocity still pointing into the boundary, so a rider arriving at
    // it diagonally presses against it and stays -- stuck in front of the
    // wave, or behind it, which is exactly what it looked like.
    //
    // The engine has a force for this instead: `FUN_004b4e50` adds up to 25
    // units (`DAT_00668348`) inward once the rider passes the marker lines
    // 0x38 and 0x39. Those markers are records filled by `FUN_005b9fd0`,
    // whose column and row are not recovered, so the magnitude cannot be
    // reproduced -- and guessing it would be the same mistake as the
    // one-unit push. What is used here instead is the engine's own
    // redirect-without-slowing pattern from `FUN_004af8d0`: drop the
    // component into the boundary and give the speed back, so he runs along
    // the edge at full pace and can steer off it.
    if (held_x - moved.x).abs() > 1e-4 || (held_z - moved.z).abs() > 1e-4 {
        let into = Vec2::new(moved.x - held_x, moved.z - held_z);
        if into.length_squared() > 1e-8 {
            let axis = into.normalize();
            let was = surfer.vel.length();
            let kept = surfer.vel - axis * surfer.vel.dot(axis);
            surfer.vel = kept.normalize_or(Vec2::new(surfer.facing, 0.0)) * was;
        }
    }
    let moved = Vec3::new(held_x, moved.y, held_z);
    let x = x.clamp(lo.x, hi.x);

    // Put back on the wave, the way the engine does it: his x is his own and
    // his y and z become the nearest point on the cross-section at that x.
    //
    // `FUN_005c0cd0` is a Newton solve for the closest point on a pair of
    // cubic splines -- one for y, one for z, over a single parameter -- and it
    // writes the query's x straight back out. So a rider is never off the
    // curve, and where he sits across the wave is wherever on that curve he
    // is nearest, not a place he can steer to freely.
    //
    // This replaces a rail, a one-sided clamp, a row window, a sheet-nearest
    // search and a rise bound, all of which were this project's own
    // inventions for a problem the engine does not have: a projected rider
    // cannot leave the surface, so nothing has to stop him.
    // **Not while he is flying.** The engine skips the surface query outright
    // in the air states -- `if st in {0x58, 0x12, 0x25}: gap = 1.05` and no
    // solve at all -- so a rider in the air keeps the position his momentum
    // gives him. Projecting him anyway snapped his across-wave position onto
    // the cross-section on every frame of every flight, which walked 2159
    // units of path in forty-five seconds against the recordings' 669.
    let (point, row, normal) = if surfer.airborne {
        (
            Vec3::new(x, moved.y, moved.z),
            surfer.row,
            surfer.up.normalize_or(Vec3::Y),
        )
    } else {
        sample.project(Vec3::new(x, moved.y, moved.z))
    };
    if !surfer.airborne && surfer.fall.is_none() {
        if let Some(w) = watch.as_deref_mut() {
            // Across-face only: what he asked the water for against what it
            // gave him, both in the (y, z) plane so the along-crest part is
            // not counted.
            w.want_across += ((moved.y - surfer.at.y).powi(2)
                + (moved.z - surfer.at.z).powi(2))
            .sqrt();
            w.kept_across += ((point.y - surfer.at.y).powi(2)
                + (point.z - surfer.at.z).powi(2))
            .sqrt();
            w.kept_y += (point.y - surfer.at.y).abs();
            w.kept_z += (point.z - surfer.at.z).abs();
        }
    }
    surfer.x = x;
    surfer.row = row;
    surfer.up = normal;
    // **No row band.** This used to hold the rider inside the longest run of
    // ridable rows at his x, clamping his row into it and redirecting his
    // velocity along it.
    //
    // The engine has nothing of the kind. A rider's place across the wave is
    // the solved point and nothing else; what the zones do is decide whether
    // he has fallen (`zone_ends_a_ride`) and which force regime he is in. The
    // band was this project's own, and because `rides` counts the lip's own
    // zones -- 7 at its top, 8 in the curl's throat -- the band ran from the
    // face up over the lip, so **the lip was inside it and the clamp held him
    // there**. That is the fourth place a rider got stuck in a mechanism of
    // this project's making rather than in anything the game does: the back
    // of the wave, the flat in front, the wave's edge and now the lip.
    //
    // What bounds him instead: the arena box above, the zone falls below, and
    // the per-zone force regimes in the water block -- which is what the
    // engine bounds him with.
    surfer.redirected = false;
    // Kept for the readout; nothing steers by it.
    surfer.off_line = 0.0;

    if surfer.speed.abs() > 1.0 {
        surfer.facing = if surfer.heading.cos() < 0.0 { -1.0 } else { 1.0 };
    }

    // 4. Where the water is under him.
    let target = point;

    // Height for speed. The engine has no gravity term, but its recordings
    // trade one for the other at a rate the demos measure, and without it a
    // rider who has stood up holds one speed for ever — nothing else in the
    // recovered model touches it once the thrust is gated off.
    //
    // In the air his speed is his own and the trade does not apply: the
    // height he gains there is bought with the vertical he launched at.
    //
    // The drop is measured over the surface **as it is now**, between where
    // he was and where he is: that is the height he climbed or dropped by his
    // own doing. Using his absolute height change instead charges him for the
    // wave rising under him, which is work the wave does and not work he
    // does, and it leaves a rider with no energy source at all -- speed fell
    // to a median of 4 against the recordings' 8.7 to 10.4.
    if surfer.placed && !paddling && !surfer.airborne {
        let was = sample.at(surfer.was.x, surfer.was.y).y;
        let drop = was - target.y;
        surfer.speed = rider::trade_height(surfer.speed, drop)
            .min(handling.top_speed);
    }
    surfer.was = Vec2::new(surfer.x, surfer.row);

    if !surfer.placed {
        surfer.at = target;
        surfer.placed = true;
    }
    // He is where he moved to, in x and z. The engine does not spring a
    // rider along the water -- it writes his height and leaves the rest of
    // his position alone -- so neither does this.
    surfer.at.x = target.x;
    surfer.at.z = target.z;

    // 5. On the water, or off it.
    //
    // A rider follows the surface only while the surface can hold him, and it
    // stops being able to the moment staying on it would need a downward
    // acceleration greater than gravity. That is the whole test, and it needs
    // no threshold: past the lip the water falls away faster than `g` and he
    // is in the air by arithmetic rather than by a rule.
    // Gravity in the air is **14.4**, not the 23.6 the recordings give for
    // the height-for-speed exchange: `DAT_0066829c` = 20 times
    // `DAT_00633678` = 0.72, which the rider update uses whenever the
    // airborne flag is set. A launch of 8.3 units a second upward is a second
    // of flight at 14.4 and only two thirds of that at 23.6, so the wrong one
    // cut every air short.
    let g = if surfer.airborne {
        rider::AIRBORNE_GRAVITY
    } else {
        rider::HEIGHT_FOR_SPEED
    };
    // The air cycle: `0x57` in, the hop, the flight, `0x11` out.
    //
    // `FUN_004cdc80` forces `0x57` from the zone alone whenever the board is
    // on the water, and `0x57` launches when the board has tipped past the
    // surface -- `-(Z . n) > 0.65` -- or the zone is one that launches on
    // arrival. There is **no re-entry guard** anywhere: the engine puts a
    // rider back into `0x57` on the next mode-2 frame after he lands, and
    // `0x11` jumps straight back into it in the same frame when the zone is
    // 7. What keeps that from running away is not a guard but the arithmetic
    // -- the hop is tiny and the landing takes all the speed.
    let here = sample.zone(surfer.x, surfer.row);
    if !surfer.airborne && surfer.landing <= 0.0 {
        // **Every frame, from the zone alone.** `FUN_004cdc80` is a test, not
        // a latch: it forces `0x57` while the zone is one of these and the
        // board is on the water, and the state machine moves on the moment it
        // is not. Setting this and leaving it set made it a latch -- a rider
        // who once touched the lip spent the rest of his ride in a state with
        // no steering and his across-wave velocity clamped, 2156 frames of
        // 2701, which read as a board that had stopped turning (swing median
        // 0.59) and a rider running along the crest at 21 units a second.
        // Climbing hard, off the upper face. The zone alone is not enough:
        // these three zones are most of a ride, so testing them on their own
        // would leave a rider permanently in a state with no steering, which
        // is the latch this was already once broken by.
        // **The climb has to gate the state, not just the launch.** Dropping
        // it and letting the engine's bank test alone fire the launch --
        // which is the faithful division, the zone window measured and the
        // trigger recovered -- deadlocks: `0x57` clamps the across-wave
        // velocity and takes the steering away, so a rider in it cannot bank,
        // and the bank test needs a banked board. It gave 1960 pre-launch
        // frames, 72.5% of the ride with no control, a best tip of 0.548
        // against the 0.65 it needs, and no launches at all.
        //
        // So the climb stays, and it is what keeps `0x57` to a frame or two.
        // **And the rider has to be driving it.** The rise this tests is the
        // water's own, which is what makes the air share come out right -- but
        // on its own it means the wave lifting a passive rider throws him into
        // the air with no input at all, which is what playing it feels like
        // and is not what the engine does. There, `0x57` is entered from the
        // zone alone but the launch out of it needs `-(Z . n) > 0.65`: a
        // *banked* board, which only a rider who is turning has. Requiring a
        // deflected stick stands in for the bank until that test works, and
        // keeps the take-off something the player does rather than something
        // that happens to him.
        //
        // **And the stick is not the asking.** The real game at Sebastian,
        // ridden with the arrow keys and no trick key for about forty minutes
        // (`real_sebastian_live1/2/3`, `_live2_6dp`, the probe and trial
        // files), was airborne outside a wipe-out on 35 rows in all, one
        // launch -- while on the face in zones 0xb, 3 and 6 with the stick
        // over it was rising at 2 units a second or more on 19-26% of
        // frames, at 6 or more on 1-3.6%, and up to 10.9. So no threshold
        // on the rise with a deflected stick reproduces it: the stick
        // standing in for the bank made the rebuild throw a steering rider
        // into the air within a third of a second of standing. What does
        // ask for an air is not recovered; a held trick modifier stands in
        // for it (the Bells demo's airs come with its grab states, 0x01 at
        // 15% of frames, which are trick play), and the recovered bank test
        // below still fires on its own.
        let climbing_hard = surfer.rose >= CLIMB_TO_LAUNCH
            && asked_to_launch
            && steer.abs() > 0.0
            && (LAUNCH_ROW_FLOOR..=LAUNCH_ROW_CEILING).contains(&surfer.row);
        surfer.prelaunch = climbing_hard && PRELAUNCH_ZONES.contains(&here);
        // Riding frames only. A fall throws the rider out the back and the
        // sequence runs about four seconds, so three wipeouts in a
        // forty-five second run is a quarter of it spent in zone 0 -- which
        // is what this reported, and it is the fall, not the ride. The
        // recordings this is compared against are expert play that rarely
        // falls, so counting ours would compare different things.
        if surfer.fall.is_none() {
            if let Some(w) = watch.as_deref_mut() {
                w.zone_seen[here.min(31) as usize] += 1;
                let moved_rows = w.prev_row.map_or(0.0, |p| (surfer.row - p).abs());
                w.prev_row = Some(surfer.row);
                // Barely moving across the wave: anything his row does now is
                // the wave doing it, not him.
                if surfer.vel.y.abs() < 1.0 {
                    w.drift_rows += moved_rows;
                    w.drift_frames += 1;
                } else {
                    w.own_rows += moved_rows;
                }
            }
        }
        if surfer.prelaunch {
            if let Some(w) = watch.as_deref_mut() {
                w.saw_prelaunch += 1;
                w.best_tip = w.best_tip.max(-normal.z);
            }
            // `p.z <= 0` is clamped for the whole of `0x57`, in the force
            // branch the board physics takes for it.
            surfer.vel.y = surfer.vel.y.min(0.0);
            // **The board's up, not the water's.** `0x4d0c7a` tests
            // `-(Z . n) > 0.65` with `n` at `R+0xd60`, which the decode marked
            // as *inferred* to be the surface normal at contact. Read as the
            // water's normal the test barely ever passes -- its best over a
            // forty-five second ride was 0.592 against the 0.65 it needs -- so
            // the rider sat in the lip's no-control state for 21.9% of the
            // ride and the launch fired eight times. Read as the board's own
            // up it is a bank test, and since the board banks to fifty-two
            // degrees and `sin 52` is 0.79, a hard turn into the lip throws
            // him. That is both what surfing does and what makes the state
            // leave rather than linger.
            // The water's normal, which is what the decode proposed, though
            // it marked the reading inferred. Reading `R+0xd60` as the board's
            // own banked up instead was tried: the test then reaches 0.825
            // rather than peaking at 0.592, and launches go from 8 to 11 in
            // forty-five seconds, so it certainly fires more. It also put the
            // rider off the face 37.8% of the time against 27.7%, and dropped
            // his median height from 1.32 to 0.86, so it is not kept.
            // The engine's own bank test still gets first refusal, because
            // it is recovered and this is not. Failing it, the climb that
            // opened the state is itself the take-off: `0x57` is a frame or
            // two in the recordings, not a state a rider waits in.
            if -normal.z > LAUNCH_TIP || climbing_hard {
                // Twice, because `0x57` and then `0x12`'s entry both apply it.
                // **One branch, not two.** `VERTICAL_MODEL`'s table is a
                // state-gated dispatch and its rows are alternatives, so a
                // launch applies exactly one of them. This applied the hop
                // row twice, and then the hop row followed by the `0x12` row,
                // and neither is what the table says. The state a rider
                // enters out of `0x57` is `0x12` -- the census has it as the
                // first airborne state, playing `IDLE_ON_AIR` and going on to
                // `0xb` and `0x1` -- so the `0x12` row is the one that runs:
                //
                //     x -= 0.28 * this[0x9e8],  z = 0,
                //     y += 20.0,  y = FUN_004c8d20(0) * y * 0.59,  x *= 0.85
                //
                // `0x9e8` is not identified so that term is left out, and
                // `FUN_004c8d20(0)` is taken as 1 as everywhere else here.
                // The hop row -- the one with the [0.9, 5.0] clamp, which is
                // gated on `this[0xf5] != 0` -- belongs to a different
                // transition and is not this one.
                surfer.vertical = AIR_LAUNCH_RISE * AIR_LAUNCH_RISE_KEEP;
                surfer.vel.y = AIR_LAUNCH_ACROSS.min(0.0);
                surfer.speed = surfer.vel.length();
                surfer.airborne = true;
                surfer.prelaunch = false;
                if let Some(w) = watch.as_deref_mut() {
                    w.saw_launch += 1;
                }
            }
        }
    } else {
        surfer.prelaunch = false;
    }
    if surfer.landing > 0.0 {
        surfer.landing -= dt;
        if surfer.landing <= 0.0 {
            // **No shove.** `p.z -= 4.5` on the way out of `0x11` is the
            // other half of the same state's `p = mass * (0,0,0)` on the way
            // in: it is what gives a rider his motion back when the landing
            // has taken all of it. The zeroing is gone, because the
            // recordings keep 97% to 129% of their speed through a touchdown,
            // and the shove cannot stay without it -- applied on top of a
            // velocity that was never cleared it is not a restart but a
            // sideways kick, and it put the path's turn at 90 to 115 degrees
            // a second against the recordings' 26 to 72.
        }
    }

    if surfer.airborne {
        surfer.vertical -= g * dt;
        surfer.at.y += surfer.vertical * dt;
        // **The water's height, not his own.** While he is airborne the
        // surface query is skipped -- the engine skips it too -- so `point`,
        // and therefore `target`, is set to the rider's own position, and the
        // move that produced it carries no vertical. Testing `at.y` against
        // `target.y` was therefore testing this frame's height against last
        // frame's, which is true the moment `vertical` goes negative: every
        // air ended at its apex. Ours lasted 0.74 seconds where the launch is
        // worth a 1.76-second parabola and the recordings' airs last 1.3.
        let water = sample.height_at(surfer.at.x, surfer.at.z).0;
        if surfer.at.y <= water {
            // Back on the water, and the landing costs him most of what he
            // was falling at. The engine does `p.y *= 0.25` at 0x4b2fdf
            // (`DAT_0062e40c` = 0.25) when a rider lands out of the air
            // states 0xc, 0xb, 0x59 and 1 without a trick predicate firing.
            // A penalty was looked for before and recorded as not found; it
            // is on the vertical, which is why.
            surfer.at.y = water;
            surfer.vertical *= LANDING_KEEP;
            surfer.airborne = false;
            // **And then the landing state takes everything else.** The
            // engine lands out of the air at `0x4b2dde` when the gap closes
            // and the body is moving down, scales the vertical, re-projects
            // the horizontal momentum onto the surface keeping its magnitude
            // -- and then, on the very next rider update, `0x11`'s entry
            // block at `0x4d546f` writes `p = mass * (0,0,0)`. The
            // re-projection is undone before anything reads it. A landing
            // costs the rider **all** of his speed, and `0x11` gives it back
            // as a single shove of `-4.5` along Z when it ends.
            //
            // This is the brake the model was missing. Without it a rider who
            // hops keeps his speed through the landing and hops again, and
            // forty-five seconds walked 2626 units of path against the
            // recordings' 669.
            // **Measured, and it does not.** `takeoff` times the speed over
            // the four frames before touchdown against the four after. On
            // Bells, across nineteen landings, the rider keeps a median of
            // 129% of his speed and **never less than 97%**; on Pipeline
            // 127%. He comes out of a landing faster than he went in, because
            // he lands lower down the face than he left it and the
            // height-for-speed trade pays him for the drop. (Mundaka reads
            // 51%, and Mundaka is the replay with 1.55 keys a frame, whose
            // speeds are already documented here as unusable.)
            //
            // So `0x11`'s `p = mass * (0,0,0)` at `0x4d546f` is real but is
            // not what ends an ordinary air. The census has the airborne
            // frames going to the trick states -- `0x12` is 1.1% of frames
            // and `0x25` is 0.4% of a third of the ride spent in the air --
            // so `0x11` is one particular landing and not the common one.
            // Which states the other landings pass through is not recovered.
            //
            // The brake was also justified by a path of 2626 units against
            // the recordings' 669, and that was measured with a pilot that
            // rode the whitewater at the steepest water on the wave. What the
            // engine does at `0x4b2dde` is re-project the horizontal momentum
            // onto the surface **keeping its magnitude**, which is what this
            // does by leaving the velocity alone.
            surfer.landing = LANDING_SECONDS;
        }
    } else {
        // How fast the surface is carrying him up, but never faster than he
        // is going: the vertical is a component of his velocity, not a thing
        // of its own, and the warped surface can move under him by a lot in
        // one frame when the break arrives. Without this he launches off a
        // surface jump rather than off the lip, and reaches 579 units.
        let follow = ((target.y - surfer.at.y) / dt.max(1e-4))
            .clamp(-surfer.speed.abs(), surfer.speed.abs());
        // Smoothed, because the warped surface is rebuilt every frame from a
        // travelling break: one frame's jump is the wave arriving, not the
        // rider launching, and testing the raw rate puts him in the air 46%
        // of the time against the recordings' 32%.
        let smoothed = surfer.vertical + (follow - surfer.vertical) * (dt * 20.0).min(1.0);
        // Going up with something behind it, not merely not going down. The
        // warped surface is rebuilt every frame from a travelling break, so
        // it wobbles under him constantly, and without a floor here every
        // wobble becomes a hop and the rider never settles on the water.
        // **Leaving the water is a state transition, not a physics test.**
        //
        // This used to launch him whenever the water fell away under him
        // faster than gravity, which is how a surfer leaves a wave and is not
        // how the engine decides it. Outside the air states `FUN_004b2480`
        // forces the board's airborne flag back to zero however big the gap
        // has become, so no amount of falling water lifts a rider off it. The
        // ways up are the hop out of `0x57`, the one out of `0x58`, the lip
        // launch, and the trick states. The zone decides, through
        // `PRELAUNCH_ZONES`, and that is handled below rather than here.
        {
            // No pump. This used to add `rise * 2.4` to his speed whenever
            // the surface came up under him, on the argument that a surfer
            // generates speed by weighting the board while the face rises --
            // which is true of surfing and is not what the engine does. Its
            // only energy inputs are in-plane gravity, the thrust (which is
            // zero while riding), and the linear drag pulling his velocity
            // towards the water's own. With the surface rate reaching the
            // rise bound of 40 this term was worth up to 96 units a second
            // squared of free speed, which is most of why the median ran
            // above the recordings'.
            surfer.vertical = smoothed;
            // Rate-limited. Estimating the bound in rows from the slope where
            // he is rather than where he is going underestimated it on a
            // steepening face: he was still crossing 0.4 rows a frame and
            // that was 0.8 units of height, 48 a second, when the fastest
            // rate in any recording is 35.4. Bounding his height itself
            // cannot be fooled that way.
            //
            // Where the surface outruns the bound he is briefly off it -- in
            // front of a face that has fallen away faster than he can follow,
            // which is what the launch test above is for, or behind one that
            // has risen faster, which is what the burial test is for. Both
            // are real events and both now get to happen instead of being
            // flattened by assignment.
            let step = RISE_LIMIT * dt;
            let gap = target.y - surfer.at.y;
            let before = surfer.at.y;
            surfer.at.y += gap.clamp(-step, step);
            if surfer.fall.is_none() {
                if let Some(w) = watch.as_deref_mut() {
                    w.moved_y += (surfer.at.y - before).abs();
                }
            }
        }
    }

    // In the barrel when the wave says so. Zone 1 is the water under the lip
    // -- at Bells, rows 6 to 8 of the pitching columns, which is exactly the
    // inside of the curl -- and the engine's own tube codes 0xf and 0x10 are
    // an override on top of it, keyed on the marker lines. A geometric guess
    // at the overhang stood here and put a rider in the barrel 15.1% of a
    // ride against the recordings' 4.6%.
    surfer.tubed = sample.zone(surfer.x, surfer.row) == ZONE_UNDER_THE_LIP;
    // On the lip: up where the wave is breaking, which the surface's own
    // whiteness marks -- the same value that draws the foam.
    surfer.on_the_lip =
        !surfer.airborne && !surfer.tubed && on_the_lip(sample, surfer.x, surfer.row, surfer.at);

    // Kept for the camera, which wants a steady up rather than one that
    // pitches with every contact point.
    // Smoothed towards the normal the projection returned, which is the one
    // the engine's solver writes -- not a second normal computed another way.
    surfer.up = surfer.up.lerp(normal, (dt * 8.0).min(1.0)).normalize_or(Vec3::Y);

    // Did the ride end? Only once he is up — a paddler is meant to be lying
    // in the water, and the ends of the crest are where he started from.
    // Still on a wave? He was riding flat water a hundred units from the
    // break, which is not a ride at all.
    //
    // Two ways to lose it, and the engine treats both the same way: when the
    // solved point leaves the wave's box `FUN_004b50e0` clears the
    // on-the-wave flags at `+0x98c` and `+0x98d` outright. A rider is never
    // held at the edge of the wave -- he comes off it.
    //
    // This viewer held him there instead, projecting him onto the end of the
    // cross-section every frame, and a rider who climbed over the crest sat
    // on the back of the wave while one who ran out front sat on the flat.
    // Both read as being stuck, because that is what they were.
    //
    // So: either the wave has stopped standing up at his x, or the water
    // directly under him is flat and low -- the back of the wave past the
    // crest, or the flat in front of it. Both end the ride.
    // The zone decides whether a ride is over, and only for the zones the
    // engine names: see `zone_ends_a_ride`. The flat trough in front and the
    // strip off the grid's front edge are **not** falls, so a rider who runs
    // out there is left to paddle rather than reset -- which is what this
    // was doing to him.
    let zone = sample.zone(surfer.x, surfer.row);
    if wave_height_at(sample, surfer.x) < ON_THE_WAVE {
        surfer.off_wave += dt;
    } else {
        surfer.off_wave = 0.0;
    }

    // `0x57` and `0x11` are exempt. The pre-launch is reached *through* zone
    // 2, which `zone_ends_a_ride` calls a fall off the lip, so without this
    // the rider is wiped out at the one moment the engine is about to throw
    // him into the air -- and the board physics skips `FUN_004b0dd0`, the
    // zone falls, for the whole of `0x57`.
    // **`prone`, not `paddling`.** `paddling` here is `can_thrust()`, which is
    // true for prone *and* surfing -- so gating on `!paddling` skipped every
    // one of these checks for the whole of a ride. The zone falls, the
    // backwards slide, the burial and the off-wave timer were all dead while
    // riding, which is why a rider could sit in zone 0 -- off the back of the
    // authored grid -- for a quarter of a ride without the ride ending.
    //
    // The engine does the opposite: `FUN_004b0dd0` accumulates the zone falls
    // while riding and is skipped only in state 0x57. Lying down is board mode
    // 4, which has its own fall types (0xA when the board is not upright, 0xB
    // in regions 5 and 0xc) rather than these.
    if !prone && !surfer.airborne && !surfer.prelaunch && surfer.landing <= 0.0 {
        // Where the wave says he is.
        // Upside down: the board's own up against the world's, which is what
        // the preamble tests alongside the surface normal.
        let upside_down = surfer.up.y < 0.0;
        if zone == 0 {
            surfer.behind += dt;
        } else {
            surfer.behind = 0.0;
        }
        if let Some(why) = zone_ends_a_ride(zone, upside_down, surfer.behind) {
            return Some(why);
        }
        // Sliding backwards. `FUN_004b0dd0` accumulates while
        // `momentum . boardForward < -0.96` and ends the ride at 1.3 seconds
        // of it. Mass is 1, so momentum is velocity.
        let pointing = Vec2::new(surfer.heading.cos(), surfer.heading.sin());
        let backwards = surfer.vel.normalize_or_zero().dot(pointing) < BACKWARDS;
        if backwards && surfer.speed > 1.0 {
            surfer.sliding += dt;
        } else {
            surfer.sliding = (surfer.sliding - dt).max(0.0);
        }
        if surfer.sliding > BACKWARDS_SECONDS {
            return Some(Wipeout::Backwards);
        }
        if target.y - surfer.at.y > BURIED {
            surfer.under += dt;
        } else {
            surfer.under = 0.0;
        }
        if surfer.under > BURIED_SECONDS {
            return Some(Wipeout::Buried);
        }
        if surfer.off_wave > GRACE {
            return Some(Wipeout::LostIt);
        }
    }
    // How fast he actually rose this frame, for the launch gate to read next
    // frame. See [`Surfer::rose`].
    surfer.rose = (surfer.at.y - was_y) / dt.max(1e-4);
    None
}

/// Half the board's length, in the crest direction, for the contact points.
const HALF_LEN: f32 = 1.05 * BOARD_SCALE;

/// How close to the water counts as being on it, `_DAT_0068402c`.
///
/// One of the few rider-side numbers recovered so far: `FUN_005b6230`
/// computes a point's height above the wave and sets a contact flag when it
/// falls below this.
pub const CONTACT_HEIGHT: f32 = 0.2;

/// The board's world transform, from its wave coordinates.
/// How close to the top of the face counts as riding the lip, in units.
///
/// A floater is a rider running along the very top of a breaking wave, so it
/// is being within about a board's length of the highest water at his own
/// position -- on a wave that is actually standing up.
pub const LIP_REACH: f32 = 1.2;

/// How tall the wave has to be at him for the top of it to be a lip at all.
pub const LIP_HEIGHT: f32 = 2.0;

/// The row of the crest at a crest position: the highest water across the
/// face.
///
/// Everything at a lower row index than this is the back of the wave. A rider
/// who crosses it is behind the wall with no face to ride and no way back
/// over, which is where players were getting stuck.
pub fn crest_row(sample: &WaveSample, x: f32) -> f32 {
    let rows = sample.rows();
    let (mut best, mut best_y) = (0.0f32, f32::MIN);
    let mut r = 0.0;
    while r <= rows {
        let y = sample.at(x, r).y;
        if y > best_y {
            best_y = y;
            best = r;
        }
        r += 0.5;
    }
    best
}

/// Whether he is running along the top of the breaking wave.
pub fn on_the_lip(sample: &WaveSample, x: f32, row: f32, at: Vec3) -> bool {
    let rows = sample.rows();
    let mut top = f32::MIN;
    let mut r = 0.0;
    while r <= rows {
        top = top.max(sample.at(x, r).y);
        r += 0.5;
    }
    let _ = row;
    top > LIP_HEIGHT && at.y > top - LIP_REACH
}

/// How far above the rider the lip has to be to count as over him.
///
/// A surfer is about two units tall, so water a head's height above him and
/// already past him is a roof rather than a wall.
pub const TUBE_CLEARANCE: f32 = 1.2;

/// Whether the rider is inside the barrel.
///
/// The warp pitches the lip out past the water in front of it, which the
/// `overhang` example measures as the cross-section's z running backwards as
/// the row advances. A rider under that fold has water over his head. So the
/// test walks the rows between him and the lip and asks whether any of them
/// is both **above him** and **already past him**; nothing else is needed.
pub fn in_tube(sample: &WaveSample, x: f32, row: f32, at: Vec3) -> bool {
    /// How finely to walk, in rows.
    const STEP: f32 = 0.25;

    let mut r = row - STEP;
    while r >= 0.0 {
        let p = sample.at(x, r);
        // Above him, and folded back past the side of him the lip comes from.
        if p.y > at.y + TUBE_CLEARANCE && (p.z - at.z) * (p.z - at.z) < 4.0 {
            return true;
        }
        // Stop once the surface is below him again: that is the trough side.
        if p.y < at.y - TUBE_CLEARANCE {
            break;
        }
        r -= STEP;
    }
    false
}

/// How much of the water's slope the board lies down on, rather than planing
/// across it.
///
/// A board that takes the whole slope stands on its nose on a steep face. One
/// that takes none of it floats flat through a wave it is supposed to be
/// riding. This is the share of the contact points' pitch that is kept.
pub const PLANE: f32 = 0.45;

/// Half the board's width, for the contact points that give it its bank.
const HALF_WIDTH: f32 = 0.35;

/// How far the board leans into a turn, in radians.
///
/// Not invented and not tuned: a banked turn balances when
/// `tan(lean) = v * omega / g`, and both of those are now numbers this
/// project has. `omega` is the recovered turn rate and `g` is
/// [`ksps_formats::rider::HEIGHT_FOR_SPEED`], measured from the recordings.
///
/// At a speed of 10 and the slow-gain clamp of 231 degrees a second that is
/// about 59 degrees, which is what a hard carve looks like. The cap keeps a
/// momentary spike from laying the board flat on the water.
/// How far the board is banked, in radians, from the rider's lean.
///
/// The engine's lean is `board+0x9b4`, a first-order lag at `board+0x9b0`
/// -- 4.5 a second -- toward `|stick| * board+0xdc`, where `+0xdc` is the
/// maneuver's maximum lean in degrees: **52** for riding. See [`LEAN_MAX`].
///
/// This replaced an invented bank built from the centripetal angle of the
/// rider's own speed and turn rate, capped at thirty degrees and then scaled
/// by a quarter, so the board never tipped past about seven. The engine tips
/// it to fifty-two, and the difference is most of why the recordings' boards
/// swing through so much more angle per second than this one's did.
pub fn bank(surfer: &Surfer) -> f32 {
    surfer.lean.to_radians()
}

/// The centripetal lean this used to bank the board by. **Invented**, and no
/// longer used for the bank; kept because the rider's pose still reads it and
/// because it is a reasonable shape for a body's weight shift, which is not
/// the same thing as the board's angle.
pub fn lean(speed: f32, turn_rate_degrees: f32) -> f32 {
    // Capped well short of the balancing angle. A board at sixty degrees has
    // half its width below the water it is riding on, and what reads as a
    // hard carve on screen is nearer thirty.
    const MOST: f32 = 0.52;
    let omega = turn_rate_degrees.to_radians();
    (speed.abs() * omega / ksps_formats::rider::HEIGHT_FOR_SPEED)
        .atan()
        .clamp(-MOST, MOST)
}

pub fn transform(surfer: &Surfer, sample: &WaveSample) -> Transform {
    // In the air the board flies: its attitude comes from where it is going,
    // not from water it is no longer touching. Built from the surface
    // contacts it would take the shape of the wave several units below him,
    // which is what put the board at an angle to the rider on every jump.
    if surfer.airborne {
        let (sin_h, cos_h) = surfer.heading.sin_cos();
        let flat = Vec3::new(cos_h, 0.0, sin_h);
        // Pitched by the flight path -- nose up going up, down coming down --
        // but only partly. Taking the whole flight angle stands the board on
        // its tail the moment he is dropping faster than he is travelling,
        // and a rider who has just come off the lip at four units a second is
        // doing exactly that.
        const PITCH: f32 = 0.45;
        let along = (flat * surfer.speed.abs().max(1.0)
            + Vec3::Y * surfer.vertical * PITCH)
            .normalize_or(flat);
        let right = Vec3::Y.cross(along).normalize_or(Vec3::Z);
        let up = along.cross(right).normalize_or(Vec3::Y);
        let bank = Quat::from_axis_angle(along, bank(surfer));
        // The model's length is X and its nose is -X, so travel goes in the
        // X column. See `BOARD_NOSE_IS_MINUS_X`.
        let fwd = if BOARD_NOSE_IS_MINUS_X { -along } else { along };
        let rot = Quat::from_mat3(&Mat3::from_cols(
            bank * fwd,
            bank * up,
            (bank * fwd).cross(bank * up),
        ));
        return Transform {
            translation: surfer.at + (bank * up) * CONTACT_HEIGHT
                - rot * Vec3::new(BOARD_CENTRE_X, 0.0, 0.0),
            rotation: rot,
            scale: Vec3::splat(BOARD_SCALE),
        };
    }

    // Three contact points -- nose, middle, tail -- each put on the water,
    // and the board laid through them. `FUN_005acd90` does exactly this with
    // the board's three points, which is the engine's own account of how a
    // board meets the wave: a single point and a surface normal cannot show
    // the nose lifting over a steepening face or the tail dropping into a
    // trough, and that difference is most of how a board reads.
    //
    // The contacts are taken along the **heading**, which is what makes the
    // model turn. Laying them along the crest and flipping them with `facing`
    // gave the board two possible yaws, so the recovered turn rate moved the
    // rider without ever pointing them anywhere.
    let (sin_h, cos_h) = surfer.heading.sin_cos();

    // The wave grid is indexed by row across the face, so a length along the
    // heading has to be converted into rows before it can be sampled. The
    // conversion is local, because row spacing varies across the face.
    let span = (sample.at(surfer.x, surfer.row + 0.5) - sample.at(surfer.x, surfer.row - 0.5))
        .length();
    let rows_per_unit = if span > 1e-4 { 1.0 / span } else { 0.0 };
    let rows = sample.rows();
    let at = |forward: f32, side: f32| {
        let dx = cos_h * forward - sin_h * side;
        let drow = (sin_h * forward + cos_h * side) * rows_per_unit;
        sample.at(surfer.x + dx, (surfer.row + drow).clamp(0.0, rows))
    };

    let nose = at(HALF_LEN, 0.0);
    let tail = at(-HALF_LEN, 0.0);
    let mid = at(0.0, 0.0);

    // Along the board: nose minus tail, so it pitches with the water under
    // it -- but only partly. A board **planes**: it rides across a slope
    // rather than lying down on it, and taking the contact points whole
    // stands it on its nose wherever the face is steep, which is everywhere
    // worth riding.
    let fallback = Vec3::new(cos_h, 0.0, sin_h);
    let conform = (nose - tail).normalize_or(fallback);
    let along = fallback.lerp(conform, PLANE).normalize_or(fallback);
    // Up: the water's own normal, not a cross-product of two samples taken
    // across the board.
    //
    // That is what the engine uses. `FUN_005c0cd0` writes a normal when its
    // flag bit 5 is set, built from the cross-section spline's derivatives
    // with a constant along-crest lean -- one vector at one point, not a
    // difference of nearby points.
    //
    // The difference matters at the only place a rider spends his time. The
    // baseline was `at(0, 0.35) - at(0, -0.35)`, seven tenths of a unit
    // across a face that can stand near vertical, so `across` came out nearly
    // vertical itself and the `up` built from it came out nearly horizontal:
    // the board stood on its rail and every turn looked like a board tipped
    // at a strange angle. A normal cannot do that.
    //
    // Blended towards world up by the same share a board planes rather than
    // conforms, so a wall does not lay him flat against it.
    let water_up = surfer.up.normalize_or(Vec3::Y);
    let up = Vec3::Y.lerp(water_up, PLANE).normalize_or(Vec3::Y);
    let right = up.cross(along).normalize_or(Vec3::Z);
    // Re-orthogonalise, so a steep face cannot shear the board.
    let along = right.cross(up).normalize_or(fallback);

    // Lean into the turn -- but only a little, and the board is not where
    // most of it belongs.
    //
    // `FUN_004aefb0` rotates the body's orientation matrix about
    // `DAT_006e7030`, and the initialiser at 0x4a9e40 sets that global to
    // exactly (0, 1, 0): **world up**. The engine's turn is pure yaw and
    // contributes no roll at all, so a board that banks by the balance of its
    // own turn is this project's invention stacked on top of the water's
    // normal, which already tilts it. Taking the whole of it rolled the board
    // onto its rail on every carve, which is the turn that reads as a strange
    // angle.
    //
    // Not removed outright: a surfer plainly does lean, and whether the
    // engine keeps that in the rider's animation rather than the board's
    // matrix is not established here.
    let tilt = lean(surfer.speed, surfer.turn.rate) * BOARD_BANK;
    let bank = Quat::from_axis_angle(along, tilt);
    let up = bank * up;
    let right = bank * right;
    // Lifted by what the bank buries. Rotating about the board's centre line
    // puts its lower rail under the surface; raising it by the half-width
    // that rail drops keeps the board on the water it is turning on.
    let clear = HALF_WIDTH * tilt.abs().sin();

    // Sit the board on the mean of its contact points rather than on its
    // middle, so a board spanning a crest rides it instead of cutting in.
    // The board sits at its sprung position, not at the query point: the gap
    // between the two is the quarter-second lag, which is the whole point of
    // the constraint.
    let seat = if surfer.placed {
        surfer.at
    } else {
        (nose + tail + mid) / 3.0
    };
    let fwd = if BOARD_NOSE_IS_MINUS_X { -along } else { along };
    let rot = Quat::from_mat3(&Mat3::from_cols(fwd, up, fwd.cross(up)));
    Transform {
        // Seated on the model's middle, not on its origin, which sits 0.4
        // units off it.
        translation: seat + up * (CONTACT_HEIGHT + clear)
            - rot * Vec3::new(BOARD_CENTRE_X, 0.0, 0.0),
        rotation: rot,
        scale: Vec3::splat(BOARD_SCALE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksps_formats::state::{Activity, Side};

    const DT: f32 = 1.0 / 60.0;

    /// A ride starts lying down, and the thrust only applies there.
    #[test]
    fn a_ride_starts_paddling() {
        let r = Rider::default();
        assert_eq!(r.activity(), Some(Activity::Paddling));
        assert!(r.can_thrust(), "a paddler can push for speed");
        assert!(!r.can_turn(), "a prone rider does not carve");
    }

    /// Paddle up to speed, get to your feet, then you can turn.
    #[test]
    fn the_wave_picks_him_up_and_he_stands() {
        let mut r = Rider::default();
        // Below the take-off speed he stays down however long he paddles.
        for _ in 0..600 {
            r.step(TAKE_OFF_SPEED - 0.1, 0.0, 0.0, DT, None, false, false, false, false);
        }
        assert_eq!(r.activity(), Some(Activity::Paddling));

        // At it, he takes off.
        r.step(TAKE_OFF_SPEED, 0.0, 0.0, DT, None, false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::TakeOff));
        assert!(!r.can_thrust() && !r.can_turn(), "take-off does neither");

        // Which lasts about a clip, and then he is up.
        let mut t = 0.0;
        while r.activity() == Some(Activity::TakeOff) && t < 5.0 {
            r.step(10.0, 0.0, 0.0, DT, None, false, false, false, false);
            t += DT;
        }
        assert!(
            (t - TAKE_OFF_SECONDS).abs() < 0.05,
            "took off over {t} seconds"
        );
        assert_eq!(r.activity(), Some(Activity::Standing));
        assert!(r.can_turn());
        // A standing rider CAN work for speed: the game's own tutorial says
        // to hold up or Cross to gain it, and says so to a rider in the tube.
        assert!(r.can_thrust(), "a standing rider can work for speed");
    }

    /// Each beach's turn sense, from its own row.
    #[test]
    fn the_turn_sense_comes_from_the_beach_row() {
        // Sebastian: factor -0.93, breaks right. The Left key raises the yaw.
        assert_eq!(Handling::for_beach(-0.93, true).turn_hand(), -1.0);
        // Bells: -0.64, right. The same.
        assert_eq!(Handling::default().turn_hand(), -1.0);
        // A left-breaking beach (Pipeline, -0.64): the flag negates the
        // input, so the Left key lowers the yaw there.
        assert_eq!(Handling::for_beach(-0.64, false).turn_hand(), 1.0);
    }

    /// Turning hard enough puts him in the turning state for that side, and
    /// those are the ids the recordings hold while turning.
    #[test]
    fn the_turn_rate_picks_the_turning_state() {
        let mut r = Rider {
            state: 0x4a,
            frames: 0,
        };
        // The turn's sense, not the stick: a rising yaw is 0x1c and a
        // falling one 0x3d on every demo beach (`real_demos_extra.csv`). At
        // Sebastian `turn_hand` is -1, so the Left key (stick -1) arrives
        // here as +1 and holds 0x1c, as the live game does.
        r.step(10.0, TURN_STATE_RATE + 1.0, 1.0, DT, None, false, false, false, false);
        assert_eq!(r.state, 0x1c);

        r.step(10.0, -TURN_STATE_RATE - 1.0, -1.0, DT, None, false, false, false, false);
        assert_eq!(r.state, 0x3d);

        // And letting go returns him to standing.
        r.step(10.0, 0.0, 0.0, DT, None, false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::Standing));
    }

    /// Losing the wave puts him back on his stomach.
    #[test]
    fn stopping_returns_him_to_paddling() {
        let mut r = Rider {
            state: 0x4a,
            frames: 0,
        };
        r.step(0.5, 0.0, 0.0, DT, None, false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::Paddling));
    }

    /// Every state the machine can reach is one the engine has.
    #[test]
    fn it_only_uses_states_the_recordings_name() {
        let mut r = Rider::default();
        let mut seen = vec![r.state];
        for (speed, rate) in [
            (10.0, 0.0),
            (10.0, 200.0),
            (10.0, -200.0),
            (0.0, 0.0),
            (5.0, 0.0),
        ] {
            for _ in 0..120 {
                r.step(speed, rate, rate.signum() * (rate != 0.0) as i32 as f32, DT, None, false, false, false, false);
                seen.push(r.state);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        for state in seen {
            assert!(
                ksps_formats::state::activity(state).is_some(),
                "{state:#04x} is not a state any recording reaches"
            );
        }
    }

    /// A held modifier picks a tighter turn's state, in the game's own order.
    #[test]
    fn a_held_modifier_picks_a_tighter_turn() {
        use crate::pad::Move;

        let hard = TURN_STATE_RATE + 1.0;
        let mut r = Rider { state: 0x4a, frames: 0 };
        r.step(10.0, hard, 1.0, DT, Some(Move::TailSlide), false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::TailSlide(Side::Right)));
        r.step(10.0, -hard, -1.0, DT, Some(Move::TailSlide), false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::TailSlide(Side::Left)));

        r.step(10.0, hard, 1.0, DT, Some(Move::GrabTurn), false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::Snap(Side::Right)));
        r.step(10.0, -hard, -1.0, DT, Some(Move::GrabTurn), false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::Snap(Side::Left)));

        // A carve has a right-handed id in the recordings and no left-handed
        // one, so turning left with it held stays the plain turn rather than
        // inventing a state.
        r.step(10.0, hard, 1.0, DT, Some(Move::Carve), false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::Carving(Side::Right)));
        r.step(10.0, -hard, -1.0, DT, Some(Move::Carve), false, false, false, false);
        assert_eq!(r.state, 0x3d, "a falling-yaw carve has no id of its own: the plain turn");

        // And none of them does anything while the turn is gentle.
        r.step(10.0, 0.0, 0.0, DT, Some(Move::TailSlide), false, false, false, false);
        assert_eq!(r.activity(), Some(Activity::Standing));
    }

    /// The lean is the angle that balances the turn, not a chosen one.
    #[test]
    fn the_lean_balances_the_turn() {
        use ksps_formats::rider::{HEIGHT_FOR_SPEED, TURN_GAIN_FIELD, TURN_LIMIT};

        // Going straight, the board is flat.
        assert_eq!(lean(10.0, 0.0), 0.0);

        // Below the cap it is exactly the angle that balances the turn:
        // tan(lean) = v w / g.
        let gentle = 40.0;
        let l = lean(6.0, gentle);
        let want = (6.0 * gentle.to_radians() / HEIGHT_FOR_SPEED).atan();
        assert!((l - want).abs() < 1e-5, "{l} vs {want}");

        // A hard carve asks for more than the board can give it. The
        // balancing angle at the clamp is about sixty degrees, which puts
        // half the board under the water it is riding on, so the lean is held
        // short of it and the board stays on the surface.
        let clamp = TURN_LIMIT * 1.0 * TURN_GAIN_FIELD;
        let balancing = (10.0 * clamp.to_radians() / HEIGHT_FOR_SPEED).atan();
        assert!(balancing.to_degrees() > 50.0, "{}", balancing.to_degrees());
        let hard = lean(10.0, clamp);
        assert!(hard < balancing, "the cap should bite on a hard carve");
        assert!(
            hard.to_degrees() > 25.0 && hard.to_degrees() < 35.0,
            "a hard carve leans {} degrees",
            hard.to_degrees()
        );

        // It leans the other way turning the other way.
        assert!(lean(10.0, -clamp) < 0.0);

        // And it is capped, so one odd frame cannot lay the board flat.
        assert!(lean(100.0, 900.0).to_degrees() < 35.0);
    }
}
