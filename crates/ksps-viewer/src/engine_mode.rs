//! Engine mode: the viewer driven by the ported engine
//! (`ksps_formats::engine::session::Session`).
//!
//! The default. `KSPS_OLD_RIDER=1` restores the viewer's own rider model
//! (`surf.rs`), which this mode leaves untouched and switched off.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bevy::prelude::*;
use bevy::text::FontSize;
use ksps_formats::anmx;
use ksps_formats::engine::limits::Track;
use ksps_formats::engine::session::{Session, UNPORTED_RESPAWN_TICKS};
use ksps_formats::engine::state::{Inputs, WaveGlobals};
use ksps_formats::engine::step::ported;
use ksps_formats::engine::surface::{self, Globals, WaveSetup};

use crate::pad::RealInput;
use crate::{AssetIndex, RiderAnchor, RiderClips, View, anim, demo, surf, wave};

/// The environment variable that restores the old rider model.
pub const OLD_RIDER_ENV: &str = "KSPS_OLD_RIDER";

/// Whether a `KSPS_OLD_RIDER` value asks for the old model: `1` does,
/// anything else (or unset) leaves engine mode on.
pub fn wants_old_rider(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

/// The engine's step, 1/60 s.
pub const TICK_HZ: f64 = 60.0;
/// At most this many engine ticks per rendered frame.
pub const MAX_TICKS_PER_FRAME: u32 = 4;

/// Present while engine mode is on; the old model's systems run without it.
#[derive(Resource, Default)]
pub struct EngineMode;

/// Run condition: the old model's systems.
pub fn old_model(mode: Option<Res<EngineMode>>) -> bool {
    mode.is_none()
}

/// Run condition: engine mode's systems.
pub fn engine_model(mode: Option<Res<EngineMode>>) -> bool {
    mode.is_some()
}

/// Whether the old timeline draws the wave: in the old model, and under a
/// playing demo in engine mode (the demo's rider rides the old wave, not
/// the session's).
fn old_wave_shown(engine: bool, demo_playing: bool) -> bool {
    !engine || demo_playing
}

/// Run condition: the old timeline and its warped surface.
pub fn old_wave(mode: Option<Res<EngineMode>>, demo: Option<Res<demo::Demo>>) -> bool {
    old_wave_shown(mode.is_some(), demo.is_some_and(|d| d.playing))
}

/// Whether the rig takes its clips' root track: in engine mode the rig hangs
/// from the engine's rider node, which the clips were authored against; a
/// playing demo hangs it from the old board, as the old model does.
fn engine_root_motion(demo_playing: bool) -> bool {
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

// ---------------------------------------------------------------------------
// The session
// ---------------------------------------------------------------------------

/// The beaches the timeline port was checked on (the recorded ones:
/// Sebastian, Trestles, Wave House).
pub const CHECKED_BEACHES: [&str; 3] = ["SEBASTIAN", "TRESTLES", "INDOOR"];

/// The session and what the viewer needs alongside it. A non-send
/// resource: the session's roll source may hold a closure that is not
/// `Send` (`timeline::Rolls::Fed`), so its systems run on the main thread.
pub struct Engine {
    pub session: Session,
    /// The `.BEACH` id the session runs.
    pub beach: String,
    /// Whether the timeline port was checked on this beach.
    pub checked: bool,
    /// The fixed seed (`KSPS_SEED`), if one was given; else the clock seeds.
    pub seed: Option<u32>,
    /// Clip id to clip name: manifest 0 of `DEMOS/REPLAY8.RPL`, the table
    /// the engine's clip ids index (TAKEOFF.md 3.2).
    clip_names: BTreeMap<u16, String>,
    /// What [`load`] has to say, logged once logging is up.
    said: Vec<String>,
}

/// Parse a seed: decimal, or hex with `0x`.
fn parse_seed(s: &str) -> Option<u32> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

/// The `.BEACH` id of a beach stash: `BEACHDATA.DAT`'s row whose stash
/// column is the file's stem (`SEBASTIA.ST2` is `SEBASTIAN`), else the stem;
/// and whether a row matched (the stash is a beach).
fn beach_id(root: &Path, stash: &Path) -> (String, bool) {
    let stem = stash
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase());
    crate::find_beachdata(root)
        .and_then(|t| {
            t.iter()
                .find(|b| b.stash().eq_ignore_ascii_case(&stem))
                .map(|b| (b.id().to_ascii_uppercase(), true))
        })
        .unwrap_or((stem, false))
}

/// Clip id to name from the install's `REPLAY8.RPL`.
fn clip_names(root: &Path) -> BTreeMap<u16, String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if e
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("REPLAY8.RPL")
            {
                let Ok(bytes) = std::fs::read(&p) else {
                    continue;
                };
                let Ok(replay) = ksps_formats::replay::parse(&bytes) else {
                    continue;
                };
                return (0..0x400u16)
                    .filter_map(|id| replay.clip_name(id).map(|n| (id, n.to_ascii_uppercase())))
                    .collect();
            }
        }
    }
    BTreeMap::new()
}

