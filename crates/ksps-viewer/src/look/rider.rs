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
//! **Exact lighting.** With a beach's light data (`RiderLight`, built by the
//! level loader) the rider and board are lit as the game's generated vertex
//! and pixel shaders light them (VISUALS.md section 7.1):
//!
//!     pixel = min(tex * min(A * (1 + sum_k S_k * max(N . -L_k, 0)), 2), 1)
//!
//! per channel, with `A` the TER ambient plus BEACHDATA col 84 / 256 (clamped
//! to [0, 1]) times the vertex colour, and `S_k` a SCN directional light's
//! colour times col 86 (unclamped). The sum is computed per vertex on the CPU
//! (the rider is skinned, so its normals are skinned here from the joints'
//! transforms) into vertex colours of an unlit material. The game does this
//! arithmetic on gamma-space values; Bevy blends in linear light, so the
//! colour written is the sum raised to the power 2.2, which makes
//! `tex_linear * colour` equal `(tex_gamma * sum)` raised to 2.2. The
//! ceiling at 2 does not bite after the framebuffer clamp (a texel above 0.5
//! saturates anyway), but is kept.
//!
//! This is the default; `KSPS_RIDER_FLOOR=1` selects the emissive floor.
//! Without a `RiderLight` (INDOOR and other beaches with no SCN lights) the
//! emissive floor below is used.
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
        app.add_systems(
            PostUpdate,
            exact_light.after(bevy::transform::TransformSystems::Propagate),
        );
    }
}

/// The exact lighting is the default (with the sun term premultiplied by the
/// ambient, VISUALS 7.4); `KSPS_RIDER_FLOOR=1` brings back the emissive floor.
/// Skin means at Sebastian, Bells Night and TEANIGHT: real (171,123,76),
/// (132,99,72), (167,105,59); floor (115,87,60), (105,81,57), (134,96,63);
/// exact (119,89,62), (105,82,58), (136,98,64).
fn exact_on() -> bool {
    std::env::var_os("KSPS_RIDER_FLOOR").is_none()
}

/// A beach's lighting for characters and objects.
#[derive(Resource, Clone, Debug)]
pub struct RiderLight {
    /// `A` before the entity colour (white): TER ambient + col84/256, clamped.
    pub ambient: [f32; 3],
    /// Each SCN type-2 light: colour times col86, and the direction it travels.
    pub suns: Vec<([f32; 3], Vec3)>,
}

impl RiderLight {
    /// `A + sum S_k * max(N . -L_k, 0)` for a world-space normal and the
    /// vertex colour `v1`, before the ceiling.
    pub fn lit(&self, normal: Vec3, v1: [f32; 3]) -> [f32; 3] {
        let n = normal.normalize_or_zero();
        let mut out = [self.ambient[0] * v1[0], self.ambient[1] * v1[1], self.ambient[2] * v1[2]];
        for (c, l) in &self.suns {
            let ndl = n.dot(-*l).max(0.0);
            for k in 0..3 {
                // VISUALS 7.4: the sun colour is premultiplied by the ambient.
                out[k] += c[k] * self.ambient[k] * ndl;
            }
        }
        out
    }
}

