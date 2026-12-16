//! Assembling a whole level from a `.SCN`.
//!
//! The chain is `.SCN` → `.ENT` → `.XBMESH`, and the indirection in the middle
//! is by *type name*: an entity of type `BEACH` is described by `BEACH.ENT`,
//! which names a mesh called something like `Beach000`. That mesh name is not
//! an asset name — it is the name *inside* an `.XBMESH` file — so a level
//! loader has to index the stash's meshes by their internal names first.

use std::collections::HashMap;

use bevy::prelude::*;
use ksps_formats::install::Install;
use ksps_formats::{breakfile, chunk, scene, st2, wave, xbmesh};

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
    /// Distance from the framing centre to the furthest point of any piece,
    /// backdrops included. The camera's far plane has to reach this or the sky
    /// domes and the sea plane are simply clipped away.
    pub full_radius: f32,
    /// Where the play area is, and how big, taken from the scene itself.
    pub play_centre: Vec3,
    pub play_radius: f32,
    /// The terrain region mesh `<BEACH>R`, drawn by `spawn_region`.
    pub skipped_region: Option<String>,
    /// The wave this beach gives you, if the stash names one we can resolve.
    pub wave: Option<crate::wave::WaveInfo>,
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

/// Does any vertex this section draws carry alpha below full?
///
/// This is the difference between a cut-out and a soft overlay, and it decides
/// masking against blending. The mountain cards and the fish schools are all
/// opaque white at every vertex and get their shape from the texture, so a
/// binary test is right for them. The ocean sheets -- shorebreak and whitecaps
/// -- carry vertex alpha of 0 at their outer vertices to fade away, and a
/// binary test turns that gradient into a hard hole, which is why the sea had
/// gaps and the mountains looked like they floated above the horizon.
fn has_vertex_alpha(
    file: &xbmesh::MeshFile,
    mesh: &xbmesh::Mesh,
    section: &xbmesh::Section,
) -> bool {
    let Some(geom) = file.geometry(section) else {
        return false;
    };
    let Ok(triangles) = file.triangles(section) else {
        return false;
    };
    triangles.iter().flatten().any(|&i| {
        file.vertex(mesh, geom, u32::from(i))
            .is_ok_and(|v| v.color >> 24 != 0xFF)
    })
}

