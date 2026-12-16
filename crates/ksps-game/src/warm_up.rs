//! Making the ride's render pipelines before the first engine tick, behind
//! the host's loading screen (the browser build: `ksps-web` inserts
//! [`WarmUp`]; natively nothing does, and every system here is idle).
//!
//! Why: Chrome on D3D12 compiles each render pipeline on the GPU process's
//! main thread, one after another, about a second for each of the PBR
//! variants. Bevy asks for a pipeline the first frame a mesh with a new
//! material and vertex layout is drawn, so the ride's first frames, and
//! later the first wipe-out (the underwater set, the bubbles, the wave seen
//! from below), froze the page for seconds.
//!
//! Not drawn: the viewer's wave overlays (the authored grid in its two
//! colourings, the engine surface, the marker path, the break band), which
//! no ride shows; each would cost a pipeline variant of its own (the grid
//! and the marker path have no UVs, the band no vertex colours), about a
//! second apiece in Chrome.
//!
//! What: from the first frame, with the virtual clock paused (no engine
//! tick, nothing moves), every mesh is drawn: the hidden ones are shown and
//! none is frustum-culled, and two stand-ins draw what does not exist yet
//! (the wave's underside material on the wave's mesh; an additive,
//! unlit, vertex-coloured quad, which is how the spray and the bubbles are
//! drawn once their meshes fill). Once the frames run fast again (the GPU
//! has compiled what they asked for) everything is put back as it was, the
//! game's first frame runs at clock 0, and the clock runs. The input, the
//! pause key and the chase camera wait too, so the ride starts from the same
//! state as without the warm-up; on that first frame every mesh is queued
//! for drawing afresh (`requeue`), so the draw order is the same too.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, VisibilitySystems};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, MeshVertexAttribute, PrimitiveTopology};
use bevy::render::render_resource::Face;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// A frame this long or longer means the GPU is still compiling.
pub const SLOW_FRAME_SECS: f32 = 0.1;
/// Fast frames in a row that end the warm-up.
pub const FAST_FRAMES: u32 = 5;
/// The warm-up draws at least this many frames.
pub const MIN_FRAMES: u32 = 3;
/// It never holds the ride longer than this (real seconds).
pub const MAX_SECS: f32 = 60.0;

/// The warm-up, when a host asks for one (insert before `GamePlugin`).
#[derive(Resource, Debug, Default)]
pub struct WarmUp {
    /// Over: the clock runs and everything is as it was.
    pub done: bool,
    /// Frames drawn so far, and the fast ones in a row at the end.
    pub frames: u32,
    fast: u32,
    secs: f32,
    started: bool,
    /// The clock runs again (the frame after `done`).
    resumed: bool,
    /// Every mesh was queued afresh on the game's first frame.
    requeued: bool,
    /// Hidden meshes shown for the warm-up.
    shown: Vec<Entity>,
    /// Meshes that had no `NoFrustumCulling` before.
    unculled: Vec<Entity>,
    /// The stand-ins.
    proxies: Vec<Entity>,
}

impl WarmUp {
    /// The warm-up holds the virtual clock: from its start until the frame
    /// after it is over, when the clock runs again.
    pub fn holds_clock(&self) -> bool {
        !self.resumed
    }
}

/// Whether the game runs as usual: no warm-up asked for, or it is over.
pub fn idle(w: Option<Res<WarmUp>>) -> bool {
    w.is_none_or(|w| w.done)
}

/// Whether a warm-up is running.
pub fn warming(w: Option<Res<WarmUp>>) -> bool {
    !idle(w)
}

pub struct WarmUpPlugin;