/// The rest data an exactly lit mesh keeps: its normals, skin and authored
/// vertex colours.
#[derive(Component)]
struct ExactRest {
    normals: Vec<[f32; 3]>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    colors: Vec<[f32; 4]>,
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

/// Give each rider and board material its floor, once. Without a
/// [`RiderLight`] only: with one, [`exact_light`] does the work.
fn light_rider_and_board(
    exact: Option<Res<RiderLight>>,
    riders: Query<&MeshMaterial3d<StandardMaterial>, With<SkinnedMesh>>,
    boards: Query<(&MeshMaterial3d<StandardMaterial>, &ChildOf), (Without<SkinnedMesh>, Without<BoardShadow>)>,
    board_roots: Query<(), With<surf::Board>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut done: Local<HashSet<AssetId<StandardMaterial>>>,
) {
    if exact.is_some() {
        return;
    }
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

/// Light the rider and the board exactly (see the module doc), every frame.
#[allow(clippy::too_many_arguments)]
fn exact_light(
    light: Option<Res<RiderLight>>,
    mut commands: Commands,
    meshes_q: Query<
        (Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>, &GlobalTransform, Option<&SkinnedMesh>, Option<&ChildOf>),
        Without<BoardShadow>,
    >,
    board_roots: Query<(), With<surf::Board>>,
    rest: Query<&ExactRest>,
    joints: Query<&GlobalTransform>,
    bindposes: Res<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    use bevy::mesh::{Mesh, VertexAttributeValues as V};
    let Some(light) = light else { return };
    for (entity, mesh3d, material, global, skin, parent) in &meshes_q {
        let is_rider = skin.is_some();
        let is_board = parent.is_some_and(|p| board_roots.contains(p.parent()));
        if !is_rider && !is_board {
            continue;
        }
        let Ok(rest) = rest.get(entity) else {
            // First sight: keep the rest data and switch the material to unlit.
            let Some(m) = meshes.get(&mesh3d.0) else { continue };
            let n = match m.attribute(Mesh::ATTRIBUTE_NORMAL) {
                Some(V::Float32x3(v)) => v.clone(),
                _ => continue,
            };
            let colors = match m.attribute(Mesh::ATTRIBUTE_COLOR) {
                Some(V::Float32x4(v)) => v.clone(),
                _ => vec![[1.0; 4]; n.len()],
            };
            let (j, w) = match (m.attribute(Mesh::ATTRIBUTE_JOINT_INDEX), m.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)) {
                (Some(V::Uint16x4(j)), Some(V::Float32x4(w))) => (j.clone(), w.clone()),
                _ => (Vec::new(), Vec::new()),
            };
            commands.entity(entity).insert(ExactRest { normals: n, joints: j, weights: w, colors });
            if let Some(mut mat) = materials.get_mut(&material.0) {
                mat.unlit = true;
                mat.emissive = LinearRgba::BLACK;
                mat.emissive_texture = None;
                mat.base_color = Color::WHITE;
            }
            continue;
        };
        // Joint matrices: world from bind pose.
        let skin_mats: Vec<Mat4> = match skin {
            Some(sk) => {
                let Some(ibp) = bindposes.get(&sk.inverse_bindposes) else { continue };
                sk.joints
                    .iter()
                    .zip(ibp.iter())
                    .map(|(e, ib)| joints.get(*e).map_or(Mat4::IDENTITY, |g| g.to_matrix() * *ib))
                    .collect()
            }
            None => Vec::new(),
        };
        let world3 = Mat3::from_mat4(global.to_matrix());
        let out: Vec<[f32; 4]> = (0..rest.normals.len())
            .map(|i| {
                let n = Vec3::from(rest.normals[i]);
                let nw = if is_rider && !rest.joints.is_empty() && !skin_mats.is_empty() {
                    let (j, w) = (rest.joints[i], rest.weights[i]);
                    let mut acc = Vec3::ZERO;
                    for k in 0..4 {
                        if w[k] > 0.0
                            && let Some(m) = skin_mats.get(usize::from(j[k]))
                        {
                            acc += Mat3::from_mat4(*m) * n * w[k];
                        }
                    }
                    acc
                } else {
                    world3 * n
                };
                let c = rest.colors[i];
                let lit = light.lit(nw, [c[0], c[1], c[2]]);
                // Gamma-space sum to linear light (see the module doc).
                let g = |v: f32| v.clamp(0.0, 2.0).powf(2.2);
                [g(lit[0]), g(lit[1]), g(lit[2]), c[3]]
            })
            .collect();
        if let Some(mut m) = meshes.get_mut(&mesh3d.0) {
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, out);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn light() -> RiderLight {
        RiderLight { ambient: [0.5, 0.4, 0.3], suns: vec![([2.0, 1.0, 0.5], Vec3::new(0.0, -1.0, 0.0))] }
    }

    #[test]
    fn a_face_towards_the_sun_gets_ambient_plus_sun() {
        // The light travels down, so an upward normal faces it: N . -L = 1.
        let l = light().lit(Vec3::Y, [1.0; 3]);
        for (a, b) in l.iter().zip([1.5, 0.8, 0.45]) {
            assert!((a - b).abs() < 1e-6, "{l:?}");
        }
    }

    #[test]
    fn a_face_away_gets_ambient_only() {
        assert_eq!(light().lit(-Vec3::Y, [1.0; 3]), [0.5, 0.4, 0.3]);
        assert_eq!(light().lit(Vec3::X, [1.0; 3]), [0.5, 0.4, 0.3]);
    }

    #[test]
    fn the_vertex_colour_scales_the_ambient_term_alone() {
        let lit = light().lit(Vec3::Y, [0.5, 0.5, 0.5]);
        for (a, b) in lit.iter().zip([1.25, 0.6, 0.3]) {
            assert!((a - b).abs() < 1e-6, "{lit:?}");
        }
    }

    #[test]
    fn the_normal_is_normalised() {
        assert_eq!(light().lit(Vec3::new(0.0, 7.0, 0.0), [1.0; 3]), light().lit(Vec3::Y, [1.0; 3]));
    }
}
