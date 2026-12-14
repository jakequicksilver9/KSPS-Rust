//! Telemetry out, and recorded inputs in, for comparing this rebuild with the
//! real game frame by frame.
//!
//! The contract is `tools/compare/SCHEMA.md`: one CSV row per simulation
//! frame, the same columns from either side, so a single tool
//! (`tools/compare/diff.py`) runs one formula over both. Six reference
//! figures in `docs/ride-reference.md` turned out to compare two differently
//! computed numbers; a shared file format and a shared diff tool is the way to
//! make that impossible rather than merely unlikely.
//!
//! - `KSPS_TELEMETRY=<path>` writes the CSV, in play and under
//!   `KSPS_RIDESTATS` alike. Nothing is written, and nothing changes, when it
//!   is unset.
//! - `KSPS_INPUT_REPLAY=<csv>` drives the rider from the `stick_x`, `stick_y`
//!   and `buttons` columns of such a file instead of the pilot or the
//!   controller, at the harness's fixed step, after seeding him from the
//!   file's first row. See [`InputReplay`] for what the seed can and cannot
//!   reproduce.
//!
//! # What each column is, on this side
//!
//! | column | from |
//! | --- | --- |
//! | `x,y,z` | [`Surfer::at`], which is in the wave grid's own frame: the warped surface is built from the `.WAVE` grid with an identity transform, and the demo player puts recorded positions straight into the same world |
//! | `vx,vy,vz` | the model's state velocity. On the water that is `vel.x` along the crest and `vel.y` along the cross-section's tangent, the direction [`surf::drive`] moves him in before the projection; in the air `(vel.x, vertical, vel.y)` |
//! | `state` | [`surf::Rider::state`], the engine's ids where the model has them |
//! | `zone` | the authored zone under him through the warped column, the same lookup `drive` gates on; empty during a fall |
//! | `airborne` | [`Surfer::airborne`]; empty during a fall, when he is off the board and neither riding nor flying |
//! | `stick_x,stick_y` | the turn and the thrust the model was given this frame: the stick after the engine's 0.2 dead zone as [`pad::read`] conditions it, with the speed button already folded into the thrust -- or the pilot's, under `KSPS_RIDESTATS` |
//! | `buttons` | [`BUTTON_BITS`] |

use crate::sink::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use bevy::prelude::*;

use crate::engine_mode::TickRecord;
use crate::pad;
use crate::surf::{Rider, Surfer};
use crate::wave::WaveSample;

/// The meaning of each bit of the `buttons` column, written into the file's
/// header so the other side's tap can be read against it.
///
/// The four face buttons by their PlayStation names, which is how the game's
/// own tutorial text spells them (see [`pad`]).
pub const BUTTON_BITS: [(u8, &str); 4] = [
    (0, "cross"),
    (1, "square"),
    (2, "circle"),
    (3, "triangle"),
];

pub const CROSS: u8 = 1 << 0;
pub const SQUARE: u8 = 1 << 1;
pub const CIRCLE: u8 = 1 << 2;
pub const TRIANGLE: u8 = 1 << 3;

/// The CSV header line, as `SCHEMA.md` gives it.
pub const COLUMNS: &str = "t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons";

/// Columns this side writes after the schema's fourteen. `SCHEMA.md` fixes
/// the first fourteen and their order; readers that do not know these ignore
/// them, and a file without them replays as before. See `TELEMETRY.md`.
pub const EXTRA_COLUMNS: &str = "wave_clock,wave_phase";

/// The rider model's own state, after the wave columns: everything
/// [`surf::drive`](crate::surf::drive) and [`Rider::step`] carry from one
/// frame to the next, in round-trip form. Only this side can write them -- a
/// real-game file leaves them out, and its replay seeds as described on
/// [`InputReplay`] -- but with them a replay of one of this viewer's own files
/// starts from exactly the state the recording had, so any divergence left
/// is the model, not the seed.
pub const MODEL_COLUMNS: [&str; 33] = [
    "m_x", "m_row", "m_off_line", "m_speed", "m_heading", "m_travel", "m_vel_x", "m_vel_y",
    "m_lean", "m_lean_step", "m_bucket", "m_prelaunch", "m_landing", "m_sliding", "m_rose",
    "m_behind", "m_under", "m_turn_dir", "m_turn_rate", "m_turn_turned", "m_turn_abs",
    "m_at_x", "m_at_y", "m_at_z", "m_vertical", "m_was_x", "m_was_row", "m_ridden",
    "m_off_wave", "m_facing", "m_up_x", "m_up_y", "m_up_z",
];

/// Columns after those: the state machine's frame counter, and the flags.
pub const MODEL_TAIL: [&str; 3] = ["m_state_frames", "m_tubed", "m_on_the_lip"];

/// The model's state as numbers, in [`MODEL_COLUMNS`] then [`MODEL_TAIL`]
/// order. Integers and flags are small enough to be exact as `f32`.
pub fn model_values(s: &Surfer, r: &Rider) -> [f32; 36] {
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    [
        s.x, s.row, s.off_line, s.speed, s.heading, s.travel, s.vel.x, s.vel.y, s.lean,
        s.lean_step as f32, s.bucket as f32, b(s.prelaunch), s.landing, s.sliding, s.rose,
        s.behind, s.under, s.turn.dir as f32, s.turn.rate, s.turn.turned, s.turn.turned_abs,
        s.at.x, s.at.y, s.at.z, s.vertical, s.was.x, s.was.y, s.ridden, s.off_wave, s.facing,
        s.up.x, s.up.y, s.up.z, r.frames as f32, b(s.tubed), b(s.on_the_lip),
    ]
}

/// Put [`model_values`] back.
pub fn apply_model(s: &mut Surfer, r: &mut Rider, v: &[f32; 36]) {
    s.x = v[0];
    s.row = v[1];
    s.off_line = v[2];
    s.speed = v[3];
    s.heading = v[4];
    s.travel = v[5];
    s.vel = Vec2::new(v[6], v[7]);
    s.lean = v[8];
    s.lean_step = v[9] as i32;
    s.bucket = v[10] as i32;
    s.prelaunch = v[11] != 0.0;
    s.landing = v[12];
    s.sliding = v[13];
    s.rose = v[14];
    s.behind = v[15];
    s.under = v[16];
    s.turn.dir = v[17] as i32;
    s.turn.rate = v[18];
    s.turn.turned = v[19];
    s.turn.turned_abs = v[20];
    s.at = Vec3::new(v[21], v[22], v[23]);
    s.vertical = v[24];
    s.was = Vec2::new(v[25], v[26]);
    s.ridden = v[27];
    s.off_wave = v[28];
    s.facing = v[29];
    s.up = Vec3::new(v[30], v[31], v[32]);
    r.frames = v[33] as u32;
    s.tubed = v[34] != 0.0;
    s.on_the_lip = v[35] != 0.0;
}

/// The header for everything after the schema's fourteen.
fn extra_header() -> String {
    let mut h = EXTRA_COLUMNS.to_string();
    for c in MODEL_COLUMNS.iter().chain(MODEL_TAIL.iter()) {
        h.push(',');
        h.push_str(c);
    }
    h.push_str(",yaw");
    h
}

/// The open telemetry file and the frame clock it writes against.
#[derive(Resource)]
pub struct Telemetry {
    out: BufWriter<File>,
    path: PathBuf,
    /// Simulation frames written so far, which is the `frame` column.
    pub frame: u64,
    /// Seconds of simulation, the sum of the steps taken: the `t` column.
    pub t: f64,
    /// The source's own `t` and `frame` for the next row, when a replay on a
    /// file's clock wants its rows to line up with the file's one for one.
    next_clock: Option<(f64, u64)>,
}

