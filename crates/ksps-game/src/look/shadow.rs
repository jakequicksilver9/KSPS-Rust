//! The board and rider shadow on the water (VISUALS.md section 6, WATERSURF.md
//! sections 3 and 5).
//!
//! What the account pins down:
//!
//! - the shadow is the black silhouette of the board and the surfer, drawn
//!   from a light camera into a 256 x 256 map and projected onto the wave;
//! - the wave multiplies what is behind it by
//!   `1 - 0.25 * a_shadow * max(-L . N, 0)`, so the darkest it can make the
//!   water is 25 percent, less where the sun grazes the surface;
//! - the intensity is always 1.0 (the height fade, `FUN_004d9ad0`, is
//!   bypassed), so **nothing fades or shrinks with height**; a rider in the
//!   air throws the same shadow, moved along the light's direction;
//! - the pass is skipped while the player's `+0x2c` state is 4, 7 or 10
//!   (`FUN_005c35a0`).
//!
//! The light camera is orthographic, 3 x 3 units, its eye 1000 straight below
//! the board: the shadow drops **straight down** at true size into a square
//! centred under the board, whatever the sun does, and the sloped water
//! stretches it by 1/cos(slope). It is skipped in mode 3 (the whole
//! wipe-out) and in states 4, 7 and 10.
//!
//! Not traced: the darkening's `0.25 * cos` term. The cap of 25 percent and
//! the sun's `cos` are kept from the measured pixels (about 0.75 of the
//! water); `// TUNED`.
//!
//! The viewer rasterises the board's and the CPU-skinned rider's triangles,
//! by their x and z, into a mask over the 3 x 3 square and draws the mask on
//! the local water plane (the engine's height at the board, tilted by its
//! slope) as one darkening quad. A mask, not the triangles, so overlapping
//! parts darken once.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues as V};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::rider::RiderLight;
use crate::game_types;

pub struct ShadowLookPlugin;

impl Plugin for ShadowLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, shadow.after(bevy::transform::TransformSystems::Propagate));
    }
}

/// The map's side, texels.
const SIZE: usize = 128;
/// The deepest the shadow darkens the water (`0xc1.z` of the vertex shader).
const DARKEST: f32 = 0.25;
/// The shadow lies this far off the water along its normal, against z-fighting.
const LIFT: f32 = 0.03;
/// Half the light camera's box, world units (3 x 3, `0x6846c0`).
const HALF: f32 = 1.5;
/// Below this `-L . N` the shadow is under 4 percent and is not drawn.
const MIN_COS: f32 = 0.15;
/// Where the slope of the water is sampled, metres.
const SLOPE_STEP: f32 = 0.75;
/// The player states (`+0x2c`) in which the pass is skipped.
const SKIPPED_STATES: [u32; 3] = [4, 7, 10];

/// The water factor `1 - 0.25 * max(-L . N, 0)` for unit `light` (the way
/// the light travels) and `normal`.
pub fn water_factor(light: Vec3, normal: Vec3) -> f32 {
    1.0 - DARKEST * (-light.dot(normal)).max(0.0)
}

/// Where a point lands in the shadow's square: straight down, so its x and z
/// from the board's.
pub fn footprint(v: Vec3, board: Vec3) -> Vec2 {
    Vec2::new(v.x - board.x, v.z - board.z)
}

/// Whether the pass runs: not in mode 3 (`P+0x34`, wiped out: the whole
/// wipe-out) nor in states 4, 7, 10 (`FUN_005c35a0`).
pub fn pass_runs(state: u32, mode: u32) -> bool {
    mode != 3 && !SKIPPED_STATES.contains(&state)
}

