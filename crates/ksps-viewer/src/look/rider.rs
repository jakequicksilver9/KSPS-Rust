//! Rider and board lighting.
//! Values set by eye carry `// TUNED:` comments.
//!
//! Why the rider read as a silhouette: the viewer lights the whole scene with
//! one sun (32,000 lux) and an ambient of 900, which is under 3% of the sun.
//! The wave and water are broad surfaces that catch the sun somewhere; a
//! rider is a small, curved, upright body, and whichever side faces away from
//! the beach's light gets only that 3% ambient, tinted by the sky colour (teal
//! at Sebastian). Nothing is wrong with his normals, skinning or texture: lit
//! flat he is correct. The original draws its characters nearly evenly lit
//! from every side (a D3D fixed-function ambient of the order of the diffuse
//! term), so the rider and board get that floor here, as an emissive copy of
//! their own texture, and the rest of the scene is untouched.
//!
//! The real game also draws a soft shadow of the rider and board on the water;
//! a quad under the board did not show through the water pass, so it is left
//! for a later pass.

use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use std::collections::HashSet;

use crate::surf;

pub struct RiderLookPlugin;

impl Plugin for RiderLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, light_rider_and_board);
    }
}

/// How much of the texture's own colour the rider gets whatever the sun does,
/// as a multiple of the texture (emissive is not exposure-scaled here).
// TUNED: Sebastian f1084651 and Bells real frames, where the skin and trunks
// read at full colour on the side away from the sun.
const RIDER_FLOOR: f32 = 0.35;

/// The same floor for the board, lower so it is not washed out: its white
/// deck clips to flat white where the sun also hits it.
// TUNED: gfx-ref sebastian/bells, board deck stays off pure white, art visible.
const BOARD_FLOOR: f32 = 0.3;

/// `KSPS_RIDER_FLOOR=<rider>,<board>` overrides the two, for tuning by eye.
fn floors() -> (f32, f32) {
    std::env::var("KSPS_RIDER_FLOOR")
        .ok()
        .and_then(|v| {
            let mut it = v.split(',').filter_map(|s| s.trim().parse::<f32>().ok());
            Some((it.next()?, it.next()?))
        })
        .unwrap_or((RIDER_FLOOR, BOARD_FLOOR))
}

/// Give each rider and board material its floor, once.
fn light_rider_and_board(
    riders: Query<&MeshMaterial3d<StandardMaterial>, With<SkinnedMesh>>,
    boards: Query<(&MeshMaterial3d<StandardMaterial>, &ChildOf), Without<SkinnedMesh>>,
    board_roots: Query<(), With<surf::Board>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut done: Local<HashSet<AssetId<StandardMaterial>>>,
) {
    let (rider_floor, board_floor) = floors();
    let mut apply = |handle: &Handle<StandardMaterial>, floor: f32| {
        if !done.insert(handle.id()) {
            return;
        }
        if let Some(mut m) = materials.get_mut(handle) {
            if m.base_color_texture.is_some() {
                m.emissive_texture = m.base_color_texture.clone();
            }
            m.emissive = LinearRgba::rgb(floor, floor, floor);
            // No sun glints on skin or on the deck.
            m.reflectance = 0.0;
            m.perceptual_roughness = 1.0;
        }
    };
    for m in &riders {
        apply(&m.0, rider_floor);
    }
    for (m, parent) in &boards {
        if board_roots.contains(parent.parent()) {
            apply(&m.0, board_floor);
        }
    }
}