/// One frame's worth of what the rider did, as the row will record it.
pub struct Row {
    /// `None` on the one frame between a fall ending and the new ride being
    /// placed, when the model holds no position at all.
    pub at: Option<Vec3>,
    pub vel: Option<Vec3>,
    pub state: u8,
    pub zone: Option<u8>,
    pub airborne: Option<bool>,
    pub stick: Vec2,
    pub buttons: u8,
    /// The wave's clock and phase accumulator this frame was stepped on,
    /// [`crate::wave::Timeline::clock`] and [`crate::wave::Timeline::phase`].
    pub wave: Option<(f32, f32)>,
    /// [`model_values`], while he is riding.
    pub model: Option<[f32; 36]>,
    /// The board's heading in the (x, z) plane: [`yaw_of`].
    pub yaw: Option<f32>,
}

impl Telemetry {
    /// Open `KSPS_TELEMETRY`, if it is set, and write the header.
    ///
    /// `beach` names the stash for the header; `fixed` says whether the run
    /// steps at a fixed 1/60 or at the real frame time.
    pub fn from_env(beach: &str, fixed: bool, replaying: Option<&Path>) -> Option<Telemetry> {
        let path = PathBuf::from(crate::dev_env::var_os("KSPS_TELEMETRY")?);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = crate::sink::create_dir_all(dir);
        }
        let file = match File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                error!("KSPS_TELEMETRY: cannot create {}: {e}", path.display());
                return None;
            }
        };
        let mut out = BufWriter::new(file);
        let bits: Vec<String> = BUTTON_BITS
            .iter()
            .map(|(b, n)| format!("bit{b}={n}"))
            .collect();
        let driver = match (replaying, fixed) {
            (Some(p), _) => format!("inputs replayed from {}", p.display()),
            (None, true) => "the KSPS_RIDESTATS pilot".to_string(),
            (None, false) => "a player".to_string(),
        };
        let header = [
            format!(
                "# source: rebuild, beach: {beach}, fps: 60, step: {}, driven by {driver}",
                if fixed { "fixed 1/60" } else { "the real frame time" }
            ),
            format!("# buttons: {}", bits.join(" ")),
            "# position: Surfer::at, the board, in the wave grid's own frame".to_string(),
            "# velocity: the model's state velocity (vel.x along the crest, vel.y along the face tangent on the water; (vel.x, vertical, vel.y) in the air)".to_string(),
            "# zone, airborne: empty during a fall".to_string(),
            "# stick_x: the turn the model was given, stick_y: its thrust (stick up, with cross folded in), after the 0.2 dead zone".to_string(),
            "# extra columns after the schema's fourteen (ignore them if you do not know them): wave_clock = the wave timeline's clock in seconds, wave_phase = its phase accumulator (DAT_00938758); both as the frame was stepped on them, written to round-trip".to_string(),
            "# then m_*: this rebuild's rider-model state after the step (surf::Surfer and surf::Rider fields, round-trip), so KSPS_INPUT_REPLAY can seed a replay of this file exactly; empty during a fall. See tools/compare/TELEMETRY.md".to_string(),
            "# then yaw: SCHEMA.md's optional column, the board's heading in the x-z plane, atan2(nose_z, nose_x), radians; empty during a fall".to_string(),
            format!("{COLUMNS},{}", extra_header()),
        ];
        for line in header {
            if writeln!(out, "{line}").is_err() {
                error!("KSPS_TELEMETRY: cannot write {}", path.display());
                return None;
            }
        }
        info!("telemetry: writing {}", path.display());
        Some(Telemetry {
            out,
            path,
            frame: 0,
            t: 0.0,
            next_clock: None,
        })
    }

    /// Write one simulation frame, `dt` seconds after the last.
    pub fn write(&mut self, dt: f32, row: &Row) {
        match self.next_clock.take() {
            Some((t, frame)) => {
                self.t = t;
                self.frame = frame;
            }
            None => self.t += dt as f64,
        }
        let f = |v: f32| format!("{v:.5}");
        let (x, y, z) = row
            .at
            .map_or((String::new(), String::new(), String::new()), |p| (f(p.x), f(p.y), f(p.z)));
        let (vx, vy, vz) = row
            .vel
            .map_or((String::new(), String::new(), String::new()), |v| (f(v.x), f(v.y), f(v.z)));
        // Shortest round-trip form: these seed a replay, and a rounded clock
        // puts the replay on a slightly different wave.
        let (clock, phase) = row
            .wave
            .map_or((String::new(), String::new()), |(c, p)| (format!("{c}"), format!("{p}")));
        let model: String = match &row.model {
            Some(v) => v.iter().map(|x| format!(",{x}")).collect(),
            None => ",".repeat(MODEL_COLUMNS.len() + MODEL_TAIL.len()),
        };
        // `t` to nine places: at five, the steps a reader differentiates
        // position over jitter by 0.06%, which was enough to move a printed
        // percentile in the last digit against the harness's exact 1/60.
        let line = format!(
            "{:.9},{},{x},{y},{z},{vx},{vy},{vz},{:x},{},{},{},{},{:x},{clock},{phase}{model},{}",
            self.t,
            self.frame,
            row.state,
            row.zone.map_or_else(String::new, |z| format!("{z:x}")),
            row.airborne.map_or("", |a| if a { "1" } else { "0" }),
            // Round-trip, not four places: the pilot moves the stick in
            // sixths, and 0.8333 for 0.8333333 was the first thing to part a
            // replay of this file from the run that wrote it (frame 89).
            format!("{}", row.stick.x),
            format!("{}", row.stick.y),
            row.buttons,
            row.yaw.map_or_else(String::new, |y| format!("{y}")),
        );
        if writeln!(self.out, "{line}").is_err() {
            error!("KSPS_TELEMETRY: write to {} failed", self.path.display());
        }
        self.frame += 1;
        // Often enough that a window closed mid-ride still leaves a usable
        // file; a buffered writer is otherwise only flushed when dropped.
        if self.frame % 60 == 0 {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        let _ = self.out.flush();
    }

    /// Write the next row at the source's `t` and `frame` instead of this
    /// file's own running count: a replay of a real-game file then writes
    /// rows that line up with the source's, frame number for frame number.
    pub fn align(&mut self, t: f64, frame: u64) {
        self.next_clock = Some((t, frame));
    }
}

/// This frame's row, from the model's state after it was stepped.
///
/// `steer` and `thrust` are what the model was given, which under the
/// harness is the pilot's rather than the pad's.
pub fn row(
    surfer: &Surfer,
    rider: &Rider,
    sample: &WaveSample,
    controls: &pad::Controls,
    steer: f32,
    thrust: f32,
    wave: Option<(f32, f32)>,
) -> Row {
    // During a fall the board is not being ridden: the model has no zone or
    // airborne flag that means anything, and the fall's own velocity is not
    // the board's.
    let riding = surfer.fall.is_none() && surfer.placed;
    Row {
        at: surfer.placed.then_some(surfer.at),
        vel: riding.then(|| velocity_of(surfer, sample)),
        state: rider.state,
        zone: riding.then(|| sample.zone(surfer.x, surfer.row)),
        airborne: riding.then_some(surfer.airborne),
        stick: Vec2::new(steer, thrust),
        buttons: buttons_of(controls),
        wave,
        model: riding.then(|| model_values(surfer, rider)),
        yaw: riding.then(|| yaw_of(surfer, sample)),
    }
}

