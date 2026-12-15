//! The pause menu's beach switch is the game's (`ksps_game::beach_switch`);
//! the viewer gives it its session start and window title, and keeps the
//! load measurement.

pub use ksps_game::beach_switch::*;
mod measure;

/// The viewer's switch: sessions as `engine_mode` starts them (`KSPS_SEED`
/// fixed, else reseeded from the clock), prepared on the async compute
/// pool, the window title following the beach.
pub fn config() -> SwitchConfig {
    SwitchConfig {
        make_session: crate::engine_mode::make_session,
        seed: crate::engine_mode::game_seed,
        window_title: Some("KSPS viewer"),
        ..SwitchConfig::default()
    }
}

/// The switch's dev runs, before `GamePlugin` is built:
/// `KSPS_DRIFT_SWITCH=<id>[,<id>...]` (the drift guard's switch run, one
/// every `KSPS_DRIFT_SWITCH_EVERY` engine ticks, default 650) and
/// `KSPS_SWITCH_TEST=<n>` (the memory test).
pub fn insert_dev_runs(app: &mut bevy::prelude::App) {
    if let Ok(list) = crate::dev_env::var("KSPS_DRIFT_SWITCH") {
        let every = crate::dev_env::var("KSPS_DRIFT_SWITCH_EVERY")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(650);
        if let Some(d) = drift::DriftSwitch::new(&list, every) {
            app.insert_resource(d);
        }
    }
    if let Some(n) = crate::dev_env::var("KSPS_SWITCH_TEST")
        .ok()
        .and_then(|v| v.trim().parse().ok())
    {
        app.insert_resource(switch_test::SwitchTest::new(n));
    }
}
