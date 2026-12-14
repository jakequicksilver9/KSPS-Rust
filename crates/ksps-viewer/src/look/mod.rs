//! The look plugins: the game's own (`ksps_game::look`) plus the two checkers that read
//! the ride's engine session, which stay with the ride.

use bevy::prelude::*;

pub use ksps_game::look::*;

pub mod animcheck;
pub mod clipcheck;

pub struct LookPlugin;

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ksps_game::look::LookPlugin,
            clipcheck::ClipCheckPlugin,
            animcheck::AnimCheckPlugin,
        ));
    }
}
