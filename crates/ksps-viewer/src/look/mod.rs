//! The look: the game's own (`ksps_game::look`, added by `GamePlugin`) plus
//! the two checkers that read the ride's engine session, which stay in the
//! viewer.

use bevy::prelude::*;

pub mod animcheck;
pub mod clipcheck;

/// The viewer's checkers.
pub struct LookCheckPlugin;

impl Plugin for LookCheckPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((clipcheck::ClipCheckPlugin, animcheck::AnimCheckPlugin));
    }
}
