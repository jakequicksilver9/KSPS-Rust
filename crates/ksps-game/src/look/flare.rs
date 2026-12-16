//! The lens flare (LOOK_COLUMNS.md 3, plan Task 32).
//!
//! A beach whose BEACHDATA columns 36-38 are not all zero gets a flare node at
//! that world point (a sun thousands of units out), built from the beach
//! stash's `LENSFLARE.ENT`. Every `losfreq` seconds (0.2: no shipped file sets
//! it) the node tests its line of sight past the wave and hides in the tube
//! (zone 9); its intensity `I` follows that target at `speed` a second. While
//! `I > 0` and the node is within about 41 degrees of the view axis
//! (`c > 0.75`) each record is drawn as an additive (blend 3, SRCALPHA / ONE)
//! camera-facing quad at depth 0.201, along the line from the sun through the
//! screen centre, growing and brightening toward the centre.
//!
//! The creation gates on the session type (`[*0x71bff4 + 0xdc] != 2`) and a
//! display option (`[*0x71bea8 + 0x56] != 0`) both read as passing in free
//! surf (live L2: 1 and 1 on every row tried), so they are taken as passing.
//!
//! **RNG.** Creating the node steps the shared generator `*0x6ed9b8` twice
//! (`FUN_0053c960`, then the parser's end at `0x53cfb2`, which sets the LOS
//! accumulator). The engine's rider generator (`Session`, `tube::hold_generator`)
//! starts at the session seed and does not model these two draws; this module
//! does not touch it. It runs the two draws on its own copy of the seed, so the
//! flare's first check lands where the original's would for that word.

use bevy::prelude::*;

use crate::viewer_types::{BeachOwned, BeachRow};

/// The LOS period when the file has no `losfreq` (`FUN_0053c960`).
pub const LOS_PERIOD: f32 = 0.2;
/// The record alpha (`+0x18`, initialiser `0x53cad8`; no key sets it).
pub const RECORD_ALPHA: f32 = 0.5;
/// The depth the sprites are pulled to, `k = 0.201 / d`.
pub const DEPTH: f32 = 0.201;
/// The near cut of the draw: skip when `d <= 0.2`.
pub const NEAR: f32 = 0.2;
/// The zone that hides the flare (`P+0xdb4`, the tube).
pub const TUBE_ZONE: u32 = 9;
/// Markers `0x2c`, `0x2d`, `0x2e`: index, static column, static row
/// (initialiser `0x5b9eb7..0x5b9ee4`, pushed row then column to
/// `FUN_005b9fd0`).
pub const M_2C: (usize, f32, f32) = (0x2c, 1.0, 9.0);
pub const M_2D: (usize, f32, f32) = (0x2d, 13.0, 9.0);
pub const M_2E: (usize, f32, f32) = (0x2e, 10.0, 9.0);

/// One `flare ... chunkend` block of `LENSFLARE.ENT` (28 bytes at
/// `this + 0x204 + 28 i`).
#[derive(Clone, Debug, PartialEq)]
pub struct FlareRecord {
    pub offset: f32,
    pub size: f32,
    pub texture: String,
    pub color: [f32; 3],
}

impl Default for FlareRecord {
    fn default() -> Self {
        FlareRecord { offset: 0.0, size: 0.0, texture: String::new(), color: [1.0; 3] }
    }
}

/// `LENSFLARE.ENT` as `FUN_0053ca80` reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct FlareFile {
    /// `+0x1f0`, the fade rate a second.
    pub speed: f32,
    /// `+0x2e8`, the LOS period.
    pub losfreq: f32,
    /// `+0x1f4`.
    pub farrange: f32,
    /// At most 8 (more is an error in the original; extra blocks are dropped).
    pub flares: Vec<FlareRecord>,
}

