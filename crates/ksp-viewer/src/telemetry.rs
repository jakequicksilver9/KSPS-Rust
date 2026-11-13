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
//! - `KSP_TELEMETRY=<path>` writes the CSV, in play and under
//!   `KSP_RIDESTATS` alike. Nothing is written, and nothing changes, when it
//!   is unset.
//! - `KSP_INPUT_REPLAY=<csv>` drives the rider from the `stick_x`, `stick_y`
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
//! | `stick_x,stick_y` | the turn and the thrust the model was given this frame: the stick after the engine's 0.2 dead zone as [`pad::read`] conditions it, with the speed button already folded into the thrust -- or the pilot's, under `KSP_RIDESTATS` |
//! | `buttons` | [`BUTTON_BITS`] |

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use bevy::prelude::*;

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
}

impl Telemetry {
    /// Open `KSP_TELEMETRY`, if it is set, and write the header.
    ///
    /// `beach` names the stash for the header; `fixed` says whether the run
    /// steps at a fixed 1/60 or at the real frame time.
    pub fn from_env(beach: &str, fixed: bool, replaying: Option<&Path>) -> Option<Telemetry> {
        let path = PathBuf::from(std::env::var_os("KSP_TELEMETRY")?);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = match File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                error!("KSP_TELEMETRY: cannot create {}: {e}", path.display());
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
            (None, true) => "the KSP_RIDESTATS pilot".to_string(),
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
            "# then m_*: this rebuild's rider-model state after the step (surf::Surfer and surf::Rider fields, round-trip), so KSP_INPUT_REPLAY can seed a replay of this file exactly; empty during a fall. See tools/compare/TELEMETRY.md".to_string(),
            format!("{COLUMNS},{}", extra_header()),
        ];
        for line in header {
            if writeln!(out, "{line}").is_err() {
                error!("KSP_TELEMETRY: cannot write {}", path.display());
                return None;
            }
        }
        info!("telemetry: writing {}", path.display());
        Some(Telemetry {
            out,
            path,
            frame: 0,
            t: 0.0,
        })
    }

    /// Write one simulation frame, `dt` seconds after the last.
    pub fn write(&mut self, dt: f32, row: &Row) {
        self.t += dt as f64;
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
            "{:.9},{},{x},{y},{z},{vx},{vy},{vz},{:x},{},{},{},{},{:x},{clock},{phase}{model}",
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
        );
        if writeln!(self.out, "{line}").is_err() {
            error!("KSP_TELEMETRY: write to {} failed", self.path.display());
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
    }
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
}

impl InputReplay {
    /// Load `KSP_INPUT_REPLAY`, if it is set.
    pub fn from_env() -> Option<InputReplay> {
        let path = PathBuf::from(std::env::var_os("KSP_INPUT_REPLAY")?);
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
                error!("KSP_INPUT_REPLAY: {}: {e}", path.display());
                None
            }
        }
    }

    pub fn load(path: &Path) -> Result<InputReplay, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        InputReplay::parse(&text).map(|mut r| {
            r.path = path.to_path_buf();
            r
        })
    }

    /// Parse the CSV. Column order is taken from the header line, and the
    /// button bits from a `# buttons:` comment when there is one.
    pub fn parse(text: &str) -> Result<InputReplay, String> {
        let mut columns: Option<Vec<String>> = None;
        // Recorded bit -> our bit. Ours by default.
        let mut remap: [u8; 32] = std::array::from_fn(|b| if b < 8 { 1u8 << b } else { 0 });
        let mut seed: Option<Seed> = None;
        let mut inputs = Vec::new();
        let mut blank = 0usize;
        let mut first_frame: Option<i64> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix('#') {
                if let Some(spec) = comment.trim().strip_prefix("buttons:") {
                    remap = button_map(spec);
                }
                continue;
            }
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let Some(cols) = &columns else {
                columns = Some(cells.iter().map(|s| s.to_ascii_lowercase()).collect());
                continue;
            };
            let get = |name: &str| -> Option<&str> {
                let i = cols.iter().position(|c| c == name)?;
                cells.get(i).copied().filter(|s| !s.is_empty())
            };
            let num = |name: &str| get(name).and_then(|s| s.parse::<f32>().ok());
            let frame = get("frame").and_then(|s| s.parse::<i64>().ok());
            if seed.is_none() {
                let (Some(x), Some(y), Some(z)) = (num("x"), num("y"), num("z")) else {
                    // A leading row with no position cannot seed anything;
                    // the first one that can is the start.
                    continue;
                };
                let vel = match (num("vx"), num("vy"), num("vz")) {
                    (Some(a), Some(b), Some(c)) => Some(Vec3::new(a, b, c)),
                    _ => None,
                };
                seed = Some(Seed {
                    at: Vec3::new(x, y, z),
                    vel,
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
                });
                first_frame = frame;
            }
            // Placed by frame number, not by row, so a tap that dropped a
            // frame does not shift every input after it: a missing frame
            // holds the inputs of the one before, the way a held stick does.
            if let (Some(f), Some(f0)) = (frame, first_frame) {
                let offset = (f - f0).max(0) as usize;
                if offset < inputs.len() {
                    continue;
                }
                while inputs.len() < offset {
                    let last = inputs.last().copied().unwrap_or_default();
                    inputs.push(last);
                }
            }
            let stick = Vec2::new(
                num("stick_x").unwrap_or(0.0).clamp(-1.0, 1.0),
                num("stick_y").unwrap_or(0.0).clamp(-1.0, 1.0),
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
        }
        let seed = seed.ok_or("no row with a position to start from")?;
        Ok(InputReplay {
            path: PathBuf::new(),
            seed,
            inputs,
            cursor: 0,
            blank_inputs: blank,
        })
    }

    /// Seconds the file's inputs cover at the fixed step.
    pub fn seconds(&self, step: f32) -> f32 {
        self.inputs.len() as f32 * step
    }

    /// The wave clock and phase to hold the timeline at, while the seed
    /// frame has not been taken yet and the file carries them.
    ///
    /// The timeline runs before the rider in the frame, so it sets the wave
    /// from this rather than advancing it; the warped surface the seed frame
    /// rides is then the recorded one.
    pub fn pending_wave(&self) -> Option<(f32, f32)> {
        if self.cursor == 0 { self.seed.wave } else { None }
    }

    /// What this frame should do, or `None` once the file is used up.
    pub fn next(&mut self) -> Option<Step> {
        let i = self.cursor;
        self.cursor += 1;
        if i == 0 {
            return Some(Step::Seed(self.seed, self.inputs.first().copied().unwrap_or_default()));
        }
        self.inputs.get(i).copied().map(Step::Drive)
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
}