/// Build a material for one texture name.
///
/// Blending comes from the texture's own pixel format: an alpha-bearing DDS is
/// blended, anything else is opaque. Nothing is back-face culled, because the
/// level art leans on double-sided quads for spray, shafts and foliage.
fn material_for(
    texture: &str,
    flags: u32,
    op: u32,
    soft: bool,
    index: &mut TextureIndex,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    // Three of these bits are named by the engine itself, in the material
    // fix-up at 0x41be90 whose warnings are "has culling set to none",
    // "has fog set. Turning it off" and "has light cat, but material had
    // lighting turned off":
    //
    //   0x400 / 0x800  cull mode. The engine clears 0x800 and sets 0x400
    //                  unconditionally, so culling is always back-face.
    //   0x40000        fog, which it always clears.
    //   0x100000       lighting enabled.
    //
    // Lighting is the one that matters here. Every level mesh in Jaws lacks
    // 0x100000 and only the characters have it: static scenery is pre-lit into
    // its vertex colours and characters get the dynamic light. Shading scenery
    // anyway is what turned the fish-school billboards into black rectangles,
    // since a flat quad facing away from the sun has nothing to catch.
    let lit = flags & 0x100000 != 0;
    // Additive comes from the texture slot's own blend op, at slot+0x20,
    // which the engine reads: FUN_005fcbd0 branches on material+0x38 -- slot
    // 0's +0x20 -- according to whether it is 0 or 1 versus higher.
    //
    // Across the corpus it is a small enum, and op 3 is unambiguous:
    //
    //   op 0  1228 materials  room, boat, cameraman, surfers, skyclouds
    //   op 1    40            surfboards
    //   op 2   479            beach, shorebreak, crowds, bottom_wall
    //   op 3   146            lightshafts, whitecaps, animclouds, bottom,
    //                         icon_glow_circle / _square / _triangle
    //   op 4     4            fog, starfield
    //
    // The op 3 set includes three meshes named "glow", which is as close to a
    // label as this format gives. It also separates whitecaps (3) from
    // shorebreak (2), which the material flags cannot: those two have
    // identical flags of 0x209413, and whitecap.dds is an opaque texture whose
    // mean colour is (9, 9, 11) -- near black, with bright foam streaks. Drawn
    // any other way it is a black rectangle; added, only the foam shows.
    //
    // This replaces an earlier guess that the absence of material bit 0x8000
    // meant additive. That correlated with lightshafts, bottom_wall and
    // northernlights, but it put bottom_wall in and left whitecaps out, and
    // both were wrong.
    let additive = op == 3;

    let found = (!texture.is_empty())
        .then(|| index.resolve(texture))
        .flatten();
    let blended = found
        .as_ref()
        .is_some_and(|(b, _)| crate::textures::uses_alpha(b));
    let image = found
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
        unlit: !lit || additive,
        // Masked, not blended. Alpha *testing* writes depth and so is
        // independent of draw order, which alpha blending is not: Bevy sorts
        // transparent objects by centre distance, and with the whitecaps
        // centred near the origin and the mountain card 346 units out, the two
        // swapped order as the camera orbited and each took turns painting
        // over the other -- white foam lines crossing in front of a cliff.
        //
        // Testing is also what the original almost certainly did. It is a
        // fixed-function D3D8 game, alpha test is the cheap order-independent
        // option, and its artists would have hit the same sorting problem.
        //
        // The cost is hard-edged cut-outs with no soft fringe. If something
        // genuinely needs graded blending, the engine must record that
        // per-material and this should follow it rather than guess.
        alpha_mode: if additive {
            AlphaMode::Add
        } else if soft {
            // A vertex-alpha gradient has to be blended; masking it leaves
            // holes. These are the near-coplanar ocean sheets, so sorting
            // between them is far less damaging than the sort that put the
            // whitecaps in front of a cliff.
            AlphaMode::Blend
        } else if blended {
            AlphaMode::Mask(0.5)
        } else {
            AlphaMode::Opaque
        },
        // The engine forces back-face culling on every material, so this is
        // not a guess: it clears the front-face bit and sets the back-face one
        // before drawing anything.
        cull_mode: Some(bevy::render::render_resource::Face::Back),
        ..default()
    })
}

/// The beach's lighting for characters (VISUALS.md section 7.1): the TER
/// ambient plus BEACHDATA col 84 / 256 (clamped), and every SCN type-2 light
/// as colour times col 86 with the direction it travels, which is the third
/// column of its matrix. `None` for a scene without a directional light.
fn rider_light(data: &dyn Install, scene: &scene::Scene, terrain: &scene::Terrain, stem: &str) -> Option<crate::look::rider::RiderLight> {
    let row = crate::data::beachdata_in(data).and_then(|t| {
        t.into_iter().find(|b| b.stash().eq_ignore_ascii_case(&stem.replace(' ', "")))
    });
    let c84 = row.as_ref().and_then(|b| b.float(84)).unwrap_or(10.0);
    let c86 = row.as_ref().and_then(|b| b.float(86)).unwrap_or(0.75);
    let amb = terrain.regions.first()?.ambient;
    let ambient = [0, 1, 2].map(|k| (amb[k] + c84 / 256.0).clamp(0.0, 1.0));
    let suns: Vec<([f32; 3], Vec3)> = scene
        .lights()
        .filter_map(|p| {
            let l = p.light.as_ref().filter(|l| l.kind == 2)?;
            // VISUALS 7.5: the light is the po matrix's row 1 (f[1], f[5], f[9]); that
            // points toward the light, so it travels along the negation.
            let dir = -Vec3::new(p.transform[1], p.transform[5], p.transform[9]).normalize_or_zero();
            Some(([l.color[0] * c86, l.color[1] * c86, l.color[2] * c86], dir))
        })
        .collect();
    (!suns.is_empty()).then_some(crate::look::rider::RiderLight { ambient, suns })
}

/// What a sky piece's material said, for `look::sky`: the texture, the flag
/// word, the first slot's blend op and the uv scroll rate.
fn section_info(texture: &str, parsed: Option<&xbmesh::Material>) -> crate::look::sky::SectionInfo {
    crate::look::sky::SectionInfo {
        texture: texture.to_string(),
        flags: parsed.map_or(0, |m| m.flags),
        blend_op: parsed
            .and_then(|m| m.used().next().map(|t| t.blend_op))
            .unwrap_or(0),
        uv_scroll: parsed.map_or([0.0; 2], |m| m.uv_scroll),
    }
}

