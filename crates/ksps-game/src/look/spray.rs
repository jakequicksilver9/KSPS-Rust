//! Spray look: the board's spray sheet, its burst particles and the wake
//! (VISUALS.md sections 2 and 3).
//! Values set by eye carry `// TUNED:` comments.
//!
//! The engine keeps two 25-entry rings of rail history (one per rail), one
//! entry a frame. An entry is the rail point, a spray velocity
//! `(side + up) * strength`, and an age. The sheet draws each entry as three
//! bands along the arc
//!
//! ```text
//! p(t) = base + (1 - m) * vel * t + (0, -30 * (1 - m) * t^2, 0)
//! ```
//!
//! with `t = b * age / 3` and `m = max(i / 25, age / 0.65)`, `i` counting back
//! from the newest entry; consecutive entries are joined into quads. The
//! strength is `clamp(5000 * w / dt, 2, 20)` with `w = 1 - dot` of the
//! horizontal heading before and now (0 if the dot is not positive), only on
//! the rail whose flattened side points along `H`, last update's water-relative
//! velocity (VISUALS 2.2: `side . Hn > 0`; the other rail idles at 2; it changes at most 2 a frame (the
//! account says "rate-limits the strength by 2 per frame"; its 10 a second
//! decay is of the trick boost, not of the strength). Entries with
//! `|vel|^2 <= 12` (strength under 2.45) stay flat on the rail, a sheet of no
//! width: that is what a straight ride draws.
//!
//! Not reproduced: the trick multipliers (they need the input channels
//! 0xd1/0xce/0xd0, which the viewer's engine session does not expose to the
//! look), and the alternate spray and launch records.
//!
//! The rail points are the board's own lateral axis at a half-width; the
//! engine takes its rails from the board frame the same way. The heading is
//! the board's own length axis, flattened. (The first version read the
//! engine rider's velocity: that snakes up and down the face by 16 m/s even
//! on a straight ride and sprayed at the cap throughout.)
//!
//! Not in VISUALS.md, so not invented here: which two vectors the engine's
//! `w` is taken from (board axis or velocity), what `[esp+0x30]` is (the
//! vector the side is tested against: here the heading's turn direction), the
//! boost-decay rule, the strength the emitter holds when idle (here the
//! floor), and any gate on rider state (here: standing on the water). The
//! clamp [2, 20] saturates at a turn of 0.7 degrees a step (42 degrees a
//! second): steadier carves than that all spray at the cap.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::VecDeque;

use crate::game_types;

pub struct SprayLookPlugin;

impl Plugin for SprayLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, |_: Commands| {}).add_systems(
            PostUpdate,
            (load, drive)
                .chain()
                .after(bevy::transform::TransformSystems::Propagate),
        );
    }
}

/// Ring length (`FUN_005aedf0`).
const RING: usize = 25;
/// Lifetime of an entry, seconds (`0x683f3c`).
const LIFE: f32 = 0.65;
/// Strength bounds (`DAT_948f60/64`) and the `5000` of `k * 0.025`.
const STRENGTH_MIN: f32 = 2.0;
const STRENGTH_MAX: f32 = 20.0;
const STRENGTH_K: f32 = 5000.0;
/// Rate limit of the strength per frame.
const RISE_PER_FRAME: f32 = 2.0;
/// The game's step.
const STEP: f32 = 1.0 / 60.0;
/// Entries at or under this squared speed stay flat on the rail.
const FLAT_SPEED_SQ: f32 = 12.0;
/// Half the board's width: where the rail points sit off the board's centre.
const RAIL_HALF: f32 = 0.26; // TUNED: the board mesh is 0.52 wide.
/// Type-4 burst particles: count per emission, sizes, life.
/// OWNER: the spray rises 20% lower than the engine's (2026-12-12). The rise
/// goes with the square of the upward speed, so that speed is scaled by
/// sqrt(0.8).
const HEIGHT_SCALE: f32 = 0.894_427_2;
const BURST_COUNT: usize = 15;
const BURST_SIZE: (f32, f32) = (0.1, 0.2);
const BURST_LIFE: f32 = 0.5;
/// The particle's velocity is this much of the entry's.
const BURST_VEL: f32 = 0.3;
/// Wake: records, spacing and life.
const WAKE_RECORDS: usize = 30;
const WAKE_STEP: f32 = 1.0 / 30.0;
const WAKE_LIFE: f32 = 1.0;
const WAKE_LIFT: f32 = 0.1;

