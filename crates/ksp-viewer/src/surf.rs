//! A surfboard you can ride on the recovered wave.
//!
//! The board lives in the wave's own coordinates rather than world space: `x`
//! along the crest and `row` up and down the face. That is how surfing works —
//! you trim along the wave and climb or drop on its face — and it avoids
//! having to invert the surface, which is parametric in exactly those two
//! things.
//!
//! # What this is and is not
//!
//! The wave underneath is recovered from the game. **This is not**: nothing in
//! the binary has been read for board handling yet, so the numbers here are a
//! playable first pass, chosen to feel reasonable rather than to match the
//! original. They are gathered in [`Handling`] so they are easy to find and
//! replace once the real physics is recovered.

use bevy::prelude::*;

use crate::wave::WaveSample;

/// How much larger than life to draw the board.
///
/// A board is about 2 units long against a wave 210 units wide, which is the
/// true ratio and nearly invisible. Drawn oversized until the camera work
/// makes true scale readable.
pub const BOARD_SCALE: f32 = 3.0;

/// Marks the board.
#[derive(Component)]
pub struct Board;

/// How the board handles. **Invented, not recovered** — see the module docs.
#[derive(Resource, Clone, Copy)]
pub struct Handling {
    /// Crest-direction acceleration from steering, units/s².
    pub drive: f32,
    /// How hard gravity pulls the board down the face.
    pub gravity: f32,
    /// Speed lost per second to drag, as a fraction.
    pub drag: f32,
    /// How fast the rider can climb or drop the face, rows/s.
    pub carve: f32,
    /// Largest speed along the crest.
    pub top_speed: f32,
}

impl Default for Handling {
    fn default() -> Self {
        Handling {
            drive: 22.0,
            gravity: 18.0,
            drag: 0.9,
            carve: 2.2,
            top_speed: 42.0,
        }
    }
}

/// Where the board is and how it is moving, in wave coordinates.
#[derive(Resource, Clone, Copy)]
pub struct Surfer {
    /// Position along the crest.
    pub x: f32,
    /// Position across the face, as a fractional grid row.
    pub row: f32,
    /// Speed along the crest.
    pub speed: f32,
    /// Which way the board points along the crest: +1 or -1.
    pub facing: f32,
    /// Smoothed world transform, so the board does not jitter on the mesh.
    pub up: Vec3,
}

impl Surfer {
    /// Start partway up the face, where the wave is steep enough to ride.
    pub fn new(x: f32, rows: f32) -> Surfer {
        Surfer {
            x,
            row: rows * 0.62,
            speed: 0.0,
            facing: -1.0,
            up: Vec3::Y,
        }
    }
}

