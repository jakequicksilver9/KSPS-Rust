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
        app.add_systems(Update, (light_rider_and_board, board_shadow));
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

/// Night beaches, by stash key: the share of the day floor the rider and board
/// keep, and the cool tint of it. The beach table's light colours do not tell
/// night from day (BELLSNIGHT's are close to Sebastian's), so this is a table.
// TUNED: gfx-ref/bells-night real-02/03 and teahupoo-bc, where the rider is dim
// and blue-grey, close to the water's own brightness.
const NIGHT: &[(&str, f32, [f32; 3])] = &[
    ("BELLSNIG", 0.25, [0.75, 0.9, 1.0]),
    ("TEANIGHT", 0.2, [0.75, 0.85, 1.0]),
];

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
    boards: Query<(&MeshMaterial3d<StandardMaterial>, &ChildOf), (Without<SkinnedMesh>, Without<BoardShadow>)>,
    board_roots: Query<(), With<surf::Board>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut done: Local<HashSet<AssetId<StandardMaterial>>>,
) {
    let (rider_floor, board_floor) = floors();
    let key = super::water::beach_key();
    let (share, tint) = NIGHT
        .iter()
        .find(|n| n.0 == key)
        .map_or((1.0, [1.0; 3]), |n| (n.1, n.2));
    let (rider_floor, board_floor) = (rider_floor * share, board_floor * share);
    let mut apply = |handle: &Handle<StandardMaterial>, floor: f32| {
        if !done.insert(handle.id()) {
            return;
        }
        if let Some(mut m) = materials.get_mut(handle) {
            if m.base_color_texture.is_some() {
                m.emissive_texture = m.base_color_texture.clone();
            }
            m.emissive = LinearRgba::rgb(floor * tint[0], floor * tint[1], floor * tint[2]);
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

/// Marks the board that has its shadow, and the shadow itself.
#[derive(Component)]
struct BoardShadow;

fn board_shadow(
    boards: Query<(Entity, &Children), (With<surf::Board>, Without<BoardShadow>)>,
    pieces: Query<&Mesh3d>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    use bevy::mesh::VertexAttributeValues;
    for (board, children) in &boards {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for child in children.iter() {
            let Ok(Mesh3d(handle)) = pieces.get(child) else { continue };
            let Some(mesh) = meshes.get(handle) else { continue };
            if let Some(VertexAttributeValues::Float32x3(ps)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
                for v in ps {
                    for k in 0..3 {
                        lo[k] = lo[k].min(v[k]);
                        hi[k] = hi[k].max(v[k]);
                    }
                }
            }
        }
        if lo[0] > hi[0] {
            continue;
        }
        // A disc of vertices that multiplies the water: dark at the centre, unchanged at the rim.
        let (cx, cz) = ((lo[0] + hi[0]) * 0.5, (lo[2] + hi[2]) * 0.5);
        let (rx, rz) = ((hi[0] - lo[0]) * 0.5 * SHADOW_GROW, (hi[2] - lo[2]) * 0.5 * SHADOW_GROW);
        const RINGS: usize = 3;
        const SEGS: usize = 24;
        let mut pos = vec![[0.0f32, 0.0, 0.0]];
        let dark = 1.0 - SHADOW_ALPHA;
        let mut col = vec![[dark, dark, dark, 1.0]];
        for r in 1..=RINGS {
            let t = r as f32 / RINGS as f32;
            for k in 0..SEGS {
                let a = k as f32 / SEGS as f32 * std::f32::consts::TAU;
                pos.push([a.cos() * rx * t, 0.0, a.sin() * rz * t]);
                let d = 1.0 - SHADOW_ALPHA * (1.0 - t).powi(2);
                col.push([d, d, d, 1.0]);
            }
        }
        let mut idx: Vec<u32> = Vec::new();
        for k in 0..SEGS {
            idx.extend([0, 1 + k as u32, 1 + ((k + 1) % SEGS) as u32]);
        }
        for r in 1..RINGS {
            let (a0, b0) = (1 + (r - 1) * SEGS, 1 + r * SEGS);
            for k in 0..SEGS {
                let (k1, k2) = (k, (k + 1) % SEGS);
                let (a, b, c, d) = (a0 + k1, a0 + k2, b0 + k1, b0 + k2);
                idx.extend([a as u32, c as u32, b as u32, b as u32, c as u32, d as u32]);
            }
        }
        let normals = vec![[0.0f32, 1.0, 0.0]; pos.len()];
        let quad = meshes.add(
            Mesh::new(
                bevy::mesh::PrimitiveTopology::TriangleList,
                bevy::asset::RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(bevy::mesh::Indices::U32(idx)),
        );
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Multiply,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        let shadow = commands
            .spawn((Mesh3d(quad), MeshMaterial3d(material), Transform::from_xyz(cx, lo[1] - SHADOW_DROP, cz), BoardShadow))
            .id();
        commands.entity(shadow).insert(ChildOf(board));
        commands.entity(board).insert(BoardShadow);
    }
}

/// How dark the shadow is at its centre.
// TUNED: gfx-ref/sebastian real-01, the dark soft patch under the rider.
const SHADOW_ALPHA: f32 = 0.45;

/// How far past the board's own outline the soft edge reaches.
// TUNED: gfx-ref/sebastian real-01 and real-06 (patch a little longer and wider than the board).
const SHADOW_GROW: f32 = 1.3;

/// How far below the board's lowest point the shadow sits (negative: above).
// TUNED: gfx-ref/sebastian real-01, lies on the water just clear of it.
const SHADOW_DROP: f32 = -0.2;