/// Start a session on the beach `stash` holds. `None` when it cannot: the
/// stash is not a beach (said nowhere: a surfer or front-end stash is not an
/// error), or a beach's table the session needs is missing (said on stderr).
pub fn load(root: &Path, stash: &Path) -> Option<Engine> {
    let (beach, is_beach) = beach_id(root, stash);
    let seed = std::env::var("KSPS_SEED").ok().and_then(|s| parse_seed(&s));
    let started = match seed {
        Some(s) => Session::with_seed(root, &beach, s),
        None => Session::new(root, &beach),
    };
    let session = match started {
        Ok(s) => s,
        Err(e) => {
            if is_beach {
                eprintln!(
                    "engine mode: no session on {beach} ({e}); falling back to the old rider model"
                );
            }
            return None;
        }
    };
    let clip_names = clip_names(root);
    let checked = CHECKED_BEACHES.contains(&beach.as_str());
    let mut said = vec![format!(
        "engine mode: the ported engine rides {beach} (wave slot {}, seed {}); {} clip names; {}",
        session.timeline().wave,
        seed.map_or("from the clock".to_string(), |s| format!("{s:#x}")),
        clip_names.len(),
        if checked {
            "timeline checked on this beach"
        } else {
            "timeline UNCHECKED on this beach"
        }
    )];
    said.push(crate::pad::real_mapping_table());
    for (var, why) in [
        ("KSPS_RIDESTATS", "the old model's harness"),
        ("KSPS_TELEMETRY", "written by the old model's ride"),
    ] {
        if std::env::var_os(var).is_some() {
            said.push(format!(
                "{var} is ignored in engine mode ({why}); set KSPS_OLD_RIDER=1"
            ));
        }
    }
    Some(Engine {
        session,
        beach,
        checked,
        seed,
        clip_names,
        said,
    })
}

/// Turn engine mode on: the session, the fixed step, the systems.
pub fn install(app: &mut App, engine: Engine) {
    configure_fixed_step(app);
    app.insert_non_send(engine)
        .init_resource::<EngineMode>()
        .init_resource::<Live>()
        .init_resource::<CamFocus>()
        .init_resource::<ClipView>()
        .add_systems(Startup, (say, spawn_overlay))
        .add_systems(
            FixedUpdate,
            tick.run_if(engine_model)
                .run_if(resource_exists::<wave::WarpState>),
        )
        .add_systems(
            Update,
            (pick_clip, draw_rider, draw_wave, overlay)
                .chain()
                .before(crate::orbit)
                .before(anim::follow_view),
        );
    if let Some(script) = Script::from_env() {
        app.insert_resource(script);
    }
}

fn say(mut engine: NonSendMut<Engine>) {
    for line in std::mem::take(&mut engine.said) {
        info!("{line}");
    }
}

// ---------------------------------------------------------------------------
// Inputs and the tick
// ---------------------------------------------------------------------------

