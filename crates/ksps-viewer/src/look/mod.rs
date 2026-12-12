//! Look plugins: match the surfing scene's graphics by eye.

use bevy::prelude::*;

pub mod animcheck;
pub mod gamemesh;
pub mod clipcheck;
pub mod rider;
pub mod ripple;
pub mod ripple_fade;
pub mod shadow;
pub mod sky;
pub mod spray;
pub mod water;
pub mod wavemesh;

pub struct LookPlugin;

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            water::WaterLookPlugin,
            ripple_fade::RippleFadePlugin,
            wavemesh::WaveMeshPlugin,
            rider::RiderLookPlugin,
            clipcheck::ClipCheckPlugin,
            animcheck::AnimCheckPlugin,
            shadow::ShadowLookPlugin,
            spray::SprayLookPlugin,
            sky::SkyLookPlugin,
        ));
    }
}
