//! The ride: the ported engine's session driving the rider, the board and
//! the wave (`ksps_formats::engine::session::Session`).
//!
//! The session starts from any install ([`start`]); [`install`] puts it in
//! an app with the fixed 60 Hz step and the systems that tick it and draw
//! what it says. The viewer's own parts (the overlay text, the F1 table, the
//! old rider model, the input script read from a file) stay in the viewer.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ksps_formats::anmx;
use ksps_formats::engine::limits::Track;
use ksps_formats::engine::session::{Session, SessionParts};
use ksps_formats::engine::state::{Inputs, WaveGlobals};
use ksps_formats::engine::step::ported;
use ksps_formats::engine::surface::{Globals, WaveSetup};
use ksps_formats::engine::timeline::CHECKED_BEACHES;
use ksps_formats::install::Install;

use crate::engine_res::{Engine, EngineMode, engine_model};
use crate::game_types::{Board, RiderAnchor, RiderClips};
use crate::input::RealInput;
use crate::viewer_types::{AssetIndex, View, ViewSystems};
use crate::{anim, chase_cam, demo, wave};

pub mod telemetry;

/// The seed a session's rolls start from. The viewer takes its seed variable or
/// the clock; the web build a random number.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameSeed {
    pub seed: u32,
    /// Whether the seed was asked for (reported as such), rather than drawn.
    pub fixed: bool,
}

/// The `.BEACH` id of the beach whose stash is called `stem` (`SEBASTIA` is
/// `SEBASTIAN`): `BEACHDATA.DAT`'s row whose stash column is the stem, else
/// the stem itself; and whether a row matched (the stash is a beach).
pub fn beach_id(inst: &dyn Install, stem: &str) -> (String, bool) {
    let stem = stem.to_ascii_uppercase();
    crate::data::beachdata_in(inst)
        .and_then(|t| {
            t.iter()
                .find(|b| b.stash().eq_ignore_ascii_case(&stem))
                .map(|b| (b.id().to_ascii_uppercase(), true))
        })
        .unwrap_or((stem, false))
}

/// Clip id to name from the install's `REPLAY8.RPL`: the rider clip table
/// (manifest 0) and the board clip table (manifest 1).
pub fn clip_names(inst: &dyn Install) -> (BTreeMap<u16, String>, BTreeMap<u16, String>) {
    let replay = inst
        .files()
        .into_iter()
        .find(|p| p.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("REPLAY8.RPL")))
        .and_then(|p| inst.read(&p))
        .and_then(|bytes| ksps_formats::replay::parse(&bytes).ok());
    if let Some(replay) = replay {
        let rider = (0..0x400u16)
            .filter_map(|id| replay.clip_name(id).map(|n| (id, n.to_ascii_uppercase())))
            .collect();
        let board = replay.manifests[1]
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.is_empty() && *n != "PLACE HOLDER")
            .map(|(id, n)| (id as u16, n.to_ascii_uppercase()))
            .collect();
        return (rider, board);
    }
    (BTreeMap::new(), BTreeMap::new())
}

/// How a session is built from its parts ([`SessionParts`], read from the
/// install, off the main thread when a beach is prepared) and a seed. Reads
/// nothing. The game's default is [`fixed_session`]; a platform passes its
/// own where it can reseed from a clock at every respawn, as the game does
/// (the viewer: `Session::from_parts_clock` when no seed was asked for).
pub type MakeSession = fn(SessionParts, GameSeed) -> ksps_formats::Result<Session>;

/// The rider and board clip names ([`clip_names`]).
pub type ClipNames = (BTreeMap<u16, String>, BTreeMap<u16, String>);

/// The session on a fixed reseed chain from `seed.seed`
/// (`Session::from_parts`): reproducible, so right for a seed that was asked
/// for. Unseeded play wants a fresh seed at every respawn instead (the game
/// reads the clock there): natively `Session::from_parts_clock`, on the web
/// `Session::from_parts_reseeded`.
pub fn fixed_session(parts: SessionParts, seed: GameSeed) -> ksps_formats::Result<Session> {
    Session::from_parts(parts, seed.seed)
}

/// A fresh random number for a seed: in the browser `Math.random`;
/// natively a hash with the process's random keys over a counter. Not
/// reproducible, by design: unseeded play draws one at every respawn, as the
/// game reads its clock there.
pub fn random_seed() -> u32 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Math::random() * 4_294_967_296.0) as u32
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::hash::BuildHasher;
        use std::sync::atomic::{AtomicU64, Ordering};
        static DRAWS: AtomicU64 = AtomicU64::new(0);
        static KEYS: std::sync::OnceLock<std::collections::hash_map::RandomState> = std::sync::OnceLock::new();
        let n = DRAWS.fetch_add(1, Ordering::Relaxed);
        KEYS.get_or_init(Default::default).hash_one(n) as u32
    }
}

/// A seed drawn by [`random_seed`], not asked for.
pub fn random_game_seed() -> GameSeed {
    GameSeed {
        seed: random_seed(),
        fixed: false,
    }
}

/// The game's own session: a seed asked for gives [`fixed_session`]'s
/// reproducible chain; otherwise the rolls start from `seed.seed` and every
/// respawn reseeds from [`random_seed`] (`Session::from_parts_reseeded`), as
/// the game reseeds from its clock there (0x4da124).
pub fn fresh_session(parts: SessionParts, seed: GameSeed) -> ksps_formats::Result<Session> {
    if seed.fixed {
        fixed_session(parts, seed)
    } else {
        Session::from_parts_reseeded(parts, seed.seed, random_seed)
    }
}

/// Start a session on `beach` (the `.BEACH` id) with [`fixed_session`].
/// `Err` says why it could not: a table the session needs is missing.
pub fn start(inst: &dyn Install, beach: &str, seed: GameSeed) -> Result<Engine, String> {
    start_with(inst, beach, seed, fixed_session)
}

/// [`start`] with the session built by `make`: reads the parts and the clip
/// names from `inst`, then [`start_from_parts`].
pub fn start_with(
    inst: &dyn Install,
    beach: &str,
    seed: GameSeed,
    make: impl FnOnce(SessionParts, GameSeed) -> ksps_formats::Result<Session>,
) -> Result<Engine, String> {
    let parts = SessionParts::load_in(inst, beach).map_err(|e| e.to_string())?;
    start_from_parts(parts, clip_names(inst), seed, make)
}

