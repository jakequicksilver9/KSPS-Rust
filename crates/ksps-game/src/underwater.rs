//! The view under the water after a wipe-out (`tools/compare/UNDERWATER.md`).
//!
//! - **The flag**, every frame after the camera update: `eye.y - water(eye) <
//!   0.2`, and not while `pelvis_in_air` (`P+0x1910`). `water` is the
//!   session's cold surface query at the eye, 0 off the wave (section 1.1).
//!   No timer, no hysteresis.
//! - **The underwater set**, the level's own placements: the floor and the
//!   wall ring (BEACHDATA name columns 5 and 6), the light shafts, the camera
//!   capsule and the fish (section 3). Fish, shafts and wall follow the eye in
//!   x/z at their authored height (3.5); the capsule sits at the eye; fish,
//!   shafts and capsule show only under water; the wall and floor always. The
//!   floor's x/z scroll with the rider node while wiped, wrapped at +-100
//!   (3.4). The fish and shafts scroll their uv at the material's own rate;
//!   the caustics cycle their frame list at 15 fps (6.2).
//! - **The bubbles**: an emitter on the `BIP01 SPINE` bone, shown under
//!   water (5.1).
//! - **The look**: no fog; the rider's ambient is BEACHDATA column 83 / 255
//!   (+ column 85) under water (6.3); the wave from below is the opaque water
//!   pass alone (6.4: the foam pass is not drawn).
//!
//! Left out: the 4 x 150 drifting motes (5.2), whose coordinate space is not
//! settled; the floor's wind scroll above water (the viewer has no wind: the
//! floor holds still then).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use ksps_formats::engine::surface;

use crate::engine_res::Engine;
use crate::look::sky::SectionInfo;

/// The flag's threshold (`DAT_0068402c`).
pub const UNDER_DEPTH: f32 = 0.2;
/// `pelvis_in_air`, a byte at `P+0x1910`.
const PELVIS_IN_AIR: usize = 0x1910;
/// The player's mode (`P+0x34`); 3 is wiped out.
const MODE: usize = 0x34;
/// The floor's scroll wraps at this (`DAT_00684024/28`).
const FLOOR_WRAP: f32 = 100.0;
/// The global animated-texture rate (WATERSURF.md 3.2).
const CAUSTICS_FPS: f32 = 15.0;
/// The entity names of the set the code finds by string (the floor and wall
/// come from BEACHDATA instead).
const SHAFTS: &str = "LIGHTSHAFTS";
const CAPSULE: &str = "CAMERA_CAPSULE";
const FISH: &str = "FISH";

/// Whether the flag is on: `eye.y - water < 0.2` and the pelvis is not in
/// the air.
pub fn under_water(eye_y: f32, water: f32, pelvis_in_air: bool) -> bool {
    eye_y - water < UNDER_DEPTH && !pelvis_in_air
}

/// The water under `p` as the camera asks it (`FUN_005c25d0`, cold): the
/// session's surface query; 0 off the wave.
pub fn query_water(engine: &Engine, p: Vec3) -> f32 {
    let s = &engine.session;
    let setup = s.setup();
    if p.x < setup.xlo || p.x > setup.xhi {
        return 0.0;
    }
    let g = surface::Globals::from_wave(setup, s.wave());
    // WIPEBODY.md 4: cold, not on the water, no verify flag; the block's y.
    let req = surface::Request {
        on_water: false,
        verify: false,
        ..surface::Request::cold(p.to_array())
    };
    let solved = surface::solve(setup, &g, &req);
    if solved.on_grid { solved.point[1] } else { 0.0 }
}

/// Wrap a floor scroll coordinate from past +100 to -100 and back.
pub fn wrap_floor(v: f32) -> f32 {
    if v > FLOOR_WRAP {
        v - 2.0 * FLOOR_WRAP
    } else if v < -FLOOR_WRAP {
        v + 2.0 * FLOOR_WRAP
    } else {
        v
    }
}

