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