/// The board's heading as `SCHEMA.md`'s `yaw`: `atan2(nose_z, nose_x)` in the
/// (x, z) plane, wrapped to (-pi, pi].
///
/// The model's heading is an angle in its own plane, whose second axis runs
/// along the cross-section's tangent on the water: a pointing
/// `(cos h, sin h)` there is `(cos h, t.z sin h)` in (x, z). In the air the
/// second axis is world z. The inverse of what `seed_real` does with a yaw.
pub fn yaw_of(surfer: &Surfer, sample: &WaveSample) -> f32 {
    let (c, s) = (surfer.heading.cos(), surfer.heading.sin());
    if surfer.airborne {
        return s.atan2(c);
    }
    let t = sample.across_tangent(surfer.x, surfer.row);
    (t.x * s).atan2(c)
}

/// The buttons the model actually reads, as the `buttons` bitmask.
pub fn buttons_of(controls: &pad::Controls) -> u8 {
    let mut b = 0;
    if controls.cross {
        b |= CROSS;
    }
    match controls.move_held {
        Some(pad::Move::Carve) => b |= SQUARE,
        Some(pad::Move::GrabTurn) => b |= CIRCLE,
        Some(pad::Move::TailSlide) => b |= TRIANGLE,
        None => {}
    }
    b
}

/// The rider's velocity as the row records it. See the module table.
pub fn velocity_of(surfer: &Surfer, sample: &WaveSample) -> Vec3 {
    if surfer.airborne {
        Vec3::new(surfer.vel.x, surfer.vertical, surfer.vel.y)
    } else {
        let across = sample.across_tangent(surfer.x, surfer.row);
        Vec3::new(
            surfer.vel.x,
            across.y * surfer.vel.y,
            across.x * surfer.vel.y,
        )
    }
}

/// One recorded row's position, velocity and state, for the seed.
#[derive(Clone, Copy, Debug)]
pub struct Seed {
    pub at: Vec3,
    pub vel: Option<Vec3>,
    pub state: Option<u8>,
    pub airborne: Option<bool>,
    /// `wave_clock, wave_phase`, when the file has them: the wave is put
    /// where it was, not wherever this run's clock happens to be.
    pub wave: Option<(f32, f32)>,
    /// The `m_*` columns, when the row has every one of them: this
    /// rebuild's own model state, which then replaces what the position and
    /// velocity alone would give.
    pub model: Option<[f32; 36]>,
    /// The board's heading in the (x, z) plane, `atan2(nose_z, nose_x)`,
    /// from the schema's optional `yaw` column. Preferred over the
    /// velocity's direction when present.
    pub yaw: Option<f32>,
    /// The row's own `t`, for a wave seeded from the file's clock.
    pub t: f64,
    /// The real game's own wave clock, `rw_clock`, when the tap wrote it:
    /// seconds since the current wave started. The live game starts a new
    /// wave every time the rider respawns (`real_sebastian_live2.csv`:
    /// `rw_clock` goes to 0 on every 0x54 -> 0x04), so this is the one
    /// number that puts this rebuild's timeline where the real wave was.
    pub rw_clock: Option<f32>,
    /// Whether the row came from the real game's tap rather than from this
    /// rebuild. Its state ids then mean what the live game means by them,
    /// which for a few ids is not what this model's machine does with them
    /// (see [`real_state`]).
    pub real: bool,
}

/// One recorded row's inputs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub stick: Vec2,
    pub buttons: u8,
}

/// What the replay wants this frame.
pub enum Step {
    /// The first frame: put the rider where the file's first row has him and
    /// do not simulate. The row's inputs come along so the copy written out
    /// carries them.
    Seed(Seed, Input),
    /// Every later frame: simulate with these inputs.
    Drive(Input),
}

/// A telemetry file's inputs, played back into the rider.
///
/// # Alignment
///
/// A row records the inputs a frame was stepped with and the state that step
/// produced. So the first row is taken as the initial condition: on the first
/// frame the rider is seeded from it and nothing is simulated, and on frame
/// `n` after that the model is stepped with row `n`'s inputs, so its output
/// row `n` is directly comparable with the file's row `n`. The wave's own
/// clock advances on the seed frame as it does on every frame, which is what
/// keeps a replay of one of this viewer's own fixed-step files on the same
/// wave as the run that wrote it.
///
/// # What the seed reproduces
///
/// - **Position**: exactly, as [`Surfer::at`] and [`Surfer::x`]; the row is
///   re-solved from the position by the same projection `drive` uses, so on
///   the water the rider's y and z snap onto *this* model's surface at his x.
///   If the recorded rider is above or below this model's water there, the
///   first step moves him.
/// - **Velocity**: when the row has one. Along the crest exactly; across the
///   face, on the water, only its component along the cross-section's tangent
///   survives, because that is the only across-wave degree of freedom this
///   model's rider has. In the air all three.
/// - **Heading**: from the velocity's direction in the (x, z) plane, for both
///   the board's heading and its direction of travel. The real board's yaw is
///   not in the file, and a sliding board's heading is not its travel.
/// - **State**: the id, when the model has a rule for it; airborne from the
///   row's flag. A state this model's machine has no arm for is held until
///   something it does handle moves it on.
///
/// - **The wave**, when the row has `wave_clock` and `wave_phase`: see
///   [`InputReplay::pending_wave`].
/// - **Everything**, when the row has every `m_*` column ([`MODEL_COLUMNS`]):
///   a replay of this viewer's own file is then byte-identical to the run
///   that wrote it.
///
/// # What it cannot, from the schema's columns alone
///
/// - the wave's phase and break stage, without the wave columns.
/// - the board's own yaw. Inferring it from the velocity is right in
///   direction but can be wrong in representation: the pilot starts at
///   heading pi, this gives -pi, and the nose gate in `surf::drive` reads
///   the sign of sin(heading) when the board points exactly along the crest.
///   That alone parts a replay from its recording at frame 5.
/// - everything internal to the model: the turn's ramp state, the lean and
///   its clip step, the landing and pre-launch timers, how long the ride has
///   lasted, the smoothed surface normal. All start from rest.
pub struct InputReplay {
    pub path: PathBuf,
    seed: Seed,
    inputs: Vec<Input>,
    /// Which input row the next frame takes; 0 is the seed.
    cursor: usize,
    /// Rows in the file with no stick or buttons, which drive as centred.
    pub blank_inputs: usize,
    /// The step each input row was produced by, when the replay runs on the
    /// file's own clock ([`InputReplay::variable`]); empty otherwise.
    dts: Vec<f32>,
    /// Per input row: the seed that row would give, for re-seeding a ride
    /// part-way through the file. `None` where the row has no position.
    rows: Vec<Option<Seed>>,
    /// Per input row: the source's `frame` and `t`, so a replay on the
    /// file's clock writes rows that line up with the source's one for one.
    clock: Vec<(Option<i64>, f64)>,
    /// Input rows at which the rider is put back where the file has him:
    /// see [`InputReplay::set_reseed`].
    reseed: Vec<bool>,
    /// Whether the replay steps on the file's own clock -- the `dt` column,
    /// or the differences of `t` -- rather than a fixed 1/60. True for the
    /// real game's files, whose step varies from frame to frame.
    pub variable: bool,
    /// Whether the file is the real game's (`# source: real`).
    pub real: bool,
    /// How the wave is put where the file's was at each seed, when the file
    /// has no wave columns of its own: see [`WaveSeed`].
    pub wave_seed: Option<WaveSeed>,
    /// The dt of the row [`InputReplay::next`] last returned.
    last_dt: f32,
    /// A height taken off a real row's y before it seeds the rider:
    /// `KSPS_REPLAY_DATUM`. The real rider lying on Sebastian's flat water
    /// sits a constant 0.87 above this rebuild's water there (`KSPS_WAVE_FIT`
    /// measures it), and the seed projects his position onto this model's
    /// cross-section by distance, so on a sloping face a height offset left
    /// in would also move him across it.
    pub datum: f32,
}