/// BEACHDATA column 83 (`0xAARRGGBB`) as RGB / 255, plus column 85.
pub fn ambient_from(c83: u32, c85: f32) -> [f32; 3] {
    let ch = |shift: u32| ((c83 >> shift) & 0xff) as f32 / 255.0 + c85;
    [ch(16), ch(8), ch(0)]
}

/// The pelvis and spine bones' world positions, last frame's pose.
#[derive(Resource, Default, Clone, Copy)]
pub struct UnderBones {
    pub pelvis: Option<Vec3>,
    pub spine: Option<Vec3>,
}

/// This frame's flag and what goes with it.
#[derive(Resource, Default)]
pub struct Underwater {
    pub under: bool,
    pub depth: f32,
    floor_scroll: Vec2,
    last_node: Option<Vec3>,
    /// The rider ambient above water, to put back.
    above_ambient: Option<[f32; 3]>,
    /// This beach's ambient under water (`None` before it is read).
    under_ambient: Option<[f32; 3]>,
    beach: String,
}

/// Which piece of the set an entity is.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Part {
    Floor,
    Caustics,
    Wall,
    Shafts,
    Capsule,
    Fish,
}

/// The authored transform, before the set's per-frame placement.
#[derive(Component)]
struct Authored(Transform);

/// A caustics material and its frames.
#[derive(Component)]
struct CausticFrames(Vec<Handle<Image>>);

pub struct UnderwaterPlugin;

impl Plugin for UnderwaterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Underwater>()
            .init_resource::<UnderBones>()
            .init_resource::<Bubbles>()
            .add_systems(
                Update,
                (tag_set, update_flag, place_set, swap_surface, animate_caustics, rider_ambient)
                    .chain()
                    .after(crate::viewer_types::ViewSystems::Orbit)
                    .after(crate::viewer_types::ViewSystems::WaveView)
                    .run_if(crate::engine_res::engine_model),
            )
            .add_systems(
                PostUpdate,
                (read_bones, run_bubbles)
                    .chain()
                    .after(bevy::transform::TransformSystems::Propagate)
                    .run_if(crate::engine_res::engine_model),
            );
    }
}