/// What the last ticks did, for the overlay.
#[derive(Resource, Default)]
struct Live {
    /// The inputs the last tick ran on.
    last: RealInput,
    /// Whether they came from the script.
    scripted: bool,
    ticks: u64,
    /// Consecutive ticks in a state the step does not port.
    unported_ticks: u32,
    respawns: u32,
    /// Each note and the tick it was last seen, so a note shows for a while
    /// after the tick that raised it.
    notes: Vec<(String, u64)>,
    state: u32,
    /// The tick each state was last entered, to keep the log readable when a
    /// state flips every tick (0x32 / 0x3d).
    entered: BTreeMap<u32, u64>,
}

/// How long a note stays on screen after it was last raised, in ticks.
const NOTE_HOLD: u64 = 90;

/// Scripted inputs (`KSPS_INPUT_REPLAY` in engine mode): one row per tick, in
/// the engine's own form.
#[derive(Resource)]
pub struct Script {
    rows: Vec<Inputs>,
    cursor: usize,
    path: std::path::PathBuf,
}

impl Script {
    fn from_env() -> Option<Script> {
        let path = std::path::PathBuf::from(std::env::var_os("KSPS_INPUT_REPLAY")?);
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_script(&t))
        {
            Ok(rows) => {
                info!(
                    "input script: {} ticks ({:.1} s) from {}",
                    rows.len(),
                    rows.len() as f64 / TICK_HZ,
                    path.display()
                );
                Some(Script {
                    rows,
                    cursor: 0,
                    path,
                })
            }
            Err(e) => {
                error!("KSPS_INPUT_REPLAY: {}: {e}", path.display());
                None
            }
        }
    }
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