impl FlareFile {
    /// Tokens (whitespace separated, `//` comments): a header, then keys until
    /// the closing `chunkend`. `lensflare` and `node x` are skipped; each
    /// `flare` block runs to its own `chunkend`.
    pub fn parse(text: &str) -> FlareFile {
        let toks = ksps_formats::chunk::tokenize(text);
        let mut f = FlareFile { speed: 0.0, losfreq: LOS_PERIOD, farrange: 0.0, flares: Vec::new() };
        let num = |t: Option<&&str>| t.and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
        let mut i = 1; // the header
        while i < toks.len() {
            match toks[i] {
                "speed" => f.speed = num(toks.get(i + 1)),
                "losfreq" => f.losfreq = num(toks.get(i + 1)),
                "farrange" => f.farrange = num(toks.get(i + 1)),
                "node" => {}
                "nflares" | "lensflare" => {}
                "flare" => {
                    let mut r = FlareRecord::default();
                    i += 1;
                    while i < toks.len() && toks[i] != "chunkend" {
                        match toks[i] {
                            "offset" => r.offset = num(toks.get(i + 1)),
                            "size" => r.size = num(toks.get(i + 1)),
                            "texture" => {
                                r.texture = toks
                                    .get(i + 1)
                                    .map(|s| ksps_formats::chunk::unquote(s).to_string())
                                    .unwrap_or_default()
                            }
                            "color" => {
                                r.color = [num(toks.get(i + 1)), num(toks.get(i + 2)), num(toks.get(i + 3))];
                                i += 2;
                            }
                            _ => {
                                i += 1;
                                continue;
                            }
                        }
                        i += 2;
                    }
                    if f.flares.len() < 8 {
                        f.flares.push(r);
                    }
                    i += 1;
                    continue;
                }
                "chunkend" => break,
                _ => {
                    i += 1;
                    continue;
                }
            }
            // Keys with one value (and `node`'s name) skip it.
            i += if matches!(toks[i], "lensflare") { 1 } else { 2 };
        }
        f
    }
}

/// The beach's flare as a beach load found it: the file and the sun point
/// (columns 36-38), or `None` when the beach builds no flare.
#[derive(Resource, Clone, Debug, Default)]
pub struct FlareSource(pub Option<(FlareFile, Vec3)>);

impl FlareSource {
    pub fn new(row: &BeachRow, file: Option<FlareFile>) -> FlareSource {
        FlareSource(file.and_then(|f| Some((f, sun_point(row)?))))
    }
}

/// Columns 36-38, when at least one is non-zero (`0x50f042..0x50f06f`).
pub fn sun_point(row: &BeachRow) -> Option<Vec3> {
    let p = Vec3::new(row.float(36)?, row.float(37)?, row.float(38)?);
    (p != Vec3::ZERO).then_some(p)
}

/// One step of the shared generator: `x * 0x41c64e6d + 0x3039`, and its
/// `rand15 = (x >> 16) & 0x7fff`.
pub fn lcg(x: u32) -> (u32, u32) {
    let x = x.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
    (x, (x >> 16) & 0x7fff)
}

/// The LOS accumulator after the node's two draws from generator word `x`:
/// the default `rand15 * 6.1037e-6`, then the parser's `rand15 * losfreq /
/// 32767`. Returns it and the generator word after both draws.
pub fn initial_acc(x: u32, losfreq: f32) -> (f32, u32) {
    let (x, r1) = lcg(x);
    let _default = r1 as f32 * 6.1037e-6;
    let (x, r2) = lcg(x);
    (r2 as f32 * losfreq / 32767.0, x)
}

/// `FUN_0053d220`: whether the wave hides the sun (true = hidden). The line
/// from the camera toward the sun is cut by the plane `z = M(0x2e).z`; the
/// flare is hidden when the cut point is under that marker's height and its x
/// is strictly between `M(0x2c).x` and **`M(0x2d).z`** (the original's slip,
/// `[eax+8]` at `0x53d260`, kept as read), in either order. No guard on
/// `t < 0` or `D.z = 0`.
pub fn occluded(sun: Vec3, cam: Vec3, m2c: Vec3, m2d: Vec3, m2e: Vec3) -> bool {
    if sun == Vec3::ZERO {
        return true;
    }
    let mut d = sun - cam;
    if d.length_squared() > 1e-10 {
        d /= d.length();
    }
    let t = (m2e.z - cam.z) / d.z;
    let x = cam.x + t * d.x;
    let y = cam.y + t * d.y;
    let (a, b) = (m2c.x, m2d.z);
    y < m2e.y && ((a < x && x < b) || (b < x && x < a))
}