/// Mark the set's pieces as the level spawns them.
#[allow(clippy::type_complexity)]
fn tag_set(
    mut commands: Commands,
    engine: NonSend<Engine>,
    data: Res<crate::data::Data>,
    added: Query<(Entity, &crate::viewer_types::Piece, &Transform, Option<&SectionInfo>), Added<crate::viewer_types::Piece>>,
    mut index: Option<ResMut<crate::viewer_types::AssetIndex>>,
    mut images: ResMut<Assets<Image>>,
    mut uw: ResMut<Underwater>,
    mats: Query<&MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if added.is_empty() {
        return;
    }
    let row = crate::data::beachdata_in(&*data.0)
        .and_then(|t| t.into_iter().find(|b| b.id().eq_ignore_ascii_case(&engine.beach)));
    let floor = row.as_ref().and_then(|b| b.name(5)).unwrap_or("").to_ascii_uppercase();
    let wall = row.as_ref().and_then(|b| b.name(6)).unwrap_or("").to_ascii_uppercase();
    if uw.beach != engine.beach {
        // A new beach: its own ambient, a fresh scroll.
        uw.beach.clone_from(&engine.beach);
        uw.under_ambient = row.as_ref().and_then(|b| {
            let c83 = match b.fields.get(83)? {
                ksps_formats::beachdata::Field::Hex(v) => *v,
                f => f.as_float()? as u32,
            };
            Some(ambient_from(c83, b.float(85).unwrap_or(0.0)))
        });
        uw.above_ambient = None;
        uw.floor_scroll = Vec2::ZERO;
        uw.last_node = None;
        uw.under = false;
    }
    for (e, piece, t, info) in &added {
        let kind = piece.0.split(' ').next().unwrap_or("").to_ascii_uppercase();
        let part = if !floor.is_empty() && kind == floor {
            if info.is_some_and(|i| i.blend_op == 3) { Part::Caustics } else { Part::Floor }
        } else if !wall.is_empty() && kind == wall {
            Part::Wall
        } else if kind == SHAFTS {
            Part::Shafts
        } else if kind == CAPSULE {
            Part::Capsule
        } else if kind == FISH {
            Part::Fish
        } else {
            continue;
        };
        let mut ec = commands.entity(e);
        ec.insert((part, Authored(*t), bevy::camera::visibility::NoFrustumCulling));
        if matches!(part, Part::Fish | Part::Shafts | Part::Capsule) {
            ec.insert(Visibility::Hidden);
        }
        // The capsule is blend 2 (6.2): its texture's alpha (160 at the top
        // falling to 0) is the tint, 63 % looking up and clear looking down.
        // The level builder masks at 0.5, which gave a hard lid; this piece
        // gets its own blended, unlit, fog-free copy.
        if part == Part::Capsule
            && let Ok(m) = mats.get(e)
            && let Some(src) = materials.get(&m.0)
        {
            let mut own = src.clone();
            own.alpha_mode = AlphaMode::Blend;
            own.unlit = true;
            own.fog_enabled = false;
            own.cull_mode = Some(bevy::render::render_resource::Face::Back);
            let h = materials.add(own);
            ec.insert(MeshMaterial3d(h));
        }
        // The material's own uv scroll (fish 0.8 u/s, shafts -0.1 v/s).
        if let Some(i) = info
            && i.flags & ksps_formats::xbmesh::material_flags::UV_SCROLL != 0
            && i.uv_scroll != [0.0; 2]
        {
            ec.insert(crate::look::sky::ScrollUv(Vec2::from(i.uv_scroll)));
        }
        if part == Part::Caustics
            && let (Some(i), Some(index)) = (info, index.as_mut())
        {
            let frames: Vec<Handle<Image>> = index
                .0
                .variants(&i.texture)
                .iter()
                .filter_map(|v| index.0.resolve(v))
                .filter_map(|(b, l)| crate::textures::decode(&b, &l))
                .map(|img| images.add(img))
                .collect();
            if frames.len() > 1 {
                commands.entity(e).insert(CausticFrames(frames));
            }
        }
    }
}

/// The flag, from the camera's eye.
fn update_flag(
    engine: NonSend<Engine>,
    camera: Query<&Transform, With<Camera3d>>,
    time: Res<Time>,
    mut uw: ResMut<Underwater>,
) {
    let Ok(cam) = camera.single() else { return };
    let eye = cam.translation;
    let water = query_water(&engine, eye);
    let r = engine.session.rider();
    let in_air = r.raw_player.get(PELVIS_IN_AIR).is_some_and(|&b| b != 0);
    uw.depth = eye.y - water;
    uw.under = under_water(eye.y, water, in_air);
    // The floor's scroll point (3.4): the rider node's velocity while wiped
    // out; the wind (x 6) otherwise, which the viewer does not have.
    let node = Vec3::from(r.pos);
    let dt = time.delta_secs();
    let wiped = r.raw_player.get(MODE..MODE + 4).is_some_and(|b| b == [3, 0, 0, 0]);
    if let Some(last) = uw.last_node
        && wiped
        && dt > 0.0
    {
        let v = (node - last) / dt;
        // A respawn teleports the node: not a velocity.
        if v.length() < 100.0 {
            let s = uw.floor_scroll + Vec2::new(v.x, v.z) * dt;
            uw.floor_scroll = Vec2::new(wrap_floor(s.x), wrap_floor(s.y));
        }
    }
    uw.last_node = Some(node);
}