/// Where to put the wave at a seed, for a file that does not record it.
///
/// The real game's tap writes no `wave_clock`, so the replay cannot put the
/// wave back exactly; it can only put this rebuild's wave timeline at a
/// clock fitted to the real rider's positions (`KSPS_WAVE_FIT`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaveSeed {
    /// The wave clock is the row's `t` plus this offset, at every seed: one
    /// wave running through the whole file.
    Offset(f32),
    /// The wave clock is this value at every seed: the wave restarted at the
    /// start of each ride.
    Restart(f32),
}

impl WaveSeed {
    /// `KSPS_REPLAY_WAVE`: `<offset>` or `restart:<clock>`.
    pub fn parse(s: &str) -> Option<WaveSeed> {
        let s = s.trim();
        if let Some(c) = s.strip_prefix("restart:") {
            return c.trim().parse().ok().map(WaveSeed::Restart);
        }
        s.parse().ok().map(WaveSeed::Offset)
    }

    fn clock_at(&self, t: f64) -> f32 {
        match *self {
            WaveSeed::Offset(o) => (t as f32) + o,
            WaveSeed::Restart(c) => c,
        }
    }
}

/// What the wave should be held at on a seed frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PendingWave {
    /// The file's own `wave_clock`, `wave_phase`: exact.
    Exact(f32, f32),
    /// A clock only; the phase accumulator is to be integrated up to it.
    Clock(f32),
}

/// A real-game state id, as this model's machine should be seeded with it.
///
/// The ids are the engine's, and the live game agrees with the demos on most
/// of them, but `0x04` is not what [`ksps_formats::state`] calls it in live
/// play: `state.rs` names it "riding" from the demos' clips, while in a live
/// free surf it is the state the rider respawns in and paddles from, prone,
/// holding Up (1086 of its 1097 rows in `real_sebastian_live1.csv` have the
/// stick up, the rider's x creeps from 7.1 to 11.1, and it always gives way to
/// `0x06` or `0x05` and then the take-off `0x02`). Seeded as "riding" it would
/// put a lying rider on his feet with the turn and the zone falls live. So it
/// is seeded as paddling, `0x06`. Every other id is taken as it is.
pub fn real_state(state: u8) -> u8 {
    match state {
        0x04 => 0x06,
        s => s,
    }
}

impl InputReplay {
    /// Load `KSPS_INPUT_REPLAY`, if it is set.
    pub fn from_env() -> Option<InputReplay> {
        let path = PathBuf::from(crate::dev_env::var_os("KSPS_INPUT_REPLAY")?);
        match InputReplay::load(&path) {
            Ok(r) => {
                info!(
                    "input replay: {} rows from {} ({} with no inputs, driven centred); seed {:?}",
                    r.inputs.len(),
                    path.display(),
                    r.blank_inputs,
                    r.seed
                );
                Some(r)
            }
            Err(e) => {
                error!("KSPS_INPUT_REPLAY: {}: {e}", path.display());
                None
            }
        }
    }

    pub fn load(path: &Path) -> Result<InputReplay, String> {
        let text = crate::data::read_to_string(path).map_err(|e| e.to_string())?;
        InputReplay::parse(&text).map(|mut r| {
            r.path = path.to_path_buf();
            r
        })
    }

