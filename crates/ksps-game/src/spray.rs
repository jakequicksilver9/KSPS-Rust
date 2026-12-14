//! The spray a board throws, as the engine draws it.
//!
//! `FUN_005b0640` loads the effect textures by name, and the two this module
//! needs are in every beach's stash as `FX_BSPRAY_P.DDS` (the particle) and
//! `FX_BSPRAY_G.DDS` (the sheet). `FUN_005af3d0`, called from
//! `FUN_005ae1f0` with effect type 4 and a rate of `DAT_00948f70` = 0.3,
//! walks a twenty-five entry ring of board-rail samples that `FUN_005aedf0`
//! fills, and for each consecutive pair whose height is at or above -2 it
//! both emits particles and draws a **sheet**: a strip of up to sixty-four
//! segments, textured with `fx_bspray_g`, whose u advances by 0.1 per unit of
//! length, with render flags 0x1011.
//!
//! The sheet is what reads as spray in motion, so it is what this builds. The
//! particle emitter's template (type 4) is sizes 0.1, 0.05 and 0.2, colour
//! `0xffffffff` fading to `0x00ffffff`, count 15, with velocity `-(0.3 * v)`;
//! that is recorded here and not yet built, because a particle system is a
//! larger piece of machinery than a ribbon and the ribbon carries most of the
//! look.
//!
//! What is **not** reproduced: the engine samples the board's rail, left and
//! right, and splines the result through `FUN_005c2250`. This samples the
//! board's own position instead, which is the centre line rather than a rail,
//! so the sheet is narrower than the original's and does not widen through a
//! carve the way a rail-sampled one would.

use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::asset::RenderAssetUsages;

/// How many segments the sheet keeps. `FUN_005af3d0` draws up to sixty-four.
pub const SEGMENTS: usize = 64;

/// How often a sample is taken, in seconds. The engine's period is
/// `1 / [obj+0x10]`; the rate its caller passes for board spray is
/// `DAT_00948f70` = 0.3, which is used here as the sample interval.
pub const SAMPLE_SECONDS: f32 = 0.3 / 10.0;

/// How fast u advances along the sheet, per unit of length. 0.1 in
/// `FUN_005af3d0`.
pub const U_PER_UNIT: f32 = 0.1;

/// How far the sheet stands off the water, along the surface normal.
/// `DAT_00683ef4` = 0.1, which the trail ribbon uses for the same purpose.
pub const LIFT: f32 = 0.1;

/// How wide the sheet is, in units.
///
/// **Invented.** The engine takes the board's left and right rail points and
/// the width follows from them; this samples the centre line and has to pick
/// a width. Half a board's width either side is the nearest honest guess.
pub const HALF_WIDTH: f32 = 0.45;

/// Below this height above the water a pair of samples is skipped, as
/// `FUN_005af3d0` skips any whose height is under -2.
pub const LOWEST: f32 = -2.0;

/// One sample of where the board has been.
#[derive(Clone, Copy)]
struct Sample {
    at: Vec3,
    across: Vec3,
    up: Vec3,
    /// Distance along the path when it was taken, for the u coordinate.
    run: f32,
    /// How long ago it was taken, which fades it out.
    age: f32,
}

/// The board's recent path, and the mesh drawn from it.
#[derive(Resource)]
pub struct Spray {
    samples: Vec<Sample>,
    since: f32,
    run: f32,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
}

/// Marks the entity the sheet is drawn on.
#[derive(Component)]
pub struct SpraySheet;

impl Spray {
    pub fn new(mesh: Handle<Mesh>, material: Handle<StandardMaterial>) -> Self {
        Spray {
            samples: Vec::with_capacity(SEGMENTS + 1),
            since: 0.0,
            run: 0.0,
            mesh,
            material,
        }
    }

    /// Take a sample if enough time has passed, and age the rest.
    ///
    /// `fade` is how long a segment lasts; the engine takes a segment's alpha
    /// from its age, so the oldest end of the sheet is transparent.
    pub fn follow(&mut self, at: Vec3, along: Vec3, up: Vec3, dt: f32, fade: f32) {
        for s in &mut self.samples {
            s.age += dt;
        }
        self.samples.retain(|s| s.age < fade);
        self.since += dt;
        if self.since < SAMPLE_SECONDS {
            return;
        }
        self.since = 0.0;
        if let Some(last) = self.samples.last() {
            self.run += at.distance(last.at);
        }
        let across = up.cross(along).normalize_or(Vec3::Z);
        self.samples.push(Sample {
            at,
            across,
            up,
            run: self.run,
            age: 0.0,
        });
        if self.samples.len() > SEGMENTS {
            self.samples.remove(0);
        }
    }

    /// The sheet as a strip: two vertices per sample, u by distance along the
    /// path and alpha by age.
    pub fn sheet(&self, fade: f32) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut normals: Vec<[f32; 3]> = Vec::new();
        let mut uvs: Vec<[f32; 2]> = Vec::new();
        let mut colours: Vec<[f32; 4]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();

        for s in &self.samples {
            let lift = s.up * LIFT;
            let l = s.at - s.across * HALF_WIDTH + lift;
            let r = s.at + s.across * HALF_WIDTH + lift;
            let u = s.run * U_PER_UNIT;
            // Oldest is faintest, which is what taking alpha from the age
            // does.
            let a = (1.0 - (s.age / fade.max(1e-3))).clamp(0.0, 1.0);
            positions.push(l.into());
            positions.push(r.into());
            normals.push(s.up.into());
            normals.push(s.up.into());
            uvs.push([u, 0.0]);
            uvs.push([u, 1.0]);
            colours.push([1.0, 1.0, 1.0, a]);
            colours.push([1.0, 1.0, 1.0, a]);
        }
        for i in 1..self.samples.len() {
            let b = ((i - 1) * 2) as u32;
            indices.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
        }

        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
        mesh.insert_indices(Indices::U32(indices));
        mesh
    }

    /// Whether there is anything to draw. One sample is not a strip.
    pub fn drawable(&self) -> bool {
        self.samples.len() > 1
    }

    /// Forget the path, for when a ride ends and the rider is placed anew.
    pub fn clear(&mut self) {
        self.samples.clear();
        self.run = 0.0;
        self.since = 0.0;
    }

    /// Whether this sample height is one the engine would draw.
    pub fn rides_high_enough(height_above_water: f32) -> bool {
        height_above_water >= LOWEST
    }
}