impl Plugin for WarmUpPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            early.run_if(resource_exists::<WarmUp>).run_if(crate::waiting),
        )
        .add_systems(Startup, hold_clock.run_if(warming))
            .add_systems(Update, requeue.run_if(resource_exists::<WarmUp>))
            .add_systems(
                PostUpdate,
                warm.run_if(resource_exists::<WarmUp>).before(VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// The first frame's clock is paused before it is read (`Startup` runs
/// before `First`), so no tick runs while the warm-up draws.
fn hold_clock(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

#[derive(Component)]
struct Proxy;

/// The viewer's wave overlays: hidden in a ride, so not drawn here.
type Overlay = Or<(
    With<crate::wave::WaveSurface>,
    With<crate::wave::EngineSurface>,
    With<crate::wave::MarkerOverlay>,
    With<crate::wave::BreakBand>,
)>;

/// On the game's first frame every mesh is queued for drawing again, as on
/// a run's first frame without a warm-up: Bevy keeps a blended mesh's place
/// in the draw order from the frame it was queued (its centre then), and
/// the warm-up's frames, drawn with the camera not yet placed, must not be
/// that frame.
fn requeue(mut w: ResMut<WarmUp>, mut meshes: Query<&mut Mesh3d>) {
    if w.done && !w.requeued {
        w.requeued = true;
        for mut m in &mut meshes {
            m.set_changed();
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn warm(
    mut commands: Commands,
    mut w: ResMut<WarmUp>,
    real: Res<Time<Real>>,
    mut time: ResMut<Time<Virtual>>,
    mut meshes_q: Query<(Entity, &mut Visibility, Option<Ref<NoFrustumCulling>>), (With<Mesh3d>, Without<Proxy>)>,
    overlays: Query<(), Overlay>,
    water: Query<(&Mesh3d, &crate::viewer_types::Piece), With<crate::wave::WarpedSurface>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // Over: the game's first frame (the camera's first placement, the
    // input) ran with the clock still at 0, as a run without a warm-up
    // starts; from the next frame the clock runs.
    if w.done {
        if !w.resumed {
            w.resumed = true;
            time.unpause();
        }
        return;
    }
    // The clock stays paused, whatever the pause key did.
    if !time.is_paused() {
        time.pause();
    }
    // Wait for the beach: the wave's warped surface is the last thing the
    // first load spawns that the stand-ins need.
    let surface = water.iter().find(|(_, p)| !p.0.ends_with("(foam)")).map(|(m, _)| m.0.clone());
    if !w.started {
        let Some(surface) = surface else { return };
        w.started = true;
        let underside = materials.add(crate::underwater::underside_material());
        let white = images.add(Image::new_fill(
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            TextureDimension::D2,
            &[255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ));
        let additive = materials.add(StandardMaterial {
            base_color_texture: Some(white),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        });
        let quad = meshes.add(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(
                    Mesh::ATTRIBUTE_POSITION,
                    vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; 4])
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32, 1.0, 1.0, 1.0]; 4])
                .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3])),
        );
        for (mesh, material) in [(surface, underside), (quad, additive)] {
            let e = commands
                .spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::IDENTITY, Visibility::Visible, NoFrustumCulling, Proxy))
                .id();
            w.proxies.push(e);
        }
    }
    // Every mesh drawn, wherever it is (meshes spawned since are caught
    // the next frame).
    for (e, mut vis, unculled) in &mut meshes_q {
        if overlays.contains(e) {
            continue;
        }
        if *vis == Visibility::Hidden {
            *vis = Visibility::Visible;
            if !w.shown.contains(&e) {
                w.shown.push(e);
            }
        }
        if unculled.is_none() && !w.unculled.contains(&e) {
            commands.entity(e).insert(NoFrustumCulling);
            w.unculled.push(e);
        }
    }
    w.frames += 1;
    let dt = real.delta_secs();
    w.secs += dt;
    // The first frame's delta is the load's, not a draw's.
    w.fast = if w.frames > 1 && dt < SLOW_FRAME_SECS { w.fast + 1 } else { 0 };
    if (w.frames >= MIN_FRAMES && w.fast >= FAST_FRAMES) || w.secs > MAX_SECS {
        for e in std::mem::take(&mut w.shown) {
            if let Ok((_, mut vis, _)) = meshes_q.get_mut(e)
                && *vis == Visibility::Visible
            {
                *vis = Visibility::Hidden;
            }
        }
        // Only where the warm-up's own insert is still the last one: a
        // piece the game marked itself since (the underwater set is marked
        // when the engine first runs, after the warm-up saw it) keeps it.
        for e in std::mem::take(&mut w.unculled) {
            let ours = meshes_q
                .get(e)
                .is_ok_and(|(_, _, c)| c.is_some_and(|c| c.last_changed() == c.added()));
            if ours && let Ok(mut ec) = commands.get_entity(e) {
                ec.remove::<NoFrustumCulling>();
            }
        }
        for e in std::mem::take(&mut w.proxies) {
            commands.entity(e).despawn();
        }
        w.done = true;
        info!("warm-up: {} frames, {:.1} s", w.frames, w.secs);
    }
}

// ---------------------------------------------------------------------------
// While the data downloads (a deferred start, `crate::DeferredStart`)
// ---------------------------------------------------------------------------