#[derive(Clone, Copy)]
struct Entry {
    base: Vec3,
    vel: Vec3,
    age: f32,
}

#[derive(Clone, Copy)]
struct Wake {
    left: Vec3,
    right: Vec3,
    age: f32,
}

#[derive(Clone, Copy)]
struct Burst {
    at: Vec3,
    vel: Vec3,
    age: f32,
}

#[derive(Resource)]
struct SprayState {
    sheet: Handle<Mesh>,
    bursts: Handle<Mesh>,
    wake: Handle<Mesh>,
    rings: [VecDeque<Entry>; 2],
    strength: [f32; 2],
    heading: Option<Vec2>,
    prev_rel: Vec3,
    last_vel: Vec3,
    last_pos: Option<Vec3>,
    step_clock: f32,
    records: VecDeque<Wake>,
    wake_clock: f32,
    wake_index: u32,
    particles: Vec<Burst>,
    seed: u32,
}

impl SprayState {
    fn rand(&mut self) -> f32 {
        // xorshift32
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

fn empty_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
}

/// Build the three meshes and materials once the stash index exists.
/// Drop the spray's state, so the next beach builds its own (the pause
/// menu's beach switch; the entities are the switch's to despawn).
pub fn forget(world: &mut World) {
    world.remove_resource::<SprayState>();
}

fn load(
    old: Query<Entity, With<crate::spray::SpraySheet>>,
    index: Option<ResMut<crate::viewer_types::AssetIndex>>,
    state: Option<Res<SprayState>>,
    beach_gen: Option<Res<crate::viewer_types::BeachGen>>,
    row: Option<Res<crate::viewer_types::BeachRow>>,
    mut done: Local<bool>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if beach_gen.is_some_and(|g| g.is_changed()) {
        *done = false;
    }
    if *done || state.is_some() {
        return;
    }
    let Some(mut index) = index else { return };
    *done = true;
    // The old centre-line sheet is replaced by this.
    for e in &old {
        commands.entity(e).despawn();
    }
    let mut texture = |name: &str| {
        index
            .0
            .resolve(name)
            .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
            .map(|image| images.add(image))
    };
    let (g, p, t) = (texture("FX_BSPRAY_G"), texture("FX_BSPRAY_P"), texture("FX_TRAIL"));
    let mut make = |texture: Option<Handle<Image>>, mode: AlphaMode, mesh: &mut Handle<Mesh>| {
        *mesh = meshes.add(empty_mesh());
        if texture.is_none() {
            return;
        }
        let material = materials.add(StandardMaterial {
            base_color_texture: texture,
            alpha_mode: mode,
            unlit: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        });
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            Visibility::Inherited,
            bevy::camera::visibility::NoFrustumCulling,
            Name::new("spray"),
            crate::viewer_types::BeachOwned,
        ));
    };
    let (mut sheet, mut bursts, mut wake) = (Handle::default(), Handle::default(), Handle::default());
    make(g, AlphaMode::Add, &mut sheet);
    make(p, AlphaMode::Add, &mut bursts);
    make(t, wake_blend(row.and_then(|r| r.index)), &mut wake);
    commands.insert_resource(SprayState {
        sheet,
        bursts,
        wake,
        rings: [VecDeque::new(), VecDeque::new()],
        strength: [STRENGTH_MIN; 2],
        heading: None,
        prev_rel: Vec3::ZERO,
        last_vel: Vec3::ZERO,
        last_pos: None,
        step_clock: 0.0,
        records: VecDeque::new(),
        wake_clock: 0.0,
        wake_index: 0,
        particles: Vec::new(),
        seed: 0x2545_f491,
    });
}

/// The wake's blend (LOOK_COLUMNS.md 5, `0x5ae2c2`): material `+0x38 =
/// (row != 22) + 2`. Mode 2 on row 22 is SRCALPHA / INVSRCALPHA, a white
/// trail that covers what is under it; mode 3 elsewhere is SRCALPHA / ONE,
/// additive. Neither writes depth (nor does Bevy's blend or add).
pub fn wake_blend(row: Option<u32>) -> AlphaMode {
    if row == Some(22) { AlphaMode::Blend } else { AlphaMode::Add }
}