    /// Parse the CSV. Column order is taken from the header line, and the
    /// button bits from a `# buttons:` comment when there is one.
    ///
    /// A real-game file (`# source: real`) differs from this rebuild's own in
    /// three ways the parse takes care of:
    ///
    /// - its step varies, so it is replayed on its own clock: one input per
    ///   row, each stepped with that row's `dt` (or the difference of `t`
    ///   from the row before), rather than placed by frame at a fixed 1/60;
    /// - its `stick_y` is the engine's control 3, **-1 for up** (paddle and
    ///   gain speed), where this model's thrust is +1 for up -- so it is
    ///   negated;
    /// - its button bits carry PC key names, of which only bit0 is named
    ///   (`triangle`, the key the game prompts as `@T`: F, stand up). The
    ///   others (J, G, C, N, M, KP7, KP9) are not mapped to anything this
    ///   model reads, and are dropped.
    pub fn parse(text: &str) -> Result<InputReplay, String> {
        let mut columns: Option<Vec<String>> = None;
        // Recorded bit -> our bit. Ours by default.
        let mut remap: [u8; 32] = std::array::from_fn(|b| if b < 8 { 1u8 << b } else { 0 });
        let mut seed: Option<Seed> = None;
        let mut inputs = Vec::new();
        let mut dts = Vec::new();
        let mut rows = Vec::new();
        let mut clock = Vec::new();
        let mut blank = 0usize;
        let mut first_frame: Option<i64> = None;
        let mut real = false;
        let mut variable = false;
        let mut up_is_minus = false;
        let mut last_t: Option<f64> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix('#') {
                let comment = comment.trim();
                if let Some(spec) = comment.strip_prefix("buttons:") {
                    remap = button_map(spec);
                }
                if columns.is_none()
                    && let Some(source) = comment.strip_prefix("source:")
                {
                    if source.trim_start().starts_with("real") {
                        real = true;
                        variable = true;
                        up_is_minus = true;
                    }
                    if comment.contains("the real frame time") {
                        variable = true;
                    }
                }
                if comment.contains("+1 for up") {
                    up_is_minus = false;
                }
                continue;
            }
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let Some(cols) = &columns else {
                let names: Vec<String> = cells.iter().map(|s| s.to_ascii_lowercase()).collect();
                if names.iter().any(|c| c == "dt") {
                    variable = true;
                }
                columns = Some(names);
                continue;
            };
            let get = |name: &str| -> Option<&str> {
                let i = cols.iter().position(|c| c == name)?;
                cells.get(i).copied().filter(|s| !s.is_empty())
            };
            let num = |name: &str| get(name).and_then(|s| s.parse::<f32>().ok());
            let frame = get("frame").and_then(|s| s.parse::<i64>().ok());
            let t = get("t").and_then(|s| s.parse::<f64>().ok());
            let here = match (num("x"), num("y"), num("z")) {
                (Some(x), Some(y), Some(z)) => Some(Seed {
                    at: Vec3::new(x, y, z),
                    vel: match (num("vx"), num("vy"), num("vz")) {
                        (Some(a), Some(b), Some(c)) => Some(Vec3::new(a, b, c)),
                        _ => None,
                    },
                    state: get("state").and_then(|s| u8::from_str_radix(s, 16).ok()),
                    airborne: get("airborne").map(|s| s == "1"),
                    wave: num("wave_clock").zip(num("wave_phase")),
                    model: {
                        let mut v = [0.0f32; 36];
                        let mut all = true;
                        for (i, name) in MODEL_COLUMNS.iter().chain(MODEL_TAIL.iter()).enumerate() {
                            match num(name) {
                                Some(x) => v[i] = x,
                                None => all = false,
                            }
                        }
                        all.then_some(v)
                    },
                    yaw: num("yaw"),
                    t: t.unwrap_or(0.0),
                    rw_clock: num("rw_clock"),
                    real,
                }),
                _ => None,
            };
            if seed.is_none() {
                // A leading row with no position cannot seed anything; the
                // first one that can is the start.
                let Some(s) = here else { continue };
                seed = Some(s);
                first_frame = frame;
            }
            if variable {
                // One input per row, stepped on the row's own dt: a frame
                // the tap missed is a longer step, not a held input.
                let dt = num("dt").or_else(|| t.zip(last_t).map(|(a, b)| (a - b) as f32));
                dts.push(dt.filter(|d| *d > 0.0).unwrap_or(1.0 / 60.0));
            } else if let (Some(f), Some(f0)) = (frame, first_frame) {
                // Placed by frame number, not by row, so a tap that dropped a
                // frame does not shift every input after it: a missing frame
                // holds the inputs of the one before, the way a held stick
                // does.
                let offset = (f - f0).max(0) as usize;
                if offset < inputs.len() {
                    continue;
                }
                while inputs.len() < offset {
                    let last = inputs.last().copied().unwrap_or_default();
                    inputs.push(last);
                    rows.push(None);
                    clock.push((None, last_t.unwrap_or(0.0)));
                }
            }
            last_t = t.or(last_t);
            let sy = num("stick_y").unwrap_or(0.0).clamp(-1.0, 1.0);
            let stick = Vec2::new(
                num("stick_x").unwrap_or(0.0).clamp(-1.0, 1.0),
                if up_is_minus { -sy } else { sy },
            );
            let raw = get("buttons").and_then(|s| u32::from_str_radix(s, 16).ok());
            if get("stick_x").is_none() && get("stick_y").is_none() && raw.is_none() {
                blank += 1;
            }
            let raw = raw.unwrap_or(0);
            let buttons = (0..32)
                .filter(|b| raw >> b & 1 == 1)
                .fold(0u8, |acc, b| acc | remap[b]);
            inputs.push(Input { stick, buttons });
            rows.push(here);
            clock.push((frame, t.unwrap_or(0.0)));
        }
        let seed = seed.ok_or("no row with a position to start from")?;
        if !variable {
            dts.clear();
        }
        let n = inputs.len();
        let mut replay = InputReplay {
            path: PathBuf::new(),
            seed,
            inputs,
            cursor: 0,
            blank_inputs: blank,
            dts,
            rows,
            clock,
            reseed: vec![false; n],
            variable,
            real,
            wave_seed: None,
            last_dt: 1.0 / 60.0,
            datum: 0.0,
        };
        if real {
            replay.derive_velocities();
        }
        Ok(replay)
    }

    /// Replace each real row's velocity with the derivative of its
    /// position.
    ///
    /// The tap's `vx, vy, vz` are the rigid body's momentum, which REAL_TAP.md
    /// measured at 0.936-0.952 of the position's own derivative: the right
    /// quantity, 5-6% large, and not exactly the same thing. This model's
    /// state velocity *is* the rate its position moves on the water, so the
    /// seed that reproduces the recorded motion is the recorded motion: a
    /// central difference over the rows either side, on the file's own `t`.
    /// Rows next to a teleport or a missing position keep the file's value.
    fn derive_velocities(&mut self) {
        let n = self.rows.len();
        let mut derived = vec![None; n];
        for (i, slot) in derived.iter_mut().enumerate().take(n.saturating_sub(1)).skip(1) {
            let (Some(a), Some(b)) = (self.rows[i - 1], self.rows[i + 1]) else {
                continue;
            };
            let dt = (b.t - a.t) as f32;
            if dt <= 1e-4 {
                continue;
            }
            let v = (b.at - a.at) / dt;
            if v.length() <= 60.0 {
                *slot = Some(v);
            }
        }
        for (row, v) in self.rows.iter_mut().zip(derived) {
            if let (Some(r), Some(v)) = (row.as_mut(), v) {
                r.vel = Some(v);
            }
        }
        if let Some(first) = self.rows.first().copied().flatten() {
            self.seed = first;
        }
    }

    /// Mark the rows at which the rider is re-seeded from the file.
    ///
    /// `spec` is a comma-separated list of state transitions, each `to` or
    /// `from>to` in hex: `02` re-seeds on every row whose state becomes
    /// `0x02` (a take-off), `02>4a` on every row where `0x02` gives way to
    /// `0x4a` (the first standing frame). A real recording is many rides
    /// separated by wipe-outs, after which the two sides cannot be expected
    /// to agree; re-seeding at the start of each ride measures every ride
    /// from the same starting point. Returns how many rows were marked.
    pub fn set_reseed(&mut self, spec: &str) -> usize {
        let parse = |s: &str| u8::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
        let mut wants: Vec<(Option<u8>, u8)> = Vec::new();
        for item in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match item.split_once('>') {
                Some((a, b)) => {
                    if let (Some(a), Some(b)) = (parse(a), parse(b)) {
                        wants.push((Some(a), b));
                    }
                }
                None => {
                    if let Some(b) = parse(item) {
                        wants.push((None, b));
                    }
                }
            }
        }
        let mut marked = 0;
        for i in 1..self.rows.len() {
            let (Some(prev), Some(here)) = (self.rows[i - 1], self.rows[i]) else {
                continue;
            };
            let (Some(p), Some(h)) = (prev.state, here.state) else {
                continue;
            };
            if p == h {
                continue;
            }
            if wants.iter().any(|&(from, to)| to == h && from.is_none_or(|f| f == p)) {
                self.reseed[i] = true;
                marked += 1;
            }
        }
        marked
    }

    /// The input rows that re-seed, and the file's `t` at each, for the log.
    pub fn reseed_rows(&self) -> Vec<(usize, f64)> {
        self.reseed
            .iter()
            .enumerate()
            .filter(|(_, r)| **r)
            .map(|(i, _)| (i, self.clock[i].1))
            .collect()
    }

    /// Seconds the file's inputs cover: at the fixed step, or on the file's
    /// own clock when it has one.
    pub fn seconds(&self, step: f32) -> f32 {
        if self.variable {
            self.dts.iter().skip(1).sum::<f32>() + step
        } else {
            self.inputs.len() as f32 * step
        }
    }

    /// The step the next frame is to take, on the file's clock; `None` for a
    /// fixed-step file. The timeline system runs before the rider and asks
    /// this, so the wave and the rider advance by the same amount.
    pub fn peek_dt(&self) -> Option<f32> {
        if !self.variable {
            return None;
        }
        self.dts.get(self.cursor).copied()
    }

    /// The dt of the row [`InputReplay::next`] last returned.
    pub fn last_dt(&self) -> f32 {
        self.last_dt
    }

    /// The source's frame number and `t` for the row last returned.
    pub fn last_clock(&self) -> Option<(Option<i64>, f64)> {
        self.cursor.checked_sub(1).and_then(|i| self.clock.get(i).copied())
    }

    /// Whether the row the next frame takes is a seed.
    fn seeding_next(&self) -> bool {
        self.cursor == 0 || self.reseed.get(self.cursor).copied().unwrap_or(false)
    }

    /// The wave to hold the timeline at, when the next frame is a seed and
    /// the wave can be put back for it.
    ///
    /// The timeline runs before the rider in the frame, so it sets the wave
    /// from this rather than advancing it; the warped surface the seed frame
    /// rides is then the recorded one -- exactly, from the file's own wave
    /// columns, or at the clock a [`WaveSeed`] gives, for the real game's.
    pub fn pending_wave(&self) -> Option<PendingWave> {
        if !self.seeding_next() {
            return None;
        }
        let seed = if self.cursor == 0 {
            Some(self.seed)
        } else {
            self.rows.get(self.cursor).copied().flatten()
        }?;
        if let Some((c, p)) = seed.wave {
            return Some(PendingWave::Exact(c, p));
        }
        // An explicit `KSPS_REPLAY_WAVE` wins; otherwise the real wave's own
        // clock when the file has it. The accumulator is integrated from it
        // rather than copied: the real `rw_phase` runs across waves and with
        // the opposite sign, so it is not this timeline's number.
        match (self.wave_seed, seed.rw_clock) {
            (Some(w), _) => Some(PendingWave::Clock(w.clock_at(seed.t))),
            (None, Some(c)) => Some(PendingWave::Clock(c)),
            (None, None) => None,
        }
    }

    /// What this frame should do, or `None` once the file is used up.
    pub fn next(&mut self) -> Option<Step> {
        let i = self.cursor;
        self.cursor += 1;
        if self.variable {
            self.last_dt = self.dts.get(i).copied().unwrap_or(1.0 / 60.0);
        }
        let datum = self.datum;
        let lowered = |mut s: Seed| {
            if s.real {
                s.at.y -= datum;
            }
            s
        };
        if i == 0 {
            return Some(Step::Seed(
                lowered(self.seed),
                self.inputs.first().copied().unwrap_or_default(),
            ));
        }
        let input = self.inputs.get(i).copied()?;
        if self.reseed[i]
            && let Some(seed) = self.rows[i]
        {
            return Some(Step::Seed(lowered(seed), input));
        }
        Some(Step::Drive(input))
    }
}