/// What decides the render pipeline Bevy makes for a mesh drawn with a
/// material: the mesh's vertex attributes and topology, the material's type
/// and its pipeline key (`StandardMaterialKey`: culling, normal map,
/// depth bias and the rest) and its alpha mode. Two meshes with one key
/// share a pipeline; textures, colours and uniforms do not enter it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VariantKey {
    /// `(id, name)` of each vertex attribute, by id.
    pub attributes: Vec<(u64, String)>,
    pub topology: String,
    /// The water's `ExtendedMaterial` (its own fragment shader), else
    /// `StandardMaterial`.
    pub water: bool,
    /// `StandardMaterialKey`'s bits.
    pub material: u64,
    pub alpha: String,
}

/// The key of `mesh` drawn with `material` (`water`: as the water's
/// extended material, over `material` as its base).
pub fn key_of(mesh: &Mesh, material: &StandardMaterial, water: bool) -> VariantKey {
    let mut attributes: Vec<(u64, String)> = mesh
        .attributes()
        .map(|(a, _)| (attribute_id(a), a.name.to_string()))
        .collect();
    attributes.sort();
    let alpha = match material.alpha_mode {
        AlphaMode::Mask(_) => "Mask".to_string(),
        a => format!("{a:?}"),
    };
    VariantKey {
        attributes,
        topology: format!("{:?}", mesh.primitive_topology()),
        water,
        material: bevy::pbr::StandardMaterialKey::from(material).bits(),
        alpha,
    }
}

fn attribute_id(a: &MeshVertexAttribute) -> u64 {
    // `MeshVertexAttributeId` is opaque; its `Debug` is its number.
    let d = format!("{:?}", a.id);
    d.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(u64::MAX)
}

/// The variant of every mesh in `world` a ride draws (the viewer's overlays
/// aside, see the module doc; a mesh with no vertices yet makes no
/// pipeline until it fills, and the warm-up's additive quad stands in for
/// those), with a piece's name or the entity for each, for a test's report.
pub fn variants_in(world: &mut World) -> std::collections::BTreeMap<VariantKey, String> {
    let mut out = std::collections::BTreeMap::new();
    let overlays: Vec<Entity> = world.query_filtered::<Entity, Overlay>().iter(world).collect();
    let mut q = world.query::<(
        Entity,
        &Mesh3d,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<crate::look::ripple_fade::WaterMaterial>>,
        Option<&crate::viewer_types::Piece>,
        Has<EarlyStandIn>,
    )>();
    let items: Vec<_> = q
        .iter(world)
        .filter(|(e, ..)| !overlays.contains(e))
        .map(|(e, m, s, w, p, early)| {
            let name = p.map_or_else(|| format!("{e}"), |p| p.0.clone());
            (m.0.clone(), s.map(|s| s.0.clone()), w.map(|w| w.0.clone()), name, early)
        })
        .collect();
    let meshes = world.resource::<Assets<Mesh>>();
    let standard = world.resource::<Assets<StandardMaterial>>();
    let water = world.get_resource::<Assets<crate::look::ripple_fade::WaterMaterial>>();
    for (mesh, s, w, name, early) in items {
        let Some(mesh) = meshes.get(&mesh) else { continue };
        if mesh.count_vertices() == 0 {
            continue;
        }
        let key = if let Some(m) = s.as_ref().and_then(|h| standard.get(h)) {
            key_of(mesh, m, false)
        } else if let Some(m) = w.as_ref().and_then(|h| water.and_then(|a| a.get(h))) {
            key_of(mesh, &m.base, true)
        } else {
            continue;
        };
        // A key a stand-in draws is named by it, whatever order the query
        // visits entities in (the shadow quad shares one stand-in's key, and
        // came first once the look added archetypes).
        if early {
            out.insert(key, format!("stand-in {name}"));
        } else {
            out.entry(key).or_insert(name);
        }
    }
    out
}