/// The node's per-frame state (`+0x2e4` acc, `+0x1fc` target, `+0x1f8` I).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlareState {
    pub acc: f32,
    pub target: f32,
    pub intensity: f32,
}

impl FlareState {
    /// Vtable slot `+0x38` (`0x53d400`): `visible` is asked only on a check.
    pub fn update(&mut self, dt: f32, losfreq: f32, speed: f32, visible: impl FnOnce() -> bool) {
        self.acc += dt % losfreq;
        if self.acc >= losfreq {
            self.target = if visible() { 1.0 } else { 0.0 };
            self.acc -= losfreq;
        }
        let step = dt * speed;
        self.intensity += (self.target - self.intensity).clamp(-step, step);
    }
}

/// The size gain `b`: `(11^(2c - 1) - 1) * 0.2` above `c = 0.5`, else 0
/// (2.0 on the axis).
pub fn size_gain(c: f32) -> f32 {
    if c > 0.5 { (11f32.powf(2.0 * c - 1.0) - 1.0) * 0.2 } else { 0.0 }
}

/// The colour gain `f = max(0, 1 - 4 (1 - c))`: 0 below `c = 0.75`.
pub fn colour_gain(c: f32) -> f32 {
    (1.0 - 4.0 * (1.0 - c)).max(0.0)
}

/// The vertex colour as `FUN_0053d580` packs it, `(A << 25) | (B << 17) |
/// (G << 9) | (R << 1)`, read back as the D3DCOLOR it is drawn with:
/// `[r, g, b, a]`. Red and blue are swapped (confirmed live, L2) and every
/// channel doubled, a channel at or above 128 wrapping with its ninth bit
/// carried into the next channel's low bit (the doubling is the static read;
/// not measured live).
pub fn drawn_colour(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    let packed = ((a as u32) << 25) | ((b as u32) << 17) | ((g as u32) << 9) | ((r as u32) << 1);
    let [bb, gg, rr, aa] = packed.to_le_bytes();
    [rr, gg, bb, aa]
}

/// A colour channel as the colour struct `0x421530` takes it: `__ftol`
/// truncates toward zero and only the low byte is kept, so a component above
/// 1.0 wraps (300 -> 44) instead of saturating at 255.
pub fn channel(v: f32) -> u8 {
    v as i32 as u8
}

/// One drawn element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub centre: Vec3,
    /// Half-extent along each view axis.
    pub half: f32,
    /// Rotation about the view axis, radians (`cos(c)`, the same for all).
    pub rot: f32,
    /// `[r, g, b, a]` as drawn.
    pub colour: [u8; 4],
}

/// Vtable slot `+0x3c` (`0x53d9f0`) for a node at `p` and a camera at `cam`
/// looking along unit `fwd`: one sprite per record, or none when the node is
/// behind the near cut or past `farrange + 1`. The caller draws only while
/// `I > 0`; `I` scales nothing.
pub fn sprites(file: &FlareFile, p: Vec3, cam: Vec3, fwd: Vec3) -> Vec<Sprite> {
    let v = p - cam;
    let d = fwd.dot(v);
    if d <= NEAR || d >= file.farrange + 1.0 {
        return Vec::new();
    }
    let c = d / (fwd.length() * v.length());
    let b = size_gain(c);
    let f = colour_gain(c);
    let k = DEPTH / d;
    let rot = c.cos();
    let q = cam + fwd * d;
    let ch = |x: f32| channel(255.0 * f * x);
    file.flares
        .iter()
        .map(|r| {
            let e = p + r.offset * (q - p);
            Sprite {
                centre: cam + k * (e - cam),
                half: (r.offset + 1.0) * r.size * k * b,
                rot,
                colour: drawn_colour(ch(r.color[0]), ch(r.color[1]), ch(r.color[2]), ch(RECORD_ALPHA)),
            }
        })
        .collect()
}

pub struct FlareLookPlugin;

impl Plugin for FlareLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (build, drive.run_if(crate::warm_up::idle))
                .chain()
                .after(bevy::transform::TransformSystems::Propagate),
        );
    }
}