/// Draw one mesh by name at `world`, outside the level's framing bounds (the
/// region plane is 8760 across; a spawned backdrop is thousands out).
#[allow(clippy::too_many_arguments)]
fn spawn_extra_mesh(
    stash: &st2::Stash,
    by_mesh_name: &HashMap<String, String>,
    name: &str,
    world: Mat4,
    label: &str,
    cache: &mut HashMap<String, Handle<StandardMaterial>>,
    index: &mut TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let Some(asset) = by_mesh_name.get(&name.to_ascii_uppercase()) else { return };
    let Some(entry) = stash.find(asset) else { return };
    let Ok(payload) = stash.payload(entry) else { return };
    let Ok(file) = xbmesh::MeshFile::parse(payload) else { return };
    let Some(mesh) = file.meshes.iter().find(|m| m.name.eq_ignore_ascii_case(name)) else { return };
    for section in &mesh.sections {
        let Some(converted) = crate::assets::section_mesh(&file, mesh, section) else { continue };
        let parsed = file.material(section).ok();
        let texture = parsed
            .as_ref()
            .and_then(|m| m.used().next().map(|t| t.name.clone()))
            .unwrap_or_default();
        let info = section_info(&texture, parsed.as_ref());
        let soft = has_vertex_alpha(&file, mesh, section);
        let material = cache
            .entry(format!("{texture}/{:08x}/{}/{soft}", info.flags, info.blend_op))
            .or_insert_with(|| {
                material_for(&texture, info.flags, info.blend_op, soft, index, images, materials)
            })
            .clone();
        commands.spawn((
            Mesh3d(meshes.add(converted)),
            MeshMaterial3d(material),
            Transform::from_matrix(world),
            crate::viewer_types::Piece(format!("{label} ({name})")),
            info,
        ));
    }
}

/// The `spawn static_entity` entities of the `.BEACH` file that are drawn:
/// a `dont_move` backdrop whose look was checked against the real frames.
/// The rest (the Sebastian pier, the OPEN SEA boat and dolphins) are not read
/// as spawn commands yet.
// TUNED: COSMOS's galaxy is the sky's spiral galaxy in the real frames
// (gfx-ref/cosmos); nothing else spawned has been compared.
const DRAWN_STATICS: &[&str] = &["galaxy"];

/// Draw the `.BEACH` file's spawned static backdrops (`DRAWN_STATICS`): its
/// entity file is the last path part of the first argument, placed at
/// `position x y z`, with each node's own `po` inside it.
#[allow(clippy::too_many_arguments)]
fn spawn_beach_statics(
    stash: &st2::Stash,
    stem: String,
    by_mesh_name: &HashMap<String, String>,
    cache: &mut HashMap<String, Handle<StandardMaterial>>,
    index: &mut TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let wanted = format!("{stem}.BEACH");
    let Some(entry) = stash
        .entries
        .iter()
        .find(|e| e.name().is_ok_and(|n| n.eq_ignore_ascii_case(&wanted)))
        .or_else(|| stash.entries.iter().find(|e| e.name().is_ok_and(|n| n.to_ascii_uppercase().ends_with(".BEACH"))))
    else {
        return;
    };
    let Ok(text) = stash.payload(entry) else { return };
    for line in String::from_utf8_lossy(text).lines() {
        let line = line.split("//").next().unwrap_or("");
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() < 4 || w[0] != "spawn" || w[1] != "static_entity" {
            continue;
        }
        let file = w[2].rsplit(['\\', '/']).next().unwrap_or(w[2]);
        if !DRAWN_STATICS.iter().any(|d| d.eq_ignore_ascii_case(file)) {
            continue;
        }
        let Some(at) = w.iter().position(|t| *t == "position") else { continue };
        let pos: Vec<f32> = w.iter().skip(at + 1).take(3).filter_map(|t| t.parse().ok()).collect();
        let [x, y, z] = pos[..] else { continue };
        let Some(ent) = stash.find(&format!("{}.ENT", file.to_ascii_uppercase())) else { continue };
        let Ok(bytes) = stash.payload(ent) else { continue };
        let Ok(parsed) = chunk::parse_entity(&String::from_utf8_lossy(bytes)) else { continue };
        for node in chunk::nodes(&parsed) {
            let Some(mesh_name) = node.meshfile else { continue };
            let local = node.transform.as_ref().map_or(Mat4::IDENTITY, transform_of);
            let world = Mat4::from_translation(Vec3::new(x, y, z)) * local;
            spawn_extra_mesh(
                stash, by_mesh_name, &mesh_name, world, &file.to_ascii_uppercase(), cache, index, commands,
                meshes, materials, images,
            );
        }
    }
}

