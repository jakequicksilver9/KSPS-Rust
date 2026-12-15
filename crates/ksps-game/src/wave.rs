//! Drawing the `.WAVE` control grid.
//!
//! The grid is 15 by 15 control points straddling the water line, so it draws
//! as a plain triangulated sheet: 14 by 14 cells, two triangles each, 392 in
//! all. Everything geometric here comes from the file. Two things do not, and
//! both are flagged where they happen: the surface colour, because no texture
//! mapping for the wave has been recovered yet, and the double-sided material,
//! because a one-sided sheet vanishes from half the orbit and reads as a bug.
//!
//! The per-point `tint` is real data and is used as authored, on the reading
//! that 128 means unity (see `ksps_formats::wave`). Since the fourth component
//! is 128 everywhere, only the first three carry anything, and over most of
//! every grid they are 128 as well — so the tinted view is mostly flat, with
//! the authored variation showing through where there is any.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use ksps_formats::breakfile::{BreakScript, Lcg, Mode};
use ksps_formats::wave::Wave;
use ksps_formats::spline::Spline;
use ksps_formats::wavemode::{
    ModeCurve, Oscillators, Ripple, Stage, Surface, WavePhase, WaveVelocity,
};

/// Marks a spawned wave surface, and which of the two views it is.
#[derive(Component)]
pub struct WaveSurface {
    /// True for the region-id view, false for the tinted-water one.
    pub regions: bool,
}

/// Marks the overlay text that reports the break timeline.
#[derive(Component)]
pub struct TimelineText;

/// Marks the marker-plane overlay: the fitted marker-1 path and the marker 2
/// and 3 positions.
#[derive(Component)]
pub struct MarkerOverlay;

/// What was drawn, for the status line.
pub struct WaveInfo {
    pub beach: String,
    pub grid: String,
    /// The wave's life in seconds, from the `.BEACH` row.
    pub life: f32,
    /// The part of the grid the wave actually occupies. Framing on the full
    /// extent shows a flat sheet; framing on this shows a wave.
    pub active_min: Vec3,
    pub active_max: Vec3,
    /// The `WAVEDATA.DAT` record this beach names, which carries the surface
    /// oscillators' amplitudes and rates.
    pub wavedata: String,
    pub scale: f32,
    pub duration: f32,
    pub triangles: usize,
    pub height: f32,
    pub min: Vec3,
    pub max: Vec3,
    /// The `.BREAK` this wave uses, if the stash has it.
    pub script: Option<BreakScript>,
    pub script_name: String,
    /// The board, which is spawned with the wave but given its mesh later:
    /// the board's textures are named per rider, and the rider is not known
    /// until the beach's demo has been read.
    pub board: Option<Entity>,
    /// Where the older rider model starts (crest position, rows), when the
    /// beach has a warped wave; the viewer inserts its `Surfer` from this.
    pub surfer_start: Option<(f32, f32)>,
}

/// The break timeline, rolled and running.
#[derive(Resource)]
pub struct Timeline {
    pub script: BreakScript,
    /// One roll per keyframe. `None` means that break was skipped.
    pub rolls: Vec<Option<Mode>>,
    pub seed: u32,
    pub clock: f32,
    /// The engine's wave phase accumulator, `DAT_00938758`.
    ///
    /// Not the clock. Both surface oscillators and the ripple read this, and
    /// the engine advances it at the **wave's velocity**, which eases up to
    /// the beach's `SpeedZ` — 10 or 12 on the beaches the shipped demos
    /// cover. Feeding the clock in instead, as this viewer used to, runs the
    /// water about eleven times too slowly and skips the ramp entirely.
    ///
    /// The shipped `.RPL` demos record this very quantity once per frame,
    /// which is how its rate was recovered; see `ksps_formats::replay`.
    pub phase: f32,
    pub span: f32,
    pub running: bool,
}

/// Seconds of wave clock per real second.
///
/// This is no longer a presentation choice. The engine advances its wave clock
/// by `DAT_0071c078` once per frame, and that delta is set to
/// `0x3c888889` — exactly **1/60** — so the clock runs in real seconds at a
/// fixed 60 Hz step. `.BREAK` keyframe times are the same seconds, unscaled:
/// `FUN_005bddf0` subtracts the clock from a keyframe time directly.
///
/// An earlier version ran at 12.0, chosen to make a whole timeline watchable
/// while the unit was unknown. That made everything run twelve times too fast.
pub const CLOCK_RATE: f32 = 1.0;

impl Timeline {
    pub fn new(script: BreakScript, _name: String, seed: u32) -> Timeline {
        let span = script
            .keyframes
            .last()
            .map_or(1.0, |k| k.time)
            .max(1.0);
        let mut rng = Lcg::new(seed);
        let rolls = script.roll(&mut rng);
        Timeline {
            script,
            rolls,
            seed,
            clock: 0.0,
            phase: 0.0,
            span,
            running: true,
        }
    }

    /// Re-roll every keyframe from a fresh seed, as starting a wave does.
    pub fn reroll(&mut self, seed: u32) {
        self.seed = seed;
        let mut rng = Lcg::new(seed);
        self.rolls = self.script.roll(&mut rng);
        self.clock = 0.0;
        self.phase = 0.0;
    }

    /// Step the clock and the phase accumulator by one frame.
    ///
    /// The phase moves at the wave's velocity for wherever the wave is in its
    /// life, which is the engine's own arithmetic
    /// ([`WaveVelocity`]). With no `WAVEDATA.DAT` record to read a speed from
    /// there is nothing recovered to use, so the phase tracks the clock —
    /// what this viewer did everywhere before the speed was known.
    pub fn advance(
        &mut self,
        dt: f32,
        life: f32,
        velocity: Option<WaveVelocity>,
        restart: bool,
    ) {
        self.clock += dt;
        // Run a little past the last keyframe, then start the wave again --
        // but not under a rider. Restarting sets the clock and the phase back
        // to zero, which moves the whole surface at once: the water's own
        // vertical rate at a fixed point measures 195 units a second through
        // one of these, 3.3 units of height in a sixtieth of a second,
        // against a ninetieth percentile of 4.35. A rider on it is flung or
        // buried. The restart is this viewer's own convenience and not
        // something the engine does under a rider, so it waits for him.
        if self.clock > self.span * 1.15 {
            if restart {
                self.clock = 0.0;
                self.phase = 0.0;
            } else {
                self.clock = self.span * 1.15;
            }
        }
        let rate = match velocity {
            Some(v) => v.at(wave_phase(self.clock, life)).0,
            None => 1.0,
        };
        self.phase += rate * dt;
    }

    /// Put the clock at `clock` with the phase accumulator where advancing a
    /// fresh wave to it would have left it. See [`phase_at`].
    pub fn seek(&mut self, clock: f32, life: f32, velocity: Option<WaveVelocity>) {
        self.clock = clock;
        self.phase = phase_at(clock, life, velocity);
    }

    /// The mode currently installed.
    ///
    /// `FUN_005bddf0` rolls the whole timeline at wave start and immediately
    /// schedules the **first** break, so a mode is installed from t = 0 — not
    /// only once the first keyframe is reached. Each later keyframe swaps
    /// which mode is installed; it does not start one from nothing.
    ///
    /// Returning `None` before the first keyframe was a real bug: the viewer
    /// skipped the breaking line entirely and the wave sat frozen for the
    /// first fifteen seconds of Jaws, with not even the ripple running.
    pub fn current(&self) -> Option<Mode> {
        self.script
            .mode_at(self.clock, &self.rolls)
            .or_else(|| self.rolls.iter().flatten().next().copied())
    }