/// Read a `# buttons:` header into a map from the file's bits to ours, by
/// name. Unrecognised names are dropped rather than guessed at.
fn button_map(spec: &str) -> [u8; 32] {
    let mut map = [0u8; 32];
    let mut any = false;
    for token in spec.split([' ', ',', ';']).filter(|t| !t.is_empty()) {
        let Some((bit, name)) = token.split_once('=') else {
            continue;
        };
        let bit = bit.trim().trim_start_matches("bit");
        let Ok(bit) = bit.parse::<usize>() else { continue };
        if bit >= 32 {
            continue;
        }
        let ours = match name.trim().to_ascii_lowercase().as_str() {
            "cross" | "x" => CROSS,
            "square" | "s" => SQUARE,
            "circle" | "c" => CIRCLE,
            "triangle" | "t" => TRIANGLE,
            _ => 0,
        };
        map[bit] = ours;
        any = true;
    }
    if any {
        map
    } else {
        std::array::from_fn(|b| if b < 8 { 1u8 << b } else { 0 })
    }
}

/// Recorded inputs as the controls [`pad::read`] would have produced.
pub fn controls_from(input: Input) -> pad::Controls {
    pad::from_recorded(input.stick.x, input.stick.y, input.buttons & CROSS != 0, {
        if input.buttons & TRIANGLE != 0 {
            Some(pad::Move::TailSlide)
        } else if input.buttons & CIRCLE != 0 {
            Some(pad::Move::GrabTurn)
        } else if input.buttons & SQUARE != 0 {
            Some(pad::Move::Carve)
        } else {
            None
        }
    })
}

/// Put the rider where a recorded row has him. See [`InputReplay`] for what
/// this can and cannot carry over.
pub fn seed(surfer: &mut Surfer, rider: &mut Rider, sample: &WaveSample, seed: &Seed) {
    if seed.real {
        seed_real(surfer, rider, sample, seed);
        return;
    }
    let airborne = seed.airborne.unwrap_or(false);
    surfer.x = seed.at.x;
    surfer.at = seed.at;
    surfer.placed = true;
    surfer.airborne = airborne;
    surfer.fall = None;
    let (point, row, normal) = sample.project(seed.at);
    surfer.row = row;
    surfer.was = Vec2::new(surfer.x, row);
    if !airborne {
        surfer.at = point;
        surfer.up = normal;
    }
    if let Some(v) = seed.vel {
        let across = if airborne {
            surfer.vertical = v.y;
            v.z
        } else {
            let t = sample.across_tangent(surfer.x, surfer.row);
            surfer.vertical = 0.0;
            v.z * t.x + v.y * t.y
        };
        surfer.vel = Vec2::new(v.x, across);
        surfer.speed = surfer.vel.length();
        if Vec2::new(v.x, v.z).length() > 0.05 {
            let heading = v.z.atan2(v.x);
            surfer.heading = heading;
            surfer.travel = heading;
            surfer.facing = if heading.cos() < 0.0 { -1.0 } else { 1.0 };
        }
    }
    if let Some(state) = seed.state {
        rider.state = state;
        rider.frames = 0;
    }
    // One of this rebuild's own files: its full model state, exactly.
    if let Some(model) = &seed.model {
        apply_model(surfer, rider, model);
    }
}

/// Put the rider where a real-game row has him, as a fresh ride.
///
/// Everything internal to this model starts from rest -- a new
/// [`Surfer`] and the row's state, its frame count at zero -- because the
/// real file has none of it, and a seed taken at the start of a ride (a
/// take-off, or the first standing frame) is a moment where the real
/// rider's own turn ramp and timers are near rest too. What the row does
/// give:
///
/// - position, re-solved onto this model's surface on the water as
///   [`seed`] does;
/// - velocity: the derivative of the recorded position (see
///   `InputReplay::derive_velocities`), along the crest exactly and across
///   the face as its component along the cross-section's tangent;
/// - heading: from `yaw` when the file has it, otherwise from the velocity.
///   Both are converted into this model's own frame, whose second axis runs
///   along the cross-section's tangent rather than along world z: a
///   pointing `(cos h, sin h)` there is `(cos h, t.z sin h)` in the (x, z)
///   plane, so `h = atan2(sin(yaw) / t.z, cos(yaw))`;
/// - the state, through [`real_state`].
pub fn seed_real(surfer: &mut Surfer, rider: &mut Rider, sample: &WaveSample, seed: &Seed) {
    let airborne = seed.airborne.unwrap_or(false);
    *surfer = Surfer::new(seed.at.x, sample.rows());
    *rider = Rider::default();
    surfer.x = seed.at.x;
    surfer.at = seed.at;
    surfer.placed = true;
    surfer.airborne = airborne;
    let (point, row, normal) = sample.project(seed.at);
    surfer.row = row;
    surfer.was = Vec2::new(surfer.x, row);
    if !airborne {
        surfer.at = point;
        surfer.up = normal;
    }
    // The tangent as (dz, dy); its z part is how far a unit along it moves
    // in world z.
    let t = sample.across_tangent(surfer.x, surfer.row);
    let to_model = |dir_x: f32, dir_z: f32| -> f32 {
        if airborne || t.x.abs() < 0.05 {
            dir_z.atan2(dir_x)
        } else {
            (dir_z / t.x).atan2(dir_x)
        }
    };
    if let Some(v) = seed.vel {
        let across = if airborne {
            surfer.vertical = v.y;
            v.z
        } else {
            surfer.vertical = 0.0;
            v.z * t.x + v.y * t.y
        };
        surfer.vel = Vec2::new(v.x, across);
        surfer.speed = surfer.vel.length();
        if surfer.vel.length() > 0.05 {
            surfer.travel = surfer.vel.y.atan2(surfer.vel.x);
            surfer.heading = surfer.travel;
        }
    }
    if let Some(yaw) = seed.yaw {
        surfer.heading = to_model(yaw.cos(), yaw.sin());
    }
    surfer.facing = if surfer.heading.cos() < 0.0 { -1.0 } else { 1.0 };
    if let Some(state) = seed.state {
        rider.state = real_state(state);
        rider.frames = 0;
    }
}

// ---------------------------------------------------------------------------
// Engine mode
// ---------------------------------------------------------------------------