/// Load every placed entity of a scene into the world.
#[allow(clippy::too_many_arguments)]
/// Build a level's scenery and its wave.
///
/// `breaks_right` is `BEACHDATA.DAT` column 7, the engine's `DAT_00952a20`,
/// which mirrors the breaking line.
pub fn load(
    stash: &st2::Stash,
    scene: &scene::Scene,
    terrain: &scene::Terrain,
    breaks_right: bool,
    index: &mut TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    data: &dyn Install,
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
        full_radius: 0.0,
        play_centre: Vec3::ZERO,
        play_radius: 0.0,
        skipped_region: None,
        wave: None,
    };
    // The scene says where its camera belongs: CAMERA_CAPSULE is a 2.3-radius
    // marker the game places at the surfable area. Framing on it instead of on
    // the whole level is the difference between the game's view and an aerial
    // one -- and it matters for more than taste, because the sky dome's floor
    // sits 624 units below the water line and tiles its texture eleven times.
    // Seen from near the water it compresses into a band at the horizon; seen
    // from 2,250 units up it is a field of tiled suns.
    let capsule = scene
        .geometry()
        .find(|p| p.kind.eq_ignore_ascii_case("CAMERA_CAPSULE"))
        .map(|p| Vec3::new(p.transform[3], p.transform[7], p.transform[11]));
    let mut pieces: Vec<Piece> = Vec::new();

    // The terrain region mesh `<BEACH>R` (VISUALS.md section 4.1): a flat plane
    // at y = -625 textured with the sky and the only mesh with the fog flag.
    // It is the far "sea" past the end of the water, drawn after the scene
    // loop below by `spawn_region`.
    out.skipped_region = terrain.region_mesh().map(str::to_string);

    // The first scene entity named `northernlights`, which row 0's effects
    // update cycles (`look::northern`).
    let mut northern_seen = false;
    for placement in scene.geometry() {
        let northern = !northern_seen && placement.name.eq_ignore_ascii_case("northernlights");
        northern_seen |= northern;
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
            // The wall ring (BEACHDATA name column 6) is drawn: the game
            // always draws it, centred on the eye (UNDERWATER.md 3.2, 3.5;
            // `underwater` places it each frame). It once poked out at its
            // authored origin past the end of the wave.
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
                let Some(converted) = crate::assets::section_mesh(&file, mesh, section) else {
                    continue;
                };
                out.triangles += converted.indices().map_or(0, |i| i.len()) / 3;
                out.sections += 1;
                let parsed = file.material(section).ok();
                let texture = parsed
                    .as_ref()
                    .and_then(|m| m.used().next().map(|t| t.name.clone()))
                    .unwrap_or_default();
                let flags = parsed.as_ref().map_or(0, |m| m.flags);
                let op = parsed
                    .as_ref()
                    .and_then(|m| m.used().next().map(|t| t.blend_op))
                    .unwrap_or(0);
                let soft = has_vertex_alpha(&file, mesh, section);
                let material = cache
                    .entry(format!("{texture}/{flags:08x}/{op}/{soft}"))
                    .or_insert_with(|| {
                        material_for(&texture, flags, op, soft, index, images, materials)
                    })
                    .clone();
                let piece = commands
                    .spawn((
                        Mesh3d(meshes.add(converted)),
                        MeshMaterial3d(material.clone()),
                        Transform::from_matrix(world),
                        crate::viewer_types::Piece(format!("{} ({})", placement.kind, mesh_name)),
                        section_info(&texture, parsed.as_ref()),
                    ))
                    .id();
                if northern {
                    commands
                        .entity(piece)
                        .insert(crate::look::northern::NorthernLightsNode { loaded: material, flags });
                }
            }
        }
    }
    if let Some(name) = out.skipped_region.clone() {
        spawn_extra_mesh(
            stash, &by_mesh_name, &name, Mat4::IDENTITY, "REGION", &mut cache, index, commands, meshes,
            materials, images,
        );
    }
    if let Some(light) = rider_light(data, scene, terrain, &terrain_stem(scene)) {
        info!("rider light: ambient {:?}, {} sun(s) {:?}", light.ambient, light.suns.len(), light.suns);
        commands.insert_resource(light);
    }
    spawn_beach_statics(stash, terrain_stem(scene), &by_mesh_name, &mut cache, index, commands, meshes, materials, images);
    // The wave itself. A beach does not place it like scenery -- there is no
    // entity for it in the .SCN -- because it is not part of the set: the
    // .BEACH table lists two or three waves the game can hand you off one
    // grid, differing in the scale it multiplies every height by and in the
    // .BREAK script that drives them.
    //
    // Of those, draw the one nearest scale 1.0, so the shape on screen is as
    // close to as-authored as the beach offers.
    if let Some(info) = load_wave(
        stash,
        &terrain_stem(scene),
        breaks_right,
        index,
        commands,
        meshes,
        materials,
        images,
        data,
    ) {
        pieces.push(Piece {
            centre: (info.min + info.max) * 0.5,
            radius: (info.max - info.min).length() * 0.5,
        });
        out.triangles += info.triangles;
        out.sections += 1;
        out.drawn += 1;
        out.wave = Some(info);
    }

    let (min, max, backdrops, cutoff) = substantive_bounds(&pieces);
    out.min = min;
    out.max = max;
    out.backdrops = backdrops;
    out.cutoff = cutoff;
    let centre = (min + max) * 0.5;
    out.full_radius = pieces
        .iter()
        .map(|p| p.centre.distance(centre) + p.radius)
        .fold(0.0f32, f32::max);
    // The median piece radius is a good stand-in for "the part you play in":
    // for Jaws it is the whitecaps sheet at 404, which frames the near ocean
    // with the cliffs in the distance.
    let mut radii: Vec<f32> = pieces.iter().map(|p| p.radius).collect();
    radii.sort_by(f32::total_cmp);
    out.play_centre = capsule.unwrap_or(centre);
    out.play_radius = radii
        .get(radii.len() / 2)
        .copied()
        .unwrap_or(10.0)
        .clamp(10.0, 1200.0);
    out
}