    /// Where the stage machine is, on one continuous schedule.
    ///
    /// One break per keyframe, with stage 0 in between.
    ///
    /// `FUN_005beec0` advances `stage = (stage + 1) % 6`, and on the wrap to 0
    /// it re-runs the same mode after a second **only when `BreakLoop`
    /// (`DAT_006841f4`) is set — and that defaults to 0**. With it off the
    /// wrap moves the cursor to the next `.BREAK` keyframe
    /// (`FUN_005bd860`) and schedules stage 0 to last until that keyframe's
    /// time.
    ///
    /// So a wave breaks once per keyframe and sits in stage 0 the rest of the
    /// time, where the mode curve is gated off entirely. Bells' keyframes are
    /// twenty to sixty seconds apart and a break lasts 22.5 to 28 seconds,
    /// so most of a wave's life has no break in it at all.
    ///
    /// Measuring a ride against the previous version, which cycled on
    /// `RESCHEDULE_WAIT`, put a break in effect **100% of the time** and the
    /// installed mode changed under the rider every thirty to forty seconds
    /// -- six mode curves with spans from 78 to 193 units, so each change
    /// visibly redrew the whole wave. That is the `BreakLoop` debug path,
    /// which this had been modelling as if it shipped.
    pub fn stage_of(&self, mode: Mode) -> Stage {
        // The keyframe this break belongs to: the latest rolled one that has
        // already fired.
        let started = self
            .script
            .keyframes
            .iter()
            .zip(&self.rolls)
            .filter(|(f, r)| r.is_some() && f.time <= self.clock)
            .map(|(f, _)| f.time)
            .next_back()
            .unwrap_or(f32::MAX);
        ModeCurve::stage_from(mode, started, self.clock)
    }

    /// One line saying what the wave is doing right now.
    ///
    /// This used to print the whole rolled timeline, which was a debugging
    /// readout from before the geometry moved and told you nothing about what
    /// was on screen.
    pub fn report(&self) -> String {
        let mode = self.current();
        let stage = mode.map(|m| self.stage_of(m));
        let doing = match (mode, stage) {
            (Some(m), Some(s)) => match s.stage {
                0 => format!("{} — between breaks", m.name()),
                1 => format!("{} — building", m.name()),
                2..=4 => format!("{} — breaking", m.name()),
                _ => format!("{} — easing off", m.name()),
            },
            _ => "no break yet".to_string(),
        };
        format!("{}    t = {:.0} s", doing, self.clock)
    }
}

/// A colour per mode, so the wave's current break is visible without
/// pretending to know what the break does to its shape.
pub fn mode_tint(mode: Option<Mode>) -> Color {
    match mode {
        Some(Mode::Rush) => Color::srgb(0.10, 0.42, 0.30),
        Some(Mode::Surge) => Color::srgb(0.08, 0.26, 0.38),
        Some(Mode::Tongue) => Color::srgb(0.30, 0.22, 0.44),
        Some(Mode::BigRush) => Color::srgb(0.14, 0.52, 0.34),
        Some(Mode::BigSurge) => Color::srgb(0.10, 0.34, 0.50),
        Some(Mode::BigTongue) => Color::srgb(0.40, 0.26, 0.56),
        None => Color::srgb(0.14, 0.18, 0.22),
    }
}

/// Fifteen visually separable colours for the region ids.
///
/// The ids are a nominal label, not a quantity, so this is a qualitative
/// palette rather than a ramp: neighbouring ids need to be *distinguishable*,
/// which a gradient would defeat exactly where the patch boundaries are.
const REGION_COLORS: [[f32; 3]; 15] = [
    [0.25, 0.25, 0.30], // 0 — the flat water behind the wave
    [0.90, 0.20, 0.20],
    [0.20, 0.80, 0.30],
    [0.25, 0.45, 0.95],
    [0.95, 0.80, 0.20], // 4 — the whole offshore edge row
    [0.80, 0.30, 0.85],
    [0.20, 0.85, 0.85],
    [0.95, 0.55, 0.15],
    [0.55, 0.85, 0.25],
    [0.45, 0.35, 0.90],
    [0.95, 0.45, 0.65],
    [0.30, 0.65, 0.55],
    [0.70, 0.70, 0.75],
    [0.60, 0.40, 0.20],
    [0.15, 0.45, 0.35],
];

/// Per-vertex normals from the grid's own tangents.
///
/// Central differences where there is a neighbour on both sides, one-sided at
/// the edges. The cross product is ordered to give +y on a flat grid, which is
/// the same handedness the triangle winding below uses.
fn normals(grid: &Wave, positions: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let at = |ix: usize, iz: usize| Vec3::from(positions[ix * grid.z_samples + iz]);
    let mut out = Vec::with_capacity(positions.len());
    for ix in 0..grid.x_samples {
        for iz in 0..grid.z_samples {
            let dx =
                at(ix.saturating_add(1).min(grid.x_samples - 1), iz) - at(ix.saturating_sub(1), iz);
            let dz =
                at(ix, iz.saturating_add(1).min(grid.z_samples - 1)) - at(ix, iz.saturating_sub(1));
            let n = dz.cross(dx);
            out.push(n.try_normalize().unwrap_or(Vec3::Y).to_array());
        }
    }
    out
}