/// Build a simple board: a pointed, slightly rockered outline.
///
/// Generated rather than loaded, so a playable prototype does not wait on the
/// surfer and board meshes being wired up. It is a stand-in and looks like
/// one.
pub fn board_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    const LEN: f32 = 2.1;
    const WIDE: f32 = 0.52;
    const SEGS: usize = 14;

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Outline: widest just behind the middle, pointed at both ends, with a
    // little rocker lifting nose and tail.
    for i in 0..=SEGS {
        let t = i as f32 / SEGS as f32;
        let along = (t - 0.5) * LEN;
        let taper = (1.0 - (2.0 * (t - 0.45)).abs().powf(1.7)).max(0.0);
        let half = WIDE * 0.5 * taper;
        let rocker = ((t - 0.5) * 2.0).powi(2) * 0.10;
        for side in [-1.0f32, 1.0] {
            positions.push([side * half, rocker, along]);
            normals.push([0.0, 1.0, 0.0]);
        }
    }
    for i in 0..SEGS {
        let a = (i * 2) as u32;
        indices.extend_from_slice(&[a, a + 1, a + 3, a, a + 3, a + 2]);
        // and the underside, so it reads from below too
        indices.extend_from_slice(&[a, a + 3, a + 1, a, a + 2, a + 3]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// Advance the board and place it on the wave.
///
/// The one piece of real physics is that **gravity acts along the face**: the
/// steeper the water under the board, the harder it is pulled down the wave,
/// which is what makes dropping in accelerate you. The slope comes from the
/// recovered surface, so that part follows the wave even though the handling
/// constants do not.
pub fn drive(
    surfer: &mut Surfer,
    handling: &Handling,
    sample: &WaveSample,
    steer: f32,
    climb: f32,
    dt: f32,
) {
    let rows = sample.rows();

    // Climb or drop the face under rider control.
    surfer.row = (surfer.row + climb * handling.carve * dt).clamp(0.6, rows - 0.6);

    // Gravity along the crest, from the slope the wave actually has here.
    let ahead = sample.at(surfer.x + 2.0, surfer.row);
    let behind = sample.at(surfer.x - 2.0, surfer.row);
    let here = sample.at(surfer.x, surfer.row);
    let fall = (behind.y - ahead.y) / 4.0;

    surfer.speed += (steer * handling.drive + fall * handling.gravity) * dt;
    surfer.speed -= surfer.speed * handling.drag * dt;
    surfer.speed = surfer.speed.clamp(-handling.top_speed, handling.top_speed);
    if surfer.speed.abs() > 1.0 {
        surfer.facing = surfer.speed.signum();
    }

    surfer.x += surfer.speed * dt;

    // Stay on the wave: run off either end and you come back on at the other.
    let (b4, b8) = (
        sample.surface.index_to_x.eval(0.0),
        sample.surface.index_to_x.eval((sample.surface.x_samples - 1) as f32),
    );
    if surfer.x < b4 {
        surfer.x = b8;
    } else if surfer.x > b8 {
        surfer.x = b4;
    }

    // Kept for the camera, which wants a steady up rather than one that
    // pitches with every contact point.
    let n = sample.normal(surfer.x, surfer.row);
    surfer.up = surfer.up.lerp(n, (dt * 8.0).min(1.0)).normalize_or(Vec3::Y);
    let _ = here;
}

/// Half the board's length, in the crest direction, for the contact points.
const HALF_LEN: f32 = 1.05 * BOARD_SCALE;

/// How close to the water counts as being on it, `_DAT_0068402c`.
///
/// One of the few rider-side numbers recovered so far: `FUN_005b6230`
/// computes a point's height above the wave and sets a contact flag when it
/// falls below this.
pub const CONTACT_HEIGHT: f32 = 0.2;

/// The board's world transform, from its wave coordinates.
pub fn transform(surfer: &Surfer, sample: &WaveSample) -> Transform {
    // Three contact points -- nose, middle, tail -- each put on the water,
    // and the board laid through them. `FUN_005acd90` does exactly this with
    // the board's three points, which is the engine's own account of how a
    // board meets the wave: a single point and a surface normal cannot show
    // the nose lifting over a steepening face or the tail dropping into a
    // trough, and that difference is most of how a board reads.
    let nose_x = surfer.x + surfer.facing * HALF_LEN;
    let tail_x = surfer.x - surfer.facing * HALF_LEN;
    let nose = sample.at(nose_x, surfer.row);
    let tail = sample.at(tail_x, surfer.row);
    let mid = sample.at(surfer.x, surfer.row);

    // Along the board: nose minus tail, so it pitches with the water under it.
    let along = (nose - tail).normalize_or(Vec3::new(surfer.facing, 0.0, 0.0));
    // Across it: from the surface, so it banks with the face.
    let across = sample.at(surfer.x, surfer.row + 0.4) - sample.at(surfer.x, surfer.row - 0.4);
    let up = along.cross(across).normalize_or(Vec3::Y);
    let up = if up.y < 0.0 { -up } else { up };
    let right = up.cross(along).normalize_or(Vec3::Z);

    // Sit the board on the mean of its contact points rather than on its
    // middle, so a board spanning a crest rides it instead of cutting in.
    let seat = (nose + tail + mid) / 3.0;
    Transform {
        translation: seat + up * CONTACT_HEIGHT,
        rotation: Quat::from_mat3(&Mat3::from_cols(right, up, along)),
        scale: Vec3::splat(BOARD_SCALE),
    }
}