/// The meshes a ride draws (as [`variants_in`] counts them) with a
/// material that is neither `StandardMaterial` nor the water's: their
/// variants are not keyed here, so no stand-in can be checked against them.
pub fn other_materials(world: &mut World) -> Vec<String> {
    let overlays: Vec<Entity> = world.query_filtered::<Entity, Overlay>().iter(world).collect();
    let mut q = world.query_filtered::<(Entity, &Mesh3d, Option<&crate::viewer_types::Piece>), (
        Without<MeshMaterial3d<StandardMaterial>>,
        Without<MeshMaterial3d<crate::look::ripple_fade::WaterMaterial>>,
    )>();
    let items: Vec<_> = q
        .iter(world)
        .filter(|(e, ..)| !overlays.contains(e))
        .map(|(e, m, p)| (m.0.clone(), p.map_or_else(|| format!("{e}"), |p| p.0.clone())))
        .collect();
    let meshes = world.resource::<Assets<Mesh>>();
    items
        .into_iter()
        .filter(|(m, _)| meshes.get(m).is_some_and(|m| m.count_vertices() > 0))
        .map(|(_, n)| n)
        .collect()
}

/// What stands in while the data downloads: removed when the game starts.
#[derive(Component)]
pub struct EarlyStandIn;

/// What of a stand-in's material enters its pipeline (the rest, unlit,
/// fog, colours and textures, is uniforms).
#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    /// The water's extended material (over a standard base).
    pub water: bool,
    pub alpha: AlphaMode,
    pub cull: Option<Face>,
    pub normal_map: bool,
}

/// One pipeline variant a ride draws: a vertex layout and a material.
#[derive(Clone, Copy, Debug)]
pub struct StandIn {
    pub attributes: &'static [MeshVertexAttribute],
    pub recipe: Recipe,
}

const fn standard(attributes: &'static [MeshVertexAttribute], alpha: AlphaMode, cull: Option<Face>) -> StandIn {
    StandIn {
        attributes,
        recipe: Recipe { water: false, alpha, cull, normal_map: false },
    }
}

/// Position, normal, UV, colour: the scenery, the shadow quad, the spray.
const PNUC: &[MeshVertexAttribute] = &[
    Mesh::ATTRIBUTE_POSITION,
    Mesh::ATTRIBUTE_NORMAL,
    Mesh::ATTRIBUTE_UV_0,
    Mesh::ATTRIBUTE_COLOR,
];
/// With a tangent: the wave's surfaces.
const PNUTC: &[MeshVertexAttribute] = &[
    Mesh::ATTRIBUTE_POSITION,
    Mesh::ATTRIBUTE_NORMAL,
    Mesh::ATTRIBUTE_UV_0,
    Mesh::ATTRIBUTE_TANGENT,
    Mesh::ATTRIBUTE_COLOR,
];
/// With joints: the skinned pieces.
const PNUC_SKIN: &[MeshVertexAttribute] = &[
    Mesh::ATTRIBUTE_POSITION,
    Mesh::ATTRIBUTE_NORMAL,
    Mesh::ATTRIBUTE_UV_0,
    Mesh::ATTRIBUTE_COLOR,
    Mesh::ATTRIBUTE_JOINT_WEIGHT,
    Mesh::ATTRIBUTE_JOINT_INDEX,
];
const BACK: Option<Face> = Some(Face::Back);

/// Every variant a ride at a beach draws, as `variants_in` finds them after
/// a load and through its warm-up (the test `stand_ins_cover_the_ride` fails
/// on one not here).
pub const STAND_INS: &[StandIn] = &[
    // The wave: the water (its own fragment shader, a normal map), the
    // foam, the underside the wipe-out shows.
    StandIn {
        attributes: PNUTC,
        recipe: Recipe { water: true, alpha: AlphaMode::Opaque, cull: None, normal_map: true },
    },
    standard(PNUTC, AlphaMode::Blend, None),
    standard(PNUTC, AlphaMode::Opaque, None),
    // Scenery and the rest, two-sided and culled.
    standard(PNUC, AlphaMode::Opaque, None),
    standard(PNUC, AlphaMode::Blend, None),
    standard(PNUC, AlphaMode::Add, None),
    standard(PNUC, AlphaMode::Opaque, BACK),
    standard(PNUC, AlphaMode::Blend, BACK),
    standard(PNUC, AlphaMode::Add, BACK),
    standard(PNUC, AlphaMode::Mask(0.5), BACK),
    standard(PNUC_SKIN, AlphaMode::Opaque, BACK),
];