/// `KSPS_TELEMETRY=<path>` in engine mode: one row per engine tick, the
/// `SCHEMA.md` columns and nothing else, from the [`TickRecord`] the engine
/// publishes after each tick (this is the CSV sink; the record is the
/// engine's). `stick_y` is the engine's own control 3 (-1 for up, as the
/// real-game files have it) and `buttons` its bits, so the file replays
/// through `KSPS_INPUT_REPLAY` as it is. Position and velocity are the rider
/// node's (`RiderState::pos`, `velocity`); `zone` is left empty, which the
/// schema allows for a side that cannot supply it.
#[derive(Resource)]
pub struct EngineTelemetry {
    out: BufWriter<File>,
    path: PathBuf,
    /// Rows written so far.
    pub rows: u64,
}

/// The header of an engine-mode file, `beach` named in the first line.
pub fn engine_header(beach: &str) -> Vec<String> {
    let bits: Vec<String> = pad::REAL_BUTTONS
        .iter()
        .map(|b| format!("bit{}={}", b.bit, b.playstation.to_ascii_lowercase()))
        .collect();
    vec![
        format!("# source: rebuild, beach: {beach}, fps: 60, step: fixed 1/60, driven by the ported engine"),
        format!("# buttons: {}", bits.join(" ")),
        "# position, velocity: the engine's rider node, after the tick".to_string(),
        "# zone: empty, the session does not expose it".to_string(),
        "# stick_x, stick_y: the engine's controls 2 and 3 as given, stick_y -1 for up".to_string(),
        COLUMNS.to_string(),
    ]
}

/// One row: the record of the tick just taken, `frame` counting from 0.
pub fn engine_line(rec: &TickRecord) -> String {
    let frame = rec.tick.saturating_sub(1);
    let f = |v: f32| format!("{v:.5}");
    format!(
        "{:.9},{frame},{},{},{},{},{},{},{:x},,{},{},{},{:x}",
        (frame + 1) as f64 / 60.0,
        f(rec.pos[0]),
        f(rec.pos[1]),
        f(rec.pos[2]),
        f(rec.velocity[0]),
        f(rec.velocity[1]),
        f(rec.velocity[2]),
        rec.state,
        u8::from(rec.airborne),
        rec.stick_x,
        rec.stick_y,
        rec.buttons,
    )
}

impl EngineTelemetry {
    /// Open `KSPS_TELEMETRY`, if it is set, and write the header.
    pub fn from_env(beach: &str) -> Option<EngineTelemetry> {
        let path = PathBuf::from(crate::dev_env::var_os("KSPS_TELEMETRY")?);
        Self::create(path, beach)
    }

    pub fn create(path: PathBuf, beach: &str) -> Option<EngineTelemetry> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = crate::sink::create_dir_all(dir);
        }
        let mut out = match File::create(&path) {
            Ok(f) => BufWriter::new(f),
            Err(e) => {
                error!("KSPS_TELEMETRY: cannot create {}: {e}", path.display());
                return None;
            }
        };
        for line in engine_header(beach) {
            if writeln!(out, "{line}").is_err() {
                error!("KSPS_TELEMETRY: cannot write {}", path.display());
                return None;
            }
        }
        info!("telemetry: writing {} (engine mode)", path.display());
        Some(EngineTelemetry { out, path, rows: 0 })
    }

    /// Write the row for the tick just taken.
    pub fn write(&mut self, rec: &TickRecord) {
        if writeln!(self.out, "{}", engine_line(rec)).is_err() {
            error!("KSPS_TELEMETRY: write to {} failed", self.path.display());
        }
        self.rows += 1;
        if self.rows % 60 == 0 {
            let _ = self.out.flush();
        }
    }
}

/// The sink: one row for each tick the engine published.
fn write_engine_row(rec: Res<TickRecord>, mut t: ResMut<EngineTelemetry>) {
    if rec.tick > 0 {
        t.write(&rec);
    }
}