/// The engine from parts read ahead (a prepared beach): builds the session
/// with `make` and reads nothing, so it is cheap on the main thread.
pub fn start_from_parts(
    parts: SessionParts,
    clip_names: ClipNames,
    seed: GameSeed,
    make: impl FnOnce(SessionParts, GameSeed) -> ksps_formats::Result<Session>,
) -> Result<Engine, String> {
    let beach = parts.beach().to_string();
    let beach = beach.as_str();
    let mut session = make(parts, seed).map_err(|e| e.to_string())?;
    // No balance meter on screen yet, so the tube balance does not crash
    // the rider in play (owner's call, 2026-12-11); other falls stay.
    session.set_balance_falls(false);
    // No special meter in play: the three-key specials are always
    // available (owner's call, 2026-12-12; only the full-meter test
    // is skipped, TRICK.md 12.3).
    session.set_meter_gate(false);
    let seed = seed.fixed.then_some(seed.seed);
    let (clip_names, board_clip_names) = clip_names;
    let checked = CHECKED_BEACHES.contains(&beach);
    let said = vec![
        format!(
            "engine mode: the ported engine rides {beach} (wave slot {}, seed {}); {} clip names; {}",
            session.timeline().wave,
            seed.map_or("from the clock".to_string(), |s| format!("{s:#x}")),
            clip_names.len(),
            if checked {
                "timeline checked on this beach"
            } else {
                "timeline UNCHECKED on this beach"
            }
        ),
        crate::input::real_mapping_table(),
    ];
    Ok(Engine {
        session,
        beach: beach.to_string(),
        checked,
        seed,
        clip_names,
        board_clip_names,
        said,
    })
}

/// Turn the ride on: the session (a non-send resource, inserted here on the
/// main thread), the fixed step, the systems.
pub fn install(app: &mut App, engine: Engine) {
    install_systems(app);
    insert_engine(app.world_mut(), engine);
}

/// The session in place: the engine, and [`EngineMode`], which the ride's
/// systems wait for ([`engine_model`]).
pub fn insert_engine(world: &mut World, engine: Engine) {
    world.insert_non_send(engine);
    world.init_resource::<EngineMode>();
}

/// [`install`] less the session: the fixed step, the ride's resources and
/// systems, which wait for [`insert_engine`] (a host that starts the
/// session later, `crate::DeferredStart`).
pub fn install_systems(app: &mut App) {
    configure_fixed_step(app);
    app.init_resource::<Live>()
        .init_resource::<TickRecord>()
        .init_resource::<crate::input::PlayerInput>()
        .init_resource::<ClipView>()
        .init_resource::<crate::board_anim::BoardPose>()
        .init_resource::<crate::board_anim::BoardClips>()
        .add_systems(Startup, say.run_if(engine_model))
        .add_systems(
            FixedUpdate,
            (replay_script, tick)
                .chain()
                .run_if(engine_model)
                .run_if(resource_exists::<wave::WarpState>),
        )
        .add_systems(
            Update,
            (pick_clip, crate::board_anim::pick_board, draw_rider, draw_wave)
                .chain()
                .run_if(engine_model)
                .before(ViewSystems::Orbit)
                .before(anim::follow_view),
        );
}

/// The engine's step, 1/60 s.
pub const TICK_HZ: f64 = 60.0;
/// At most this many engine ticks per rendered frame.
pub const MAX_TICKS_PER_FRAME: u32 = 4;

/// Whether the rig takes its clips' root track: in engine mode the rig hangs
/// from the engine's rider node, which the clips were authored against; a
/// playing demo hangs it from the old board, as the old model does.
pub fn engine_root_motion(demo_playing: bool) -> bool {
    !demo_playing
}

/// The fixed step: `FixedUpdate` at [`TICK_HZ`], and the virtual clock
/// capped so one frame never runs more than [`MAX_TICKS_PER_FRAME`] ticks.
pub fn configure_fixed_step(app: &mut App) {
    let fixed = Time::<Fixed>::from_hz(TICK_HZ);
    let step = fixed.timestep();
    app.insert_resource(fixed);
    // FixedUpdate runs as many times as the virtual clock advanced; capping
    // the virtual clock's step caps the catch-up. Time a slow frame loses is
    // dropped, as a game drops it, rather than run later in a burst.
    let mut virt = Time::<Virtual>::default();
    // In whole timesteps, so rounding cannot drop a tick.
    //
    // In engine mode this cap is app-wide: `Time<Virtual>` is the clock every `Update`
    // system reads as `Res<Time>`, so after a frame longer than four ticks
    // (66.7 ms) every system's delta is clamped too (the old timeline, the
    // demo, the camera and the animation run slow rather than jump). Bevy's
    // own default cap is 250 ms.
    virt.set_max_delta(step * MAX_TICKS_PER_FRAME);
    app.insert_resource(virt);
}

/// Put a new beach's session in place of the old one (the pause menu's beach
/// switch): the session, and the per-session bookkeeping back to its start.
pub fn replace_engine(world: &mut World, mut engine: Engine) {
    for line in std::mem::take(&mut engine.said) {
        // The control table was printed at start-up; once is enough.
        if !line.starts_with("controls") && line.lines().count() < 3 {
            info!("{line}");
        }
    }
    world.insert_non_send(engine);
    world.insert_resource(Live::default());
    world.insert_resource(ClipView::default());
    world.insert_resource(crate::board_anim::BoardPose::default());
    world.insert_resource(crate::board_anim::BoardClips::default());
}

pub fn say(mut engine: NonSendMut<Engine>) {
    for line in std::mem::take(&mut engine.said) {
        info!("{line}");
    }
}

// ---------------------------------------------------------------------------
// Inputs and the tick
// ---------------------------------------------------------------------------

/// What the last engine tick did, published for the sinks that record it
/// (telemetry today; the web build's own later). Unlike [`Live`] it is never
/// reset by a beach switch: `tick` counts engine ticks since the start.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct TickRecord {
    /// Engine ticks taken, this one included; 0 before the first.
    pub tick: u64,
    pub state: u32,
    pub airborne: bool,
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub stick_x: f32,
    pub stick_y: f32,
    pub buttons: u32,
}