/// Drop the live flare (the pause menu's beach switch; its entities are
/// beach-owned, the switch despawns them): a beach with no flare source
/// does not keep driving the last beach's.
pub fn forget(world: &mut World) {
    world.remove_resource::<Flare>();
}

/// The live flare: the file, the sun, the state and one entity per record.
#[derive(Resource)]
struct Flare {
    file: FlareFile,
    sun: Vec3,
    state: FlareState,
    elements: Vec<(Entity, Handle<StandardMaterial>)>,
}

#[derive(Component)]
struct FlareElement;

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    source: Option<Res<FlareSource>>,
    index: Option<ResMut<crate::viewer_types::AssetIndex>>,
    engine: Option<NonSend<crate::engine_res::Engine>>,
    old: Query<Entity, With<FlareElement>>,
    mut pending: Local<bool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(source) = source else { return };
    if source.is_changed() {
        *pending = true;
    }
    if !*pending {
        return;
    }
    let Some(mut index) = index else { return };
    *pending = false;
    for e in &old {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<Flare>();
    let Some((file, sun)) = source.0.clone() else { return };
    // The session's generator word: the two draws run on a copy.
    let seed = engine.as_ref().and_then(|e| e.session.seeds().first().copied()).unwrap_or(0);
    let (acc, _) = initial_acc(seed, file.losfreq);
    // White vertex colours: the material's colour does the tint, and the
    // layout (position, normal, uv, colour) is the spray's, whose additive
    // pipeline the warm-up's stand-ins already make.
    let mut quad = Mesh::from(Rectangle::new(1.0, 1.0));
    quad.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4]);
    let quad = meshes.add(quad);
    let mut textures: std::collections::HashMap<String, Option<Handle<Image>>> = Default::default();
    let mut elements = Vec::new();
    for r in &file.flares {
        let image = textures
            .entry(r.texture.to_ascii_uppercase())
            .or_insert_with(|| {
                index
                    .0
                    .resolve(&r.texture)
                    .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
                    .map(|i| images.add(i))
            })
            .clone();
        // The same settings as the spray's additive materials, so the
        // pipeline is one the warm-up already builds.
        let material = materials.add(StandardMaterial {
            base_color: Color::NONE,
            base_color_texture: image,
            alpha_mode: AlphaMode::Add,
            unlit: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        });
        let e = commands
            .spawn((
                Mesh3d(quad.clone()),
                MeshMaterial3d(material.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
                Name::new("lensflare"),
                FlareElement,
                BeachOwned,
            ))
            .id();
        elements.push((e, material));
    }
    commands.insert_resource(Flare {
        file,
        sun,
        state: FlareState { acc, ..default() },
        elements,
    });
}