/// Build the sheet. `regions` picks the colouring.
fn surface(grid: &Wave, scale: f32, regions: bool) -> Mesh {
    let mut positions = Vec::with_capacity(grid.points.len());
    let mut colors = Vec::with_capacity(grid.points.len());
    for ix in 0..grid.x_samples {
        for iz in 0..grid.z_samples {
            let p = grid.point(ix, iz).expect("in range");
            positions.push([p.pos[0], p.pos[1] * scale, p.pos[2]]);
            colors.push(if regions {
                let c = REGION_COLORS[usize::from(p.region).min(14)];
                [c[0], c[1], c[2], 1.0]
            } else {
                // 128 is unity, so this is 1.0 wherever a point was left
                // alone and up to 2.0 where it was brightened.
                [
                    f32::from(p.tint[0]) / 128.0,
                    f32::from(p.tint[1]) / 128.0,
                    f32::from(p.tint[2]) / 128.0,
                    1.0,
                ]
            });
        }
    }

    // Winding chosen so the front face points up: with x increasing along one
    // index and z along the other, (a, d, c) gives z-cross-x, which is +y.
    let mut indices = Vec::with_capacity((grid.x_samples - 1) * (grid.z_samples - 1) * 6);
    let vid = |ix: usize, iz: usize| (ix * grid.z_samples + iz) as u32;
    for ix in 0..grid.x_samples - 1 {
        for iz in 0..grid.z_samples - 1 {
            let (a, b, c, d) = (
                vid(ix, iz),
                vid(ix + 1, iz),
                vid(ix + 1, iz + 1),
                vid(ix, iz + 1),
            );
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }

    let normals = normals(grid, &positions);
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// The grid's height at an arbitrary `(x, z)`, by bilinear interpolation.
///
/// The grid is separable — every point in a column shares one x and every
/// point in a row shares one z — which is exactly why the engine keeps two
/// one-dimensional coordinate tables and binary-searches them independently.
/// That is what makes a plain bilinear lookup correct here despite the
/// non-uniform spacing.
fn height_at(grid: &Wave, scale: f32, x: f32, z: f32) -> f32 {
    let xs: Vec<f32> = (0..grid.x_samples)
        .map(|i| grid.point(i, 0).expect("in range").pos[0])
        .collect();
    let zs: Vec<f32> = (0..grid.z_samples)
        .map(|i| grid.point(0, i).expect("in range").pos[2])
        .collect();
    let bracket = |t: f32, table: &[f32]| -> (usize, usize, f32) {
        if t <= table[0] {
            return (0, 0, 0.0);
        }
        let last = table.len() - 1;
        if t >= table[last] {
            return (last, last, 0.0);
        }
        let hi = table.iter().position(|&v| v >= t).unwrap_or(last);
        let lo = hi.saturating_sub(1);
        let span = table[hi] - table[lo];
        let f = if span.abs() < f32::EPSILON {
            0.0
        } else {
            (t - table[lo]) / span
        };
        (lo, hi, f)
    };
    let (x0, x1, fx) = bracket(x, &xs);
    let (z0, z1, fz) = bracket(z, &zs);
    let y = |ix: usize, iz: usize| grid.point(ix, iz).expect("in range").pos[1] * scale;
    let a = y(x0, z0) + (y(x0, z1) - y(x0, z0)) * fz;
    let b = y(x1, z0) + (y(x1, z1) - y(x1, z0)) * fz;
    a + (b - a) * fx
}

/// Build the marker overlay: the fitted marker-1 path, plus a stick at each
/// marker-2 and marker-3 point.
///
/// The path is drawn from the engine's own spline fit through the marker-1
/// points, sampled densely. The curve itself is two-dimensional — the fitter
/// takes a single value array, so it maps x to z and says nothing about
/// height — so the height used to place it on the surface is this viewer's
/// bilinear lookup, a presentation choice and not a recovered one. The small
/// lift above the surface is likewise so the line stays visible.
fn marker_overlay(grid: &Wave, scale: f32) -> Option<Mesh> {
    let spline = grid.marker_spline()?;
    let lift = 0.04 * (grid.height_span(scale).max(1.0));
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // The fitted path, as a strip of line segments.
    const STEPS: usize = 160;
    let (x_lo, x_hi) = (spline.x[0], spline.span());
    let mut prev: Option<u32> = None;
    for s in 0..=STEPS {
        let x = x_lo + (x_hi - x_lo) * (s as f32 / STEPS as f32);
        let z = spline.eval(x);
        let id = positions.len() as u32;
        positions.push([x, height_at(grid, scale, x, z) + lift, z]);
        colors.push([1.0, 0.85, 0.15, 1.0]);
        if let Some(p) = prev {
            indices.extend_from_slice(&[p, id]);
        }
        prev = Some(id);
    }

    // A vertical stick at each marker-2 and marker-3 point, so the two spans
    // the engine derives from them are visible as what they are: a set of
    // columns, not a curve.
    for (m, color) in [(2u8, [0.2, 1.0, 0.4, 1.0]), (3u8, [1.0, 0.3, 0.3, 1.0])] {
        for (_, _, pos) in grid.marker_points(m) {
            let base = [pos[0], pos[1] * scale, pos[2]];
            let top = [base[0], base[1] + lift * 6.0, base[2]];
            let id = positions.len() as u32;
            positions.push(base);
            positions.push(top);
            colors.push(color);
            colors.push(color);
            indices.extend_from_slice(&[id, id + 1]);
        }
    }

    Some(
        Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32(indices)),
    )
}

/// Build the wave as the engine's own surface: a subdivided mesh sampled from
/// the separable bicubic that `FUN_005be520` evaluates.
///
/// The authored grid gives 14x14 quads; this samples the same surface at
/// `SUBDIV` times that in each direction. Every sample comes from the two
/// spline fits the engine does, in the same order, so the extra smoothness is
/// the engine's interpolation rather than a subdivision scheme of this
/// viewer's choosing.
///
/// One honest limitation: the engine parameterises the z axis by **row
/// index** and keeps only column 0's z coordinates, so placing a sample in
/// world z goes through that same approximation. In x the grid is separable
/// to within 0.03, but in z the authored columns disagree by up to 25 units,
/// and this surface follows the engine rather than the grid.
fn engine_surface(grid: &Wave, scale: f32) -> Option<Mesh> {
    const SUBDIV: usize = 4;
    let s = Surface::build(grid, scale)?;
    let nx = (grid.x_samples - 1) * SUBDIV + 1;
    let nz = (grid.z_samples - 1) * SUBDIV + 1;

    let mut positions = Vec::with_capacity(nx * nz);
    let mut colors = Vec::with_capacity(nx * nz);
    for ix in 0..nx {
        let col = ix as f32 / SUBDIV as f32;
        let x = s.index_to_x.eval(col);
        // One query per column, as the engine does, giving both quantities.
        let profile = s.profile(x, 1.0, 0.0);
        for iz in 0..nz {
            let row = iz as f32 / SUBDIV as f32;
            let (y, z) = profile.at(row);
            positions.push([x, y, z]);
            // Nearest authored point's tint, so the colouring stays data and
            // only the geometry is interpolated.
            let p = grid
                .point(
                    (col.round() as usize).min(grid.x_samples - 1),
                    (row.round() as usize).min(grid.z_samples - 1),
                )
                .expect("in range");
            colors.push([
                f32::from(p.tint[0]) / 128.0,
                f32::from(p.tint[1]) / 128.0,
                f32::from(p.tint[2]) / 128.0,
                1.0,
            ]);
        }
    }

    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    let vid = |ix: usize, iz: usize| (ix * nz + iz) as u32;
    for ix in 0..nx - 1 {
        for iz in 0..nz - 1 {
            let (a, b, c, d) = (
                vid(ix, iz),
                vid(ix + 1, iz),
                vid(ix + 1, iz + 1),
                vid(ix, iz + 1),
            );
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }

    let at = |i: usize| Vec3::from(positions[i]);
    let mut normals = Vec::with_capacity(positions.len());
    for ix in 0..nx {
        for iz in 0..nz {
            let dx = at(ix.saturating_add(1).min(nx - 1) * nz + iz)
                - at(ix.saturating_sub(1) * nz + iz);
            let dz = at(ix * nz + iz.saturating_add(1).min(nz - 1))
                - at(ix * nz + iz.saturating_sub(1));
            normals.push(dz.cross(dx).try_normalize().unwrap_or(Vec3::Y).to_array());
        }
    }

    // Texture coordinates in **world units over a tile**, not in grid
    // indices: the grid is 15 by 15 over a wave tens of units across and the
    // warp moves its columns about, so index-space coordinates would stretch
    // the water wherever the wave is steepest.
    let uvs: Vec<[f32; 2]> = positions
        .iter()
        .map(|p| [p[0] / WATER_TILE, p[2] / WATER_TILE])
        .collect();

    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

/// How many world units one tile of the water texture covers.
///
/// The wave is about 100 units along the crest and 30 across the face, and the
/// surfer is 2 units tall, so a tile of this size puts a few repeats across
/// the face — which is the scale the game's own water reads at.
pub const WATER_TILE: f32 = 8.0;

/// Marks the smooth engine-surface view of the wave.
#[derive(Component)]
pub struct EngineSurface;

/// Spawn both views of a wave grid, with the tinted one visible.
///
/// Returns the triangle count and world bounds so the caller can frame and
/// report it.
pub fn spawn(
    grid: &Wave,
    scale: f32,
    label: &str,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> (usize, Vec3, Vec3) {
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for p in &grid.points {
        let v = Vec3::new(p.pos[0], p.pos[1] * scale, p.pos[2]);
        min = min.min(v);
        max = max.max(v);
    }

    let mut triangles = 0;
    for regions in [false, true] {
        let mesh = surface(grid, scale, regions);
        triangles = mesh.indices().map_or(0, |i| i.len()) / 3;
        let material = materials.add(StandardMaterial {
            // Unlit and double-sided are both viewer choices, not claims about
            // the data: the wave's own renderer is a separate code path from
            // the mesh materials, so none of the flag work applies to it.
            base_color: if regions {
                Color::WHITE
            } else {
                // A deep-water blue, so the authored tint reads as a
                // modulation of something rather than as the whole colour.
                Color::srgb(0.08, 0.26, 0.38)
            },
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: if regions {
                AlphaMode::Opaque
            } else {
                AlphaMode::Blend
            },
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            if regions {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
            WaveSurface { regions },
            crate::viewer_types::Piece(format!(
                "WAVE {label} ({})",
                if regions { "regions" } else { "tint" }
            )),
        ));
    }

    if let Some(mesh) = engine_surface(grid, scale) {
        let tris = mesh.indices().map_or(0, |i| i.len()) / 3;
        info!(
            "engine surface: {tris} triangles from the separable bicubic              FUN_005be520 evaluates, against {} from the authored grid",
            (grid.x_samples - 1) * (grid.z_samples - 1) * 2
        );
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(0.08, 0.26, 0.38),
                // Shaded, unlike the other two views, and deliberately: the
                // point of this surface is its *shape*, and an unlit sheet
                // with the same vertex colours would look identical to the
                // 392-triangle grid no matter how finely it was sampled. The
                // normals come from the interpolated positions, so the
                // shading is what makes the engine's curvature visible.
                unlit: false,
                perceptual_roughness: 0.55,
                double_sided: true,
                cull_mode: None,
                ..default()
            })),
            Transform::IDENTITY,
            Visibility::Hidden,
            EngineSurface,
            crate::viewer_types::Piece(format!("WAVE {label} (engine surface)")),
        ));
    }

    if let Some(mesh) = marker_overlay(grid, scale) {
        let segments = mesh.indices().map_or(0, |i| i.len()) / 2;
        let path = grid.marker_path();
        info!(
            "marker overlay: {} marker-1 points fitted into a {}-segment natural \
             cubic spline, {} marker-2 and {} marker-3 sticks, {segments} line segments\n  \
             marker-1 x spans {:.2}..{:.2}; the fit is the engine's own (FUN_004f0b30)",
            path.len(),
            path.len().saturating_sub(1),
            grid.marker_points(2).len(),
            grid.marker_points(3).len(),
            path.first().map_or(0.0, |p| p[0]),
            path.last().map_or(0.0, |p| p[0]),
        );
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                ..default()
            })),
            Transform::IDENTITY,
            Visibility::Hidden,
            MarkerOverlay,
            crate::viewer_types::Piece(format!("WAVE {label} (marker path)")),
        ));
    }

    (triangles, min, max)
}