/// `P+0x34` of the raw player block.
fn mode_of(player: &[u8]) -> u32 {
    player.get(0x34..0x38).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

struct Assets3 {
    mesh: Handle<Mesh>,
    image: Handle<Image>,
    entity: Entity,
}

#[allow(clippy::too_many_arguments)]
fn shadow(
    light: Option<Res<RiderLight>>,
    engine: Option<NonSend<crate::engine_res::Engine>>,
    board: Query<(&GlobalTransform, &Visibility), With<game_types::Board>>,
    parts: Query<(&Mesh3d, &GlobalTransform, Option<&SkinnedMesh>, Option<&ChildOf>), Without<ShadowQuad>>,
    board_roots: Query<(), With<game_types::Board>>,
    joints: Query<&GlobalTransform>,
    bindposes: Res<bevy::asset::Assets<SkinnedMeshInverseBindposes>>,
    mut commands: Commands,
    mut meshes: ResMut<bevy::asset::Assets<Mesh>>,
    mut images: ResMut<bevy::asset::Assets<Image>>,
    mut materials: ResMut<bevy::asset::Assets<StandardMaterial>>,
    mut vis: Query<&mut Visibility, (With<ShadowQuad>, Without<game_types::Board>)>,
    mut made: Local<Option<Assets3>>,
) {
    if made.is_none() {
        let mut image = Image::new(
            Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![0; SIZE * SIZE * 4],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            ..default()
        });
        let image = images.add(image);
        let mesh = meshes.add(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 4])
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; 4])
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 4])
                // White vertex colours change nothing drawn (the colour is
                // multiplied in), but give the quad the vertex layout of the
                // ride's other textured meshes, so it shares their shader
                // variant: one pipeline fewer to compile (about a second in
                // the browser).
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4])
                .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3])),
        );
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(image.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        let entity = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::IDENTITY,
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
                ShadowQuad,
            ))
            .id();
        *made = Some(Assets3 { mesh, image, entity });
        return;
    }
    let Some(made) = made.as_ref() else { return };
    let hide = |vis: &mut Query<&mut Visibility, (With<ShadowQuad>, Without<game_types::Board>)>| {
        if let Ok(mut v) = vis.get_mut(made.entity) {
            *v = Visibility::Hidden;
        }
    };

    let Some((bt, bvis)) = board.iter().next() else { return hide(&mut vis) };
    if *bvis == Visibility::Hidden {
        return hide(&mut vis);
    }
    if let Some(e) = engine.as_ref()
        && !pass_runs(e.session.rider().state, mode_of(&e.session.rider().raw_player))
    {
        return hide(&mut vis);
    }
    let at = bt.translation();

    // The light: the brightest sun's direction; straight down without one.
    let d = light
        .as_ref()
        .and_then(|l| {
            l.suns
                .iter()
                .max_by(|a, b| (a.0[0] + a.0[1] + a.0[2]).total_cmp(&(b.0[0] + b.0[1] + b.0[2])))
                .map(|s| s.1.normalize_or_zero())
        })
        .filter(|d| *d != Vec3::ZERO)
        .unwrap_or(Vec3::NEG_Y);

    // The water plane under the board.
    let (o, n) = match engine.as_ref() {
        Some(e) => {
            let h = |x: f32, z: f32| crate::engine_res::water_height(e, Vec3::new(x, at.y, z));
            let (hx0, hx1) = (h(at.x - SLOPE_STEP, at.z), h(at.x + SLOPE_STEP, at.z));
            let (hz0, hz1) = (h(at.x, at.z - SLOPE_STEP), h(at.x, at.z + SLOPE_STEP));
            let n = Vec3::new(-(hx1 - hx0), 2.0 * SLOPE_STEP, -(hz1 - hz0)).normalize();
            (Vec3::new(at.x, h(at.x, at.z), at.z), n)
        }
        None => (Vec3::ZERO, Vec3::Y), // y is set below from the board's lowest point.
    };
    let cos = -d.dot(n);
    if cos < MIN_COS {
        return hide(&mut vis);
    }

    // Gather the silhouette's triangles in world space.
    let mut tris: Vec<[Vec3; 3]> = Vec::new();
    let mut board_low = f32::MAX;
    for (mesh3d, global, skin, parent) in &parts {
        let is_rider = skin.is_some();
        let is_board = parent.is_some_and(|p| board_roots.contains(p.parent()));
        if !is_rider && !is_board {
            continue;
        }
        let Some(mesh) = meshes.get(&mesh3d.0) else { continue };
        let Some(V::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { continue };
        let skinned = match (skin, mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX), mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)) {
            (Some(sk), Some(V::Uint16x4(j)), Some(V::Float32x4(w))) => {
                let Some(ibp) = bindposes.get(&sk.inverse_bindposes) else { continue };
                let mats: Vec<Mat4> = sk
                    .joints
                    .iter()
                    .zip(ibp.iter())
                    .map(|(e, ib)| joints.get(*e).map_or(Mat4::IDENTITY, |g| g.to_matrix() * *ib))
                    .collect();
                Some((mats, j, w))
            }
            _ => None,
        };
        let model = global.to_matrix();
        let world: Vec<Vec3> = pos
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let p = Vec3::from(*p);
                match &skinned {
                    Some((mats, j, w)) => {
                        let mut acc = Vec3::ZERO;
                        let mut sum = 0.0;
                        for k in 0..4 {
                            if w[i][k] > 0.0
                                && let Some(m) = mats.get(usize::from(j[i][k]))
                            {
                                acc += m.transform_point3(p) * w[i][k];
                                sum += w[i][k];
                            }
                        }
                        if sum > 0.0 { acc / sum } else { model.transform_point3(p) }
                    }
                    None => model.transform_point3(p),
                }
            })
            .collect();
        if is_board {
            board_low = world.iter().fold(board_low, |m, v| m.min(v.y));
        }
        let order: Vec<usize> = match mesh.indices() {
            Some(Indices::U16(i)) => i.iter().map(|&x| x as usize).collect(),
            Some(Indices::U32(i)) => i.iter().map(|&x| x as usize).collect(),
            None => (0..world.len()).collect(),
        };
        for t in order.chunks_exact(3) {
            if let (Some(a), Some(b), Some(c)) = (world.get(t[0]), world.get(t[1]), world.get(t[2])) {
                tris.push([*a, *b, *c]);
            }
        }
    }
    if tris.is_empty() {
        return hide(&mut vis);
    }
    // Without an engine the surface is flat, at the board's lowest point.
    let o = if engine.is_some() { o } else { Vec3::new(at.x, board_low, at.z) };

    // The light camera is orthographic, 3 x 3 units, 1000 below the board and
    // looking straight up: the silhouette drops straight down at true size
    // into a square centred under the board (VISUALS.md 6). The sloped water
    // stretches it by 1/cos(slope) when the square is laid on the plane.
    let mut flat: Vec<[Vec2; 3]> = Vec::with_capacity(tris.len());
    for t in &tris {
        // A triangle wholly under the water casts nothing.
        if t.iter().all(|v| n.dot(*v - o) < -0.05) {
            continue;
        }
        flat.push([footprint(t[0], at), footprint(t[1], at), footprint(t[2], at)]);
    }
    if flat.is_empty() {
        return hide(&mut vis);
    }
    let (lo, hi) = (Vec2::splat(-HALF), Vec2::splat(HALF));
    let step = (hi - lo) / SIZE as f32;

    // Rasterise the silhouette.
    let mut mask = vec![0.0f32; SIZE * SIZE];
    for t in &flat {
        let g = |p: Vec2| (p - lo) / step;
        let (a, b, c) = (g(t[0]), g(t[1]), g(t[2]));
        let x0 = a.x.min(b.x).min(c.x).floor().max(0.0) as usize;
        let x1 = (a.x.max(b.x).max(c.x).ceil().max(0.0) as usize).min(SIZE - 1);
        let y0 = a.y.min(b.y).min(c.y).floor().max(0.0) as usize;
        let y1 = (a.y.max(b.y).max(c.y).ceil().max(0.0) as usize).min(SIZE - 1);
        let area = (b - a).perp_dot(c - a);
        if area.abs() < 1e-6 {
            continue;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = (b - p).perp_dot(c - p) / area;
                let w1 = (c - p).perp_dot(a - p) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    mask[y * SIZE + x] = 1.0;
                }
            }
        }
    }
    // One texel of softening, then the water factor, in linear light.
    // TUNED: the game's map is 256 wide and sampled bilinearly; the blur stands for that.
    let factor = water_factor(d, n).powf(2.2);
    // A black texture whose alpha is the share taken off the water: blending
    // black at `a` is `dst * (1 - a)`, the multiply, and unlike a white
    // multiplier it is not touched by the tone mapper.
    // The 3 x 3 sum of the mask (texels off the map count as empty, and the
    // mean is always over nine): a row pass, then a column pass, in whole
    // numbers, so each sum is exactly the nine-texel one.
    let mut rows = vec![0u8; SIZE * SIZE];
    for y in 0..SIZE {
        for x in 0..SIZE {
            rows[y * SIZE + x] = (x.saturating_sub(1)..=(x + 1).min(SIZE - 1))
                .map(|xx| mask[y * SIZE + xx] as u8)
                .sum();
        }
    }
    if let Some(mut img) = images.get_mut(&made.image) {
        // Written in place: only the alpha changes, the colour stays black.
        let data = img.data.get_or_insert_with(|| vec![0u8; SIZE * SIZE * 4]);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let s: u8 = (y.saturating_sub(1)..=(y + 1).min(SIZE - 1))
                    .map(|yy| rows[yy * SIZE + x])
                    .sum();
                let m = f32::from(s) / 9.0;
                let a = (m * (1.0 - factor) * 255.0).round().clamp(0.0, 255.0) as u8;
                data[(y * SIZE + x) * 4 + 3] = a;
            }
        }
    }
    // The quad, in world space, a little off the water.
    let corner = |u: f32, v: f32| {
        let (dx, dz) = (lo.x + (hi.x - lo.x) * u, lo.y + (hi.y - lo.y) * v);
        let y = o.y - (n.x * dx + n.z * dz) / n.y + LIFT;
        Vec3::new(at.x + dx, y, at.z + dz).to_array()
    };
    if let Some(mut m) = meshes.get_mut(&made.mesh) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)]);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    if let Ok(mut v) = vis.get_mut(made.entity) {
        *v = Visibility::Visible;
    }
}

/// Marks the shadow's quad.
#[derive(Component)]
struct ShadowQuad;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_is_never_darkened_past_a_quarter() {
        let f = water_factor(Vec3::NEG_Y, Vec3::Y);
        assert!((f - 0.75).abs() < 1e-6);
        // A grazing sun darkens less; a sun under the surface not at all.
        assert!(water_factor(Vec3::new(1.0, -0.2, 0.0).normalize(), Vec3::Y) > 0.75);
        assert_eq!(water_factor(Vec3::Y, Vec3::Y), 1.0);
    }

    #[test]
    fn the_shadow_drops_straight_down() {
        let board = Vec3::new(10.0, 1.0, 5.0);
        // High above the board or level with it: the same place.
        assert_eq!(footprint(Vec3::new(10.5, 4.0, 5.2), board), footprint(Vec3::new(10.5, 1.0, 5.2), board));
    }

    #[test]
    fn the_pass_is_skipped_in_the_gate_states_and_the_wipe_out() {
        for st in [4, 7, 10] {
            assert!(!pass_runs(st, 2));
        }
        assert!(!pass_runs(0x54, 3));
        for st in [0x02, 0x25, 0x32, 0x4a, 0x54] {
            assert!(pass_runs(st, 2));
        }
    }
}