#[allow(clippy::too_many_arguments)]
fn drive(
    flare: Option<ResMut<Flare>>,
    time: Res<Time>,
    cam: Query<&GlobalTransform, (With<Camera3d>, Without<FlareElement>)>,
    engine: Option<NonSend<crate::engine_res::Engine>>,
    mut elements: Query<(&mut Transform, &mut GlobalTransform, &mut Visibility), With<FlareElement>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(mut flare) = flare else { return };
    let Some(cam) = cam.iter().next() else { return };
    let dt = time.delta_secs().min(0.1);
    let (_, cam_rot, cam_pos) = cam.to_scale_rotation_translation();
    let fwd = (cam_rot * Vec3::NEG_Z).normalize_or_zero();
    let sun = flare.sun;
    let (losfreq, speed) = (flare.file.losfreq, flare.file.speed);
    flare.state.update(dt, losfreq, speed, || {
        let Some(e) = engine.as_ref() else {
            return true;
        };
        let s = &e.session;
        let zone = crate::ride::rider_cam_inputs(s.rider(), None).zone;
        let flip = s.timeline().flip & 0xff != 0;
        let m = |(_, c, row): (usize, f32, f32)| Vec3::from(s.setup().marker_point(c, row, flip));
        !occluded(sun, cam_pos, m(M_2C), m(M_2D), m(M_2E)) && zone != TUBE_ZONE
    });
    let drawn = if flare.state.intensity > 0.0 { sprites(&flare.file, sun, cam_pos, fwd) } else { Vec::new() };
    for (i, (entity, material)) in flare.elements.iter().enumerate() {
        let Ok((mut t, mut gt, mut vis)) = elements.get_mut(*entity) else { continue };
        let Some(s) = drawn.get(i).filter(|s| s.half > 0.0) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *t = Transform {
            translation: s.centre,
            rotation: cam_rot * Quat::from_rotation_z(s.rot),
            scale: Vec3::new(2.0 * s.half, 2.0 * s.half, 1.0),
        };
        // Written after propagation, so set the global one too.
        *gt = GlobalTransform::from(*t);
        *vis = Visibility::Inherited;
        if let Some(mut m) = materials.get_mut(material) {
            let [r, g, b, a] = s.colour;
            let want = Color::srgba_u8(r, g, b, a);
            if m.base_color != want {
                m.base_color = want;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\"HDR\"\nnode\n\"N\"\nlensflare\n speed 2 // fade\n farrange 50000.0\n nflares 2\n\
        flare\n texture fl00\n offset .5\n size 100\n color .2 .4 .6\n chunkend\n\
        flare\n texture fl00\n offset 1\n size 10\n chunkend\nchunkend\n";

    #[test]
    fn the_file_parses_with_defaults() {
        let f = FlareFile::parse(FILE);
        assert_eq!((f.speed, f.losfreq, f.farrange), (2.0, 0.2, 50000.0));
        assert_eq!(f.flares.len(), 2);
        assert_eq!(f.flares[0], FlareRecord { offset: 0.5, size: 100.0, texture: "fl00".into(), color: [0.2, 0.4, 0.6] });
        assert_eq!(f.flares[1].color, [1.0; 3]);
    }

    #[test]
    fn gains_follow_the_cosine() {
        assert!((size_gain(1.0) - 2.0).abs() < 1e-6);
        assert_eq!(size_gain(0.5), 0.0);
        assert!((size_gain(0.75) - (11f32.sqrt() - 1.0) * 0.2).abs() < 1e-6);
        assert_eq!(colour_gain(0.75), 0.0);
        assert_eq!(colour_gain(0.7), 0.0);
        assert!((colour_gain(0.875) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_channel_keeps_the_low_byte() {
        assert_eq!(channel(51.9), 51);
        assert_eq!(channel(255.0), 255);
        // A colour component of 1.2 at f = 1: 306 keeps its low byte, 50.
        assert_eq!(channel(255.0 * 1.2), 50);
        assert_eq!(channel(256.0), 0);
        let f = FlareFile::parse("\"H\"\nlensflare\n speed 1\n farrange 50000\n nflares 1\nflare\n texture fl00\n size 10\n color 1.2 0 0\n chunkend\nchunkend\n");
        let s = sprites(&f, Vec3::Z * 1000.0, Vec3::ZERO, Vec3::Z);
        assert_eq!(s[0].colour, drawn_colour(channel(255.0 * 1.2), 0, 0, 127));
        assert_eq!(s[0].colour[2], 100); // R 50, doubled, drawn as blue
    }

    #[test]
    fn colour_is_swapped_and_doubled() {
        // R only comes out blue, B only red; channels double.
        assert_eq!(drawn_colour(100, 0, 0, 0), [0, 0, 200, 0]);
        assert_eq!(drawn_colour(0, 0, 100, 0), [200, 0, 0, 0]);
        // A channel at 128 or more wraps; its ninth bit lands in the next.
        assert_eq!(drawn_colour(0, 128, 0, 0), [1, 0, 0, 0]);
        assert_eq!(drawn_colour(128, 0, 0, 127), [0, 1, 0, 254]);
    }

    #[test]
    fn sprites_sit_at_the_pulled_depth_and_grow_on_axis() {
        let f = FlareFile::parse(FILE);
        let cam = Vec3::new(1.0, 2.0, 3.0);
        let fwd = Vec3::Z;
        // On the axis: c = 1, b = 2, every element at the centre.
        let p = cam + Vec3::Z * 1000.0;
        let s = sprites(&f, p, cam, fwd);
        assert_eq!(s.len(), 2);
        let k = DEPTH / 1000.0;
        assert!(((s[0].centre - cam).dot(fwd) - DEPTH).abs() < 1e-5);
        assert!((s[0].half - 1.5 * 100.0 * k * 2.0).abs() < 1e-6);
        assert!((s[0].rot - 1f32.cos()).abs() < 1e-6);
        // f = 1: colour trunc(255 c), alpha trunc(255 * 0.5) = 127, swapped
        // and doubled.
        let ch = |x: f32| (255.0 * x) as u8;
        assert_eq!(s[0].colour, drawn_colour(ch(0.2), ch(0.4), ch(0.6), 127));
        // Off at c <= 0.75: drawn with zero colour; behind or too far: none.
        let side = cam + Vec3::new(1000.0, 0.0, 700.0);
        let off = sprites(&f, side, cam, fwd);
        assert_eq!(off[0].colour, [0, 0, 0, 0]);
        assert!(sprites(&f, cam - Vec3::Z * 10.0, cam, fwd).is_empty());
        assert!(sprites(&f, cam + Vec3::Z * 60000.0, cam, fwd).is_empty());
    }

    #[test]
    fn occlusion_uses_the_second_markers_z() {
        let cam = Vec3::new(0.0, 0.0, 0.0);
        let sun = Vec3::new(0.0, 0.0, 100.0);
        // The cut at z = 10 is at x = 0, y = 0: under y = 5.
        let m2e = Vec3::new(0.0, 5.0, 10.0);
        // Window from M(0x2c).x = -1 to M(0x2d).z = 1 (its x is ignored).
        assert!(occluded(sun, cam, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(-50.0, 0.0, 1.0), m2e));
        assert!(occluded(sun, cam, Vec3::new(1.0, 0.0, 0.0), Vec3::new(50.0, 0.0, -1.0), m2e));
        assert!(!occluded(sun, cam, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, -2.0), m2e));
        // Above the marker: seen.
        assert!(!occluded(sun, cam, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, -5.0, 10.0)));
        assert!(occluded(Vec3::ZERO, cam, Vec3::ZERO, Vec3::ZERO, m2e));
    }

    #[test]
    fn the_fade_waits_for_a_check_then_ramps() {
        let mut s = FlareState { acc: 0.1, ..default() };
        let dt = 1.0 / 60.0;
        let mut n = 0;
        while s.target == 0.0 {
            s.update(dt, 0.2, 2.0, || true);
            n += 1;
        }
        assert_eq!(n, 6); // 0.1 + 6/60 >= 0.2
        assert!((s.intensity - dt * 2.0).abs() < 1e-6);
        for _ in 0..40 {
            s.update(dt, 0.2, 2.0, || true);
        }
        assert_eq!(s.intensity, 1.0);
        // Hidden at the next check: it ramps back down.
        let mut checks = 0;
        for _ in 0..12 {
            s.update(dt, 0.2, 2.0, || {
                checks += 1;
                false
            });
        }
        assert_eq!(checks, 1);
        assert!(s.intensity < 1.0);
    }

    #[test]
    fn two_draws_set_the_first_check() {
        let (x1, r1) = lcg(1);
        assert_eq!(x1, 0x41c6_4e6d_u32.wrapping_add(0x3039));
        assert_eq!(r1, (x1 >> 16) & 0x7fff);
        let (acc, x) = initial_acc(1, 0.2);
        let (x2, r2) = lcg(x1);
        assert_eq!(x, x2);
        assert!((acc - r2 as f32 * 0.2 / 32767.0).abs() < 1e-9);
        assert!((0.0..=0.2).contains(&acc));
    }

    #[test]
    fn the_sun_needs_a_non_zero_column() {
        use ksps_formats::beachdata::{Beach, Field};
        let mut fields = vec![Field::Float(0.0); 40];
        let row = |fields: Vec<Field>| BeachRow { index: Some(9), row: Some(Beach { fields }) };
        assert_eq!(sun_point(&row(fields.clone())), None);
        fields[37] = Field::Float(3.0);
        assert_eq!(sun_point(&row(fields)), Some(Vec3::new(0.0, 3.0, 0.0)));
    }
}