/// Engine mode's telemetry: open `KSPS_TELEMETRY` and write a row after each
/// engine tick. Call after [`crate::engine_mode::install`].
pub fn install_engine(app: &mut App, beach: &str) {
    let Some(t) = EngineTelemetry::from_env(beach) else { return };
    app.insert_resource(t).add_systems(
        FixedUpdate,
        write_engine_row
            .after(crate::engine_mode::tick)
            .run_if(resource_changed::<TickRecord>),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# source: real, beach: BELLS, fps: 60\n\
        # buttons: bit0=square bit3=cross bit5=start\n\
        t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons\n\
        0.0,0,,,,,,,4,,,,,\n\
        0.016,1,10.0,1.0,-30.0,2.0,0.5,-1.0,4a,e,0,0.5,-1.0,9\n\
        0.033,2,10.1,1.0,-30.0,,,,4a,,0,1.5,0.0,20\n\
        0.050,3,10.2,1.0,-30.0,,,,4a,,0,,,\n";

    #[test]
    fn the_seed_is_the_first_row_with_a_position() {
        let r = InputReplay::parse(FILE).expect("parse");
        assert_eq!(r.seed.at, Vec3::new(10.0, 1.0, -30.0));
        assert_eq!(r.seed.vel, Some(Vec3::new(2.0, 0.5, -1.0)));
        assert_eq!(r.seed.state, Some(0x4a));
        assert_eq!(r.seed.airborne, Some(false));
        // The rows before it are dropped, the seed row is input 0.
        assert_eq!(r.inputs.len(), 3);
        assert_eq!(r.blank_inputs, 1);
    }

    #[test]
    fn buttons_are_read_by_name_from_the_header() {
        let r = InputReplay::parse(FILE).expect("parse");
        // 9 = their bit0 (square) | bit3 (cross)
        assert_eq!(r.inputs[0].buttons, SQUARE | CROSS);
        // 0x20 = their bit5, start, which the model has no use for.
        assert_eq!(r.inputs[1].buttons, 0);
        // And the stick is clamped to the schema's range.
        assert_eq!(r.inputs[1].stick, Vec2::new(1.0, 0.0));
    }

    #[test]
    fn the_first_step_seeds_and_the_rest_drive() {
        let mut r = InputReplay::parse(FILE).expect("parse");
        assert!(matches!(r.next(), Some(Step::Seed(..))));
        assert!(matches!(r.next(), Some(Step::Drive(i)) if i.stick.x == 1.0));
        assert!(matches!(r.next(), Some(Step::Drive(_))));
        assert!(r.next().is_none());
    }

    #[test]
    fn a_dropped_frame_holds_the_inputs_before_it() {
        let text = "t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons
            0,10,1,2,3,,,,4a,,0,0.5,0,0
            0,11,1,2,3,,,,4a,,0,-0.5,0,0
            0,14,1,2,3,,,,4a,,0,1.0,0,0
";
        let r = InputReplay::parse(text).expect("parse");
        let xs: Vec<f32> = r.inputs.iter().map(|i| i.stick.x).collect();
        assert_eq!(xs, vec![0.5, -0.5, -0.5, -0.5, 1.0]);
    }

    #[test]
    fn the_wave_and_the_model_state_round_trip() {
        let mut s = Surfer::new(52.0181, 15.0);
        s.heading = -3.0123457;
        s.vel = Vec2::new(-3.6714, 0.123_456_79);
        s.lean = 17.25;
        s.lean_step = -7;
        s.turn.dir = 4;
        s.turn.rate = 133.33333;
        s.at = Vec3::new(51.785_82, 0.002_970_1, -19.026_15);
        s.landing = 0.1;
        s.prelaunch = true;
        let r = Rider { state: 0x1c, frames: 41 };
        let values = model_values(&s, &r);
        let model: String = values.iter().map(|x| format!(",{x}")).collect();
        let text = format!(
            "{COLUMNS},{}\n0.016666668,0,1,2,3,,,,1c,,0,0,0,0,{},{}{model}\n",
            extra_header(),
            0.016_666_668f32,
            0.000_998_888_9f32,
        );
        let replay = InputReplay::parse(&text).expect("parse");
        assert_eq!(replay.seed.wave, Some((0.016_666_668, 0.000_998_888_9)));
        let back = replay.seed.model.expect("all m_ columns present");
        assert_eq!(back, values, "every value comes back bit for bit");
        let (mut s2, mut r2) = (Surfer::new(0.0, 15.0), Rider::default());
        apply_model(&mut s2, &mut r2, &back);
        assert_eq!(model_values(&s2, &r2), values);
        assert_eq!(r2.frames, 41);
        assert!(s2.prelaunch);
    }

    #[test]
    fn a_file_without_the_extra_columns_seeds_as_before() {
        let r = InputReplay::parse(FILE).expect("parse");
        assert_eq!(r.seed.wave, None);
        assert!(r.seed.model.is_none());
        assert_eq!(r.pending_wave(), None);
        // FILE says `source: real`, so it steps on its own clock; a rebuild
        // file at the fixed step does not.
        assert!(r.variable && r.real);
        let own = format!("# source: rebuild, beach: BELLS, fps: 60, step: fixed 1/60\n{}", &FILE[FILE.find('\n').unwrap() + 1..]);
        let r = InputReplay::parse(&own).expect("parse");
        assert!(!r.variable && !r.real);
        assert_eq!(r.peek_dt(), None);
    }

    /// The real game's tap: variable step, stick up is -1, PC key names.
    const REAL: &str = "# source: real, beach: SEBASTIAN, rate: variable\n\
        # buttons: bit0=triangle bit1=J bit2=G\n\
        t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons\n\
        0.00000,100,10.0,0.7,-5.0,3.0,0.0,3.0,6,e,0,0,-1,0\n\
        0.02500,101,10.1,0.7,-4.9,3.0,0.0,3.0,6,e,0,0,-1,0\n\
        0.05500,103,10.2,0.7,-4.8,3.0,0.0,3.0,2,e,0,0,-1,1\n\
        0.08000,104,10.3,0.7,-4.7,3.0,0.0,3.0,2,e,0,1,0,6\n\
        0.10000,105,10.4,0.7,-4.6,3.0,0.0,3.0,4a,e,0,-1,0,0\n";

    #[test]
    fn a_real_file_steps_on_its_own_clock() {
        let mut r = InputReplay::parse(REAL).expect("parse");
        assert!(r.real && r.variable);
        // One input per row: the missing frame 102 is a longer step, not a
        // padded row.
        assert_eq!(r.inputs.len(), 5);
        assert!(matches!(r.next(), Some(Step::Seed(..))));
        assert_eq!(r.peek_dt(), Some(0.025));
        assert!(matches!(r.next(), Some(Step::Drive(_))));
        assert!((r.last_dt() - 0.025).abs() < 1e-6);
        assert!((r.peek_dt().unwrap() - 0.03).abs() < 1e-6);
        assert_eq!(r.last_clock(), Some((Some(101), 0.025)));
    }

    #[test]
    fn a_real_file_has_up_negative_and_pc_buttons() {
        let r = InputReplay::parse(REAL).expect("parse");
        // stick_y -1 is up on the real side; this model's thrust is +1.
        assert_eq!(r.inputs[0].stick.y, 1.0);
        // bit0 is named triangle; J and G are not anything this model reads.
        assert_eq!(r.inputs[2].buttons, TRIANGLE);
        assert_eq!(r.inputs[3].buttons, 0);
        // Velocity is the derivative of position, not the file's momentum.
        let v = r.rows[1].unwrap().vel.unwrap();
        assert!((v.x - 0.2 / 0.055).abs() < 1e-3, "{v:?}");
    }

    #[test]
    fn rides_are_reseeded_where_the_state_says() {
        let mut r = InputReplay::parse(REAL).expect("parse");
        assert_eq!(r.set_reseed("02"), 1);
        assert_eq!(r.reseed_rows(), vec![(2, 0.055)]);
        r.wave_seed = Some(WaveSeed::Offset(10.0));
        assert!(matches!(r.pending_wave(), Some(PendingWave::Clock(c)) if c == 10.0));
        r.next();
        assert_eq!(r.pending_wave(), None);
        r.next();
        assert!(matches!(r.pending_wave(), Some(PendingWave::Clock(c)) if (c - 10.055).abs() < 1e-4));
        assert!(matches!(r.next(), Some(Step::Seed(s, _)) if s.state == Some(2)));
        assert!(matches!(r.next(), Some(Step::Drive(_))));

        let mut r = InputReplay::parse(REAL).expect("parse");
        assert_eq!(r.set_reseed("02>4a"), 1);
        assert_eq!(r.reseed_rows(), vec![(4, 0.1)]);
        assert_eq!(WaveSeed::parse("restart:3.5"), Some(WaveSeed::Restart(3.5)));
        assert_eq!(WaveSeed::parse("-2"), Some(WaveSeed::Offset(-2.0)));
    }

    #[test]
    fn the_live_respawn_state_seeds_as_paddling() {
        assert_eq!(real_state(0x04), 0x06);
        assert_eq!(real_state(0x02), 0x02);
        assert_eq!(real_state(0x4a), 0x4a);
    }

    #[test]
    fn our_own_header_maps_onto_ourselves() {
        let bits: Vec<String> = BUTTON_BITS
            .iter()
            .map(|(b, n)| format!("bit{b}={n}"))
            .collect();
        let map = button_map(&bits.join(" "));
        for (b, _) in BUTTON_BITS {
            assert_eq!(map[b as usize], 1 << b);
        }
    }

    /// `KSPS_TELEMETRY` in engine mode: one row per tick, the schema's
    /// columns, and two runs of the same script give the same bytes.
    #[test]
    fn engine_mode_writes_telemetry() {
        use ksps_formats::engine::session::Session;
        use ksps_formats::engine::state::Inputs;
        let root = ksps_formats::engine::testdata::game()
            .unwrap_or_default()
            .join("Game/Data");
        if Session::with_seed(&root, "SEBASTIAN", 1).is_err() {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
        let run = |name: &str| -> String {
            let path = std::env::temp_dir().join(format!("ksps_engine_telemetry_{name}.csv"));
            let mut s = Session::with_seed(&root, "SEBASTIAN", 1).unwrap();
            let mut t = EngineTelemetry::create(path.clone(), "SEBASTIAN").unwrap();
            for i in 0..150u64 {
                let inputs = Inputs {
                    stick_x: if i > 90 { 1.0 } else { 0.0 },
                    stick_y: -1.0,
                    buttons: 0,
                };
                s.tick(inputs.clone());
                t.write(&TickRecord::of(i + 1, s.rider(), &inputs));
            }
            drop(t);
            let text = crate::data::read_to_string(&path).unwrap();
            let _ = crate::sink::remove_file(&path);
            text
        };
        let a = run("a");
        assert_eq!(a, run("b"), "two runs of one script write the same bytes");
        let mut lines = a.lines().filter(|l| !l.starts_with('#'));
        assert_eq!(lines.next(), Some(COLUMNS));
        let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
        assert_eq!(rows.len(), 150, "one row per tick");
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r.len(), 14, "row {i}: {r:?}");
            assert_eq!(r[1], i.to_string());
        }
        assert!(rows[0][0].parse::<f64>().unwrap() > 0.0);
        assert_eq!(rows[149][11], "1", "stick_x as given");
        assert_eq!(rows[149][12], "-1", "stick_y -1 for up");
        let t = |r: &Vec<&str>| r[0].parse::<f64>().unwrap();
        assert!((t(&rows[149]) - t(&rows[0]) - 149.0 / 60.0).abs() < 1e-6);
    }
}