impl TickRecord {
    /// The record of tick number `tick`: the rider after it and the inputs
    /// it ran on.
    pub fn of(
        tick: u64,
        rider: &ksps_formats::engine::state::RiderState,
        inputs: &Inputs,
    ) -> TickRecord {
        TickRecord {
            tick,
            state: rider.state,
            airborne: rider.airborne,
            pos: rider.pos,
            velocity: rider.velocity,
            stick_x: inputs.stick_x,
            stick_y: inputs.stick_y,
            buttons: inputs.buttons,
        }
    }
}

/// What the last ticks did, for the overlay.
#[derive(Resource, Default)]
pub struct Live {
    /// The inputs the last tick ran on.
    pub last: RealInput,
    /// Whether they came from the script.
    pub scripted: bool,
    pub ticks: u64,
    /// Consecutive ticks in a state the step does not port.
    pub unported_ticks: u32,
    pub respawns: u32,
    /// Each note and the tick it was last seen, so a note shows for a while
    /// after the tick that raised it.
    pub notes: Vec<(String, u64)>,
    state: u32,
    /// The tick each state was last entered, to keep the log readable when a
    /// state flips every tick (0x32 / 0x3d).
    entered: BTreeMap<u32, u64>,
}

/// How long a note stays on screen after it was last raised, in ticks.
const NOTE_HOLD: u64 = 90;

/// Scripted inputs (the viewer's input replay in engine mode): one row per tick, in
/// the engine's own form.
#[derive(Resource)]
pub struct Script {
    pub rows: Vec<Inputs>,
    pub cursor: usize,
    /// Where the rows came from, for the log.
    pub source: String,
}

/// Parse an input script: a CSV whose header names `stick_x`, `stick_y` and
/// `buttons` (hex), and optionally `ticks` (how many ticks the row holds,
/// default 1). Other columns are ignored, so a tap file from the real game
/// (`tap_real.py`) plays as it is: its axes and bits are the engine's.
/// Lines starting `#` are comments; a comment containing `+1 for up` (this
/// viewer's own telemetry) flips `stick_y` to the engine's sense, -1 for up.
pub fn parse_script(text: &str) -> Result<Vec<Inputs>, String> {
    let mut columns: Option<Vec<String>> = None;
    let mut flip_y = false;
    let mut rows = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            if c.contains("+1 for up") {
                flip_y = true;
            }
            continue;
        }
        let cells: Vec<&str> = line.split(',').map(str::trim).collect();
        let Some(cols) = &columns else {
            columns = Some(cells.iter().map(|c| c.to_ascii_lowercase()).collect());
            continue;
        };
        let get = |name: &str| {
            cols.iter()
                .position(|c| c == name)
                .and_then(|i| cells.get(i).copied())
                .filter(|s| !s.is_empty())
        };
        let num = |name: &str| -> Result<f32, String> {
            get(name).map_or(Ok(0.0), |s| {
                s.parse::<f32>()
                    .map_err(|e| format!("line {}: {name} {s:?}: {e}", n + 1))
            })
        };
        let buttons = match get("buttons") {
            None => 0,
            Some(s) => {
                let h = s.trim_start_matches("0x").trim_start_matches("0X");
                u32::from_str_radix(h, 16)
                    .map_err(|e| format!("line {}: buttons {s:?}: {e}", n + 1))?
            }
        };
        let ticks = match get("ticks") {
            None => 1,
            Some(s) => s
                .parse::<usize>()
                .map_err(|e| format!("line {}: ticks {s:?}: {e}", n + 1))?,
        };
        let y = num("stick_y")?.clamp(-1.0, 1.0);
        let row = Inputs {
            stick_x: num("stick_x")?.clamp(-1.0, 1.0),
            stick_y: if flip_y { -y } else { y },
            buttons,
        };
        rows.extend(std::iter::repeat_n(row, ticks));
    }
    match columns {
        Some(c)
            if c.iter()
                .any(|c| c == "stick_x" || c == "stick_y" || c == "buttons") =>
        {
            Ok(rows)
        }
        Some(_) => Err("the header names none of stick_x, stick_y, buttons".into()),
        None => Err("no header line".into()),
    }
}

/// A scripted row, when the script has one, becomes the player's input for
/// the tick that follows (the input replay). Buttons above bit 7 are not
/// in `PlayerInput` and drop out.
pub fn replay_script(
    script: Option<ResMut<Script>>,
    mut input: ResMut<crate::input::PlayerInput>,
    mut live: ResMut<Live>,
) {
    let was_scripted = std::mem::replace(&mut live.scripted, false);
    let Some(mut s) = script else {
        return;
    };
    let Some(row) = s.rows.get(s.cursor).cloned() else {
        // The script is over: the last row does not carry on into the
        // frame's remaining ticks.
        if was_scripted {
            input.stick = Vec2::ZERO;
            input.held = [false; 8];
        }
        return;
    };
    s.cursor += 1;
    if s.cursor == s.rows.len() {
        info!(
            "input script {} finished after {} ticks; the controls are live",
            s.source, s.cursor
        );
    }
    input.stick = Vec2::new(row.stick_x, -row.stick_y);
    for (i, h) in input.held.iter_mut().enumerate() {
        *h = row.buttons & (1 << i) != 0;
    }
    live.scripted = true;
}

/// One engine tick: the inputs (`PlayerInput`, or the script's row written
/// into it by [`replay_script`]), the session's step, and the bookkeeping
/// the overlay shows.
pub fn tick(
    mut engine: NonSendMut<Engine>,
    mut live: ResMut<Live>,
    player: Res<crate::input::PlayerInput>,
    mut record: ResMut<TickRecord>,
) {
    let input = RealInput::from_player(&player);
    let inputs = input.inputs();
    engine.session.tick(inputs.clone());
    *record = TickRecord::of(record.tick + 1, engine.session.rider(), &inputs);
    live.last = input;
    live.ticks += 1;
    let now = live.ticks;
    let mut unported = false;
    for note in engine.session.notes() {
        unported |= note.starts_with("not ported: state");
        match live.notes.iter_mut().find(|(n, _)| n == note) {
            Some(slot) => slot.1 = now,
            None => live.notes.push((note.clone(), now)),
        }
    }
    live.notes.retain(|(_, at)| now - at <= NOTE_HOLD);
    live.unported_ticks = if unported { live.unported_ticks + 1 } else { 0 };
    let state = engine.session.rider().state;
    if state != live.state {
        let was = live.state;
        if matches!(state, 4 | 5) && !matches!(was, 4 | 5) && now > 1 {
            live.respawns += 1;
        }
        let quiet = live.entered.get(&state).is_some_and(|&t| now - t < 30);
        if !quiet {
            info!(
                "engine t {:.2} s: state {was:#04x} -> {state:#04x} {}{}",
                now as f64 / TICK_HZ,
                state_name(state),
                if ported(state) { "" } else { "  (not ported)" }
            );
        }
        live.entered.insert(state, now);
        live.state = state;
    }
}

