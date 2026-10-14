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
//! that 128 means unity (see `ksp_formats::wave`). Since the fourth component
//! is 128 everywhere, only the first three carry anything, and over most of
//! every grid they are 128 as well — so the tinted view is mostly flat, with
//! the authored variation showing through where there is any.

use bevy::prelude::*;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::asset::RenderAssetUsages;
use ksp_formats::wave::Wave;

/// Marks a spawned wave surface, and which of the two views it is.
#[derive(Component)]
pub struct WaveSurface {
    /// True for the region-id view, false for the tinted-water one.
    pub regions: bool,
}

/// What was drawn, for the status line.
pub struct WaveInfo {
    pub beach: String,
    pub grid: String,
    pub scale: f32,
    pub duration: f32,
    pub triangles: usize,
    pub height: f32,
    pub min: Vec3,
    pub max: Vec3,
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
            let dx = at(ix.saturating_add(1).min(grid.x_samples - 1), iz)
                - at(ix.saturating_sub(1), iz);
            let dz = at(ix, iz.saturating_add(1).min(grid.z_samples - 1))
                - at(ix, iz.saturating_sub(1));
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
            crate::Piece(format!(
                "WAVE {label} ({})",
                if regions { "regions" } else { "tint" }
            )),
        ));
    }
    (triangles, min, max)
}