/// Place and show the set for this frame.
#[allow(clippy::type_complexity)]
fn place_set(
    uw: Res<Underwater>,
    camera: Query<&Transform, (With<Camera3d>, Without<Part>)>,
    mut parts: Query<(&Part, &Authored, &mut Transform, &mut Visibility)>,
    mut foam: Query<(&crate::viewer_types::Piece, &mut Visibility), (With<crate::wave::WarpedSurface>, Without<Part>)>,
) {
    let Ok(cam) = camera.single() else { return };
    let eye = cam.translation;
    let shown = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    for (part, authored, mut t, mut vis) in &mut parts {
        let a = authored.0.translation;
        let want_t = match part {
            Part::Fish | Part::Shafts | Part::Wall => Vec3::new(eye.x, a.y, eye.z),
            Part::Capsule => eye,
            Part::Floor | Part::Caustics => a + Vec3::new(uw.floor_scroll.x, 0.0, uw.floor_scroll.y),
        };
        if t.translation != want_t {
            t.translation = want_t;
        }
        let want_v = match part {
            Part::Fish | Part::Shafts | Part::Capsule => shown(uw.under),
            _ => Visibility::Inherited,
        };
        if *vis != want_v {
            *vis = want_v;
        }
    }
    // The wave from below: the water pass only (UNDERWATER.md 6.4).
    if uw.under {
        for (piece, mut vis) in &mut foam {
            if piece.0.ends_with("(foam)") && *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
    }
}

/// The water pass as it is seen from below, set aside while it is on.
#[derive(Component)]
struct Topside(Handle<crate::look::ripple_fade::WaterMaterial>);

/// The underside material: the water's, opaque, no normal map, no glow, no
/// fog (also drawn by [`crate::warm_up`] so its pipeline is made ahead).
pub(crate) fn underside_material() -> StandardMaterial {
    let mut m = crate::look::water::material(None, None);
    m.alpha_mode = AlphaMode::Opaque;
    m.fog_enabled = false;
    m
}

/// The wave from below (6.4, 8 item 6): while `under`, the water pass takes
/// the underside material -- opaque, no normal map, no glow, none of the
/// above-water extras -- and gets its own back on surfacing.
#[allow(clippy::type_complexity)]
fn swap_surface(
    mut commands: Commands,
    uw: Res<Underwater>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut under_mat: Local<Option<Handle<StandardMaterial>>>,
    water: Query<
        (
            Entity,
            &crate::viewer_types::Piece,
            Option<&MeshMaterial3d<crate::look::ripple_fade::WaterMaterial>>,
            Option<&Topside>,
        ),
        With<crate::wave::WarpedSurface>,
    >,
) {
    for (e, piece, top, saved) in &water {
        if piece.0.ends_with("(foam)") {
            continue;
        }
        match (uw.under, top, saved) {
            (true, Some(top), _) => {
                let h = under_mat.get_or_insert_with(|| materials.add(underside_material())).clone();
                commands
                    .entity(e)
                    .insert((Topside(top.0.clone()), MeshMaterial3d(h)))
                    .remove::<MeshMaterial3d<crate::look::ripple_fade::WaterMaterial>>();
            }
            (false, None, Some(saved)) => {
                commands
                    .entity(e)
                    .insert(MeshMaterial3d(saved.0.clone()))
                    .remove::<(Topside, MeshMaterial3d<StandardMaterial>)>();
            }
            _ => {}
        }
    }
}

fn animate_caustics(
    time: Res<Time>,
    q: Query<(&CausticFrames, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (frames, mat) in &q {
        let n = frames.0.len();
        let k = (time.elapsed_secs() * CAUSTICS_FPS).round() as usize % n;
        if let Some(m) = materials.get(&mat.0)
            && m.base_color_texture.as_ref() != Some(&frames.0[k])
            && let Some(mut m) = materials.get_mut(&mat.0)
        {
            m.base_color_texture = Some(frames.0[k].clone());
        }
    }
}

/// Under water the rider's ambient is column 83's (6.3); the sun stays.
fn rider_ambient(mut uw: ResMut<Underwater>, light: Option<ResMut<crate::look::rider::RiderLight>>) {
    let Some(mut light) = light else { return };
    match (uw.under, uw.under_ambient) {
        (true, Some(a)) => {
            if uw.above_ambient.is_none() {
                uw.above_ambient = Some(light.ambient);
            }
            if light.ambient != a {
                light.ambient = a;
            }
        }
        _ => {
            if let Some(a) = uw.above_ambient.take() {
                light.ambient = a;
            }
        }
    }
}

fn read_bones(
    rig: Option<Res<crate::anim::Rig>>,
    joints: Query<&GlobalTransform>,
    mut bones: ResMut<UnderBones>,
) {
    let Some(rig) = rig else {
        *bones = UnderBones::default();
        return;
    };
    let find = |name: &str| {
        rig.bones
            .iter()
            .zip(&rig.joints)
            .find(|(b, _)| same_bone(&b.name, name))
            .and_then(|(_, &j)| joints.get(j).ok())
            .map(GlobalTransform::translation)
    };
    bones.pelvis = find("BIP01 PELVIS");
    bones.spine = find("BIP01 SPINE");
}

/// Bone names match ignoring case and `_` for space (`BIP01_PELVIS` in the
/// entity files is `BIP01 PELVIS` in the binary's strings).
pub fn same_bone(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim().replace('_', " ").to_ascii_uppercase();
    n(a) == n(b)
}

// ---------------------------------------------------------------------------
// The bubbles (UNDERWATER.md 5.1)
// ---------------------------------------------------------------------------

/// The emitter's parameters, from the PARTICLE file's fields.
pub const BUBBLE_RATE: f32 = 30.0;
pub const BUBBLE_RATE_VAR: f32 = 0.3;
pub const BUBBLE_SPEED: f32 = 2.0;
pub const BUBBLE_SPEED_VAR: f32 = 0.3;
pub const BUBBLE_OFF_AXIS: f32 = 0.3;
pub const BUBBLE_OFF_PLANE: f32 = 0.2;
pub const BUBBLE_LIFE: f32 = 4.0;
pub const BUBBLE_LIFE_VAR: f32 = 0.2;
pub const BUBBLE_OFF_SCALE: f32 = 0.2;
pub const BUBBLE_RADIUS: f32 = 0.35;
pub const BUBBLE_HEIGHT: f32 = 2.0;
/// The billboard's radius (*inference*: the draw was not traced).
pub const BUBBLE_SIZE: f32 = 0.8;
/// Grow-for, fade-in and fade-out, seconds (*inference* from the names).
pub const BUBBLE_GROW: f32 = 0.2;
pub const BUBBLE_FADE_IN: f32 = 0.3;
pub const BUBBLE_FADE_OUT: f32 = 0.5;

/// One bubble, in the emitter's space.
#[derive(Clone, Copy, Debug)]
pub struct Bubble {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub scale: f32,
}

/// The emitter: particles kept relative to it (LOCAL_SPACE).
#[derive(Resource, Default)]
pub struct Bubbles {
    pub live: Vec<Bubble>,
    /// Seconds to the next emission.
    next: f32,
    seed: u32,
    mesh: Option<(Entity, Handle<Mesh>)>,
    beach: u64,
}

impl Bubbles {
    fn rand(&mut self) -> f32 {
        // The game's LCG form, scaled by 1/32768.
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.seed >> 16) & 0x7fff) as f32 / 32768.0
    }

    fn spawn_one(&mut self) {
        let speed = BUBBLE_SPEED - self.rand() * BUBBLE_SPEED * BUBBLE_SPEED_VAR;
        let a = (self.rand() * 2.0 - 1.0) * BUBBLE_OFF_AXIS;
        let turn = (self.rand() * 2.0 - 1.0) * BUBBLE_OFF_PLANE;
        // Turned about +y by the off-plane angle (*inference*: the rotation
        // helper's axis was not read).
        let vel = Quat::from_rotation_y(turn) * Vec3::new(a.sin(), a.cos(), 0.0) * speed;
        let life = BUBBLE_LIFE - self.rand() * BUBBLE_LIFE * BUBBLE_LIFE_VAR;
        let scale = 1.0 - self.rand() * BUBBLE_OFF_SCALE;
        let pos = Vec3::new(
            (self.rand() * 2.0 - 1.0) * BUBBLE_RADIUS,
            (self.rand() * 2.0 - 1.0) * BUBBLE_HEIGHT,
            (self.rand() * 2.0 - 1.0) * BUBBLE_RADIUS,
        );
        self.live.push(Bubble { pos, vel, age: 0.0, life, scale });
    }

    /// Advance by `dt`, emitting while `on`; everything goes when off.
    pub fn step(&mut self, dt: f32, on: bool) {
        if !on {
            self.live.clear();
            self.next = 0.0;
            return;
        }
        for b in &mut self.live {
            b.age += dt;
            b.pos += b.vel * dt;
        }
        self.live.retain(|b| b.age < b.life);
        self.next -= dt;
        while self.next <= 0.0 {
            self.spawn_one();
            let rate = BUBBLE_RATE - self.rand() * BUBBLE_RATE * BUBBLE_RATE_VAR;
            self.next += 1.0 / rate;
        }
    }
}