/// The game blends gamma-space values; Bevy blends in linear light.
fn lin(v: f32) -> f32 {
    v.powf(2.2)
}

#[allow(clippy::too_many_arguments)]
fn drive(
    state: Option<ResMut<SprayState>>,
    time: Res<Time>,
    board: Query<(&GlobalTransform, &Visibility), With<game_types::Board>>,
    cam: Query<&GlobalTransform, With<Camera3d>>,
    engine: Option<NonSend<crate::engine_res::Engine>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut s) = state else { return };
    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.1);

    // Age everything.
    for r in &mut s.rings {
        for e in r.iter_mut() {
            e.age += dt;
        }
        while r.back().is_some_and(|e| e.age > LIFE) {
            r.pop_back();
        }
    }
    for r in &mut s.records {
        r.age += dt;
    }
    while s.records.back().is_some_and(|r| r.age > WAKE_LIFE) {
        s.records.pop_back();
    }
    for p in &mut s.particles {
        p.age += dt;
        p.at += p.vel * dt;
        p.vel.y -= 30.0 * dt; // TUNED: the sheet's own drop, as g.
    }
    s.particles.retain(|p| p.age < BURST_LIFE);

    let mut riding = false;
    if let Some((gt, vis)) = board.iter().next() {
        let (_, rot, pos) = gt.to_scale_rotation_translation();
        // The board mesh's width is its local Z (length X); the engine's
        // board frame is the same turned a quarter.
        let lateral = (rot * Vec3::Z).normalize_or_zero();
        let up = (rot * Vec3::Y).normalize_or(Vec3::Y);
        let (vel, airborne, rel) = match engine.as_ref() {
            Some(e) => {
                let r = e.session.rider();
                // Standing on the board, on the water; not prone, not falling.
                // State 4 is the get-up after a wipe-out: the table calls it
                // "riding", but the recordings show it prone (and the shadow
                // pass skips it, VISUALS.md 6). No spray while climbing back on.
                let up_on_water = game_types::Rider { state: r.state as u8, frames: 0 }.can_turn() && r.state != 4;
                // `A` of VISUALS 2.2: the body momentum (mass 1) less the water
                // velocity `P+0xd54`.
                let water = r.raw_player.get(0xd54..0xd60).map_or(Vec3::ZERO, |b| {
                    let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
                    Vec3::new(f(0), f(4), f(8))
                });
                (Vec3::from(r.velocity), r.airborne || !up_on_water, Vec3::from(r.momentum) - water)
            }
            None => {
                let v = s.last_pos.map_or(Vec3::ZERO, |p| (pos - p) / dt);
                {
                    let v = if v.length_squared() > 1e-6 { v } else { s.last_vel };
                    (v, false, v)
                }
            }
        };
        s.last_pos = Some(pos);
        let speed_h = Vec2::new(vel.x, vel.z).length();
        riding = *vis != Visibility::Hidden && !airborne && speed_h > 1.0 && pos.y > -2.0;
        if riding {
            // The heading is the board's own, its length axis flattened. The
            // engine's velocity snakes up and down the face even on a straight
            // ride, and read as a heading it sprays at the cap all the time.
            let fwd = rot * Vec3::X;
            let head = Vec2::new(fwd.x, fwd.z).try_normalize().unwrap_or_else(|| Vec2::new(vel.x, vel.z) / speed_h);
            // The game steps at about 60 a second and `w`, a one-minus-cosine,
            // goes as the square of the step: measure the turn as it would be
            // over one 1/60 s step.
            let w = match s.heading {
                Some(prev) => {
                    let d = prev.dot(head).clamp(-1.0, 1.0);
                    if d > 0.0 {
                        let theta = d.acos() * (STEP / dt);
                        1.0 - theta.cos()
                    } else {
                        0.0
                    }
                }
                None => 0.0,
            };
            s.heading = Some(head);
            // `H`: last update's `A`, unit (3-D). The rail whose side points
            // along it is the one that throws water (VISUALS 2.2).
            let hn = s.prev_rel.normalize_or_zero();
            s.step_clock += dt;
            let mut steps = 0;
            while s.step_clock >= STEP && steps < 4 {
                s.step_clock -= STEP;
                steps += 1;
            }
            s.step_clock = s.step_clock.min(STEP);
            for _ in 0..steps {
                for (k, sign) in [(0usize, -1.0f32), (1, 1.0)] {
                    let side = lateral * sign;
                    // The rail on the outside of the turn throws the water: the
                    // board's push on the water is away from the turn's centre.
                    // The board's lateral axis flattened into its plane.
                    let flat_side = (side - up * side.dot(up)).normalize_or_zero();
                    let target = if flat_side.dot(hn) > 0.0 {
                        (STRENGTH_K * w / STEP).clamp(STRENGTH_MIN, STRENGTH_MAX)
                    } else {
                        STRENGTH_MIN
                    };
                    let prev = s.strength[k];
                    // FUN_005b4db0 limits the change to 2 a frame; read both ways.
                    s.strength[k] = prev + (target - prev).clamp(-RISE_PER_FRAME, RISE_PER_FRAME);
                }
                for (k, sign) in [(0usize, -1.0f32), (1, 1.0)] {
                    let st = s.strength[k];
                    let other = s.strength[1 - k];
                    // When both rails are over the floor only the stronger sprays.
                    let st = if st > STRENGTH_MIN && other > STRENGTH_MIN && st < other { STRENGTH_MIN } else { st };
                    let side = lateral * sign;
                    let raw = (side + Vec3::Y) * st;
                    let entry = Entry {
                        base: pos + side * RAIL_HALF,
                        vel: Vec3::new(raw.x, raw.y * HEIGHT_SCALE, raw.z),
                        age: 0.0,
                    };
                    s.rings[k].push_front(entry);
                    if s.rings[k].len() > RING {
                        s.rings[k].pop_back();
                    }
                    if raw.length_squared() > FLAT_SPEED_SQ {
                        for _ in 0..BURST_COUNT {
                            let (r, q) = (s.rand(), s.rand());
                            let t = LIFE * (0.2 + 0.8 * r);
                            let at = entry.base + entry.vel * t * 0.5 + Vec3::new(0.0, -30.0 * 0.25 * t * t, 0.0);
                            s.particles.push(Burst {
                                at,
                                vel: entry.vel * BURST_VEL * (0.5 + q),
                                age: 0.0,
                            });
                        }
                    }
                }
            }
            // Wake records.
            s.wake_clock += dt;
            if s.wake_clock >= WAKE_STEP {
                s.wake_clock %= WAKE_STEP;
                s.wake_index = s.wake_index.wrapping_add(1);
                let lift = up * WAKE_LIFT;
                s.records.push_front(Wake {
                    left: pos - lateral * RAIL_HALF + lift,
                    right: pos + lateral * RAIL_HALF + lift,
                    age: 0.0,
                });
                if s.records.len() > WAKE_RECORDS {
                    s.records.pop_back();
                }
            }
        } else {
            // Off the board (wiped out, prone, in the air) the emitter is idle:
            // it must not resume at the last turn's strength on the next stand-up.
            s.heading = None;
            s.strength = [STRENGTH_MIN; 2];
        }
        if riding {
            s.prev_rel = rel;
        }
        s.last_vel = vel;
    }
    let _ = riding;

    // Sheet mesh.
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let shade = lin(0xDE as f32 / 255.0);
    for ring in &s.rings {
        let first = pos.len() as u32;
        let mut run = 0.0f32;
        let mut prev: Option<Vec3> = None;
        let mut rows = 0u32;
        for (i, e) in ring.iter().enumerate() {
            if let Some(p) = prev {
                run += p.distance(e.base);
            }
            prev = Some(e.base);
            let m = (i as f32 / RING as f32).max(e.age / LIFE).min(1.0);
            let flat = Vec3::new(e.vel.x, e.vel.y / HEIGHT_SCALE, e.vel.z).length_squared() <= FLAT_SPEED_SQ;
            let alpha = 1.0 - 0.25 * (e.age / LIFE).min(1.0);
            for b in 0..4 {
                let t = b as f32 * e.age / 3.0;
                let p = if flat {
                    e.base
                } else {
                    e.base + (1.0 - m) * e.vel * t + Vec3::new(0.0, -30.0 * (1.0 - m) * t * t, 0.0)
                };
                pos.push(p.into());
                uv.push([run * 0.1, b as f32 / 3.0]); // TUNED: the account has (band/3, run*0.1); the texture's streaks read along the ring this way round.
                col.push([shade, shade, shade, alpha]);
            }
            rows += 1;
        }
        for r in 0..rows.saturating_sub(1) {
            for b in 0..3u32 {
                let a = first + r * 4 + b;
                let c = first + (r + 1) * 4 + b;
                idx.extend_from_slice(&[a, a + 1, c, c, a + 1, c + 1]);
            }
        }
    }
    set(&mut meshes, &s.sheet, pos, uv, col, idx);

    // Burst particles: camera-facing quads.
    let (right, upc) = cam
        .iter()
        .next()
        .map_or((Vec3::X, Vec3::Y), |c| (c.right().as_vec3(), c.up().as_vec3()));
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for p in &s.particles {
        let f = p.age / BURST_LIFE;
        let size = BURST_SIZE.0 + (BURST_SIZE.1 - BURST_SIZE.0) * f;
        let n = pos.len() as u32;
        for (dx, dy, u, v) in [(-1.0, -1.0, 0.0, 1.0), (1.0, -1.0, 1.0, 1.0), (1.0, 1.0, 1.0, 0.0), (-1.0, 1.0, 0.0, 0.0)] {
            pos.push((p.at + right * dx * size + upc * dy * size).into());
            uv.push([u, v]);
            col.push([1.0, 1.0, 1.0, 1.0 - f]);
        }
        idx.extend_from_slice(&[n, n + 1, n + 2, n, n + 2, n + 3]);
    }
    set(&mut meshes, &s.bursts, pos, uv, col, idx);

    // Wake ribbon.
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let n = s.records.len();
    for (i, r) in s.records.iter().enumerate() {
        let a = (1.0 - r.age / WAKE_LIFE).min(1.0 - i as f32 / WAKE_RECORDS as f32).clamp(0.0, 1.0);
        let k = s.wake_index.wrapping_sub(i as u32);
        let v = (k % 20) as f32 / 20.0;
        pos.push(r.left.into());
        pos.push(r.right.into());
        uv.push([0.0, v]);
        uv.push([1.0, v]);
        col.push([1.0, 1.0, 1.0, a]);
        col.push([1.0, 1.0, 1.0, a]);
    }
    for i in 0..n.saturating_sub(1) as u32 {
        let a = i * 2;
        idx.extend_from_slice(&[a, a + 1, a + 2, a + 2, a + 1, a + 3]);
    }
    set(&mut meshes, &s.wake, pos, uv, col, idx);
}

