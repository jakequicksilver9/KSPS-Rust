//! Look plugins: match the surfing scene's graphics by eye.

use bevy::prelude::*;

pub mod flare;
pub mod gamemesh;
pub(crate) mod mesh_anchor;
pub mod northern;
pub mod outfit;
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
            shadow::ShadowLookPlugin,
            spray::SprayLookPlugin,
            sky::SkyLookPlugin,
            mesh_anchor::MeshAnchorPlugin,
            flare::FlareLookPlugin,
            northern::NorthernLightsPlugin,
            outfit::OutfitPlugin,
        ));
    }
}