/// Marks the moving band that shows where the break currently is.
#[derive(Component)]
pub struct BreakBand;

/// The recovered mode curves for the loaded wave, plus the bounds needed to
/// draw against it.
#[derive(Resource)]
pub struct BreakCurves {
    /// One per mode, in [`Mode`] order; `None` if the curve did not build.
    pub curves: Vec<Option<ModeCurve>>,
    /// The wave's z and y extents, for sizing the band.
    pub z_range: (f32, f32),
    pub y_range: (f32, f32),
}

impl BreakCurves {
    pub fn build(grid: &Wave, scale: f32) -> BreakCurves {
        let curves = (0..6)
            .map(|i| Mode::from_index(i).and_then(|m| ModeCurve::build(grid, m)))
            .collect();
        let mut zlo = f32::INFINITY;
        let mut zhi = f32::NEG_INFINITY;
        let mut ylo = f32::INFINITY;
        let mut yhi = f32::NEG_INFINITY;
        for p in &grid.points {
            zlo = zlo.min(p.pos[2]);
            zhi = zhi.max(p.pos[2]);
            ylo = ylo.min(p.pos[1] * scale);
            yhi = yhi.max(p.pos[1] * scale);
        }
        BreakCurves {
            curves,
            z_range: (zlo, zhi),
            y_range: (ylo, yhi),
        }
    }

    pub fn get(&self, mode: Mode) -> Option<&ModeCurve> {
        self.curves.get(mode as usize).and_then(|c| c.as_ref())
    }
}

/// Spawn the band. It is positioned every frame, so the mesh is a unit cube
/// and all the work happens in its transform.
pub fn spawn_break_band(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.75, 0.2, 0.35),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
        Transform::IDENTITY,
        Visibility::Hidden,
        BreakBand,
        crate::viewer_types::Piece("WAVE break band".to_string()),
    ));
}

/// The water's own textures, named by the engine at `0x684654`.
///
/// `wtc`, `CubeEnv`, `wtcnormal`, `wtcspecular` and `FomE`. The two with
/// `.IFL` extensions are animated sequences — the foam runs to 51 frames —
/// which is how the engine's water moves.
#[derive(Default, Clone)]
pub struct WaterTextures {
    /// `wtcnormal`, every frame of it. A hundred and ten on every beach.
    pub normal: Vec<Handle<Image>>,
    /// The same frames as a brightness map for the emissive slot
    /// (`look::ripple::GLOW`); empty if they could not be rewritten.
    pub glow: Vec<Handle<Image>>,
    /// `FomE`, every frame of it. Fifty-one on the beaches that have it.
    pub foam: Vec<Handle<Image>>,
}

/// A material whose texture is a sequence, and the sequence.
#[derive(Resource)]
pub struct Foam {
    pub material: Handle<StandardMaterial>,
    pub frames: Vec<Handle<Image>>,
    /// The water's own normal map sequence and the material wearing it.
    pub water: Option<(Handle<crate::look::ripple_fade::WaterMaterial>, Vec<Handle<Image>>, Vec<Handle<Image>>)>,
    /// Frames a second.
    ///
    /// The engine's global IFL rate, 15 (`0x69c5f0`, set by `FUN_005c4b10` on
    /// every beach; WATERSURF.md 3.2): `frame = round(15 * t)` for the water's
    /// normal sequence and the foam alike.
    pub rate: f32,
}

/// The IFL frame rate of the foam and water sequences. See [`Foam::rate`].
/// It was 20, a guess: the ripple ran a third too fast.
pub const FOAM_FPS: f32 = 15.0;

/// Step the foam sequence.
pub fn run_foam(
    time: Res<Time>,
    foam: Option<Res<Foam>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water_materials: ResMut<Assets<crate::look::ripple_fade::WaterMaterial>>,
) {
    let Some(foam) = foam else { return };
    if foam.frames.len() < 2 {
        return;
    }
    let i = (time.elapsed_secs() * foam.rate).round() as usize % foam.frames.len();
    if let Some(mut m) = materials.get_mut(&foam.material)
        && m.base_color_texture.as_ref() != Some(&foam.frames[i])
    {
        m.base_color_texture = Some(foam.frames[i].clone());
    }
    // The water's surface moves too: wtcnormal is a 110-frame sequence, and
    // using one frame of it is a still photograph of moving water.
    if let Some((material, frames, glow)) = &foam.water
        && frames.len() > 1
    {
        let j = (time.elapsed_secs() * foam.rate).round() as usize % frames.len();
        if let Some(mut m) = water_materials.get_mut(material)
            && m.base.normal_map_texture.as_ref() != Some(&frames[j])
        {
            m.base.normal_map_texture = Some(frames[j].clone());
            if let Some(g) = glow.get(j) {
                m.base.emissive_texture = Some(g.clone());
            }
        }
    }
}

/// Marks the warped surface: the wave as the engine actually builds it.
#[derive(Component)]
pub struct WarpedSurface;

/// Uniform x samples across the crest, as the engine takes them.
///
/// `FUN_005bb870` sets a step of `(b8 - b4) * 0.1`, so the engine itself uses
/// eleven columns. This viewer uses more, because the breaking line is a
/// continuous function of x and sampling it finer is a refinement of the same
/// surface rather than a different one — but eleven is what the game draws.
pub const WARP_COLUMNS: usize = 72;