/// A state's name: the ported states as the port's modules name them
/// (`takeoff.rs`, `ride.rs`, `limits.rs`), the rest as the older reading
/// of the recordings (`ksps_formats::state`) has them.
pub fn state_name(state: u32) -> String {
    let ported_name = match state {
        0x02 => "stand-up",
        0x04 => "prone (respawn get-up)",
        0x05 => "prone (lying still)",
        0x06 => "paddling",
        0x0e => "F-release jump",
        0x4a => "standing",
        0x1c | 0x3d | 0x32 => "riding (turn / coast)",
        0x53 => "bogging",
        0x54 => "wiped out",
        0x24 => "zone-exit recovery",
        0x47 => "duck dive",
        _ => "",
    };
    if !ported_name.is_empty() {
        return ported_name.to_string();
    }
    u8::try_from(state)
        .ok()
        .and_then(ksps_formats::state::activity)
        .map_or_else(
            || "(unnamed)".to_string(),
            |a| format!("{a:?} (recordings' reading)"),
        )
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

pub fn f32_at(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4)
        .map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// A rotation from an engine matrix's rows (the node's local axes). Bevy's
/// columns are the engine's rows (`demo::rotation` makes the same
/// conversion), re-orthonormalised so a slightly sheared matrix still gives a
/// rotation.
fn rows_to_quat(rows: [[f32; 3]; 3]) -> Quat {
    let x = Vec3::from(rows[0]).normalize_or(Vec3::X);
    let z = x.cross(Vec3::from(rows[1])).normalize_or(Vec3::Z);
    let y = z.cross(x);
    Quat::from_mat3(&Mat3::from_cols(x, y, z))
}

/// The board mesh's rotation from the engine board frame's rows. The engine's
/// board points along its local +Z (`FORWARD_LOCAL` `(0, 0, 1)`, up +Y); the
/// mesh's length is X with its nose at -X (`crate::game_types::BOARD_NOSE_IS_MINUS_X`), so
/// a quarter turn about the board's up axis carries the mesh nose onto +Z.
fn board_rotation(rows: [[f32; 3]; 3]) -> Quat {
    let yaw = if crate::game_types::BOARD_NOSE_IS_MINUS_X {
        std::f32::consts::FRAC_PI_2
    } else {
        -std::f32::consts::FRAC_PI_2
    };
    rows_to_quat(rows) * Quat::from_rotation_y(yaw)
}

/// The body's orientation: rows at `body+0x2c`, `+0x3c`, `+0x4c` (the
/// field map's `orientation`, stride 16).
fn body_rows(body: &[u8]) -> [[f32; 3]; 3] {
    let row = |o: usize| [f32_at(body, o), f32_at(body, o + 4), f32_at(body, o + 8)];
    [row(0x2c), row(0x3c), row(0x4c)]
}

/// The player's `clip_id` (u16 at `0x210`): the clip the controller holds.
pub fn clip_id(player: &[u8]) -> u16 {
    player
        .get(0x210..0x212)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

/// The player fields and wave markers the chase camera reads
/// (`chase_cam::CamInputs`, CAMERA.md sections 3 and 4).
pub fn cam_inputs(engine: &Engine) -> chase_cam::CamInputs {
    let s = &engine.session;
    let flip = s.timeline().flip & 0xff != 0;
    rider_cam_inputs(s.rider(), Some((s.setup(), flip)))
}

/// [`cam_inputs`] from a rider state and, for the curl test, the wave build.
pub fn rider_cam_inputs(
    r: &ksps_formats::engine::state::RiderState,
    wave: Option<(&WaveSetup, bool)>,
) -> chase_cam::CamInputs {
    let pl = &r.raw_player;
    let node = Vec3::from(r.pos);
    let curl = wave.map(|(setup, flip)| {
        let m = |(_, c, row): (usize, f32, f32)| Vec3::from(setup.marker_point(c, row, flip));
        chase_cam::CurlMarkers::new(
            m(chase_cam::M_MID_A),
            m(chase_cam::M_MID_B),
            m(chase_cam::M_LIP),
        )
    });
    // The tube branch's inputs (CAMERA.md 11.2): the grid's x bounds, WAVEDATA
    // slots 115..120 and the node's row 0 x.
    let tube = wave.and_then(|(setup, _)| {
        let rec = setup.wavedata.as_ref()?;
        Some(chase_cam::TubeInputs {
            xlo: setup.xlo,
            xhi: setup.xhi,
            s115: rec.float(115)?,
            s116: rec.float(116)?,
            s118: rec.float(118)?,
            s119: rec.float(119)?,
            s120: rec.float(120)?,
            row0_x: r.rot[0][0],
        })
    });
    // The level word comes with the wave build; without it the row test
    // cannot be applied (LOOK_COLUMNS.md 1).
    let row = wave.and_then(|(setup, _)| setup.level);
    let duck_dive = chase_cam::duck_dive(r.state, f32_at(pl, 0x1848), row);
    chase_cam::CamInputs {
        rider: node,
        mode: u32_at(pl, 0x34),
        zone: u32_at(pl, 0xdb4),
        node2_z: board_node(r).z,
        e00: Vec3::new(f32_at(pl, 0xe00), f32_at(pl, 0xe04), f32_at(pl, 0xe08)),
        curl,
        wipe_phase: u32_at(pl, 0x18c8),
        pelvis: node,
        tube,
        duck_dive,
        row,
    }
}

/// The board node's orientation rows, `Rz(lean) * R`: row 0 `cos R0 - sin R1`,
/// row 1 `sin R0 + cos R1`, row 2 `R2` (RIDER_STEP.md 3.5), `lean` at `P+0xd20`.
pub fn board_node_rows(r: &ksps_formats::engine::state::RiderState) -> [[f32; 3]; 3] {
    let rows = body_rows(&r.raw_body);
    let lean = f32_at(&r.raw_player, 0xd20);
    let (sn, cs) = (lean.sin(), lean.cos());
    let mix = |a: [f32; 3], b: [f32; 3], x: f32, y: f32| [a[0] * x + b[0] * y, a[1] * x + b[1] * y, a[2] * x + b[2] * y];
    [mix(rows[0], rows[1], cs, -sn), mix(rows[0], rows[1], sn, cs), rows[2]]
}

/// The board node `*(P+0xe18)`: the body's position plus `(0, 0.1, 0.2)`
/// in the body's axes (`ride.rs` `node_from_body`, RIDER_STEP.md 3.5).
pub fn board_node(r: &ksps_formats::engine::state::RiderState) -> Vec3 {
    let rows = body_rows(&r.raw_body);
    Vec3::from(r.body_pos) + Vec3::from(rows[1]) * 0.1 + Vec3::from(rows[2]) * 0.2
}


/// The board at the body (position and orientation), the rider at the node.
pub fn draw_rider(
    engine: NonSend<Engine>,
    view: Res<View>,
    demo: Option<Res<demo::Demo>>,
    pose: Res<crate::board_anim::BoardPose>,
    mut board: Query<(&mut Transform, &mut Visibility), (With<Board>, Without<RiderAnchor>)>,
    mut anchor: Query<&mut Transform, (With<RiderAnchor>, Without<Board>)>,
) {
    if demo.is_some_and(|d| d.playing) {
        return;
    }
    let r = engine.session.rider();
    // The session's wave is drawn on the breaking-wave view, so the board
    // belongs there only.
    let shown = view.wave_surface == 3 && view.isolate.is_none();
    let rows = body_rows(&r.raw_body);
    // The board is the board node (`node2`, `P+0xd24`): the body's position
    // plus (0, 0.1, 0.2) in the body's axes, turned by the lean about the
    // body's forward axis (RIDER_STEP.md 3.5). The viewer drew it at the
    // body itself: 0.1 low, 0.2 aft and without the lean, so the nose and
    // the rails dipped under the face in turns.
    let (body_rot, at) = if rows[0] == [0.0; 3] {
        (rows_to_quat(r.rot), Vec3::from(r.body_pos))
    } else {
        (board_rotation(board_node_rows(r)), board_node(r))
    };
    // The board clip's `BOARD` bone (board_anim.rs), in the board mesh's own
    // frame: the rider node's axes, which `board_rotation` gives the mesh.
    // Measured against the rider's feet: in this frame they land on the deck
    // to 1 cm in two clips; in the board node's own axes they do not.
    let (at, body_rot) = (at + body_rot * pose.pos, body_rot * pose.rot);
    for (mut t, mut vis) in &mut board {
        *t = Transform {
            translation: at,
            rotation: body_rot,
            scale: Vec3::splat(crate::game_types::BOARD_SCALE),
        };
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
    }
    for mut t in &mut anchor {
        t.translation = Vec3::from(r.pos);
        t.rotation = rows_to_quat(r.rot);
    }
}

/// The wave from the session's globals, through the ported breaking line
/// (`surface::breaking_line`, `FUN_005be2b0`) and cross-section
/// (`surface::cross_section`, `FUN_005be520`): the surface the rider's own
/// query solves on, drawn into the old warped view's mesh.
pub fn draw_wave(
    engine: NonSend<Engine>,
    view: Res<View>,
    demo: Option<Res<demo::Demo>>,
    warp: Option<Res<wave::WarpState>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(warp) = warp else { return };
    // Under a playing demo the old timeline draws the wave (`old_wave`).
    if view.wave_surface != 3 || demo.is_some_and(|d| d.playing) {
        return;
    }
    let mesh = wave_mesh(engine.session.setup(), engine.session.wave());
    if crate::dev_env::flags().wavelog {
        // Diagnostic: the wave phase and the deepest fold, twice a second.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n % 30 == 0 {
            let g = Globals::from_wave(engine.session.setup(), engine.session.wave());
            let fold = f32::from_bits(
                crate::look::gamemesh::LAST_FOLD.load(std::sync::atomic::Ordering::Relaxed),
            );
            info!("wavelog frame {n}: wphase {} k {:.3} fold {fold:.2}", g.wphase, g.wphase_k);
        }
    }
    if let Some(mut slot) = meshes.get_mut(&warp.mesh) {
        *slot = mesh;
    }
}


/// The z distance flowed when x has flowed `phase` at `speeds[0]`.
fn flow_z(speeds: [f32; 4], phase: f32) -> f32 {
    if speeds[0].abs() > 1e-6 { phase * speeds[1] / speeds[0] } else { 0.0 }
}

/// The engine's surface as a mesh, built as the original builds it
/// (`look::gamemesh`): position, normal, uv, colour with the foam weight in
/// alpha, tangents.
pub fn wave_mesh(setup: &WaveSetup, w: &WaveGlobals) -> Mesh {
    // `w.phase` already integrates SpeedX, so it is the x distance flowed;
    // z flows at the slot-7 speed in the same time. World units, no wrap:
    // `gamemesh` turns them into UV and wraps there.
    let flow = Vec2::new(w.phase, flow_z(setup.speeds, w.phase));
    crate::look::gamemesh::build(setup, w, flow)
}

// ---------------------------------------------------------------------------
// The rider's clip
// ---------------------------------------------------------------------------

/// Which clips the viewer could not show.
#[derive(Resource, Default)]
pub struct ClipView {
    /// Clip ids with no clip the viewer can load: no name in the table, or
    /// the named `.ANMX` not in the stashes it indexed.
    pub missing: BTreeSet<u16>,
}

/// The clip the controller holds (`clip_id`), by its name in the clip
/// table, timed by the controller's track; a neutral pose (the stand clip)
/// where the viewer lacks the clip.
pub fn pick_clip(
    engine: NonSend<Engine>,
    clips: Option<Res<RiderClips>>,
    mut index: Option<ResMut<AssetIndex>>,
    rig: Option<ResMut<anim::Rig>>,
    demo: Option<Res<demo::Demo>>,
    mut view: ResMut<ClipView>,
) {
    let Some(mut rig) = rig else {
        return;
    };
    // Set every frame from the demo state: a demo toggled on mid-run drives
    // the rig without root motion, and toggled off gives it back.
    let demo_on = demo.is_some_and(|d| d.playing);
    let root = engine_root_motion(demo_on);
    if rig.root_motion != root {
        rig.root_motion = root;
    }
    if demo_on {
        if !rig.playing {
            rig.playing = true;
        }
        return;
    }
    let (Some(clips), Some(index)) = (clips, index.as_mut()) else {
        return;
    };
    let id = clip_id(&engine.session.rider().raw_player);
    let named = engine
        .clip_names
        .get(&id)
        .map(|n| format!("{n}.ANMX"))
        .filter(|_| !view.missing.contains(&id));
    if let Some(want) = &named {
        if rig.clip_name != *want {
            match index.0.exact(want).map(|b| anmx::Animation::parse(&b)) {
                Some(Ok(clip)) => rig.set_clip(clip, want.clone()),
                Some(Err(e)) => {
                    warn!("clip {id:#x} {want}: {e}; holding a neutral pose");
                    view.missing.insert(id);
                }
                None => {
                    info!("clip {id:#x} {want} is not in the viewer; holding a neutral pose");
                    view.missing.insert(id);
                }
            }
        }
        if rig.clip_name == *want {
            // The controller's own clock, so the pose is where the engine's
            // clip is (the take-off and respawn exits are timed by it).
            // The engine's clock is the only one: `anim::pose` must not
            // advance and wrap it as well.
            match engine.session.timers().and_then(Track::read) {
                Some(track) => {
                    rig.time = clip_time(&track, rig.duration);
                    if rig.playing {
                        rig.playing = false;
                    }
                }
                None => {
                    if !rig.playing {
                        rig.playing = true;
                    }
                }
            }
            return;
        }
    } else if !engine.clip_names.contains_key(&id) && view.missing.insert(id) {
        info!("clip {id:#x} has no name in the clip table; holding a neutral pose");
    }
    if !rig.playing {
        rig.playing = true;
    }
    let neutral = clips.stand.clone();
    if rig.clip_name != neutral
        && let Some(Ok(clip)) = index.0.exact(&neutral).map(|b| anmx::Animation::parse(&b))
    {
        rig.set_clip(clip, neutral);
    }
}

/// The controller's time as the pose samples it (the engine's
/// `limits::pose_time`): a looped clip (flag 4) wraps, which the advance
/// already does; a clip played once holds its last key past its end until
/// the game sets another clip, where wrapping it would replay the trick.
fn clip_time(track: &Track, duration: f32) -> f32 {
    let d = duration.max(0.001);
    if track.flags & 4 != 0 {
        track.time.rem_euclid(d)
    } else {
        track.time.clamp(0.0, d)
    }
}

// ---------------------------------------------------------------------------
// The overlay
// ---------------------------------------------------------------------------

/// For the diagnostics in `look`.
pub fn body_rows_pub(body: &[u8]) -> [[f32; 3]; 3] {
    body_rows(body)
}

/// For the diagnostics in `look`.
pub fn board_rotation_pub(rows: [[f32; 3]; 3]) -> Quat {
    board_rotation(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{PadState, PlayerInput, REAL_BUTTONS, RealInput, keyboard_form, merge_pad};
    use bevy::time::TimeUpdateStrategy;
    use ksps_formats::engine::surface;
    use std::time::Duration;

    /// The play-test report: a trick clip kept looping. A clip played once
    /// (no flag 4) holds its last key past its end; a looped one wraps.
    #[test]
    fn clip_played_once_holds_its_end() {
        let mut t = Track {
            time: 1.3,
            step: 1.0 / 60.0,
            end: 0.8,
            speed: 1.0,
            blend: 0.2,
            elapsed: 1.3,
            flags: 0x1a11,
            laps: -1,
            root: 0.0,
            prev: [None, None, None],
        };
        assert_eq!(clip_time(&t, 0.8), 0.8);
        t.flags |= 4;
        assert!((clip_time(&t, 0.8) - 0.5).abs() < 1e-5);
    }

    /// The engine's board points along its local +Z (`FORWARD_LOCAL`, up
    /// +Y); the mesh's nose is its -X. A board yawed to face world +X must
    /// draw with its nose at world +X and its deck up.
    #[test]
    fn board_nose_follows_engine_forward() {
        // Rows are local axes in world space: x -> -Z, y -> +Y, z (forward) -> +X.
        let rows = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let q = board_rotation(rows);
        let nose = q * if crate::game_types::BOARD_NOSE_IS_MINUS_X { -Vec3::X } else { Vec3::X };
        assert!(nose.abs_diff_eq(Vec3::X, 1e-5), "nose {nose}");
        assert!((q * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-5), "up {}", q * Vec3::Y);
    }

    /// Keyboard and pad in the engine's form, as the systems write it.
    fn real_form(pad: Option<&PadState>, keys: &ButtonInput<KeyCode>) -> RealInput {
        let mut p: PlayerInput = keyboard_form(keys);
        if let Some(pad) = pad {
            merge_pad(&mut p, pad, |_| false);
        }
        let mut r = RealInput::from_player(&p);
        r.from_pad = pad.is_some_and(|pad| {
            pad.held.iter().any(|&h| h) || pad.stick.abs().max_element() > 0.5 || pad.dpad != Vec2::ZERO
        });
        r
    }

    fn keys(held: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut k = ButtonInput::<KeyCode>::default();
        for &key in held {
            k.press(key);
        }
        k
    }

    fn pad(stick: Vec2, dpad: Vec2, held: &[usize]) -> PadState {
        let mut p = PadState {
            stick,
            dpad,
            held: [false; 8],
        };
        for &i in held {
            p.held[i] = true;
        }
        p
    }

    #[test]
    fn inputs_map_to_real_form() {
        let none = keys(&[]);
        // Stick thresholds at +-0.5, y negated (up is -1 in the engine).
        let cases = [
            (Vec2::new(0.6, 0.6), (1.0, -1.0)),
            (Vec2::new(-0.6, -0.6), (-1.0, 1.0)),
            (Vec2::new(0.4, -0.4), (0.0, 0.0)),
            (Vec2::new(0.5, 0.5), (0.0, 0.0)),
            (Vec2::new(0.51, -0.51), (1.0, 1.0)),
            (Vec2::new(-1.0, 0.0), (-1.0, 0.0)),
        ];
        for (stick, (x, y)) in cases {
            let r = real_form(Some(&pad(stick, Vec2::ZERO, &[])), &none);
            assert_eq!((r.stick_x, r.stick_y), (x, y), "stick {stick:?}");
            assert_eq!(r.buttons, 0);
        }
        // The d-pad wins over the stick.
        let r = real_form(
            Some(&pad(Vec2::new(-1.0, -1.0), Vec2::new(1.0, 1.0), &[])),
            &none,
        );
        assert_eq!((r.stick_x, r.stick_y), (1.0, -1.0));
        assert!(r.from_pad);
        // Each button: Triangle bit 0, Cross bit 1, Circle bit 2, Square bit
        // 3, L1 bit 4, R1 bit 5 (SESSION_START.md section 4).
        let named = [
            (0, GamepadButton::North),
            (1, GamepadButton::South),
            (2, GamepadButton::East),
            (3, GamepadButton::West),
            (4, GamepadButton::LeftTrigger),
            (5, GamepadButton::RightTrigger),
        ];
        for (bit, button) in named {
            assert_eq!(REAL_BUTTONS[bit].pad, Some(button));
            assert_eq!(REAL_BUTTONS[bit].bit, bit as u32);
            let r = real_form(Some(&pad(Vec2::ZERO, Vec2::ZERO, &[bit])), &none);
            assert_eq!(r.buttons, 1 << bit, "pad button {button:?}");
        }
        // Each default key, set 0.
        let set0 = [
            (KeyCode::Numpad8, 0),
            (KeyCode::Numpad2, 1),
            (KeyCode::Numpad6, 2),
            (KeyCode::Numpad4, 3),
            (KeyCode::Delete, 4),
            (KeyCode::PageDown, 5),
            (KeyCode::Numpad7, 6),
            (KeyCode::Numpad9, 7),
        ];
        for (key, bit) in set0 {
            let r = real_form(None, &keys(&[key]));
            assert_eq!(r.buttons, 1 << bit, "key {key:?}");
        }
        // Keys and pad are or-ed.
        let r = real_form(
            Some(&pad(Vec2::ZERO, Vec2::ZERO, &[1])),
            &keys(&[KeyCode::Numpad8]),
        );
        assert_eq!(r.buttons, 0b11);
        // The form the session takes.
        let i = RealInput {
            stick_x: 1.0,
            stick_y: -1.0,
            buttons: 3,
            from_pad: true,
        }
        .inputs();
        assert_eq!((i.stick_x, i.stick_y, i.buttons), (1.0, -1.0, 3));
    }

    #[test]
    fn keyboard_works_without_a_pad() {
        let r = real_form(None, &keys(&[KeyCode::KeyW, KeyCode::KeyD]));
        assert_eq!((r.stick_x, r.stick_y), (1.0, -1.0));
        assert!(!r.from_pad);
        let r = real_form(None, &keys(&[KeyCode::KeyS, KeyCode::KeyA]));
        assert_eq!((r.stick_x, r.stick_y), (-1.0, 1.0));
        let r = real_form(None, &keys(&[KeyCode::KeyA, KeyCode::KeyD]));
        assert_eq!((r.stick_x, r.stick_y), (0.0, 0.0));
        let r = real_form(None, &keys(&[KeyCode::Numpad8, KeyCode::KeyW]));
        assert_eq!((r.stick_y, r.buttons), (-1.0, 1));
        // A pad that is connected but centred leaves the keys in charge.
        let centred = pad(Vec2::new(0.1, -0.2), Vec2::ZERO, &[]);
        let r = real_form(Some(&centred), &keys(&[KeyCode::KeyW]));
        assert_eq!((r.stick_x, r.stick_y), (0.0, -1.0));
        // The arrow keys are the face buttons now; Space and Enter jump.
        for k in [KeyCode::ArrowDown, KeyCode::Space, KeyCode::Enter] {
            let r = real_form(None, &keys(&[k]));
            assert_eq!((r.stick_y, r.buttons), (0.0, 1 << 1), "{k:?}");
        }
    }

    #[derive(Resource, Default)]
    struct Ticks(u32);

    fn count(mut t: ResMut<Ticks>) {
        t.0 += 1;
    }

    fn ticks_per_frame(frame: Duration, frames: usize) -> Vec<u32> {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_fixed_step(&mut app);
        app.init_resource::<Ticks>();
        app.add_systems(FixedUpdate, count);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(frame));
        // The first update starts the clocks.
        app.update();
        let mut out = Vec::new();
        for _ in 0..frames {
            let before = app.world().resource::<Ticks>().0;
            app.update();
            out.push(app.world().resource::<Ticks>().0 - before);
        }
        out
    }

    /// A beach the timeline port was not checked on starts, and is marked
    /// unchecked (the overlay's "timeline unchecked on this beach"); a
    /// checked one is not; a surfer stash's stem is no beach.
    #[test]
    fn start_marks_unchecked_beaches() {
        let root = ksps_formats::engine::testdata::game()
            .unwrap_or_default()
            .join("Game/Data");
        if !root.join("BEACHES/PIPELINE.ST2").is_file() {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
        let inst = ksps_formats::install::DirInstall::new(&root);
        let seed = GameSeed { seed: 1, fixed: true };
        let pipe = start(&inst, "PIPELINE", seed).expect("PIPELINE session");
        assert_eq!(pipe.beach, "PIPELINE");
        // Whether PIPELINE is checked moves with `CHECKED_BEACHES`; the flag
        // and the said line must agree with it.
        let listed = CHECKED_BEACHES.contains(&"PIPELINE");
        assert_eq!(pipe.checked, listed);
        if !listed {
            assert!(pipe.said[0].contains("timeline UNCHECKED on this beach"));
        }
        assert_eq!(beach_id(&inst, "SEBASTIA"), ("SEBASTIAN".to_string(), true));
        let seb = start(&inst, "SEBASTIAN", seed).expect("SEBASTIAN session");
        assert!(seb.checked);
        assert_eq!(seb.seed, Some(1));
        assert!(!beach_id(&inst, "PIPE_BRD").1);
        assert!(start(&inst, "PIPE_BRD", seed).is_err());
    }

    /// A demo toggled on in engine mode takes the rig's root motion off;
    /// toggled off, it comes back.
    #[test]
    fn demo_switches_root_motion() {
        assert!(engine_root_motion(false));
        assert!(!engine_root_motion(true));
    }

    /// The cap is app-wide. `Time<Virtual>`'s `max_delta` bounds every
    /// system's virtual delta, not only the fixed step's catch-up.
    #[test]
    fn fixed_step_caps_catch_up_at_four() {
        // A half-second frame (a slow machine) runs four ticks, not thirty.
        let slow = ticks_per_frame(Duration::from_millis(500), 5);
        assert_eq!(slow, vec![4; 5]);
        // At 1/60 a frame runs one tick.
        let even = ticks_per_frame(Duration::from_secs_f64(1.0 / 60.0), 120);
        let total: u32 = even.iter().sum();
        assert!((119..=121).contains(&total), "{total} ticks in 120 frames");
        assert!(even.iter().all(|&n| n <= 2));
        // A 30 Hz frame runs two.
        let half = ticks_per_frame(Duration::from_secs_f64(1.0 / 30.0), 60);
        let total: u32 = half.iter().sum();
        assert!((119..=121).contains(&total), "{total} ticks in 60 frames");
    }

    /// A tab hidden for a minute comes back with one 60 s frame: the session
    /// takes four ticks, not 3600, and no catch-up follows.
    #[test]
    fn long_frame_caps_at_four_ticks() {
        let require = ksps_formats::engine::testdata::require_data();
        let Some(game) = ksps_formats::engine::testdata::game() else {
            ksps_formats::engine::testdata::skip_with(require, "no game install");
            return;
        };
        let inst = ksps_formats::install::DirInstall::new(&game.join("Game/Data"));
        let engine = start(&inst, "SEBASTIAN", GameSeed { seed: 1, fixed: true }).expect("SEBASTIAN session");
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_fixed_step(&mut app);
        app.insert_non_send(engine)
            .init_resource::<Live>()
            .init_resource::<TickRecord>()
            .init_resource::<PlayerInput>()
            .add_systems(FixedUpdate, tick);
        let tick_now = |app: &App| app.world().resource::<TickRecord>().tick;
        let frame = |app: &mut App, d: Duration| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(d));
            app.update();
        };
        // The first update starts the clocks; then a few even frames.
        frame(&mut app, Duration::from_secs_f64(1.0 / 60.0));
        for _ in 0..10 {
            frame(&mut app, Duration::from_secs_f64(1.0 / 60.0));
        }
        let before = tick_now(&app);
        assert!(before > 0, "the session ticks at 60 Hz");
        frame(&mut app, Duration::from_secs(60));
        assert_eq!(tick_now(&app) - before, u64::from(MAX_TICKS_PER_FRAME));
        assert_eq!(app.world().non_send::<Engine>().session.rider().state, app.world().resource::<TickRecord>().state);
        // The next even frame runs about one tick: nothing was banked.
        let after = tick_now(&app);
        frame(&mut app, Duration::from_secs_f64(1.0 / 60.0));
        assert!(tick_now(&app) - after <= 2, "{} ticks after the long frame", tick_now(&app) - after);
    }

    #[test]
    fn input_script_takes_the_engine_form() {
        let text = [
            "# a tap file",
            "t,frame,x,stick_x,stick_y,buttons,ticks",
            "0.0,1,7.1,0,-1,0,3",
            "0.1,2,7.2,1,0,0x1,",
        ]
        .join("\n");
        let rows = parse_script(&text).unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(
            (rows[0].stick_x, rows[0].stick_y, rows[0].buttons),
            (0.0, -1.0, 0)
        );
        assert_eq!(rows[2], rows[0]);
        assert_eq!(
            (rows[3].stick_x, rows[3].stick_y, rows[3].buttons),
            (1.0, 0.0, 1)
        );
        // This viewer's own telemetry has +1 for up; it is flipped.
        let own = [
            "# stick_y: thrust, +1 for up",
            "stick_x,stick_y,buttons",
            "0,1,0",
        ]
        .join("\n");
        assert_eq!(parse_script(&own).unwrap()[0].stick_y, -1.0);
        assert!(parse_script(&["x,y", "1,2"].join("\n")).is_err());
    }

    #[test]
    fn session_wave_draws_through_the_ported_line() {
        let root = ksps_formats::engine::testdata::game()
            .unwrap_or_default()
            .join("Game/Data");
        let Ok(mut s) = Session::with_seed(&root, "SEBASTIAN", 1) else {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        };
        for _ in 0..600 {
            s.tick(Inputs {
                stick_x: 0.0,
                stick_y: -1.0,
                buttons: 0,
            });
        }
        let setup = s.setup();
        let mesh = wave_mesh(setup, s.wave());
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let nz = crate::look::gamemesh::ROWS;
        // The grid sits inside a one-cell skirt of open water.
        let pnz = nz + 2;
        let ncol = crate::look::gamemesh::COLS;
        assert_eq!(p.len(), (ncol + 2) * pnz);
        assert!(p.iter().flatten().all(|v| v.is_finite()));
        assert!(p[0][0] < -1000.0 && p[p.len() - 1][0] > 1000.0);
        // Interior vertices are the ported cross-section at the ported line,
        // on the game's rows; the ring is flat water.
        let g = Globals::from_wave(setup, s.wave());
        let rows = crate::look::gamemesh::render_rows(&setup.row_knots);
        for ix in [ncol / 3, ncol / 2] {
            let x = p[(ix + 1) * pnz + 1][0];
            let line = surface::breaking_line(setup, &g, x);
            let sec = surface::cross_section(setup, &g, x, line);
            for iz in [nz / 3, nz / 2, nz - 3] {
                let (y, z) = surface::section_point(setup, &sec, rows[iz]);
                assert_eq!(p[(ix + 1) * pnz + iz + 1], [x, y, z]);
            }
        }
        assert_eq!(p[(ncol / 2 + 1) * pnz + 1][1], 0.0);
    }
}