/// Find this stash's `.BEACH`, pick a wave from it, and draw that grid.
///
/// Returns `None` when the stash has no `.BEACH` (the front end and `COSMOS`
/// do not), when its rows are unreadable, or when the grid it names is not in
/// the stash -- which happens for exactly one shipped beach, `TEA EVE`, whose
/// table spells the grid `teaeve` while the file is `TEA EVE.WAVE`.
#[allow(clippy::too_many_arguments)]
fn load_wave(
    stash: &st2::Stash,
    stem: &str,
    breaks_right: bool,
    index: &mut TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    data: &dyn Install,
) -> Option<crate::wave::WaveInfo> {
    // Seven stashes ship both `NAME.BEACH` and `NAME2.BEACH`. For Jaws the two
    // tables name the same grid at the same three scales and differ only in
    // their `.BREAK` scripts and durations, so the `2` is a second wave
    // personality for one spot rather than a different beach. Prefer the one
    // named after the scene; the `2` is reachable by its own scene.
    // The board is spawned here but has no mesh yet: its textures are named
    // per rider, and who rides is not known until the beach's demo is read.
    let mut spawned_board: Option<Entity> = None;
    let mut surfer_start: Option<(f32, f32)> = None;
    let wanted_beach = format!("{stem}.BEACH");
    let beach_entry = stash
        .entries
        .iter()
        .find(|e| e.name().is_ok_and(|n| n == wanted_beach))
        .or_else(|| {
            stash
                .entries
                .iter()
                .find(|e| e.name().is_ok_and(|n| n.ends_with(".BEACH")))
        })?;
    let beach_name = beach_entry.name().ok()?;
    let rows = wave::parse_beach(stash.payload(beach_entry).ok()?).ok()?;
    // A beach with no `wave` line (OPENSEA) takes the engine's default grid
    // name, scale 1 and no break script (`FUN_005bb0f0`).
    let default_row = wave::BeachWave {
        score: "A".to_string(),
        wave: wave::DEFAULT_WAVE.to_string(),
        brk: String::new(),
        wavedata: stem.to_string(),
        scale: 1.0,
        duration: 0.0,
        life: 0.0,
        rest: Vec::new(),
    };
    let row = rows
        .iter()
        .min_by(|a, b| (a.scale - 1.0).abs().total_cmp(&(b.scale - 1.0).abs()))
        .unwrap_or(&default_row);

    // `<wave>.WAVE`, else `<level name>.WAVE` (TEAEVE names a grid that no
    // stash holds and loads `TEA EVE.WAVE`).
    let level_name = crate::data::beachdata_in(data)
        .and_then(|t| {
            t.iter()
                .find(|b| b.stash().eq_ignore_ascii_case(&stem.replace(' ', "")))
                .map(|b| b.level_name().to_string())
        })
        .unwrap_or_default();
    let found = wave::resolve_wave_file(&row.wave, &level_name, |n| stash.find(n).is_some());
    let Some(wanted) = found else {
        warn!("{beach_name} names {}.WAVE, which is not in this stash", row.wave);
        return None;
    };
    let Some(entry) = stash.find(&wanted) else { return None };
    let grid = match wave::Wave::parse(stash.payload(entry).ok()?) {
        Ok(g) => g,
        Err(err) => {
            warn!("{wanted}: {err}");
            return None;
        }
    };
    // The .BREAK the table names, which drives this wave. A missing or
    // unparsable one is not fatal: the grid still draws.
    let break_name = format!("{}.BREAK", row.brk.to_ascii_uppercase());
    let script = stash
        .find(&break_name)
        .and_then(|e| stash.payload(e).ok())
        .and_then(|bytes| match breakfile::BreakScript::parse(bytes) {
            Ok(s) => Some(s),
            Err(err) => {
                warn!("{break_name}: {err}");
                None
            }
        });

    // The palette and the look key on the label's leading letters, so a
    // fallback grid ("TEA EVE.WAVE") is labelled with the scene's own name.
    let label = if wanted.eq_ignore_ascii_case(&format!("{}.WAVE", row.wave)) {
        format!("{wanted} {}", row.score)
    } else {
        format!("{}.WAVE {}", stem.replace(' ', ""), row.score)
    };
    let (triangles, min, max) =
        crate::wave::spawn(&grid, row.scale, &label, commands, meshes, materials);

    // The recovered mode curves, built from this grid plus the constants in
    // the binary. Reported so the numbers can be checked by eye against the
    // wave they came from.
    let curves = crate::wave::BreakCurves::build(&grid, row.scale);
    for (i, c) in curves.curves.iter().enumerate() {
        if let Some(c) = c {
            let (lo, hi) = c.plateau(ksps_formats::wavemode::Stage { stage: 2, k: 0.0 });
            info!(
                "mode curve {:<9} delta {:7.2}  origin {:8.2}  span {:7.2}  \
                 plateau at rest x {:7.2}..{:7.2}  break lasts {:.1} units",
                ksps_formats::breakfile::MODE_NAMES[i],
                c.delta,
                c.origin,
                c.span,
                lo,
                hi,
                ksps_formats::breakfile::Mode::from_index(i)
                    .map_or(0.0, ksps_formats::wavemode::ModeCurve::break_length)
            );
        }
    }
    commands.insert_resource(curves);
    crate::wave::spawn_break_band(commands, meshes, materials);

    // The wave as the engine actually builds it: warped by the breaking line.
    // The game's own water textures, named by the engine at `0x684654`.
    // `.IFL` sequences resolve to their first frame through the index, which
    // is also how the viewer handles every other animated texture.
    // The game tilts the water normal along the face only (look/ripple.rs).
    // Its size is the beach's BumpScale (BEACHDATA column 46).
    let bump = crate::data::beachdata_in(data)
        .and_then(|t| {
            t.iter()
                .find(|b| b.stash().eq_ignore_ascii_case(&stem.replace(' ', "")))
                .and_then(|b| b.float(46))
        })
        .unwrap_or(1.0);
    info!("water ripple: BumpScale {bump}");
    // Every frame: wtcnormal is a 110-frame sequence on every beach, and
    // one frame of it is a still photograph of moving water.
    let mut normal = Vec::new();
    let mut glow = Vec::new();
    let mut sources: Vec<Image> = Vec::new();
    for variant in index.variants("wtcnormal") {
        if let Some(image) = index
            .resolve(&variant)
            .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
        {
            sources.push(image);
        }
    }
    if sources.is_empty()
        && let Some(image) = index
            .resolve("wtcnormal")
            .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
    {
        sources.push(image);
    }
    for image in sources {
        if let Some(g) = crate::look::ripple::glow_map(&image, bump) {
            glow.push(images.add(g));
        }
        let t = crate::look::ripple::tilt_map(&image, bump * crate::look::ripple::LIT)
            .unwrap_or(image);
        normal.push(images.add(t));
    }
    let water = crate::wave::WaterTextures {
        normal,
        glow,
        // Every frame of the sequence, not just the first: FomE is an .IFL
        // and the beaches that have it ship FOME0000 to FOME0050.
        foam: {
            let mut frames = Vec::new();
            for variant in index.variants("FomE") {
                if let Some(image) = index
                    .resolve(&variant)
                    .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
                {
                    frames.push(images.add(image));
                }
            }
            frames
        },
    };
    info!(
        "water textures: wtcnormal {} frame(s), FomE {} frame(s)",
        water.normal.len(),
water.foam.len()
    );
    if let Some(mesh) =
        crate::wave::spawn_warped(&grid, row.scale, &label, water, commands, meshes, materials)
        && let Some(surface) = crate::prepare::memo(&format!("surface/{wanted}/{}", row.scale), || {
            ksps_formats::wavemode::Surface::build(&grid, row.scale)
        })
    {
        info!(
            "warped surface: {} columns, each sampling the profile at its own              breaking-line value (FUN_005c0030 does this at 11)",
            crate::wave::WARP_COLUMNS
        );
        if let Some(r) = ksps_formats::wavemode::Ripple::build(&surface.index_to_x) {
            info!(
                "ripple: a seventh mode object, period {:.2} over the crest; \
                 taken alone when no break is in effect",
                r.period
            );
        }
        let ripple = ksps_formats::wavemode::Ripple::build(&surface.index_to_x);
        // A board to ride it. Wave coordinates, so it starts partway along
        // the crest and partway up the face.
        let rows = (grid.z_samples - 1) as f32;
        let start_x = surface.index_to_x.eval((grid.x_samples - 1) as f32 * 0.55);
        surfer_start = Some((start_x, rows));
        let board_entity = commands
            .spawn((
                Transform::IDENTITY,
                Visibility::default(),
                crate::game_types::Board,
                crate::viewer_types::Piece("SURFBOARD".to_string()),
            ))
            .id();
        spawned_board = Some(board_entity);
        info!(
            "board: arrow keys to ride -- left/right drive along the crest, \
             up/down climb and drop the face"
        );

        commands.insert_resource(crate::wave::WarpState {
            grid: grid.clone(),
            surface,
            scale: row.scale,
            mesh,
            // Which way the wave breaks: `DAT_00952a20`, which the engine
            // sets from column 7 of `BEACHDATA.DAT`.
            mirrored: breaks_right,
            ripple,
            life: row.life,
            ride_line: grid.marker_spline(),
        });
    }
    let (active_min, active_max) = grid.active_bounds(row.scale, 0.5);
    Some(crate::wave::WaveInfo {
        board: spawned_board,
        surfer_start,
        beach: beach_name,
        active_min: Vec3::from(active_min),
        active_max: Vec3::from(active_max),
        wavedata: row.wavedata.clone(),
        life: row.life,
        grid: format!("{wanted} {}x{}", grid.x_samples, grid.z_samples),
        scale: row.scale,
        duration: row.duration,
        triangles,
        height: grid.height_span(row.scale),
        min,
        max,
        script,
        script_name: break_name,
    })
}

/// The scene's own name, taken from the terrain file it names.
///
/// `.SCN` files do not record their own name, but every one names a `.TER`
/// alongside it -- `JAWS.SCN` names `Jaws.ter` -- and the `.BEACH` shares that
/// stem. Uppercased, because stash names are.
fn terrain_stem(scene: &scene::Scene) -> String {
    scene
        .terrain
        .rsplit_once('.')
        .map_or(scene.terrain.as_str(), |(stem, _)| stem)
        .to_ascii_uppercase()
}
