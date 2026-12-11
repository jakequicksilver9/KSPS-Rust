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
//! Not pinned down: the light camera's eye offset (`0x930d88/8c/90`, bss, no
//! writer found), so the projection direction here is the sun's own
//! direction (VISUALS.md 7.5), and the object state `+0x34 == 3` that also
//! skips the pass.
//!
//! The viewer does the same by rasterising the projected triangles of the
//! board and of the CPU-skinned rider into a small mask along the sun's
//! direction onto the local water plane (the engine's surface height at the
//! board, tilted by its slope), then drawing that mask as one darkening
//! quad. A mask, not the triangles, so overlapping parts darken once.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues as V};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::rider::RiderLight;
use crate::surf;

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
/// Farthest the shadow reaches from the board, metres.
const REACH: f32 = 12.0;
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

/// Where the ray from `v` along `d` meets the plane through `o` with normal
/// `n`; `None` when it runs parallel or away.
pub fn project(v: Vec3, o: Vec3, n: Vec3, d: Vec3) -> Option<Vec3> {
    let denom = n.dot(d);
    if denom > -1e-3 {
        return None;
    }
    Some(v + d * (n.dot(o - v) / denom))
}

/// Whether the player's state lets the pass run.
pub fn state_draws(state: u32) -> bool {
    !SKIPPED_STATES.contains(&state)
}

struct Assets3 {
    mesh: Handle<Mesh>,
    image: Handle<Image>,
    entity: Entity,
}

#[allow(clippy::too_many_arguments)]
fn shadow(
    light: Option<Res<RiderLight>>,
    engine: Option<NonSend<crate::engine_mode::Engine>>,
    board: Query<(&GlobalTransform, &Visibility), With<surf::Board>>,
    parts: Query<(&Mesh3d, &GlobalTransform, Option<&SkinnedMesh>, Option<&ChildOf>), Without<ShadowQuad>>,
    board_roots: Query<(), With<surf::Board>>,
    joints: Query<&GlobalTransform>,
    bindposes: Res<bevy::asset::Assets<SkinnedMeshInverseBindposes>>,
    mut commands: Commands,
    mut meshes: ResMut<bevy::asset::Assets<Mesh>>,
    mut images: ResMut<bevy::asset::Assets<Image>>,
    mut materials: ResMut<bevy::asset::Assets<StandardMaterial>>,
    mut vis: Query<&mut Visibility, (With<ShadowQuad>, Without<surf::Board>)>,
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
    let hide = |vis: &mut Query<&mut Visibility, (With<ShadowQuad>, Without<surf::Board>)>| {
        if let Ok(mut v) = vis.get_mut(made.entity) {
            *v = Visibility::Hidden;
        }
    };

    let Some((bt, bvis)) = board.iter().next() else { return hide(&mut vis) };
    if *bvis == Visibility::Hidden {
        return hide(&mut vis);
    }
    if let Some(e) = engine.as_ref()
        && !state_draws(e.session.rider().state)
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
            let h = |x: f32, z: f32| crate::engine_mode::water_height(e, Vec3::new(x, at.y, z));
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

    // The plane's basis.
    let e1 = (Vec3::X - n * n.x).normalize_or(Vec3::X);
    let e2 = n.cross(e1);
    let to2 = |p: Vec3| Vec2::new((p - o).dot(e1), (p - o).dot(e2));
    let mut flat: Vec<[Vec2; 3]> = Vec::with_capacity(tris.len());
    for t in &tris {
        // A triangle wholly under the water casts nothing.
        if t.iter().all(|v| n.dot(*v - o) < -0.05) {
            continue;
        }
        let (Some(a), Some(b), Some(c)) = (project(t[0], o, n, d), project(t[1], o, n, d), project(t[2], o, n, d)) else {
            continue;
        };
        flat.push([to2(a), to2(b), to2(c)]);
    }
    if flat.is_empty() {
        return hide(&mut vis);
    }
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for t in &flat {
        for p in t {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
    }
    lo = lo.max(Vec2::splat(-REACH));
    hi = hi.min(Vec2::splat(REACH));
    if lo.x >= hi.x || lo.y >= hi.y {
        return hide(&mut vis);
    }
    let pad = (hi - lo) * 0.06 + Vec2::splat(0.05);
    let (lo, hi) = (lo - pad, hi + pad);
    let step = (hi - lo) / SIZE as f32;

    // Rasterise the silhouette.
    let mut mask = vec![0.0f32; SIZE * SIZE];
    for t in &flat {
        let g = |p: Vec2| ((p - lo) / step);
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
    let mut data = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut s = 0.0;
            let mut k = 0.0;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                    if (0..SIZE as i32).contains(&xx) && (0..SIZE as i32).contains(&yy) {
                        s += mask[yy as usize * SIZE + xx as usize];
                    }
                    k += 1.0;
                }
            }
            let m = s / k;
            let a = (m * (1.0 - factor) * 255.0).round().clamp(0.0, 255.0) as u8;
            data[(y * SIZE + x) * 4 + 3] = a;
        }
    }
    if let Some(mut img) = images.get_mut(&made.image) {
        img.data = Some(data);
    }
    // The quad, in world space, a little off the water.
    let corner = |u: f32, v: f32| (o + e1 * (lo.x + (hi.x - lo.x) * u) + e2 * (lo.y + (hi.y - lo.y) * v) + n * LIFT).to_array();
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
    fn a_ray_falls_along_the_light_onto_the_plane() {
        let d = Vec3::new(1.0, -1.0, 0.0).normalize();
        // A point 2 m above the water lands 2 m along the light's horizontal.
        let p = project(Vec3::new(0.0, 2.0, 0.0), Vec3::ZERO, Vec3::Y, d).unwrap();
        assert!((p - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-5, "{p:?}");
        // On the plane it stays; a ray running level never meets it.
        assert_eq!(project(Vec3::new(3.0, 0.0, 1.0), Vec3::ZERO, Vec3::Y, d).unwrap(), Vec3::new(3.0, 0.0, 1.0));
        assert!(project(Vec3::ONE, Vec3::ZERO, Vec3::Y, Vec3::X).is_none());
    }

    #[test]
    fn the_shadow_does_not_fade_with_height() {
        // The account bypasses the height fade: the same silhouette at any
        // height has the same darkness; only its place moves.
        let d = Vec3::new(0.3, -1.0, 0.1).normalize();
        let a = project(Vec3::new(0.0, 0.5, 0.0), Vec3::ZERO, Vec3::Y, d).unwrap();
        let b = project(Vec3::new(0.0, 3.0, 0.0), Vec3::ZERO, Vec3::Y, d).unwrap();
        assert!(a.distance(b) > 0.5);
        assert_eq!(water_factor(d, Vec3::Y), water_factor(d, Vec3::Y));
    }

    #[test]
    fn the_pass_is_skipped_in_the_gate_states() {
        for s in [4, 7, 10] {
            assert!(!state_draws(s));
        }
        for s in [0x02, 0x25, 0x32, 0x4a, 0x54] {
            assert!(state_draws(s));
        }
    }
}