/// Build the wave warped by the breaking line.
///
/// This is the shape `FUN_005c0030` produces. For each uniform x it evaluates
/// the breaking line, then reads the surface cross-section **at that displaced
/// x** while leaving the vertex at its own x:
///
/// ```text
/// x    = uniform sample across the crest
/// line = FUN_005be2b0(x)                 the breaking line there
/// profile = FUN_005be520(.., line, ..)   the surface sampled at `line`
/// vertex  = (x, profile(row), z(row))
/// ```
///
/// Where `line` runs ahead of `x` the profile is drawn from further along the
/// wave, which stacks steep water over flat and is what makes the lip pitch.
/// The warp is the engine's; the column count is this viewer's.
/// Everything needed to place a point on the wave as it is currently drawn.
///
/// The warped surface is rebuilt every frame from the breaking line, so
/// anything riding it has to be sampled through the **same** chain or it will
/// float above or sink through the water.
#[derive(Clone, Copy)]
pub struct WaveSample<'a> {
    pub surface: &'a Surface,
    pub curve: Option<(&'a ModeCurve, Stage, bool)>,
    pub phase: WavePhase,
    pub ripple: Option<(&'a Ripple, f32)>,
    pub osc: (f32, f32),
}

impl WaveSample<'_> {
    /// The breaking line at a crest position: which x the profile is read at.
    pub fn line(&self, x: f32) -> f32 {
        match self.curve {
            Some((c, at, mirrored)) => {
                let (r, ph) = match self.ripple {
                    Some((r, ph)) => (Some(r), ph),
                    None => (None, 0.0),
                };
                c.breaking_line_rippled(x, at, mirrored, self.phase, r, ph)
            }
            None => x,
        }
    }

    /// World position at a crest position and a fractional row.
    /// The authored zone of the wave under a world position.
    ///
    /// The engine's own notion of where a rider is. `line(x)` is the warped
    /// column parameter, which is what `FUN_005c0cd0` rounds to a slice, and
    /// the row is the cross-section parameter it rounds to a point.
    pub fn zone(&self, x: f32, row: f32) -> u8 {
        // Through the column inverse: `Surface::zone` indexes the authored
        // grid and wants a column, while `line` gives a warped world x.
        self.surface
            .zone(self.surface.column_of(self.line(x)), row)
    }

    /// The world x of a grid column, which is how the marker records are
    /// addressed: `FUN_005bcda0` evaluates them as `x = spline_x(column)`.
    pub fn column_x(&self, column: f32) -> f32 {
        self.surface.index_to_x.eval(column)
    }

    pub fn at(&self, x: f32, row: f32) -> Vec3 {
        let p = self
            .surface
            .profile(self.line(x), self.osc.0, self.osc.1)
            .at(row);
        Vec3::new(x, p.0, p.1)
    }

    /// The **resting** cross-section point at a row: the profile with both
    /// oscillators at their neutral values.
    ///
    /// This is `s(u)` in the engine's flow expression -- each profile point's
    /// position in the unbroken cross-section. The flow's magnitude is scaled
    /// by `1 / s'(u)`, which is how far the profile has been stretched or
    /// compressed against its rest spacing, so the rest shape has to be
    /// available separately from the current one.
    pub fn rest_at(&self, x: f32, row: f32) -> Vec3 {
        let p = self.surface.profile(self.line(x), 1.0, 0.0).at(row);
        Vec3::new(x, p.0, p.1)
    }

    /// The water's own velocity across the face at a point, as the
    /// across-wave component only.
    ///
    /// The surface query `FUN_005c0cd0`, with bit 5 of its flags set, returns
    /// the water velocity as `x = -0x948cc8` and the across part as
    /// `0x948cac` **carried along the cross-section tangent**. Both globals
    /// are the eased `SpeedX` and `SpeedZ` converted back into world units a
    /// second at `0x5bec7e` and `0x5bec90`.
    ///
    /// So the magnitude is simply `SpeedZ` and the direction is the unit
    /// tangent of the profile. An earlier reading had this scaled by
    /// `1 / s'(u)`, the derivative of the resting cross-section; that factor
    /// is real but belongs to `FUN_005c1db0`, which moves a *floating object*
    /// in grid coordinates and needs `(dz/ds)` to turn a world z velocity
    /// into a rate in rows. It is not part of the flow itself. With it in,
    /// the magnitude reached three times the water's own stated speed.
    ///
    /// Returning only the z part, because the rider's velocity here is a
    /// horizontal plane vector and the y part belongs to the surface
    /// following rather than to the drag.
    /// The unit tangent of the cross-section across the face, as
    /// `(dz, dy)` for an increasing row.
    ///
    /// The across-wave velocity has to be carried along this rather than
    /// straight through the water. The rider's position is advanced and then
    /// projected to the nearest point on the cross-section, and on a steep
    /// face a horizontal push projects back to very nearly the point it
    /// started from -- rows 6 to 10 of Bells all sit between z -23 and -22,
    /// so the face is near vertical there and pushing in z alone slides along
    /// a wall instead of climbing it. Measured, the velocity's across-face
    /// component ran p50 3.12 against the recordings' 2.1 to 3.9, and the
    /// height it actually produced was p50 0.92 against their 2.1 to 3.6:
    /// about sixty per cent of the climb was being absorbed by the
    /// projection.
    ///
    /// The engine does not have the problem because its rider carries a real
    /// three-dimensional momentum and climbs with it. This model derives the
    /// vertical from the surface instead, so the climb has to come from the
    /// across-wave push, and that push has to run along the water.
    pub fn across_tangent(&self, x: f32, row: f32) -> Vec2 {
        const H: f32 = 0.25;
        let rows = self.rows();
        let lo = (row - H).clamp(0.0, rows);
        let hi = (row + H).clamp(0.0, rows);
        if hi - lo < 1e-4 {
            return Vec2::new(1.0, 0.0);
        }
        let a = self.at(x, lo);
        let b = self.at(x, hi);
        Vec2::new(b.z - a.z, b.y - a.y).normalize_or(Vec2::new(1.0, 0.0))
    }

    pub fn across_flow(&self, x: f32, row: f32, speed_z: f32) -> f32 {
        const H: f32 = 0.25;
        let rows = self.rows();
        let lo = (row - H).clamp(0.0, rows);
        let hi = (row + H).clamp(0.0, rows);
        if hi - lo < 1e-4 {
            return 0.0;
        }
        let a = self.at(x, lo);
        let b = self.at(x, hi);
        let tangent = Vec2::new(b.z - a.z, b.y - a.y);
        let len = tangent.length();
        if len < 1e-4 {
            return 0.0;
        }
        speed_z * (tangent.x / len)
    }

    /// The water's height at a world `(x, z)`, and the row it came from.
    ///
    /// **This is what the engine does.** `FUN_005c25d0` is handed a block
    /// whose first and third floats are x and z, and its plain path is
    ///
    /// ```text
    /// param_1[1] = FUN_005b71b0(param_1[0], param_1[2]);   // y = f(x, z)
    /// ```
    ///
    /// — it writes the water's height at that position back into the block.
    /// So the wave is read as a **height field**: a rider moves where he
    /// likes in x and z and the water decides how high he is. He is not
    /// parametrised by anything, which is why no rule about rows, marker
    /// lines or sides of the crest ever placed him correctly.
    ///
    /// The warped surface can overhang, so one `(x, z)` may have more than
    /// one row above it. A height field has a single answer, and the engine's
    /// is a single float: this takes the **highest**, which is the lip rather
    /// than the water under it.
    /// The rider put back on the wave: his x kept, his y and z replaced by
    /// the nearest point on the cross-section at that x.
    ///
    /// **This is what the engine does.** `FUN_005c0cd0` builds eight arrays
    /// of sixteen cubic coefficients for one x (`FUN_005be520`), evaluates
    /// two cubic splines over a single parameter -- one for y, one for z --
    /// and runs Newton's method on the squared distance from the query:
    ///
    /// ```text
    /// dy = spline_y(t) - query_y;   dz = spline_z(t) - query_z
    /// first  = 2 * (dy'*dy + dz'*dz)
    /// second = 2 * (dy''*dy + dy'^2 + dz'^2 + dz''*dz)
    /// t -= first / second
    /// ```
    ///
    /// with the parameter clamped to the spline's ends, a halving bisection
    /// fallback when Newton misbehaves (`DAT_0090ccb0` = 0.56), and a
    /// tolerance of 0.0002. Then:
    ///
    /// ```text
    /// *out = query_x;        // x passed straight through
    /// out[1] = spline_y(t);  out[2] = spline_z(t);
    /// ```
    ///
    /// So a rider's x is his own and his place across the wave is wherever on
    /// the cross-section he is nearest. He is never off the curve. The row
    /// parameter here is that spline parameter, so this is the same solve on
    /// the same curve, by scan-and-refine rather than by Newton -- the answer
    /// is the parameter, and how it is found is not observable.
    ///
    /// Returns the point, its row, and the surface normal there.
    pub fn project(&self, query: Vec3) -> (Vec3, f32, Vec3) {
        let rows = self.rows();
        // Coarse sweep for the basin, then refine. Newton needs a starting
        // guess and the engine has one -- the rider's parameter from last
        // frame -- but a cross-section can fold back on itself at the lip,
        // and a scan cannot be fooled by that.
        let dist2 = |row: f32| {
            let p = self.at(query.x, row);
            let dy = p.y - query.y;
            let dz = p.z - query.z;
            dy * dy + dz * dz
        };
        let mut best = 0.0f32;
        let mut best_d = f32::MAX;
        let mut r = 0.0;
        while r <= rows {
            let d = dist2(r);
            if d < best_d {
                best_d = d;
                best = r;
            }
            r += 0.125;
        }
        // Refine by halving, which is the engine's own fallback step.
        let mut step = 0.0625;
        for _ in 0..12 {
            let lo = (best - step).max(0.0);
            let hi = (best + step).min(rows);
            let (dl, dh) = (dist2(lo), dist2(hi));
            if dl < best_d {
                best_d = dl;
                best = lo;
            }
            if dh < best_d {
                best_d = dh;
                best = hi;
            }
            step *= 0.5;
        }
        let point = self.at(query.x, best);
        (point, best, self.normal_at(query.x, best))
    }

    /// The water's normal at a point on the cross-section.
    ///
    /// `FUN_005c0cd0` writes this when its flag bit 5 is set, and its shape is
    /// worth keeping: the x component is a **constant**, `-DAT_00948cc8`, and
    /// the other two come from the spline's derivatives scaled by
    /// `-1/(...) * DAT_00948cac`. So the wave's normal leans a fixed amount
    /// along the crest and the rest of it is the cross-section's own slope.
    ///
    /// The constants are not read, so the along-crest lean is left out here
    /// and the normal is the cross-section's.
    pub fn normal_at(&self, x: f32, row: f32) -> Vec3 {
        let rows = self.rows();
        let step = 0.125;
        let a = self.at(x, (row - step).max(0.0));
        let b = self.at(x, (row + step).min(rows));
        let dy = b.y - a.y;
        let dz = b.z - a.z;
        // Perpendicular to the tangent, in the cross-section plane, pointing
        // up out of the water.
        let n = Vec3::new(0.0, dz, -dy);
        let n = if n.y < 0.0 { -n } else { n };
        n.normalize_or(Vec3::Y)
    }

    pub fn height_at(&self, x: f32, z: f32) -> (f32, f32) {
        self.height_near(x, z, None)
    }

    /// The same, but staying on the sheet of water the rider is already on.
    ///
    /// A breaking wave is multivalued in z: one z crosses the flat in front
    /// of the wave and the face above it, and at Bells a whole stretch of
    /// rows shares a single z where the profile goes vertical. Taking the
    /// highest crossing flips between sheets as the surface animates -- the
    /// rider's row was seen jumping between 2.5 and 9.3 at one z, which
    /// teleported him 1.6 units of height in a frame, three times the fastest
    /// rate in any recording.
    ///
    /// So the crossing nearest the row he was on is his. Keyed on the row and
    /// not on his height: height traps him, because once he is low the low
    /// sheet is always the nearer one and he can never climb, while his row
    /// moves smoothly as he rides up the face.
    pub fn height_near(&self, x: f32, z: f32, near: Option<f32>) -> (f32, f32) {
        self.height_within(x, z, near, None)
    }

    /// The same, with the search confined to a span of rows.
    ///
    /// One z crosses a breaking wave more than once -- the flat in front, the
    /// face above it, and the back beyond the crest -- so which crossing is
    /// the rider's cannot be decided from z alone. Told which rows he may be
    /// on, the question has one answer.
    pub fn height_within(
        &self,
        x: f32,
        z: f32,
        near: Option<f32>,
        within: Option<(f32, f32)>,
    ) -> (f32, f32) {
        let rows = self.rows();
        let mut best = (0.0f32, 0.0f32);
        let mut best_gap = f32::MAX;
        let mut top: Option<(f32, f32)> = None;

        let (from, to) = match within {
            Some((a, b)) => (a.max(0.0), b.min(rows)),
            None => (0.0, rows),
        };
        let mut r = from;
        let mut previous: Option<(f32, f32, f32)> = None;
        while r <= to {
            let p = self.at(x, r);
            let gap = (p.z - z).abs();
            if gap < best_gap {
                best_gap = gap;
                best = (p.y, r);
            }
            // A crossing of the asked-for z: interpolate it, and keep the
            // highest one found.
            if let Some((pz, py, pr)) = previous
                && (pz - z) * (p.z - z) <= 0.0
                && (p.z - pz).abs() > 1e-6
            {
                let k = ((z - pz) / (p.z - pz)).clamp(0.0, 1.0);
                let y = py + (p.y - py) * k;
                let row = pr + (r - pr) * k;
                let better = match (top, near) {
                    // On the sheet he was on, when that is known.
                    (Some((_, tr)), Some(was)) => (row - was).abs() < (tr - was).abs(),
                    // Otherwise the highest, so an overhang reads as the lip
                    // rather than as the water underneath it.
                    (Some((ty, _)), None) => y > ty,
                    (None, _) => true,
                };
                if better {
                    top = Some((y, row));
                }
            }
            previous = Some((p.z, p.y, r));
            r += 0.25;
        }
        top.unwrap_or(best)
    }

    /// Surface normal there, by central differences along both axes.
    pub fn normal(&self, x: f32, row: f32) -> Vec3 {
        let dx = 1.0;
        let dr = 0.25;
        let along = self.at(x + dx, row) - self.at(x - dx, row);
        let up = self.at(x, row + dr) - self.at(x, row - dr);
        up.cross(along).try_normalize().unwrap_or(Vec3::Y)
    }

    /// The row range the grid covers.
    /// The wave grid's own box in x and z, inset by a margin.
    ///
    /// `FUN_005c2760(lo, hi, m, m)` returns
    /// `(DAT_006840b4 + m, -20, DAT_006840bc + m)` to
    /// `(DAT_006840b8 - m, +20, DAT_006840c0 - m)`, and the rider update
    /// clamps its solved position to that box with **m = 5.0** at 0x4b4231
    /// before writing it to the body. The four globals are the wave grid's
    /// extent, filled at beach load.
    ///
    /// So a rider cannot reach the edge of the wave's own model: he stops
    /// five units short of it, which is what keeps him off the flat sheet
    /// the grid sits on.
    pub fn arena(&self, margin: f32) -> (Vec2, Vec2) {
        let rows = self.rows();
        let columns = (self.surface.x_samples - 1) as f32;
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        // Walk the grid's corners through the same sampler the rider uses, so
        // the box is in the space he is actually in.
        for &column in &[0.0, columns] {
            let x = self.surface.index_to_x.eval(column);
            for &row in &[0.0, rows] {
                let p = self.at(x, row);
                lo = lo.min(Vec2::new(p.x, p.z));
                hi = hi.max(Vec2::new(p.x, p.z));
            }
        }
        let inset = Vec2::splat(margin);
        (lo + inset, hi - inset)
    }

    pub fn rows(&self) -> f32 {
        (self.surface.z_samples - 1) as f32
    }

    /// The fractional row the **marker-1 path** passes through at a crest
    /// position — the wave's authored ride line.
    ///
    /// `FUN_005c22b0`, which computes the rider's target point, binary-searches
    /// the marker-1 knot table and Horners the marker-1 spline's coefficients.
    /// So the line the authors drew through each `.WAVE` is the line the rider
    /// is held to, which is what the marker planes were *for* — a question
    /// this project left open from the `.WAVE` work until the physics hunt
    /// answered it from the other end.
    ///
    /// The spline gives a **z**, and everything here works in rows, so this
    /// inverts the profile: z is monotonic across the face, so a bisection
    /// finds the row. `None` when the target z is off this profile's range,
    /// which happens near the ends of a warped crest.
    pub fn ride_row(&self, ride_line: &Spline, x: f32) -> Option<f32> {
        let want = ride_line.eval(x);
        let profile = self.surface.profile(self.line(x), self.osc.0, self.osc.1);
        let (mut lo, mut hi) = (0.0f32, self.rows());
        let (z_lo, z_hi) = (profile.at(lo).1, profile.at(hi).1);
        // Bisection needs the target bracketed and the sense of the axis known.
        let rising = z_hi > z_lo;
        if (rising && (want < z_lo || want > z_hi)) || (!rising && (want > z_lo || want < z_hi)) {
            return None;
        }
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            let z = profile.at(mid).1;
            if (z < want) == rising {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(0.5 * (lo + hi))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn rebuild_warped(
    grid: &Wave,
    surface: &Surface,
    curve: Option<(&ModeCurve, Stage, bool)>,
    phase: WavePhase,
    ripple: Option<(&Ripple, f32)>,
    osc: (f32, f32),
    scale: f32,
    flow: Vec2,
) -> Mesh {
    let palette = crate::look::water::current();
    warped_mesh(&palette, grid, surface, curve, phase, ripple, osc, scale, flow)
}

/// The record key of the standing warped mesh ([`standing_warped`]).
pub(crate) fn warped_key(label: &str, scale: f32) -> String {
    format!("warped/{label}/{scale}")
}

/// The warped mesh at rest, as [`spawn_warped`] first draws it: in the
/// palette of the beach `label` names, passed in rather than read from the
/// beach on screen, so a beach being prepared builds it too
/// (`beach_switch::preparation`). `None` when the grid has no surface.
pub(crate) fn standing_warped(grid: &Wave, scale: f32, label: &str) -> Option<Mesh> {
    let surface = Surface::build(grid, scale)?;
    Some(warped_mesh(
        &crate::look::water::palette_for(label),
        grid,
        &surface,
        None,
        WavePhase::STANDING,
        None,
        (1.0, 0.0),
        scale,
        Vec2::ZERO,
    ))
}

#[allow(clippy::too_many_arguments)]
fn warped_mesh(
    palette: &crate::look::water::WaterPalette,
    grid: &Wave,
    surface: &Surface,
    curve: Option<(&ModeCurve, Stage, bool)>,
    phase: WavePhase,
    ripple: Option<(&Ripple, f32)>,
    osc: (f32, f32),
    scale: f32,
    flow: Vec2,
) -> Mesh {
    // **Subdivided across the face.** This used one vertex per authored row
    // -- fifteen on Bells -- and the whole ridable face spans only about four
    // units of z across rows 3 to 11, so the crest came out as two or three
    // big flat quads: side-on the wave read as a folded slab with a sharp top
    // edge rather than a swell with a rounded crest. The profile is a spline
    // and `Profile::at` takes a fractional row, so the shape is there to be
    // sampled; nothing but the step size was missing. The engine surface
    // alongside this one has subdivided by four since it was written, which
    // is why *that* mesh looked right in the same frame.
    const ROW_SUBDIV: usize = 4;
    let nz = (grid.z_samples - 1) * ROW_SUBDIV + 1;
    let row_step = 1.0 / ROW_SUBDIV as f32;
    let (b4, b8) = (
        grid.point(0, 0).expect("in range").pos[0],
        grid.point(grid.x_samples - 1, 0).expect("in range").pos[0],
    );

    let mut xs = Vec::with_capacity(WARP_COLUMNS);
    let mut cols: Vec<crate::look::wavemesh::Column> = Vec::with_capacity(WARP_COLUMNS);
    for ix in 0..WARP_COLUMNS {
        let f = ix as f32 / (WARP_COLUMNS - 1) as f32;
        let x = b4 + (b8 - b4) * f;
        // The displacement. With no break in effect this is x itself, so the
        // surface is the resting one and nothing is invented.
        let line = match curve {
            Some((c, at, mirrored)) => {
                let (r, ph) = match ripple {
                    Some((r, ph)) => (Some(r), ph),
                    None => (None, 0.0),
                };
                c.breaking_line_rippled(x, at, mirrored, phase, r, ph)
            }
            None => x,
        };
        // Both quantities come from the one query: y scaled by the first
        // oscillator, z offset by the second. Taking z from here rather than
        // from the row index is what lets the surface overhang.
        let profile = surface.profile(line, osc.0, osc.1);
        xs.push(x);
        cols.push((0..nz).map(|iz| profile.at(iz as f32 * row_step)).collect());
    }
    // Whitewater only where the lip has pitched over (under it and in the
    // barrel), and a translucent glow on the outer lip.
    let foam = crate::look::wavemesh::foam(&cols);
    let glow = crate::look::wavemesh::lip_glow(&cols);
    let mut positions = Vec::with_capacity(WARP_COLUMNS * nz);
    let mut colors = Vec::with_capacity(WARP_COLUMNS * nz);
    for (ix, points) in cols.iter().enumerate() {
        let f = ix as f32 / (WARP_COLUMNS - 1) as f32;
        for (iz, &(y, z)) in points.iter().enumerate() {
            let row = iz as f32 * row_step;
            positions.push([xs[ix], y, z]);
            // The authored point this subdivided vertex sits nearest, for
            // its tint. `iz` now steps in fractions of a row, so it is not an
            // index into the grid any more.
            let p = grid
                .point(
                    ((f * (grid.x_samples - 1) as f32).round() as usize)
                        .min(grid.x_samples - 1),
                    (row.round() as usize).min(grid.z_samples - 1),
                )
                .expect("in range");
            let tint = [
                f32::from(p.tint[0]) / 128.0,
                f32::from(p.tint[1]) / 128.0,
                f32::from(p.tint[2]) / 128.0,
            ];
            let c = crate::look::water::vertex_color_in(palette, tint, y, foam[ix][iz]);
            colors.push(crate::look::wavemesh::glow_color(c, glow[ix][iz]));
        }
    }
    let _ = scale;

    let tz = crate::look::wavemesh::texture_z(&cols);
    let (ncol, nz) = crate::engine_res::pad_to_open_water_in(palette, &mut positions, &mut colors, WARP_COLUMNS, nz);
    let mut indices = Vec::with_capacity((ncol - 1) * (nz - 1) * 6);
    let vid = |ix: usize, iz: usize| (ix * nz + iz) as u32;
    for ix in 0..ncol - 1 {
        for iz in 0..nz - 1 {
            let (a, b, c, d) = (
                vid(ix, iz),
                vid(ix + 1, iz),
                vid(ix + 1, iz + 1),
                vid(ix, iz + 1),
            );
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }

    let normals = warp_normals(&positions, ncol, nz);
    crate::look::wavemesh::backlight(&positions, &normals, &mut colors);
    // World-unit texture coordinates, as in `engine_surface`: the warp moves
    // columns about, so index-space coordinates would stretch the water
    // exactly where the wave is steepest and the stretch would show most.
    // Scrolled by `flow`, so the water moves with the wave rather than
    // sitting still under it. The rate is the beach's own SpeedX and SpeedZ
    // -- the speeds the wave itself travels at, already recovered -- so the
    // surface flows at the speed the water is going.
    let uvs = crate::look::wavemesh::uvs(&positions, ncol, nz, &tz, flow, WATER_TILE);
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    // **Tangents, or the normal map does nothing.**
    //
    // The water material has carried `wtcnormal` -- all 110 frames of it,
    // which do load -- since it was written, and the water still rendered as
    // a flat colour gradient. A normal map is applied in tangent space, and
    // without `ATTRIBUTE_TANGENT` the renderer has no basis to apply it in,
    // so it is silently ignored. Nothing warns.
    //
    // That is the whole reason our water had no surface while the real
    // game's catches light across both the flat water and the wave's face.
    // It was never the material or the textures: it was a missing vertex
    // attribute.
    if let Err(e) = mesh.generate_tangents() {
        warn!("water tangents: {e}; the normal map will not show");
    }
    mesh
}

fn warp_normals(positions: &[[f32; 3]], nx: usize, nz: usize) -> Vec<[f32; 3]> {
    let at = |ix: usize, iz: usize| Vec3::from(positions[ix * nz + iz]);
    let mut out = Vec::with_capacity(positions.len());
    for ix in 0..nx {
        for iz in 0..nz {
            let dx = at(ix.saturating_add(1).min(nx - 1), iz) - at(ix.saturating_sub(1), iz);
            let dz = at(ix, iz.saturating_add(1).min(nz - 1)) - at(ix, iz.saturating_sub(1));
            out.push(dz.cross(dx).try_normalize().unwrap_or(Vec3::Y).to_array());
        }
    }
    out
}

/// Spawn the warped view, hidden until asked for.
#[allow(clippy::too_many_arguments)]
pub fn spawn_warped(
    grid: &Wave,
    scale: f32,
    label: &str,
    water: WaterTextures,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Option<Handle<Mesh>> {
    // The beach's palette, for the water material and the meshes rebuilt
    // each frame; the standing mesh is given its palette.
    crate::look::water::set_beach(label);
    let mesh = crate::prepare::memo(&warped_key(label, scale), || standing_warped(grid, scale, label))?;
    let handle = meshes.add(mesh);

    // The water. White, so the per-vertex colour carries the whole thing: a
    // dark base multiplied by vertex colour swallowed the foam entirely,
    // which is why the water once looked uniform. `wtcnormal` is what gives
    // it a surface rather than a shade.
    let base = crate::look::water::material(water.normal.first().cloned(), water.glow.first().cloned());
    let flat = base.emissive.to_f32_array();
    // The glow map is 0.5 where the surface is flat.
    let flat_glow = Vec4::new(flat[0], flat[1], flat[2], 0.0) * (128.0 / 255.0);
    let flat_glow = flat_glow.with_w(crate::dev_env::look().ripple_fade);
    // The material's asset store is not threaded through the loader, so the
    // asset is inserted by a queued command under an id minted here.
    static NEXT_WATER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x5741_5445_5200);
    let water_material = Handle::<crate::look::ripple_fade::WaterMaterial>::Uuid(bevy::asset::uuid::Uuid::from_u128(
        NEXT_WATER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u128), std::marker::PhantomData,
    );
    {
        let (id, mat) = (
            water_material.id(),
            crate::look::ripple_fade::WaterMaterial {
                base,
                extension: crate::look::ripple_fade::RippleFade { flat_glow },
            },
        );
        commands.queue(move |world: &mut World| {
            if let Some(mut a) = world.get_resource_mut::<Assets<crate::look::ripple_fade::WaterMaterial>>() {
                let _ = a.insert(id, mat);
            }
        });
    }
    commands.spawn((
        Mesh3d(handle.clone()),
        MeshMaterial3d(water_material.clone()),
        Transform::IDENTITY,
        Visibility::Hidden,
        WarpedSurface,
        crate::viewer_types::Piece(format!("WAVE {label} (warped by the break)")),
    ));

    // The foam, over the same geometry. `FomE` is a 51-frame sequence in
    // every beach that has one; the vertex alpha is the whiteness the water
    // pass computes, so this shows up only where the wave is breaking.
    if let Some(first) = water.foam.first().cloned() {
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(first),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            Mesh3d(handle.clone()),
            MeshMaterial3d(material.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
            WarpedSurface,
            crate::viewer_types::Piece(format!("WAVE {label} (foam)")),
        ));
        commands.insert_resource(Foam {
            material,
            frames: water.foam.clone(),
            water: Some((water_material, water.normal.clone(), water.glow.clone())),
            rate: FOAM_FPS,
        });
    }
    Some(handle)
}

/// Everything the warp system needs to rebuild the mesh each frame.
#[derive(Resource)]
pub struct WarpState {
    pub grid: Wave,
    pub surface: Surface,
    pub scale: f32,
    pub mesh: Handle<Mesh>,
    /// Whether the wave breaks left or right: `DAT_00952a20`.
    pub mirrored: bool,
    /// The ripple, which is a seventh mode object built from this wave.
    pub ripple: Option<Ripple>,
    /// The wave's life in seconds, from the `.BEACH` row.
    pub life: f32,
    /// The marker-1 spline: the wave's authored ride line.
    ///
    /// Fitted once at load, because `FUN_005c22b0` evaluates this very spline
    /// to find the rider's target point. See [`WaveSample::ride_row`].
    pub ride_line: Option<Spline>,
}

/// This beach's surface oscillators, looked up in `WAVEDATA.DAT`.
///
/// Kept apart from [`WarpState`] because the record lives in `SYSTEM.ST2`
/// rather than the beach's own stash, so only the caller that knows the data
/// root can find it.
#[derive(Resource, Default)]
pub struct WaveOscillators(pub Option<Oscillators>, pub Option<WaveVelocity>);

/// Where the wave is in its own lifecycle, in seconds.
///
/// Everything here is the engine's: five seconds building, five closing, the
/// remainder standing, over the life the beach supplies.
///
/// With the shipped life of 1000 seconds that means a wave builds over its
/// first five seconds and then stands for the rest of the ride, and the
/// closing sweep never runs — the ride ends by other means long before the
/// sentinel does. So the big sweep is a one-off lead-in, and what carries the
/// rest is the ripple and the breaks.
///
/// Two earlier versions of this were wrong. One invented fractional phases
/// because the durations were unknown; the other looped the wave at
/// `MIN_WAVE_LIFE`, which is the floor for unusually short waves rather than a
/// typical length, and made every wave live 1.25 seconds.
/// The phase accumulator a fresh wave reaches at `clock`.
///
/// [`Timeline::advance`] adds `rate(clock) * dt` every frame, where the rate
/// is the wave's eased velocity for wherever it is in its life. The
/// accumulator is therefore a pure function of the clock for a wave that
/// started at zero and was never restarted, and this integrates it at the
/// fixed 1/60 step the harness uses. A replay that seeds the wave from a
/// fitted clock (the viewer's wave replay) needs it, because the real game's file
/// records no accumulator.
pub fn phase_at(clock: f32, life: f32, velocity: Option<WaveVelocity>) -> f32 {
    let Some(v) = velocity else {
        return clock;
    };
    const STEP: f32 = 1.0 / 60.0;
    let mut c = 0.0f32;
    let mut phase = 0.0f32;
    while c + STEP <= clock {
        c += STEP;
        phase += v.at(wave_phase(c, life)).0 * STEP;
    }
    let rest = clock - c;
    if rest > 0.0 {
        phase += v.at(wave_phase(clock, life)).0 * rest;
    }
    phase
}

pub fn wave_phase(clock: f32, life: f32) -> WavePhase {
    // The shipped life is 1000 seconds -- a sentinel meaning the wave never
    // expires -- so in game a wave builds over its first five seconds and
    // then stands for the whole ride, and the closing sweep never runs at
    // all. That is correct, and it is also the least informative thing to
    // watch: the big sweep happens once and is gone.
    //
    // So the viewer loops a short life instead, to show the whole arc --
    // building, standing while the breaks cycle, then closing out -- over and
    // over. The 5/5 phase durations inside it are the engine's; only this
    // loop length is the viewer's, and it is why the sweep repeats here when
    // it would not in game.
    let _ = life;
    WavePhase::at(clock.rem_euclid(DEMO_WAVE_LIFE), DEMO_WAVE_LIFE)
}

/// How long a wave lives in this viewer, so the whole arc is visible.
///
/// A viewing choice, not a recovered value: see [`wave_phase`].
///
/// Long enough that the **standing** phase dominates, because the engine's
/// own proportions are lopsided: building and closing are five seconds each
/// and sweep the whole crest in that time, while a break cycle takes 22.5
/// seconds to sweep a comparable distance. So the two phase sweeps are about
/// four times faster than the break, and at a 30-second life they were a
/// third of everything on screen -- the wave appeared to accelerate into its
/// closeout and then restart. At 60 they are brief punctuation either side of
/// two full break cycles, which is the shape of a real ride.
pub const DEMO_WAVE_LIFE: f32 = 60.0;

/// Visibility of the three wave overlays, in one query.
///
/// Three separate queries would each have to exclude the other two to be
/// provably disjoint, which Bevy requires; one query with optional markers
/// says the same thing and reads better.
pub type OverlayVisibility<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Visibility,
        Option<&'static MarkerOverlay>,
        Option<&'static EngineSurface>,
        Option<&'static WarpedSurface>,
    ),
    Without<WaveSurface>,
>;

/// Pick which of the wave surfaces is shown ([`View::wave_surface`](crate::viewer_types::View)).
///
/// This runs after the viewer's `isolate`, which revives every labelled piece
/// when nothing is isolated -- including both wave views at once. While a
/// piece *is* isolated, leave the choice alone: the user asked for exactly
/// that one.
pub fn wave_view(
    view: Res<crate::viewer_types::View>,
    mut surfaces: Query<(&WaveSurface, &mut Visibility)>,
    // One query over all three overlays rather than three near-identical
    // ones: separate queries would each need to exclude the other two to be
    // provably disjoint, which Bevy requires and which reads far worse.
    mut overlays: OverlayVisibility,
) {
    if view.isolate.is_some() {
        return;
    }
    for (mut visibility, marker, engine, warped) in &mut overlays {
        let shown = if marker.is_some() {
            view.wave_markers
        } else if engine.is_some() {
            view.wave_surface == 2
        } else if warped.is_some() {
            view.wave_surface == 3
        } else {
            continue;
        };
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    for (surface, mut visibility) in &mut surfaces {
        let want = if view.wave_surface < 2 && surface.regions == view.wave_regions {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}
