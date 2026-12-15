//! Engine mode: the viewer driven by the ported engine
//! (`ksps_formats::engine::session::Session`).
//!
//! The default. `KSPS_OLD_RIDER=1` restores the viewer's own rider model
//! (`surf.rs`), which this mode leaves untouched and switched off.
//!
//! The ride itself (the session, the tick, the rider, board and wave drawn
//! from it) is `ksps_game::ride`, started by `ksps_game::GamePlugin`; this is
//! the viewer's side of it: the seed (`KSPS_SEED`, else the clock), the
//! scripts (`KSPS_INPUT_REPLAY`, `KSPS_KEY_REPLAY`), the old model's
//! switches, and the overlay text with its F1 control table.

use bevy::prelude::*;
use bevy::text::FontSize;
use ksps_formats::engine::session::UNPORTED_RESPAWN_TICKS;
use ksps_formats::engine::step::ported;
use ksps_formats::engine::surface::Globals;

use crate::{View, demo, wave};

pub use ksps_game::engine_res::{Engine, EngineMode, engine_model, surface_height, water_height};
pub use ksps_game::ride::{
    ClipView, GameSeed, Live, Script, TICK_HZ, TickRecord, board_node, board_node_rows, board_rotation_pub,
    body_rows_pub, configure_fixed_step, parse_script, rider_cam_inputs, tick, wave_mesh,
};
use ksps_game::ride::{clip_id, state_name, u32_at};

/// The environment variable that restores the old rider model.
pub const OLD_RIDER_ENV: &str = "KSPS_OLD_RIDER";

/// Whether a `KSPS_OLD_RIDER` value asks for the old model: `1` does,
/// anything else (or unset) leaves engine mode on.
pub fn wants_old_rider(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

/// Run condition: the old model's systems.
pub fn old_model(mode: Option<Res<EngineMode>>) -> bool {
    mode.is_none()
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

// ---------------------------------------------------------------------------
// The session
// ---------------------------------------------------------------------------

/// Parse a seed: decimal, or hex with `0x`.
fn parse_seed(s: &str) -> Option<u32> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

/// The session's seed: `KSPS_SEED` (fixed, reported), else the clock (the
/// unseeded session takes its own clock seeds, `Session::new`).
pub fn game_seed() -> GameSeed {
    match crate::dev_env::var("KSPS_SEED").ok().and_then(|s| parse_seed(&s)) {
        Some(seed) => GameSeed { seed, fixed: true },
        None => GameSeed {
            seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x2545_f491, |d| d.as_nanos() as u32),
            fixed: false,
        },
    }
}

/// The viewer's session from its parts: a seed asked for gives the fixed,
/// reproducible reseed chain; none gives the clock at the start and again at
/// every respawn, as the game reseeds from the performance counter there
/// (0x4da124).
pub fn make_session(
    parts: ksps_formats::engine::session::SessionParts,
    seed: GameSeed,
) -> ksps_formats::Result<ksps_formats::engine::session::Session> {
    if seed.fixed {
        ksps_game::ride::fixed_session(parts, seed)
    } else {
        ksps_formats::engine::session::Session::from_parts_clock(parts)
    }
}

/// Turn the viewer's side of engine mode on, after `GamePlugin` started the
/// session: the input script, the overlay, the notes on what engine mode
/// ignores. Returns the session's beach id.
pub fn install(app: &mut App) -> String {
    let mut beach = String::new();
    if let Some(mut engine) = app.world_mut().get_non_send_mut::<Engine>() {
        beach.clone_from(&engine.beach);
        for (var, why) in [("KSPS_RIDESTATS", "the old model's harness")] {
            if crate::dev_env::var_os(var).is_some() {
                engine.said.push(format!(
                    "{var} is ignored in engine mode ({why}); set KSPS_OLD_RIDER=1"
                ));
            }
        }
    }
    app.add_systems(Startup, spawn_overlay).add_systems(
        Update,
        overlay
            .after(ksps_game::ride::draw_wave)
            .before(crate::ViewSystems::Orbit)
            .before(crate::anim::follow_view),
    );
    if let Some(script) = script_from_env() {
        app.insert_resource(script);
    }
    beach
}

/// `KSPS_INPUT_REPLAY`: scripted inputs, one row per tick, in the engine's
/// own form (`parse_script`).
fn script_from_env() -> Option<Script> {
    let path = std::path::PathBuf::from(crate::dev_env::var_os("KSPS_INPUT_REPLAY")?);
    match crate::data::read_to_string(&path)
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
                source: path.display().to_string(),
            })
        }
        Err(e) => {
            error!("KSPS_INPUT_REPLAY: {}: {e}", path.display());
            None
        }
    }
}


/// `KSPS_KEY_REPLAY=<file>`: key events by engine tick (the drift guard's
/// key-level replay), played through the game's keyboard input.
pub fn key_script_from_env() -> Option<ksps_game::input::KeyScript> {
    let path = std::path::PathBuf::from(crate::dev_env::var_os("KSPS_KEY_REPLAY")?);
    let text = match crate::data::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            error!("KSPS_KEY_REPLAY: {}: {e}", path.display());
            return None;
        }
    };
    match ksps_game::input::parse_key_script(&text) {
        Ok(events) => {
            info!("key script: {} events from {}", events.len(), path.display());
            Some(ksps_game::input::KeyScript { events, cursor: 0 })
        }
        Err(e) => {
            error!("KSPS_KEY_REPLAY: {}: {e}", path.display());
            None
        }
    }
}

/// The `W` key cycles the wave's debug views (the authored grid in the
/// break-mode tint, the region ids, the engine's surface). In engine mode that
/// showed a flat, untextured green ribbon across the water and took the board
/// away (the board is drawn on the breaking-wave view only). Play stays on the
/// game's own wave; `KSPS_DEBUG_VIEWS=1` keeps the cycle.
pub fn pin_wave_view(mut view: ResMut<View>) {
    if crate::dev_env::var_os("KSPS_DEBUG_VIEWS").is_some() {
        return;
    }
    if view.wave_surface != 3 || view.wave_regions {
        view.wave_surface = 3;
        view.wave_regions = false;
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
    let hidden = crate::dev_env::var("KSPS_NO_OVERLAY").is_ok_and(|v| v.trim() == "1");
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.9, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            // Below the game's hint, which takes the top-left corner for its
            // first seconds (`ksps_game::guide`).
            top: Val::Px(44.0),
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

    /// A demo toggled on in engine mode hands the wave to the old timeline;
    /// toggled off, it comes back.
    #[test]
    fn demo_switches_wave() {
        assert!(old_wave_shown(false, false));
        assert!(old_wave_shown(false, true));
        assert!(!old_wave_shown(true, false));
        assert!(old_wave_shown(true, true));
    }

    #[test]
    fn seeds_parse_decimal_and_hex() {
        assert_eq!(parse_seed("1"), Some(1));
        assert_eq!(parse_seed(" 0x1F "), Some(0x1f));
        assert_eq!(parse_seed("nope"), None);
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
}