/// One engine tick: the inputs (the script's row, else pad and keyboard),
/// the session's step, and the bookkeeping the overlay shows.
fn tick(
    mut engine: NonSendMut<Engine>,
    mut live: ResMut<Live>,
    script: Option<ResMut<Script>>,
    pads: Query<&Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    let scripted = script.and_then(|mut s| {
        let row = s.rows.get(s.cursor).cloned();
        if row.is_some() {
            s.cursor += 1;
            if s.cursor == s.rows.len() {
                info!(
                    "input script {} finished after {} ticks; the controls are live",
                    s.path.display(),
                    s.cursor
                );
            }
        }
        row
    });
    let input = match &scripted {
        Some(i) => RealInput {
            stick_x: i.stick_x,
            stick_y: i.stick_y,
            buttons: i.buttons,
            from_pad: false,
        },
        None => crate::pad::read_real(&pads, &keys),
    };
    engine.session.tick(input.inputs());
    live.last = input;
    live.scripted = scripted.is_some();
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
fn state_name(state: u32) -> String {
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

fn f32_at(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4)
        .map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u32_at(b: &[u8], o: usize) -> u32 {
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
/// mesh's length is X with its nose at -X (`surf::BOARD_NOSE_IS_MINUS_X`), so
/// a quarter turn about the board's up axis carries the mesh nose onto +Z.
fn board_rotation(rows: [[f32; 3]; 3]) -> Quat {
    let yaw = if surf::BOARD_NOSE_IS_MINUS_X {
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
fn clip_id(player: &[u8]) -> u16 {
    player
        .get(0x210..0x212)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

/// Where the chase camera looks in engine mode. Normally at the board; during
/// a wipe-out the rider node travels 10 to 60 units from the board, so the
/// camera eases onto the rider node (`weight` 0 = board, 1 = node) and back
/// once he is on the board again.
#[derive(Resource, Default)]
pub struct CamFocus {
    pub node: Vec3,
    pub on_rider: bool,
    pub weight: f32,
}

impl CamFocus {
    /// The point to look at: the board, or the rider while `weight` is up.
    /// Never below the board: a wipe-out drags the rider node under the
    /// water, and the camera hangs off this point, so following him down put
    /// the camera inside the wave and under the surface. The board floats.
    pub fn target(&self, board: Vec3) -> Vec3 {
        let p = board.lerp(self.node, self.weight.clamp(0.0, 1.0));
        Vec3::new(p.x, p.y.max(board.y), p.z)
    }

    /// Ease `weight` toward its goal over `dt` seconds.
    pub fn ease(&mut self, dt: f32) {
        let goal = if self.on_rider { 1.0 } else { 0.0 };
        let k = 1.0 - (-5.0 * dt).exp();
        self.weight += (goal - self.weight) * k;
    }
}

/// States where the rider, not the board, is the subject: the wipe-out.
fn rider_is_subject(state: u32) -> bool {
    state == 0x54
}

/// The board at the body (position and orientation), the rider at the node.
fn draw_rider(
    engine: NonSend<Engine>,
    mut focus: ResMut<CamFocus>,
    view: Res<View>,
    demo: Option<Res<demo::Demo>>,
    mut board: Query<(&mut Transform, &mut Visibility), (With<surf::Board>, Without<RiderAnchor>)>,
    mut anchor: Query<&mut Transform, (With<RiderAnchor>, Without<surf::Board>)>,
) {
    if demo.is_some_and(|d| d.playing) {
        return;
    }
    let r = engine.session.rider();
    focus.node = Vec3::from(r.pos);
    focus.on_rider = rider_is_subject(r.state);
    // The session's wave is drawn on the breaking-wave view, so the board
    // belongs there only.
    let shown = view.wave_surface == 3 && view.isolate.is_none();
    let rows = body_rows(&r.raw_body);
    let body_rot = if rows[0] == [0.0; 3] {
        rows_to_quat(r.rot)
    } else {
        board_rotation(rows)
    };
    for (mut t, mut vis) in &mut board {
        *t = Transform {
            translation: Vec3::from(r.body_pos),
            rotation: body_rot,
            scale: Vec3::splat(surf::BOARD_SCALE),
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

/// Columns across the crest the engine's surface is sampled at (the old
/// warped view's count).
const COLUMNS: usize = wave::WARP_COLUMNS;
/// Samples per authored row across the face.
const ROW_SUBDIV: usize = 4;

/// The wave from the session's globals, through the ported breaking line
/// (`surface::breaking_line`, `FUN_005be2b0`) and cross-section
/// (`surface::cross_section`, `FUN_005be520`): the surface the rider's own
/// query solves on, drawn into the old warped view's mesh.
fn draw_wave(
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
    if let Some(mut slot) = meshes.get_mut(&warp.mesh) {
        *slot = mesh;
    }
}

/// How far the water skirt runs past the wave's grid, in world units.
const OPEN_WATER: f32 = 4000.0;

/// Surround the wave's grid (`nx` columns of `nz` vertices, column-major)
/// with a skirt one cell wide on every side, running out to `OPEN_WATER`
/// at the height of the edge it grows from, so the water never ends short of
/// the camera and the sea floor cannot show past it. The skirt's colour is
/// the edge's with the foam taken out. Returns the new `(nx, nz)`.
pub fn pad_to_open_water(
    positions: &mut Vec<[f32; 3]>,
    colors: &mut Vec<[f32; 4]>,
    nx: usize,
    nz: usize,
) -> (usize, usize) {
    let (px, pz) = (nx + 2, nz + 2);
    let mut np = Vec::with_capacity(px * pz);
    let mut nc = Vec::with_capacity(px * pz);
    for ix in 0..px {
        let sx = ix.clamp(1, nx) - 1;
        for iz in 0..pz {
            let sz = iz.clamp(1, nz) - 1;
            let mut p = positions[sx * nz + sz];
            let mut c = colors[sx * nz + sz];
            let (ex, ez) = (ix == 0 || ix == px - 1, iz == 0 || iz == pz - 1);
            if ex {
                p[0] += if ix == 0 { -OPEN_WATER } else { OPEN_WATER };
            }
            if ez {
                p[2] += if iz == 0 { -OPEN_WATER } else { OPEN_WATER };
            }
            if ex || ez {
                c = crate::look::water::vertex_color([1.0; 3], p[1], 0.0);
            }
            np.push(p);
            nc.push(c);
        }
    }
    *positions = np;
    *colors = nc;
    (px, pz)
}

/// The engine's surface as a mesh: the same attributes as the old warped
/// view (position, normal, uv, colour with the foam weight in alpha,
/// tangents), so the water material draws it the same way.
pub fn wave_mesh(setup: &WaveSetup, w: &WaveGlobals) -> Mesh {
    let g = Globals::from_wave(setup, w);
    let rows = setup.rows.max(2);
    let nz = (rows - 1) * ROW_SUBDIV + 1;
    let cols = setup.cols.max(2);
    let (x0, x1) = (setup.x_knots[0], setup.x_knots[cols - 1]);
    let grid = &setup.grid;
    let mut xs = Vec::with_capacity(COLUMNS);
    let mut cols: Vec<crate::look::wavemesh::Column> = Vec::with_capacity(COLUMNS);
    for ix in 0..COLUMNS {
        let f = ix as f32 / (COLUMNS - 1) as f32;
        let x = x0 + (x1 - x0) * f;
        let line = surface::breaking_line(setup, &g, x);
        let section = surface::cross_section(setup, &g, x, line);
        xs.push(x);
        cols.push(
            (0..nz)
                .map(|iz| surface::section_point(setup, &section, iz as f32 / ROW_SUBDIV as f32))
                .collect(),
        );
    }
    crate::look::wavemesh::soften_shoulders(&mut cols);
    let foam = crate::look::wavemesh::foam(&cols);
    let glow = crate::look::wavemesh::lip_glow(&cols);
    let mut positions = Vec::with_capacity(COLUMNS * nz);
    let mut colors = Vec::with_capacity(COLUMNS * nz);
    for (ix, points) in cols.iter().enumerate() {
        let f = ix as f32 / (COLUMNS - 1) as f32;
        for (iz, &(y, z)) in points.iter().enumerate() {
            let t = iz as f32 / ROW_SUBDIV as f32;
            positions.push([xs[ix], y, z]);
            let p = grid.point(
                ((f * (grid.x_samples - 1) as f32).round() as usize).min(grid.x_samples - 1),
                (t.round() as usize).min(grid.z_samples - 1),
            );
            let tint = p.map_or([1.0; 3], |p| {
                [
                    f32::from(p.tint[0]) / 128.0,
                    f32::from(p.tint[1]) / 128.0,
                    f32::from(p.tint[2]) / 128.0,
                ]
            });
            let c = crate::look::water::vertex_color(tint, y, foam[ix][iz]);
            colors.push(crate::look::wavemesh::glow_color(c, glow[ix][iz]));
        }
    }
    let tz = crate::look::wavemesh::texture_z(&cols);
    let (mut positions, mut colors) = (positions, colors);
    let (ncol, nz) = pad_to_open_water(&mut positions, &mut colors, COLUMNS, nz);
    let vid = |ix: usize, iz: usize| (ix * nz + iz) as u32;
    let mut indices = Vec::with_capacity((ncol - 1) * (nz - 1) * 6);
    for ix in 0..ncol - 1 {
        for iz in 0..nz - 1 {
            let (a, b, c, d) = (
                vid(ix, iz),
                vid(ix + 1, iz),
                vid(ix + 1, iz + 1),
                vid(ix, iz + 1),
            );
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }
    let at = |ix: usize, iz: usize| Vec3::from(positions[ix * nz + iz]);
    let mut normals = Vec::with_capacity(positions.len());
    for ix in 0..ncol {
        for iz in 0..nz {
            let dx = at((ix + 1).min(ncol - 1), iz) - at(ix.saturating_sub(1), iz);
            let dz = at(ix, (iz + 1).min(nz - 1)) - at(ix, iz.saturating_sub(1));
            normals.push(dz.cross(dx).try_normalize().unwrap_or(Vec3::Y).to_array());
        }
    }
    crate::look::wavemesh::backlight(&positions, &normals, &mut colors);
    // The water scrolls with the wave's phase accumulator at the wave's own
    // speeds, as in the old view.
    let flow = Vec2::new(setup.speeds[0], setup.speeds[1]) * w.phase;
    let flow = Vec2::new(
        flow.x.rem_euclid(wave::WATER_TILE),
        flow.y.rem_euclid(wave::WATER_TILE),
    );
    let uvs = crate::look::wavemesh::uvs(&positions, ncol, nz, &tz, flow, wave::WATER_TILE);
    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(bevy::mesh::Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

// ---------------------------------------------------------------------------
// The rider's clip
// ---------------------------------------------------------------------------

/// Which clips the viewer could not show.
#[derive(Resource, Default)]
struct ClipView {
    /// Clip ids with no clip the viewer can load: no name in the table, or
    /// the named `.ANMX` not in the stashes it indexed.
    missing: BTreeSet<u16>,
}

/// The clip the controller holds (`clip_id`), by its name in the clip
/// table, timed by the controller's track; a neutral pose (the stand clip)
/// where the viewer lacks the clip.
fn pick_clip(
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

#[derive(Component)]
struct EngineText;

#[derive(Component)]
struct HelpText;

fn spawn_overlay(mut commands: Commands) {
    let hidden = std::env::var("KSPS_NO_OVERLAY").is_ok_and(|v| v.trim() == "1");
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.9, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left: Val::Px(10.0),
            ..default()
        },
        EngineText,
        if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
    ));
    commands.spawn((
        Text::new(crate::pad::real_mapping_table()),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.95, 0.7)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            left: Val::Px(10.0),
            padding: UiRect::all(Val::Px(6.0)),
            ..default()
        },
        HelpText,
        Visibility::Hidden,
    ));
}

/// State id and name, zone, speed, the clip, the inputs, the session's
/// notes, and whether the timeline was checked on this beach. F1 shows the
/// control table.
#[allow(clippy::too_many_arguments)]
fn overlay(
    engine: NonSend<Engine>,
    live: Res<Live>,
    clip_view: Res<ClipView>,
    script: Option<Res<Script>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut text: Query<&mut Text, With<EngineText>>,
    mut help: Query<&mut Visibility, (With<HelpText>, Without<wave::TimelineText>)>,
    mut old: Query<&mut Visibility, (With<wave::TimelineText>, Without<HelpText>)>,
) {
    // The old model's panel reports the old model's timeline; hide it.
    for mut v in &mut old {
        if *v != Visibility::Hidden {
            *v = Visibility::Hidden;
        }
    }
    if keys.just_pressed(KeyCode::F1) {
        for mut v in &mut help {
            *v = if *v == Visibility::Hidden {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }
    let s = &engine.session;
    let r = s.rider();
    let g = Globals::from_wave(s.setup(), s.wave());
    let id = clip_id(&r.raw_player);
    let clip = match engine.clip_names.get(&id) {
        Some(n) if !clip_view.missing.contains(&id) => format!("{id:#x} {n}"),
        Some(n) => format!("{id:#x} {n} (not in the viewer: neutral pose)"),
        None => format!("{id:#x} (no name: neutral pose)"),
    };
    let source = match &script {
        Some(sc) if live.scripted => format!("script {}/{}", sc.cursor, sc.rows.len()),
        _ if live.last.from_pad => "pad".to_string(),
        _ => "keys".to_string(),
    };
    let mut out = format!(
        "ENGINE MODE: the ported engine (KSPS_OLD_RIDER=1 for the old model)   [F1] controls\n\
         {}  wave slot {}  clock {:.1} s  stage {} mode {}{}\n\
         state {:#04x} {}{}   zone {:#04x}   speed {:.2}   {}\n\
         clip {}\n\
         input stick ({:+.0}, {:+.0}) buttons {:#04x}  [{}]\n\
         t {:.1} s  respawns {}  seed {}",
        engine.beach,
        g.wave,
        s.wave().clock,
        g.stage,
        g.mode,
        if engine.checked {
            ""
        } else {
            "   -- timeline unchecked on this beach"
        },
        r.state,
        state_name(r.state),
        if ported(r.state) { "" } else { "  NOT PORTED" },
        u32_at(&r.raw_player, ZONE),
        r.speed(),
        if r.airborne {
            "airborne"
        } else {
            "on the water"
        },
        clip,
        live.last.stick_x,
        live.last.stick_y,
        live.last.buttons,
        source,
        live.ticks as f64 / TICK_HZ,
        live.respawns,
        engine
            .seed
            .map_or_else(|| "clock".to_string(), |v| format!("{v:#x}")),
    );
    if !live.notes.is_empty() {
        out.push_str("\nnotes:");
        for (n, _) in &live.notes {
            out.push_str("\n  ");
            out.push_str(n);
            if n.starts_with("not ported: state") && live.unported_ticks > 0 {
                let left = UNPORTED_RESPAWN_TICKS.saturating_sub(live.unported_ticks);
                out.push_str(&format!(
                    " -- the rider is held; respawn in {:.1} s",
                    f64::from(left) / TICK_HZ
                ));
            }
        }
    }
    for mut t in &mut text {
        if t.0 != out {
            t.0.clone_from(&out);
        }
    }
}

/// The player's `zone` (`M+0xa48`, `P+0xdb4`).
const ZONE: usize = 0xdb4;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::{PadState, REAL_BUTTONS, RealInput, real_form};
    use bevy::time::TimeUpdateStrategy;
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
            prev: None,
        };
        assert_eq!(clip_time(&t, 0.8), 0.8);
        t.flags |= 4;
        assert!((clip_time(&t, 0.8) - 0.5).abs() < 1e-5);
    }

    /// A wipe-out drags the rider node under the water; the camera follows
    /// him across but not below the board, which floats at the surface.
    #[test]
    fn wipeout_focus_stays_above_the_board() {
        let f = CamFocus { node: Vec3::new(10.0, -6.0, 4.0), on_rider: true, weight: 1.0 };
        let board = Vec3::new(0.0, 2.0, 0.0);
        let t = f.target(board);
        assert_eq!((t.x, t.z), (10.0, 4.0));
        assert_eq!(t.y, 2.0);
        // A rider above the board is followed up.
        let up = CamFocus { node: Vec3::new(0.0, 5.0, 0.0), ..f };
        assert_eq!(up.target(board).y, 5.0);
    }

    /// The engine's board points along its local +Z (`FORWARD_LOCAL`, up
    /// +Y); the mesh's nose is its -X. A board yawed to face world +X must
    /// draw with its nose at world +X and its deck up.
    #[test]
    fn board_nose_follows_engine_forward() {
        // Rows are local axes in world space: x -> -Z, y -> +Y, z (forward) -> +X.
        let rows = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let q = board_rotation(rows);
        let nose = q * if surf::BOARD_NOSE_IS_MINUS_X { -Vec3::X } else { Vec3::X };
        assert!(nose.abs_diff_eq(Vec3::X, 1e-5), "nose {nose}");
        assert!((q * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-5), "up {}", q * Vec3::Y);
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
        let r = real_form(None, &keys(&[KeyCode::ArrowUp, KeyCode::ArrowRight]));
        assert_eq!((r.stick_x, r.stick_y), (1.0, -1.0));
        assert!(!r.from_pad);
        let r = real_form(None, &keys(&[KeyCode::ArrowDown, KeyCode::ArrowLeft]));
        assert_eq!((r.stick_x, r.stick_y), (-1.0, 1.0));
        let r = real_form(None, &keys(&[KeyCode::ArrowLeft, KeyCode::ArrowRight]));
        assert_eq!((r.stick_x, r.stick_y), (0.0, 0.0));
        let r = real_form(None, &keys(&[KeyCode::Numpad8, KeyCode::ArrowUp]));
        assert_eq!((r.stick_y, r.buttons), (-1.0, 1));
        // A pad that is connected but centred leaves the keys in charge.
        let centred = pad(Vec2::new(0.1, -0.2), Vec2::ZERO, &[]);
        let r = real_form(Some(&centred), &keys(&[KeyCode::ArrowUp]));
        assert_eq!((r.stick_x, r.stick_y), (0.0, -1.0));
        // The owner device's extra keys: Enter is Jump.
        let r = real_form(None, &keys(&[KeyCode::Enter]));
        assert_eq!(r.buttons, 1 << 1);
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

    /// A beach the timeline port was not checked on loads, and is marked
    /// unchecked (the overlay's "timeline unchecked on this beach"); a
    /// checked one is not; a non-beach stash gives no session.
    #[test]
    fn load_marks_unchecked_beaches() {
        let root = ksps_formats::engine::testdata::game()
            .unwrap_or_default()
            .join("Game/Data");
        if !root.join("BEACHES/PIPELINE.ST2").exists() {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
        let pipe = load(&root, &root.join("BEACHES/PIPELINE.ST2")).expect("PIPELINE session");
        assert_eq!(pipe.beach, "PIPELINE");
        assert!(!pipe.checked);
        assert!(pipe.said[0].contains("timeline UNCHECKED on this beach"));
        let seb = load(&root, &root.join("BEACHES/SEBASTIA.ST2")).expect("SEBASTIAN session");
        assert_eq!(seb.beach, "SEBASTIAN");
        assert!(seb.checked);
        assert!(load(&root, &root.join("SURFERS/BCHBRD/PIPE_BRD.ST2")).is_none());
        assert!(!beach_id(&root, &root.join("SURFERS/BCHBRD/PIPE_BRD.ST2")).1);
    }

    /// A demo toggled on in engine mode takes the rig's root motion off
    /// and hands the wave to the old timeline; toggled off, both come back.
    #[test]
    fn demo_switches_root_motion_and_wave() {
        assert!(engine_root_motion(false));
        assert!(!engine_root_motion(true));
        assert!(old_wave_shown(false, false));
        assert!(old_wave_shown(false, true));
        assert!(!old_wave_shown(true, false));
        assert!(old_wave_shown(true, true));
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

    #[derive(Resource, Default)]
    struct Ran {
        old: u32,
        engine: u32,
    }

    fn ran_old(mut r: ResMut<Ran>) {
        r.old += 1;
    }
    fn ran_engine(mut r: ResMut<Ran>) {
        r.engine += 1;
    }

    fn run_once(engine: bool) -> (u32, u32) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Ran>();
        if engine {
            app.init_resource::<EngineMode>();
        }
        app.add_systems(
            Update,
            (ran_old.run_if(old_model), ran_engine.run_if(engine_model)),
        );
        app.update();
        let r = app.world().resource::<Ran>();
        (r.old, r.engine)
    }

    #[test]
    fn old_rider_env_restores_old_model() {
        assert!(wants_old_rider(Some("1")));
        assert!(wants_old_rider(Some(" 1 ")));
        assert!(!wants_old_rider(None));
        assert!(!wants_old_rider(Some("0")));
        assert!(!wants_old_rider(Some("")));
        // Without the engine-mode marker only the old model's systems run;
        // with it, only engine mode's.
        assert_eq!(run_once(false), (1, 0));
        assert_eq!(run_once(true), (0, 1));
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
    fn camera_follows_the_rider_through_a_wipe_out() {
        assert!(rider_is_subject(0x54));
        assert!(!rider_is_subject(0x4a) && !rider_is_subject(4));
        let board = Vec3::new(10.0, 0.0, 0.0);
        let mut f = CamFocus {
            node: Vec3::new(10.0, 0.0, 30.0),
            on_rider: false,
            weight: 0.0,
        };
        assert_eq!(f.target(board), board);
        f.on_rider = true;
        for _ in 0..180 {
            f.ease(1.0 / 60.0);
        }
        // Three seconds on: within a unit of the rider, never past him.
        assert!(f.target(board).distance(f.node) < 0.1);
        f.on_rider = false;
        for _ in 0..180 {
            f.ease(1.0 / 60.0);
        }
        assert!(f.target(board).distance(board) < 0.1);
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
        let nz = (setup.rows - 1) * ROW_SUBDIV + 1;
        // The grid sits inside a one-cell skirt of open water.
        let pnz = nz + 2;
        assert_eq!(p.len(), (COLUMNS + 2) * pnz);
        assert!(p.iter().flatten().all(|v| v.is_finite()));
        assert!(p[0][0] < -1000.0 && p[p.len() - 1][0] > 1000.0);
        // Each vertex is the ported cross-section at the ported line.
        let g = Globals::from_wave(setup, s.wave());
        for ix in [0, COLUMNS / 3, COLUMNS - 1] {
            let x = p[(ix + 1) * pnz + 1][0];
            let line = surface::breaking_line(setup, &g, x);
            let sec = surface::cross_section(setup, &g, x, line);
            for iz in [0, nz / 2, nz - 1] {
                let (y, z) = surface::section_point(setup, &sec, iz as f32 / ROW_SUBDIV as f32);
                assert_eq!(p[(ix + 1) * pnz + iz + 1], [x, y, z]);
            }
        }
    }
}