/// The stand-in mesh: one small triangle with `attributes`, zero but for
/// its positions.
pub fn stand_in_mesh(attributes: &[MeshVertexAttribute]) -> Mesh {
    use bevy::mesh::VertexAttributeValues as V;
    use bevy::render::render_resource::VertexFormat as F;
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    for a in attributes {
        let values = if a.id == Mesh::ATTRIBUTE_POSITION.id {
            V::Float32x3(vec![[0.0, 0.0, 0.0], [0.01, 0.0, 0.0], [0.0, 0.01, 0.0]])
        } else if a.id == Mesh::ATTRIBUTE_JOINT_WEIGHT.id {
            V::Float32x4(vec![[1.0, 0.0, 0.0, 0.0]; 3])
        } else {
            match a.format {
                F::Float32 => V::Float32(vec![0.0; 3]),
                F::Float32x2 => V::Float32x2(vec![[0.0; 2]; 3]),
                F::Float32x3 => V::Float32x3(vec![[0.0, 0.0, 1.0]; 3]),
                F::Float32x4 => V::Float32x4(vec![[1.0; 4]; 3]),
                F::Uint32 => V::Uint32(vec![0; 3]),
                F::Uint16x4 => V::Uint16x4(vec![[0; 4]; 3]),
                F::Unorm8x4 => V::Unorm8x4(vec![[255; 4]; 3]),
                f => panic!("stand-in for a {f:?} attribute ({})", a.name),
            }
        };
        mesh.insert_attribute(*a, values);
    }
    mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
    mesh
}

/// The stand-in material for `r`.
pub fn stand_in_material(r: &Recipe, images: &mut Assets<Image>) -> StandardMaterial {
    let pixel = |images: &mut Assets<Image>, format| {
        images.add(Image::new_fill(
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            TextureDimension::D2,
            &[255, 255, 255, 255],
            format,
            RenderAssetUsages::default(),
        ))
    };
    StandardMaterial {
        base_color_texture: Some(pixel(images, TextureFormat::Rgba8UnormSrgb)),
        normal_map_texture: r.normal_map.then(|| pixel(images, TextureFormat::Rgba8Unorm)),
        alpha_mode: r.alpha,
        cull_mode: r.cull,
        ..default()
    }
}

/// The first frame of a deferred start: a camera as the game's (the
/// mirror sends it to its image, as it will the game's), a sun, and a
/// stand-in for each of [`STAND_INS`] in front of it, so the renderer makes
/// the ride's pipelines while the data is still on its way.
#[allow(clippy::too_many_arguments)]
fn early(
    mut commands: Commands,
    mut done: Local<bool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water: Option<ResMut<Assets<crate::look::ripple_fade::WaterMaterial>>>,
    mut images: ResMut<Assets<Image>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
) {
    if std::mem::replace(&mut *done, true) {
        return;
    }
    commands.spawn((Camera3d::default(), Transform::IDENTITY, EarlyStandIn));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.0, 1.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y),
        EarlyStandIn,
    ));
    // The skinned stand-ins' one joint.
    let joint = commands.spawn((Transform::IDENTITY, EarlyStandIn)).id();
    let bindposes = bindposes.add(SkinnedMeshInverseBindposes::from(vec![Mat4::IDENTITY]));
    for (i, s) in STAND_INS.iter().enumerate() {
        let mesh = meshes.add(stand_in_mesh(s.attributes));
        let at = Transform::from_xyz(i as f32 * 0.02 - 0.2, 0.0, -1.0);
        let base = stand_in_material(&s.recipe, &mut images);
        let mut e = commands.spawn((Mesh3d(mesh), at, Visibility::Visible, NoFrustumCulling, EarlyStandIn));
        if s.attributes.iter().any(|a| a.id == Mesh::ATTRIBUTE_JOINT_INDEX.id) {
            e.insert(SkinnedMesh {
                inverse_bindposes: bindposes.clone(),
                joints: vec![joint],
            });
        }
        if s.recipe.water {
            if let Some(water) = water.as_deref_mut() {
                e.insert(MeshMaterial3d(water.add(crate::look::ripple_fade::WaterMaterial {
                    base,
                    extension: default(),
                })));
            }
        } else {
            e.insert(MeshMaterial3d(materials.add(base)));
        }
    }
}

/// The game starts: what stood in goes.
pub fn end_early(world: &mut World) {
    let early: Vec<Entity> = world.query_filtered::<Entity, With<EarlyStandIn>>().iter(world).collect();
    for e in early {
        world.despawn(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_without_a_warm_up_or_after_it() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        assert!(world.run_system_once(idle).unwrap());
        world.insert_resource(WarmUp::default());
        assert!(world.run_system_once(warming).unwrap());
        world.resource_mut::<WarmUp>().done = true;
        assert!(world.run_system_once(idle).unwrap());
    }
}