/// A bubble's size and alpha at its age.
pub fn bubble_look(b: &Bubble) -> (f32, f32) {
    let grow = (b.age / BUBBLE_GROW).min(1.0);
    let fade_in = (b.age / BUBBLE_FADE_IN).min(1.0);
    let fade_out = ((b.life - b.age) / BUBBLE_FADE_OUT).clamp(0.0, 1.0);
    (BUBBLE_SIZE * b.scale * grow, fade_in.min(fade_out))
}

#[allow(clippy::too_many_arguments)]
fn run_bubbles(
    mut commands: Commands,
    time: Res<Time>,
    uw: Res<Underwater>,
    bones: Res<UnderBones>,
    beach_gen: Res<crate::viewer_types::BeachGen>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    mut index: Option<ResMut<crate::viewer_types::AssetIndex>>,
    mut bubbles: ResMut<Bubbles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut vis: Query<&mut Visibility>,
) {
    if bubbles.beach != beach_gen.0 {
        // A beach switch despawns the old one; the texture is the beach's.
        bubbles.beach = beach_gen.0;
        bubbles.mesh = None;
        bubbles.live.clear();
    }
    if bubbles.mesh.is_none() {
        let Some(index) = index.as_mut() else { return };
        let texture = index
            .0
            .resolve("bubble")
            .and_then(|(b, l)| crate::textures::decode(&b, &l))
            .map(|i| images.add(i));
        let mesh = meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()));
        // *Inference*, against UNDERWATER.md 5.1's "blend 2": the texture is
        // a dark teal ring (mean (13, 61, 67), alpha to 212) that alpha
        // blending over the teal water leaves invisible, while every real
        // underwater shot shows a bright column. The emitter's draw
        // (`0x549f10`) was not traced; added (blend 3) matches the shots.
        let material = materials.add(StandardMaterial {
            base_color_texture: texture,
            alpha_mode: AlphaMode::Add,
            unlit: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        });
        let e = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::IDENTITY,
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
                Name::new("bubbles"),
                crate::viewer_types::BeachOwned,
            ))
            .id();
        bubbles.mesh = Some((e, mesh));
        return;
    }
    let on = uw.under && bones.spine.is_some();
    bubbles.step(time.delta_secs().min(0.1), on);
    let Some((e, handle)) = bubbles.mesh.clone() else { return };
    if let Ok(mut v) = vis.get_mut(e) {
        let want = if on { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
    if !on {
        return;
    }
    let (Some(spine), Ok(cam)) = (bones.spine, camera.single()) else { return };
    let (right, up) = (cam.right().as_vec3(), cam.up().as_vec3());
    let n = bubbles.live.len();
    let mut pos = Vec::with_capacity(n * 4);
    let mut uv = Vec::with_capacity(n * 4);
    let mut col = Vec::with_capacity(n * 4);
    let mut idx = Vec::with_capacity(n * 6);
    for b in &bubbles.live {
        let (size, alpha) = bubble_look(b);
        // Drawn through the emitter's current transform: the column moves
        // with the spine.
        let c = spine + b.pos;
        let base = pos.len() as u32;
        for (sx, sy, u, v) in [(-1.0, -1.0, 0.0, 1.0), (1.0, -1.0, 1.0, 1.0), (1.0, 1.0, 1.0, 0.0), (-1.0, 1.0, 0.0, 0.0)] {
            pos.push((c + (right * sx + up * sy) * size).to_array());
            uv.push([u, v]);
            col.push([1.0, 1.0, 1.0, alpha]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    if let Some(mut m) = meshes.get_mut(&handle) {
        *m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n * 4])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_is_depth_under_a_fifth_and_not_while_the_pelvis_flies() {
        assert!(under_water(0.1, 0.0, false));
        assert!(!under_water(0.2, 0.0, false));
        assert!(under_water(-3.0, 0.5, false));
        assert!(!under_water(-3.0, 0.5, true));
        assert!(!under_water(1.0, 0.5, false));
    }

    #[test]
    fn bone_names_match_across_spellings() {
        assert!(same_bone("Bip01_Spine", "BIP01 SPINE"));
        assert!(!same_bone("BIP01 SPINE1", "BIP01 SPINE"));
    }

    #[test]
    fn the_floor_wraps_by_two_hundred() {
        assert_eq!(wrap_floor(100.5), -99.5);
        assert_eq!(wrap_floor(-100.5), 99.5);
        assert_eq!(wrap_floor(42.0), 42.0);
    }

    #[test]
    fn column_83_is_argb_over_255_plus_85() {
        let a = ambient_from(0xFF5C_8E91, 0.0);
        assert!((a[0] - 92.0 / 255.0).abs() < 1e-6);
        assert!((a[1] - 142.0 / 255.0).abs() < 1e-6);
        assert!((a[2] - 145.0 / 255.0).abs() < 1e-6);
        assert!((ambient_from(0, 0.1)[2] - 0.1).abs() < 1e-6);
    }

    /// 21..30 a second, rising 1.4..2.0, living 3.2..4.0 s, starting within
    /// the spawn box and scaled 0.8..1.0.
    #[test]
    fn the_emitter_keeps_its_ranges() {
        let mut b = Bubbles { seed: 7, ..Default::default() };
        let dt = 1.0 / 60.0;
        let mut births = 0usize;
        for _ in 0..600 {
            b.step(dt, true);
            births += b.live.iter().filter(|x| x.age == 0.0).count();
        }
        let per_s = births as f32 / 10.0;
        assert!((21.0..=30.5).contains(&per_s), "{per_s} a second");
        for x in &b.live {
            let s = x.vel.length();
            assert!((1.4 - 1e-4..=2.0 + 1e-4).contains(&s), "speed {s}");
            assert!(x.vel.y > 0.0);
            assert!((3.2 - 1e-4..=4.0).contains(&x.life));
            assert!((0.8 - 1e-4..=1.0).contains(&x.scale));
            assert!(x.age < x.life);
        }
        // Off: none kept.
        b.step(dt, false);
        assert!(b.live.is_empty());
    }

    #[test]
    fn a_bubble_grows_then_fades() {
        let mut b = Bubble { pos: Vec3::ZERO, vel: Vec3::Y, age: 0.0, life: 4.0, scale: 1.0 };
        assert_eq!(bubble_look(&b), (0.0, 0.0));
        b.age = 1.0;
        assert_eq!(bubble_look(&b), (BUBBLE_SIZE, 1.0));
        b.age = 3.75;
        assert!((bubble_look(&b).1 - 0.5).abs() < 1e-5);
    }
}
