//! A free-surf session from the shipped game files alone: the wave timeline
//! ([`super::timeline`]) and the rider step ([`super::step`]) run together,
//! one fixed 1/60 frame at a time, the way the game's session update runs
//! them (the wave ticks first, then the rider; a respawn's wave start comes
//! after the rider in the same frame).
//!
//! The first frame is the respawn routine's output (`FUN_00514420`,
//! `tools/compare/SESSION_START.md`): wave slot 0, state 5 (lying still), the
//! respawn point, then the h = 0 player update for the surface query's
//! outputs. The words the account labels FITTED or MEASURED (no source in the
//! binary) are the account's values, and say so below.
//!
//! What the recordings fed the step (`ORACLE-FED`) has a play behaviour here:
//! the session never has a next record, so `World::oracle` is `None` and each
//! path takes its port's own prediction where it has one, else holds the
//! value it had; every firing is a note ([`Session::notes`]):
//!
//! - `duck_ratio` (`0x47`): no longer read from record N+1; computed from
//!   the break-segment table (`duck.rs`), kept across frames in play.
//! - `pelvis_bone`: the posed bone (`clip_pelvis`) when it can be posed,
//!   else the rider node; the water entry from the computed test;
//!   `unported:pelvis bone (...)`.
//! - `anim_offset`, `clip_finished`: the session always carries the
//!   controller (`timers`), so the port's own values; without one, 0 and
//!   "not finished" (`unported:clip end (no controller)`).
//! - the query outputs (`query_point` .. `tube_refused`, `pelvis_query`,
//!   `flight_query`): never, the session's wave always has a `wave2` region,
//!   so the ported solve runs.
//!
//! A state the step does not port holds the rider (note
//! `not ported: state 0xNN`); after 120 such ticks the ported respawn
//! routine respawns it, as the game's wiped branch would.

use std::path::Path;

use super::limits::{self, LIMIT_MARKERS};
use super::ride::{self, Markers};
use super::state::{Frame, Inputs, RiderState, WaveGlobals};
use super::step::{World, ported, step_with_timers};
use super::surface::{self, WaveSetup};
use super::takeoff::{self, TAKEOFF_MARKERS};
use super::timeline::{DT, Rolls, Timeline, w2};
use crate::Result;
use crate::install::{DirInstall, Install};

/// Ticks a rider may spend in a state the step does not port before the
/// session respawns it (two seconds).
pub const UNPORTED_RESPAWN_TICKS: u32 = 120;

/// `wave2` offsets of the wave build's products the rider reads
/// (SNAPSHOT.md).
const W2_GRID_BOX: usize = 0x190;
const W2_MARKERS: usize = 0x4d74;
const W2_WAVEDATA: usize = 0x68dc;
const W2_ITER_CAP: usize = 0x4;

/// The player and body regions' sizes, as the recorder takes them.
const PLAYER_LEN: usize = 0x2000;
const BODY_LEN: usize = 0x100;

/// How the generator is reseeded at each respawn's wave start.
#[derive(Debug, Clone, Copy)]
enum Reseed {
    /// From the system clock, as the game reseeds from
    /// `QueryPerformanceCounter` (`0x4da11b`).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Clock,
    /// A fixed sequence: each reseed is the next draw of a generator
    /// seeded with the session's seed, so a run is reproducible.
    Fixed(u32),
    /// From a caller-supplied source, called once per respawn: the web
    /// build's stand-in for the clock (`Session::from_install_reseeded`).
    Source(fn() -> u32),
}

pub struct Session {
    /// One per `.BEACH` row.
    setups: Vec<WaveSetup>,
    timeline: Timeline,
    wave: WaveGlobals,
    rider: RiderState,
    timers: Option<Vec<u8>>,
    prev_buttons: u32,
    notes: Vec<String>,
    /// The session start's notes (its h = 0 update) are kept into the
    /// first tick's.
    carry_notes: bool,
    unported: u32,
    /// The `0x47` ratio held from the last duck-dive frame
    /// (`limits::hold_duck_ratio`).
    duck_ratio: Option<f32>,
    /// The rider generator's word `*(0x6ed9b8)` (`tube::hold_generator`),
    /// seeded with the session's seed.
    generator: Option<u32>,
    /// Whether the tube balance may crash the rider (`tube::hold_balance_falls`);
    /// on unless [`Session::set_balance_falls`] turns it off.
    balance_falls: bool,
    /// Whether the matcher's flag-0x80 rows need the full special meter
    /// (`trick::hold_meter_gate`); on unless [`Session::set_meter_gate`]
    /// turns it off.
    meter_gate: bool,
    reseed: Reseed,
    seeds: Vec<u32>,
    /// The rider step's tables row when it differs from the timeline's
    /// ([`Session::with_table_row`]); cleared at the next wave start.
    table_row: Option<usize>,
    /// The level objects and the session clock they spawn on (objects.rs).
    objects: super::objects::Play,
}