fn set(
    meshes: &mut Assets<Mesh>,
    handle: &Handle<Mesh>,
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
) {
    let Some(mut m) = meshes.get_mut(handle) else { return };
    // An empty mesh warns every frame: keep one degenerate triangle.
    let (pos, uv, col, idx) = if pos.is_empty() {
        (vec![[0.0; 3]; 3], vec![[0.0; 2]; 3], vec![[0.0; 4]; 3], vec![0, 1, 2])
    } else {
        (pos, uv, col, idx)
    };
    let normals = vec![[0.0f32, 1.0, 0.0]; pos.len()];
    *m = empty_mesh()
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T34a: alpha-blended on row 22 (mode 2), additive elsewhere (mode 3).
    #[test]
    fn the_wake_blends_on_row_22_only() {
        assert_eq!(wake_blend(Some(22)), AlphaMode::Blend);
        for row in [Some(0), Some(9), Some(21), Some(23), None] {
            assert_eq!(wake_blend(row), AlphaMode::Add);
        }
    }

    #[test]
    fn the_floor_strength_draws_flat_and_throws_no_burst() {
        // (side + up) * 2 has a squared length of 8, under the 12 the sheet
        // and the bursts need: a straight ride shows nothing.
        let v = (Vec3::X + Vec3::Y) * STRENGTH_MIN;
        assert!(v.length_squared() <= FLAT_SPEED_SQ);
        let v = (Vec3::X + Vec3::Y) * 2.5;
        assert!(v.length_squared() > FLAT_SPEED_SQ);
    }
}
