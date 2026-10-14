//! Assembling a whole level from a `.SCN`.
//!
//! The chain is `.SCN` → `.ENT` → `.XBMESH`, and the indirection in the middle
//! is by *type name*: an entity of type `BEACH` is described by `BEACH.ENT`,
//! which names a mesh called something like `Beach000`. That mesh name is not
//! an asset name — it is the name *inside* an `.XBMESH` file — so a level
//! loader has to index the stash's meshes by their internal names first.

use std::collections::HashMap;

use bevy::prelude::*;
use ksp_formats::{chunk, scene, st2, xbmesh};

use crate::textures::TextureIndex;

/// What the level loader produced, for framing the camera and reporting.
pub struct Loaded {
    pub placements: usize,
    pub drawn: usize,
    pub sections: usize,
    pub triangles: usize,
    pub missing: Vec<String>,
    /// Bounds of the substantive geometry, with the backdrops excluded.
    pub min: Vec3,
    pub max: Vec3,
    /// Pieces left out of those bounds, and the radius that cut them.
    pub backdrops: usize,
    pub cutoff: f32,
}

/// One drawn piece's bounding sphere, in world space.
struct Piece {
    centre: Vec3,
    radius: f32,
}

/// Bounds of everything except the backdrops.
///
/// A scene's extent is otherwise meaningless for framing: the sky dome and the
/// distant sea plane are tens of thousands of units across — Jaws measures
/// 24,646 on every axis — while the part you want to look at is a few tens.
/// Taking the median piece radius and dropping anything an order of magnitude
/// larger separates the two cleanly, without hardcoding entity names.
fn substantive_bounds(pieces: &[Piece]) -> (Vec3, Vec3, usize, f32) {
    if pieces.is_empty() {
        return (Vec3::splat(-10.0), Vec3::splat(10.0), 0, 0.0);
    }
    let mut radii: Vec<f32> = pieces.iter().map(|p| p.radius).collect();
    radii.sort_by(f32::total_cmp);
    let median = radii[radii.len() / 2];
    let cutoff = (median * 10.0).max(1.0);
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    let mut excluded = 0;
    for piece in pieces {
        if piece.radius > cutoff {
            excluded += 1;
            continue;
        }
        min = min.min(piece.centre - Vec3::splat(piece.radius));
        max = max.max(piece.centre + Vec3::splat(piece.radius));
    }
    if min.x > max.x {
        return (Vec3::splat(-10.0), Vec3::splat(10.0), excluded, cutoff);
    }
    (min, max, excluded, cutoff)
}

/// The `po` transform as glam wants it.
///
/// The text formats store three rows of `[basis x, basis y, basis z,
/// translation]`, so the translation is the last *column* — already the
/// column-vector convention glam uses, unlike the mesh bone matrices which are
/// D3D row-vector. Only the transpose from row-major storage is needed.
fn transform_of(po: &[f32; 12]) -> Mat4 {
    Mat4::from_cols(
        Vec4::new(po[0], po[4], po[8], 0.0),
        Vec4::new(po[1], po[5], po[9], 0.0),
        Vec4::new(po[2], po[6], po[10], 0.0),
        Vec4::new(po[3], po[7], po[11], 1.0),
    )
}

/// Index a stash's `.XBMESH` assets by the mesh names they contain.
///
/// One asset can hold several meshes, and the name a `.ENT` uses is the
/// internal one, so this is the only way to get from `Beach000` to the file
/// that holds it.
fn index_meshes(stash: &st2::Stash) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for entry in &stash.entries {
        let Ok(asset) = entry.name() else { continue };
        if !asset.ends_with(".XBMESH") {
            continue;
        }
        let Ok(payload) = stash.payload(entry) else {
            continue;
        };
        let Ok(file) = xbmesh::MeshFile::parse(payload) else {
            continue;
        };
        for mesh in &file.meshes {
            out.entry(mesh.name.to_ascii_uppercase())
                .or_insert_with(|| asset.clone());
        }
    }
    out
}

/// Load every placed entity of a scene into the world.
#[allow(clippy::too_many_arguments)]
pub fn load(
    stash: &st2::Stash,
    scene: &scene::Scene,
    index: &mut TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Loaded {
    let by_mesh_name = index_meshes(stash);
    let mut cache: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let mut out = Loaded {
        placements: scene.placements.len(),
        drawn: 0,
        sections: 0,
        triangles: 0,
        missing: Vec::new(),
        min: Vec3::splat(f32::MAX),
        max: Vec3::splat(f32::MIN),
        backdrops: 0,
        cutoff: 0.0,
    };
    let mut pieces: Vec<Piece> = Vec::new();

    for placement in scene.geometry() {
        // The entity file names the mesh; without it there is nothing to draw.
        let Some(entry) = stash.find(&placement.entity_file()) else {
            out.missing.push(placement.entity_file());
            continue;
        };
        let Ok(bytes) = stash.payload(entry) else {
            continue;
        };
        let Ok(parsed) = chunk::parse_entity(&String::from_utf8_lossy(bytes)) else {
            out.missing
                .push(format!("{} (unparsable)", placement.entity_file()));
            continue;
        };
        let wanted: Vec<String> = chunk::nodes(&parsed)
            .into_iter()
            .filter_map(|n| n.meshfile)
            .collect();
        if wanted.is_empty() {
            continue;
        }
        let world = transform_of(&placement.transform);

        for mesh_name in wanted {
            let key = mesh_name.to_ascii_uppercase();
            let Some(asset) = by_mesh_name.get(&key) else {
                out.missing.push(mesh_name.clone());
                continue;
            };
            let Some(mesh_entry) = stash.find(asset) else {
                continue;
            };
            let Ok(payload) = stash.payload(mesh_entry) else {
                continue;
            };
            let Ok(file) = xbmesh::MeshFile::parse(payload) else {
                continue;
            };
            let Some(mesh) = file
                .meshes
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(&mesh_name))
            else {
                continue;
            };
            out.drawn += 1;

            pieces.push(Piece {
                centre: world.transform_point3(Vec3::from(mesh.bounds.center)),
                radius: mesh.bounds.radius,
            });

            for section in &mesh.sections {
                let Some(converted) = crate::section_mesh(&file, mesh, section) else {
                    continue;
                };
                out.triangles += converted.indices().map_or(0, |i| i.len()) / 3;
                out.sections += 1;
                let texture = file
                    .material(section)
                    .ok()
                    .and_then(|m| m.used().next().map(|t| t.name.clone()))
                    .unwrap_or_default();
                let material = cache
                    .entry(texture.clone())
                    .or_insert_with(|| {
                        let image = (!texture.is_empty())
                            .then(|| index.resolve(&texture))
                            .flatten()
                            .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
                            .map(|image| images.add(image));
                        materials.add(StandardMaterial {
                            base_color: if image.is_some() {
                                Color::WHITE
                            } else {
                                Color::srgb(0.7, 0.7, 0.68)
                            },
                            base_color_texture: image,
                            perceptual_roughness: 0.9,
                            reflectance: 0.04,
                            // Level art uses alpha for foliage, spray and the
                            // like, and double-sided geometry is common.
                            alpha_mode: AlphaMode::Mask(0.5),
                            cull_mode: None,
                            ..default()
                        })
                    })
                    .clone();
                commands.spawn((
                    Mesh3d(meshes.add(converted)),
                    MeshMaterial3d(material),
                    Transform::from_matrix(world),
                ));
            }
        }
    }
    let (min, max, backdrops, cutoff) = substantive_bounds(&pieces);
    out.min = min;
    out.max = max;
    out.backdrops = backdrops;
    out.cutoff = cutoff;
    out
}