#[cfg(not(target_arch = "wasm32"))]
fn clock_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x2545_f491, |d| d.as_nanos() as u32)
}

/// There is no system clock to read on wasm32 and `Session::new` is not
/// built there; only `Reseed::Clock` (never made there) names this. The
/// value is a constant, so a web build that wants a fresh seed at every
/// respawn must use [`Session::from_install_reseeded`] with its own source.
#[cfg(target_arch = "wasm32")]
fn clock_seed() -> u32 {
    0x2545_f491
}

fn load_setups(inst: &dyn Install, beach: &str) -> Result<Vec<WaveSetup>> {
    let first = WaveSetup::load_in(inst, beach, 0)?;
    let n = first.beach_rows;
    let mut v = vec![first];
    for w in 1..n {
        v.push(WaveSetup::load_in(inst, beach, w)?);
    }
    Ok(v)
}

fn put_f(b: &mut [u8], o: usize, v: f32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_u(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_v(b: &mut [u8], o: usize, v: [f32; 3]) {
    for (i, x) in v.iter().enumerate() {
        put_f(b, o + 4 * i, *x);
    }
}

/// The wave build's products the rider reads, into a `wave2` region: the
/// grid box, the marker records the ported arms read (column, row, point;
/// `FUN_005bcda0` as `WaveSetup::marker_point` rebuilds it), and the row's
/// `WAVEDATA.DAT` record.
fn write_build(setup: &WaveSetup, flip: bool, e: &mut Vec<u8>) {
    if e.len() < w2::LEN {
        e.resize(w2::LEN, 0);
    }
    for (i, v) in [setup.xlo, setup.xhi, setup.zlo, setup.zhi]
        .iter()
        .enumerate()
    {
        put_f(e, W2_GRID_BOX + 4 * i, *v);
    }
    let records = Markers::records()
        .into_iter()
        .chain(LIMIT_MARKERS)
        .chain(TAKEOFF_MARKERS)
        .chain([(0x1d, 13.0, 9.0)]);
    for (idx, col, row) in records {
        let o = W2_MARKERS + 32 * idx;
        put_f(e, o, col);
        put_f(e, o + 4, row);
        put_v(e, o + 8, setup.marker_point(col, row, flip));
    }
    if let Some(rec) = &setup.wavedata {
        for (i, v) in rec.values.iter().enumerate() {
            let bits = match v {
                crate::wavedata::Value::Float(f) => f.to_bits(),
                crate::wavedata::Value::Int(n) => *n as u32,
                crate::wavedata::Value::Color(c) => *c,
            };
            put_u(e, W2_WAVEDATA + 4 * i, bits);
        }
    }
}

/// `FUN_004ae080` (the wave start's player hook): `M+0xa94 :=` the unit flat
/// direction from marker `0x17` to marker `0x1d`, `M+0xaa0 := ±(a × up)`,
/// minus when the break flag is set (SESSION_START.md section 3, AXIS).
fn write_axes(setup: &WaveSetup, flip: bool, pl: &mut [u8]) {
    let m17 = setup.marker_point(11.0, 9.0, flip);
    let m1d = setup.marker_point(13.0, 9.0, flip);
    let d = [m1d[0] - m17[0], m1d[2] - m17[2]];
    let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let a = [d[0] / n, 0.0, d[1] / n];
    // a x up = (-a.z, 0, a.x).
    let c = if flip {
        [a[2], 0.0, -a[0]]
    } else {
        [-a[2], 0.0, a[0]]
    };
    put_v(pl, 0xe00, a);
    put_v(pl, 0xe0c, c);
}

/// Where the motion object's preset table starts: `M+0x34` = `P+0x3a0`.
const PRESETS_AT: usize = 0x3a0;

/// The preset table `M+0x34..=M+0xe4` (`P+0x3a0..=0x450`) as `FUN_004adb50`
/// (`0x4adbc1..0x4add08`) fills it: (lean_max_deg, turn_scale) pairs the
/// pick states and the lean sets copy into `LEAN_MAX`/`TURN_SCALE`
/// (SESSION_START.md section 3, "The preset table"). Every value is an
/// immediate (or `edx` = 0, `eax` = 3, 20, `esi` = 9.5) in the binary;
/// every recording holds these values (cross-checked; not their source),
/// but for the live pair `M+0xdc`/`0xe0`. `M+0xa4`/`M+0xa8` (`P+0x410`,
/// `0x414`) have no writer in `FUN_004adb50` or the constructor
/// `FUN_004ad940` (heap garbage in the recordings); no ported state reads
/// them (LEFTOVER, left 0).
const PRESETS: [f32; 45] = [
    45.0, 4.0, // M+0x34: maneuver 0 (0x33, and the limits' lean set 0)
    52.0, 6.0, // M+0x3c: maneuver 1 (0x2d)
    50.0, 9.5, // M+0x44: maneuver 2 (0x26, Grab Turns)
    60.0, 6.5, // M+0x4c
    3.0, 12.0, // M+0x54: maneuver 4 (0x30)
    3.0, 12.0, // M+0x5c: maneuver 5 (0x31)
    3.0, 8.0, // M+0x64
    0.0, 9.5, // M+0x6c
    65.0, 12.0, // M+0x74
    0.0, 13.0, // M+0x7c
    0.0, 9.5, // M+0x84
    0.0, 11.0, // M+0x8c
    0.0, 11.0, // M+0x94
    0.0, 9.5, // M+0x9c
    0.0, 0.0, // M+0xa4: no writer (LEFTOVER)
    59.0, 7.5, // M+0xac: maneuver 0xf (0x27, Carve/Snaps)
    8.0, 2.5, // M+0xb4: lean set 0x10 (0x47, the duck dive)
    8.0, 3.0, // M+0xbc
    16.5, 15.0, // M+0xc4
    33.0, 16.0, // M+0xcc
    20.0, 5.0, // M+0xd4: lean set 0x14 (0x24) and the prone set
    45.0, 11.0, // M+0xdc: the live lean_max/turn_scale the sets copy into
    20.0, // M+0xe4
];

/// The rider as the level load leaves it, before the session start's
/// respawn routine: the constructors, the motion object's init, the surfer
/// and `FUN_004cbf80`'s writes (SESSION_START.md section 2), with the
/// account's values (`tools/compare/checks/session/account.py`, fresh
/// column) for every word the engine reads. Everything else is 0 (the game
/// leaves uninitialised heap there).
fn fresh_rider() -> RiderState {
    let mut pl = vec![0u8; PLAYER_LEN];
    let mut bd = vec![0u8; BODY_LEN];
    // FUN_004cbf10 in the constructor: state 5, base 0, mode 4, mode copy 0.
    put_u(&mut pl, 0x2c, 5);
    put_u(&mut pl, 0x30, 0);
    put_u(&mut pl, 0x34, 4);
    put_u(&mut pl, 0x38, 0);
    // FUN_004cba60, surfer 3 (measured: P+0x1598 = 3 in every recording):
    // the stand clips base 0x16a + i.
    put_u(&mut pl, 0x1598, 3);
    for i in 0..6 {
        put_u(&mut pl, 0x54 + 4 * i, 0x16a + i as u32);
    }
    // FUN_004cba60's other two clip-base runs, 0x12 words each (the picks'
    // clips read them): surfer 3's values, measured (the exe's table and
    // every recording: P+0xb4 = 0x170, P+0x6c = 0x194). F3 (the surfer
    // stats writer FUN_004cb740) replaces them with the per-surfer table.
    for i in 0..0x12 {
        put_u(&mut pl, 0xb4 + 4 * i, 0x170 + i as u32);
        put_u(&mut pl, 0x6c + 4 * i, 0x194 + i as u32);
    }
    // FITTED: the stance byte 0x1dc is 0 (filled at run time; the static
    // .data holds 0).
    pl[0x1dc] = 0;
    // FITTED: 0x19f8 = 0.93, the recorded value. Its writer FUN_004cb740
    // (called from FUN_004cba60, 0x4cbc7a) computes 0.85 + 0.15 (a + b) / 30
    // from the surfer's run-time stats (0x66a568.., zero in the file) and a
    // board row of 0x6a7460 picked by the profile; neither is read here
    // (SESSION_START.md section 2).
    put_f(&mut pl, 0x19f8, 0.93);
    // FITTED: the other rider stats FUN_004c8d20(i) reads (P+0x19f4 + 4 i),
    // the values in every recording: 0x19f4 = 0.7 (the 0x12 launch),
    // 0x19fc = 0.634 (the air turn, the spins), 0x1a00 = 0.5. Same writer
    // and run-time sources as 0x19f8.
    put_f(&mut pl, 0x19f4, 0.7);
    put_f(&mut pl, 0x19fc, 0.634);
    put_f(&mut pl, 0x1a00, 0.5);
    // FUN_004c7e50 (0x4c7e60..0x4c7e75, AIR.md 6.2): the spin durations of
    // the rotation object's types 0..3.
    for (i, v) in [0.4f32, 0.96, 1.44, 1.92].iter().enumerate() {
        put_f(&mut pl, 0x1860 + 4 * i, *v);
    }
    // The constructor FUN_004c91b0: u16 0x210 = 0xff, 0x216 = 0x59, byte
    // 0x15b0 = 1, 0x1ec = 0.2; 0x18e0, 0x19cc, 0x190c, 0x1824 zero.
    pl[0x210..0x212].copy_from_slice(&0xffu16.to_le_bytes());
    pl[0x216..0x218].copy_from_slice(&0x59u16.to_le_bytes());
    pl[0x15b0] = 1;
    put_f(&mut pl, 0x1ec, 0.2);
    // FUN_004f1000 from the constructor (TRICK.md 1): the trick matcher's
    // window scale T+0x1d0 = 0x3c888889 (1/60), T+0x1cc = -1.
    put_u(&mut pl, 0xffc, 0x3c88_8889);
    put_u(&mut pl, 0xff8, u32::MAX);
    // M = P+0x36c: its constructor FUN_004ad940 (M+0xe8/0xe9 = 1,
    // M+0xec = -1, M+0x9ac/0xa2c/0xa40/0xa70 = 1, M+0xa84 = 7) and init
    // FUN_004adb50 (M+4 = 17, M+0xc and M+0xf8 = (0, 0, 1), M+0x18 = 0, and
    // the preset table M+0x34..0xe4, `PRESETS`).
    pl[0x454] = 1;
    pl[0x455] = 1;
    put_u(&mut pl, 0x458, u32::MAX);
    for o in [0xd18, 0xd98, 0xdac, 0xddc] {
        put_f(&mut pl, o, 1.0);
    }
    put_f(&mut pl, 0xdf0, 7.0);
    put_f(&mut pl, 0x370, 17.0);
    put_v(&mut pl, 0x378, [0.0, 0.0, 1.0]);
    put_v(&mut pl, 0x464, [0.0, 0.0, 1.0]);
    for (i, v) in PRESETS.iter().enumerate() {
        put_f(&mut pl, PRESETS_AT + 4 * i, *v);
    }
    // FUN_004cbf80: 0x184 = 0.86, 0x188 = 4, 0x18c = 0.35, 0x18d4/0x18d8 =
    // 0x144/0x60 (0x18d4 was 0), 0x1d8 = 0.001; the rest it writes is 0.
    put_f(&mut pl, 0x184, 0.86);
    put_f(&mut pl, 0x188, 4.0);
    put_f(&mut pl, 0x18c, 0.35);
    put_u(&mut pl, 0x18d4, 0x144);
    put_u(&mut pl, 0x18d8, 0x60);
    put_f(&mut pl, 0x1d8, 0.001);
    // FITTED (no writer before the first read; uninitialised heap in the
    // game, the commonest value in the respawn records): 0x181 = 1,
    // 0x15b8 = 1, 0x15d4 = 9, 0x1810 = 1; 0x16c, 0x180, 0x218, 0x45c, 0x460,
    // 0x1001, 0x15d8 = 0.
    pl[0x181] = 1;
    put_u(&mut pl, 0x15b8, 1);
    put_u(&mut pl, 0x15d4, 9);
    pl[0x1810] = 1;
    // MEASURED: the h = 0 query's render column and row (record +0x14,
    // +0x18), which the port does not compute: 4, 1.
    put_u(&mut pl, 0x6b8, 4);
    put_u(&mut pl, 0x6bc, 1);
    // The body: mass 1 (M init), body+4 = 1.
    put_f(&mut bd, 0x0, 1.0);
    put_f(&mut bd, 0x4, 1.0);
    RiderState {
        pos: [0.0; 3],
        rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        momentum: [0.0; 3],
        mass: 1.0,
        state: 5,
        airborne: true,
        body_pos: [0.0; 3],
        velocity: [0.0; 3],
        step_h: 0.0,
        raw_player: pl,
        raw_body: bd,
    }
}

/// What a session start reads from the install: the wave setups (one per
/// `.BEACH` row) and the level-object list. Plain data, so it can be built
/// off the main thread (or a row at a time, [`SessionParts::begin`] and
/// [`SessionParts::load_row`]) and handed to [`Session::from_parts`], which
/// reads nothing.
#[derive(Debug, Clone)]
pub struct SessionParts {
    beach: String,
    setups: Vec<WaveSetup>,
    /// `None` when the scripts cannot be read (`Play::load_in`'s rule).
    level: Option<super::objects::Level>,
    /// Whether the level list was read yet ([`SessionParts::load_level`]).
    level_read: bool,
}

impl SessionParts {
    /// Every part at once.
    pub fn load_in(inst: &dyn Install, beach: &str) -> Result<SessionParts> {
        let mut parts = SessionParts::begin(inst, beach)?;
        while parts.rows_left() > 0 {
            parts.load_row(inst)?;
        }
        parts.load_level(inst);
        Ok(parts)
    }

    /// The first wave row's setup, which says how many rows there are.
    pub fn begin(inst: &dyn Install, beach: &str) -> Result<SessionParts> {
        let first = WaveSetup::load_in(inst, beach, 0)?;
        Ok(SessionParts {
            beach: beach.to_string(),
            setups: vec![first],
            level: None,
            level_read: false,
        })
    }

    /// Wave rows still to load.
    pub fn rows_left(&self) -> usize {
        let n = self.setups.first().map_or(0, |s| s.beach_rows as usize);
        n.saturating_sub(self.setups.len())
    }

    /// Load the next wave row's setup (no-op when none is left).
    pub fn load_row(&mut self, inst: &dyn Install) -> Result<()> {
        if self.rows_left() > 0 {
            let w = self.setups.len() as u32;
            self.setups.push(WaveSetup::load_in(inst, &self.beach, w)?);
        }
        Ok(())
    }

    /// Read the level-object list (no-op once read).
    pub fn load_level(&mut self, inst: &dyn Install) {
        if !self.level_read {
            self.level = crate::levelobj::LevelData::load_in(inst, &self.beach)
                .ok()
                .map(|d| super::objects::Level::from_data(&d));
            self.level_read = true;
        }
    }

    /// Whether every part is read.
    pub fn complete(&self) -> bool {
        self.rows_left() == 0 && self.level_read
    }

    /// The beach these parts are for.
    pub fn beach(&self) -> &str {
        &self.beach
    }
}

impl Session {
    /// A session at `beach` (the `.BEACH` stem, e.g. `SEBASTIAN`), its rolls
    /// seeded from the system clock as the game seeds them from
    /// `QueryPerformanceCounter`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(game_dir: &Path, beach: &str) -> Result<Session> {
        Session::start(&DirInstall::new(game_dir), beach, clock_seed(), Reseed::Clock)
    }

    /// [`Session::new`] from parts already read: the clock seeds the rolls
    /// and every respawn's reseed.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_parts_clock(parts: SessionParts) -> Result<Session> {
        Session::from_parts_in(parts, clock_seed(), Reseed::Clock, fresh_rider())
    }

    /// [`Session::from_install`] from parts already read: the fixed,
    /// reproducible reseed chain from `seed`. Reads nothing.
    pub fn from_parts(parts: SessionParts, seed: u32) -> Result<Session> {
        Session::from_parts_in(parts, seed, Reseed::Fixed(seed), fresh_rider())
    }

    /// [`Session::from_install_reseeded`] from parts already read.
    pub fn from_parts_reseeded(parts: SessionParts, seed: u32, reseed: fn() -> u32) -> Result<Session> {
        Session::from_parts_in(parts, seed, Reseed::Source(reseed), fresh_rider())
    }

    /// [`Session::new`] with a fixed seed: the rolls, and the reseed at each
    /// respawn, are reproducible.
    pub fn with_seed(game_dir: &Path, beach: &str, seed: u32) -> Result<Session> {
        Session::from_install(&DirInstall::new(game_dir), beach, seed)
    }

    /// [`Session::with_seed`] over any install (a directory, or files in
    /// memory).
    pub fn from_install(inst: &dyn Install, beach: &str, seed: u32) -> Result<Session> {
        Session::start(inst, beach, seed, Reseed::Fixed(seed))
    }

    /// [`Session::from_install`] whose reseed at each respawn's wave start
    /// is `reseed()` (one call per respawn) in place of the fixed chain: the
    /// game reseeds there from the clock (`0x4da124` -> `FUN_004a33d0`,
    /// `QueryPerformanceCounter`), which wasm32 cannot read, so the web
    /// build passes its own source (e.g. `Math.random` or `performance.now`).
    /// `seed` seeds the session start's rolls and the rider generator.
    pub fn from_install_reseeded(
        inst: &dyn Install,
        beach: &str,
        seed: u32,
        reseed: fn() -> u32,
    ) -> Result<Session> {
        Session::start(inst, beach, seed, Reseed::Source(reseed))
    }

    fn start(inst: &dyn Install, beach: &str, seed: u32, reseed: Reseed) -> Result<Session> {
        Session::start_from_in(inst, beach, seed, reseed, fresh_rider())
    }

    /// The session start from a given pre-respawn rider (`fresh_rider`, or
    /// a perturbed one in the tests).
    #[cfg(test)]
    fn start_from(
        game_dir: &Path,
        beach: &str,
        seed: u32,
        reseed: Reseed,
        rider: RiderState,
    ) -> Result<Session> {
        Session::start_from_in(&DirInstall::new(game_dir), beach, seed, reseed, rider)
    }

    fn start_from_in(
        inst: &dyn Install,
        beach: &str,
        seed: u32,
        reseed: Reseed,
        rider: RiderState,
    ) -> Result<Session> {
        Session::from_parts_in(SessionParts::load_in(inst, beach)?, seed, reseed, rider)
    }

    fn from_parts_in(
        mut parts: SessionParts,
        seed: u32,
        reseed: Reseed,
        rider: RiderState,
    ) -> Result<Session> {
        if !parts.complete() {
            return Err(crate::Error::Grammar {
                detail: format!("session parts for {} not fully read", parts.beach),
            });
        }
        let setups = std::mem::take(&mut parts.setups);
        let refs: Vec<&WaveSetup> = setups.iter().collect();
        let mut timeline = Timeline::new(&refs, Rolls::Lcg(seed))?;
        let mut s = Session {
            timeline: Timeline::bare(),
            setups: Vec::new(),
            wave: WaveGlobals {
                clock: 0.0,
                phase: 0.0,
                rate: 0.0,
                stage: 0,
                break_right: false,
                raw: Vec::new(),
                extra: None,
            },
            rider,
            timers: None,
            prev_buttons: 0,
            notes: Vec::new(),
            carry_notes: true,
            unported: 0,
            duck_ratio: None,
            generator: Some(seed),
            balance_falls: true,
            meter_gate: true,
            reseed,
            seeds: vec![seed],
            table_row: None,
            objects: Default::default(),
        };
        // FUN_005bdd00: rw_wave := 0 and the wave start.
        timeline.start(0, None);
        s.setups = setups;
        s.timeline = timeline;
        s.objects = super::objects::Play::with_level(parts.level.take(), s.timeline.remaining);
        let mut e = vec![0u8; w2::LEN];
        put_u(&mut e, W2_ITER_CAP, surface::ITER_CAP_START);
        s.wave.extra = Some(e);
        s.build_wave();
        // The respawn routine and the h = 0 update, on the started wave.
        s.write_axes_into_rider();
        s.respawn_rider();
        let bx = s.rider.body_pos[0];
        s.timeline.recompute_columns(Some(bx));
        s.timeline.write(&mut s.wave);
        Ok(s)
    }

    /// A session seeded from a recorded frame (for checks against the
    /// engine's free run and the recordings): the frame's rider, wave
    /// (`wave2` included) and controller, the timeline rebuilt from the
    /// frame's words (`Timeline::from_wave`), rolls from `seed`.
    pub fn from_frame(
        game_dir: &Path,
        beach: &str,
        frame: &Frame,
        timers: Option<Vec<u8>>,
        seed: u32,
    ) -> Result<Session> {
        let inst = DirInstall::new(game_dir);
        let setups = load_setups(&inst, beach)?;
        let refs: Vec<&WaveSetup> = setups.iter().collect();
        let timeline = Timeline::from_wave(&refs, &frame.wave, Rolls::Lcg(seed))?;
        let mut wave = frame.wave.clone();
        timeline.write(&mut wave);
        let objects = super::objects::Play::load_in(&inst, beach, timeline.remaining);
        Ok(Session {
            setups,
            timeline,
            wave,
            rider: frame.rider.clone(),
            timers,
            prev_buttons: frame.inputs.buttons,
            notes: Vec::new(),
            carry_notes: false,
            unported: 0,
            duck_ratio: None,
            generator: Some(seed),
            balance_falls: true,
            meter_gate: true,
            reseed: Reseed::Fixed(seed),
            seeds: vec![seed],
            table_row: None,
            objects,
        })
    }

    fn flip(&self) -> bool {
        self.timeline.flip & 0xff != 0
    }

    fn wave_row(&self) -> usize {
        (self.timeline.wave as usize).min(self.setups.len() - 1)
    }

    /// `FUN_004ae080`, the wave start's player hook: the current row's
    /// axes into the rider, before the respawn's h = 0 update reads them.
    fn write_axes_into_rider(&mut self) {
        let (w, flip) = (self.wave_row(), self.flip());
        write_axes(&self.setups[w], flip, &mut self.rider.raw_player);
    }

    /// Runs the rider step on row `row`'s tables while the timeline keeps
    /// its own row, until the next wave start. For a seed whose wave words
    /// say one row while the game had another row's tables loaded
    /// (AIRFIX.md (e): `land.py`'s write-back restores the row word, not
    /// the tables). Seeding only: play never calls it.
    pub fn with_table_row(mut self, row: usize) -> Session {
        self.table_row = Some(row);
        self
    }

    /// The current wave row's tables (or [`Session::with_table_row`]'s).
    pub fn setup(&self) -> &WaveSetup {
        let w = self.table_row.unwrap_or(self.timeline.wave as usize);
        &self.setups[w.min(self.setups.len() - 1)]
    }

    fn build_wave(&mut self) {
        let flip = self.flip();
        let w = (self.timeline.wave as usize).min(self.setups.len() - 1);
        let e = self.wave.extra.get_or_insert_with(|| vec![0u8; w2::LEN]);
        write_build(&self.setups[w], flip, e);
        self.timeline.write(&mut self.wave);
    }

    /// The respawn routine (`FUN_004b0110`, `FUN_004cbf80`) and the h = 0
    /// player update (`0x4cc12b`) for the board update's outputs.
    fn respawn_rider(&mut self) {
        let w = (self.timeline.wave as usize).min(self.setups.len() - 1);
        let setup = &self.setups[w];
        let world = World {
            setup: Some(setup),
            wave: &self.wave,
            oracle: None,
            prev_buttons: self.prev_buttons,
            prev_wave: Some(&self.wave),
            timers: self.timers.as_deref(),
        };
        let Some((r, t)) = ride::respawn_routine(&self.rider, &world) else {
            self.notes.push("not ported: respawn (no beach row)".into());
            return;
        };
        let none = Inputs {
            stick_x: 0.0,
            stick_y: 0.0,
            buttons: 0,
        };
        let world = World {
            timers: t.as_deref(),
            ..world
        };
        let (r, t) = step_with_timers(&r, &none, 0.0, &world);
        self.rider = r;
        self.timers = t;
        self.collect_counts();
        self.store_iter_cap();
    }

    fn collect_counts(&mut self) {
        for (k, _) in ride::take_counts() {
            if k.starts_with("oracle:") || k.starts_with("unported:") {
                self.notes.push(k);
            }
        }
    }

    fn store_iter_cap(&mut self) {
        if let Some(cap) = surface::take_iter_cap() {
            if let Some(e) = self.wave.extra.as_mut() {
                put_u(e, W2_ITER_CAP, cap);
            }
        }
    }

    /// `FUN_005bdfd0(1)` from the respawn: the next wave row from clock 0,
    /// the rolls, the reseed after it, the wave build.
    fn next_wave(&mut self, body_x: f32) {
        self.table_row = None;
        self.timeline.next_wave(Some(body_x));
        // `FUN_005bdd80` -> `FUN_004ab480`: the level objects' break change,
        // this frame (objects.rs).
        self.objects.change_break(self.timeline.wave as i32);
        let seed = match &mut self.reseed {
            Reseed::Clock => clock_seed(),
            Reseed::Source(f) => f(),
            Reseed::Fixed(s) => {
                let mut g = crate::breakfile::Lcg::new(*s);
                g.next_draw();
                *s = g.state;
                g.state
            }
        };
        self.timeline.reseed(seed);
        self.seeds.push(seed);
        self.build_wave();
    }

    /// One frame at 1/60: the wave tick, then the rider step with
    /// `h = 1/60` (the step N -> N+1 sees the ticked wave, `prev_buttons`
    /// and the wave before the tick).
    pub fn tick(&mut self, inputs: Inputs) {
        if !std::mem::take(&mut self.carry_notes) {
            self.notes.clear();
        }
        let prev_wave = self.wave.clone();
        // 0x5174a7..0x5174be, before the wave tick: the session clock,
        // frozen in mode 3 and state 7 (record N's, CARRIED.md 4).
        let mode = ride::ru(&self.rider.raw_player, ride::p::MODE);
        self.timeline
            .session_clock(DT, mode == 3 || self.rider.state == 7);
        self.timeline.tick(DT, Some(self.rider.body_pos[0]));
        self.timeline.write(&mut self.wave);
        self.notes.append(&mut self.timeline.notes);
        // The level objects' frame (objects.rs, OBJECTS.md 7.1).
        let zhi = self.setup().zhi;
        self.objects.tick(&self.timeline, zhi, mode, DT);
        let now = self.rider.clone();
        // Mode 6 steps only the air family's states (`air::mode6`): another
        // family's state id there (state 2, whose mode-6 arm hangs the
        // game, FLIP.md 1) is not ported either.
        let in_air = mode == 6 && !super::air::STATES.contains(&now.state);
        if !ported(now.state) || in_air {
            self.notes
                .push(format!("not ported: state {:#x}", now.state));
            self.unported += 1;
            if self.unported >= UNPORTED_RESPAWN_TICKS {
                self.unported = 0;
                // The respawn routine restarts the wave (`0x4da110`) before
                // its h = 0 update.
                self.next_wave(self.rider.body_pos[0]);
                self.write_axes_into_rider();
                self.respawn_rider();
                self.timeline
                    .recompute_columns(Some(self.rider.body_pos[0]));
                self.timeline.write(&mut self.wave);
            }
            self.pier_check();
            self.prev_buttons = inputs.buttons;
            return;
        }
        self.unported = 0;
        let _ = ride::take_counts();
        let _ = surface::take_iter_cap();
        // The duck dive's wave call asks for the restart; the timeline's
        // gate decides it (EXTRA.md 1.4, section 5).
        takeoff::hold_restart_gate(self.timeline.restart_allowed());
        let _ = takeoff::take_wave_call();
        let _ = takeoff::take_penalty();
        let (mut next, mut timers) = self.step(&now, &inputs, &prev_wave);
        let wave_call = takeoff::take_wave_call();
        if (now.state == 0x54 && next.state == 4) || (now.state == 7 && wave_call) {
            // The duck dive's wave call (`FUN_005bdfd0(1)`, gate open) is the
            // same frame: the respawn, the next wave, the rerun on it.
            // The respawn (`FUN_004b0110` from the wiped branch) restarts the
            // wave (`FUN_005bdfd0(1)`) inside the board update, which goes on
            // with the new wave: run the frame again on it.
            // The wave start's player hook (`FUN_004ae080`) runs inside the
            // respawn, before its h = 0 update: the rerun starts from the
            // new wave's axes.
            self.next_wave(next.body_pos[0]);
            let mut now = now.clone();
            write_axes(
                &self.setups[self.wave_row()],
                self.flip(),
                &mut now.raw_player,
            );
            let _ = ride::take_counts();
            let _ = surface::take_iter_cap();
            // The rerun is the frame the game ran: only its penalties count.
            let _ = takeoff::take_penalty();
            (next, timers) = self.step(&now, &inputs, &prev_wave);
            let _ = takeoff::take_wave_call();
        }
        self.timeline.penalise(takeoff::take_penalty());
        // The meter and score updates after the board update (`points.rs`).
        super::points::frame_end(&now, &mut next, DT, self.setup());
        self.rider = next;
        self.timers = timers;
        self.pier_check();
        self.collect_counts();
        self.store_iter_cap();
        self.prev_buttons = inputs.buttons;
    }

    /// The manager update's pier check (`FUN_004abc10`, level 9 only;
    /// LEVEL_BRANCHES.md 6.2) on the rider the player update left: the
    /// world update runs the player loop (`0x52832e`) before the manager
    /// update (`0x528349`), which calls the check (`0x4ab6b0`).
    fn pier_check(&mut self) {
        let w = self.table_row.unwrap_or(self.timeline.wave as usize);
        let setup = &self.setups[w.min(self.setups.len() - 1)];
        super::points::pier_frame(&mut self.objects, &mut self.rider, setup);
    }

    fn step(
        &mut self,
        now: &RiderState,
        inputs: &Inputs,
        prev_wave: &WaveGlobals,
    ) -> (RiderState, Option<Vec<u8>>) {
        limits::hold_duck_ratio(self.duck_ratio);
        self.objects.install();
        let world = World {
            setup: Some(self.setup()),
            wave: &self.wave,
            oracle: None,
            prev_buttons: self.prev_buttons,
            prev_wave: Some(prev_wave),
            timers: self.timers.as_deref(),
        };
        super::tube::hold_generator(self.generator);
        super::tube::hold_balance_falls(self.balance_falls);
        super::trick::hold_meter_gate(self.meter_gate);
        let out = step_with_timers(now, inputs, DT, &world);
        self.objects.uninstall();
        self.generator = super::tube::take_generator().or(self.generator);
        if let Some(r) = limits::take_duck_ratio() {
            self.duck_ratio = Some(r);
        }
        out
    }

    /// Turns the tube balance crash on or off for this session's steps. The
    /// game always has it; play without a balance meter turns it off.
    pub fn set_balance_falls(&mut self, on: bool) {
        self.balance_falls = on;
    }

    /// Turns the special meter's gate on the three-key specials (the
    /// matcher's flag-0x80 rows, TRICK.md 12.3) on or off for this
    /// session's steps. The game always has it; play without a special
    /// meter turns it off, so the specials are always available (the unlock
    /// test still applies).
    pub fn set_meter_gate(&mut self, on: bool) {
        self.meter_gate = on;
    }

    pub fn rider(&self) -> &RiderState {
        &self.rider
    }

    /// The level objects and their session clock (objects.rs).
    pub fn objects_mut(&mut self) -> &mut super::objects::Play {
        &mut self.objects
    }

    pub fn wave(&self) -> &WaveGlobals {
        &self.wave
    }

    /// The timeline behind [`Session::wave`]: the render columns, the break
    /// state, the hidden words.
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// The rider's animation controller (the `timers` region).
    pub fn timers(&self) -> Option<&[u8]> {
        self.timers.as_deref()
    }

    /// The pelvis bone's world position, posed from the rider and
    /// its controller after this tick ([`limits::pelvis_bone_of`]): what the
    /// wipe-out camera looks at (WIPEBODY.md 2). `None` when it cannot be
    /// posed.
    pub fn pelvis_bone(&self) -> Option<[f32; 3]> {
        limits::pelvis_bone_of(self.setup(), &self.rider, self.timers()?)
    }

    /// This tick's notes: unported state, and every path the port does not
    /// follow or that a recording would have fed (`unported:...`,
    /// `oracle:...`, `not ported: ...`).
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The generator seeds used: the session's, then one per respawn.
    pub fn seeds(&self) -> &[u32] {
        &self.seeds
    }
}

#[cfg(test)]
mod tests;
