//! The rider and his board: the surfer's skinned mesh hung from an anchor the
//! ride moves, his clip names, and the board mesh in his graphics.

use std::collections::{BTreeSet, HashMap};

use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use ksps_formats::{anmx, chunk, surferdata, xbmesh};

use crate::assets::section_mesh;
use crate::game_types::{RiderAnchor, RiderClips};
use crate::{anim, textures};

/// The clip the rider holds while surfing.
///
/// `ALL_W_1_R_GOB` is what the Bells recording plays at rest -- W for wave, R
/// for right, GOB for goofy-on-backside -- so it is the game's own choice of
/// pose for this situation rather than one picked by eye.
pub const RIDING_CLIP: &str = "ALL_W_1_R_GOB.ANMX";

/// Hang the board's mesh off the board entity, with its rider's graphics.
///
/// `BOARD.XBMESH` names its textures by bare stems -- `brdtop`, `brdbot`,
/// `fnbld`, `fnbl`, `fnwhd` -- and nothing in the data is called that. Each
/// surfer's own stash holds them prefixed with his initials, which is the
/// runtime prefixing this viewer already suspected for board and fin names.
/// So the prefix is tried first and the bare stem second.
///
/// Returns false when the mesh cannot be reached, so the caller can fall back
/// to the generated outline.
fn spawn_board_mesh(
    board: Entity,
    initials: &str,
    index: &mut textures::TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> bool {
    const MESH: &str = "BOARD.XBMESH";
    let Some(bytes) = index.exact(MESH) else {
        return false;
    };
    let Ok(file) = xbmesh::MeshFile::parse(&bytes) else {
        return false;
    };
    let Some(mesh) = file.meshes.first() else {
        return false;
    };

    let mut cache: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let mut spawned = 0usize;
    let mut unresolved: BTreeSet<String> = BTreeSet::new();
    // Which way the model's nose points. The board is drawn by mapping its
    // local +Z to the direction of travel, and a rider reports the rail
    // leading instead of the nose, so the model's long axis is worth knowing
    // rather than assuming.
    {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for section in &mesh.sections {
            if let Some(m) = section_mesh(&file, mesh, section) {
                if let Some(bevy::render::mesh::VertexAttributeValues::Float32x3(ps)) =
                    m.attribute(Mesh::ATTRIBUTE_POSITION)
                {
                    for v in ps {
                        for k in 0..3 {
                            lo[k] = lo[k].min(v[k]);
                            hi[k] = hi[k].max(v[k]);
                        }
                    }
                }
            }
        }
        let span = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        let long = if span[0] >= span[1] && span[0] >= span[2] {
            "X"
        } else if span[2] >= span[1] {
            "Z"
        } else {
            "Y"
        };
        info!(
            "BOARD.XBMESH extents: x {:.2}..{:.2} y {:.2}..{:.2} z {:.2}..{:.2}  spans {:.2},{:.2},{:.2}  long axis {long}",
            lo[0], hi[0], lo[1], hi[1], lo[2], hi[2], span[0], span[1], span[2]
        );
    }
    for section in &mesh.sections {
        let Some(converted) = section_mesh(&file, mesh, section) else {
            continue;
        };
        let texture = file
            .material(section)
            .ok()
            .and_then(|m| m.used().next().map(|t| t.name.clone()))
            .unwrap_or_default();
        let material = cache
            .entry(texture.clone())
            .or_insert_with(|| {
                let prefixed = format!("{initials}_{texture}");
                let image = index
                    .resolve(&prefixed)
                    .or_else(|| index.resolve(&texture))
                    .and_then(|(bytes, label)| textures::decode(&bytes, &label))
                    .map(|image| images.add(image));
                if image.is_none() && !texture.is_empty() {
                    unresolved.insert(texture.clone());
                }
                materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    base_color_texture: image,
                    perceptual_roughness: 0.6,
                    reflectance: 0.05,
                    // The board is a thin shell, so it is drawn from both
                    // sides rather than vanishing when seen from underneath.
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                })
            })
            .clone();
        let piece = commands
            .spawn((
                Mesh3d(meshes.add(converted)),
                MeshMaterial3d(material),
                Transform::IDENTITY,
            ))
            .id();
        commands.entity(piece).insert(ChildOf(board));
        spawned += 1;
    }
    if spawned == 0 {
        return false;
    }
    info!(
        "board: {MESH}, {spawned} section(s), textures prefixed {initials}_{}",
        if unresolved.is_empty() {
            String::new()
        } else {
            format!(" ({} unresolved: {})", unresolved.len(), unresolved
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", "))
        }
    );
    true
}

/// Load the surfer and hang him off an anchor that follows the board.
///
/// Returns nothing: failure here leaves the level perfectly usable, so every
/// step warns and gives up rather than taking the viewer down with it.
#[allow(clippy::too_many_arguments)]
pub fn spawn_rider(
    surfer_id: Option<usize>,
    board: Option<Entity>,
    index: &mut textures::TextureIndex,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    bindposes: &mut Assets<SkinnedMeshInverseBindposes>,
) {
    // The roster says which files a surfer is drawn from. Without it, or
    // without an id, the title character rides.
    let roster = index
        .exact("SURFERDATA.DAT")
        .and_then(|b| surferdata::parse(&b).inspect_err(|err| warn!("{err}")).ok())
        .unwrap_or_default();
    let who = surfer_id
        .and_then(|id| surferdata::by_id(&roster, id).cloned())
        .or_else(|| surferdata::find(&roster, "KellySlater").cloned());
    let (mesh_name, entity_name, who_name) = match &who {
        Some(s) => (s.mesh_file(), s.entity_file(), s.display_name().to_string()),
        None => (
            "KELLYSLATER.XBMESH".to_string(),
            "KELLYSLATER.ENT".to_string(),
            "Kelly Slater".to_string(),
        ),
    };

    let Some(bytes) = index.exact(&mesh_name) else {
        return warn!("{mesh_name} not found; riding with no surfer");
    };
    let file = match xbmesh::MeshFile::parse(&bytes) {
        Ok(f) => f,
        Err(err) => return warn!("{mesh_name}: {err}"),
    };
    let Some(mesh) = file.meshes.first() else {
        return warn!("{mesh_name} has no meshes");
    };

    let entity = index.exact(&entity_name).and_then(|b| {
        chunk::parse_entity(&String::from_utf8_lossy(&b))
            .inspect_err(|err| warn!("{entity_name}: {err}"))
            .ok()
    });
    let clip = index.exact(RIDING_CLIP).and_then(|b| {
        anmx::Animation::parse(&b)
            .inspect_err(|err| warn!("{RIDING_CLIP}: {err}"))
            .ok()
    });
    let Some((rig, inverse)) = anim::build(
        &file,
        mesh,
        entity.as_ref(),
        clip,
        RIDING_CLIP.to_string(),
        commands,
    ) else {
        return warn!("{mesh_name} is not skinned; riding with no surfer");
    };

    // The anchor, and the rig's roots hung from it.
    // Where his feet are, by the mesh's own bounds.
    let lift = mesh.bounds.radius - mesh.bounds.center[1];
    let anchor = commands
        .spawn((
            RiderAnchor(lift),
            Transform::IDENTITY,
            Visibility::default(),
        ))
        .id();
    let mut roots = 0usize;
    for (bone, &joint) in rig.bones.iter().zip(&rig.joints) {
        if bone.parent.is_none() {
            commands.entity(joint).insert(ChildOf(anchor));
            roots += 1;
        }
    }
    info!("rider: {roots} root bone(s) hung from the anchor, lifted {lift:.2} to start");

    let skin = SkinnedMesh {
        inverse_bindposes: bindposes.add(SkinnedMeshInverseBindposes::from(inverse)),
        joints: rig.joints.clone(),
    };
    let mut cache: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let mut sections = 0usize;
    // Every section's material id, in mesh order: the outfit's hide lists
    // look sections up by it (`look::outfit`).
    let mesh_ids: std::sync::Arc<[u32]> = mesh
        .sections
        .iter()
        .map(|s| crate::look::outfit::material_id(&bytes, s.material_offset))
        .collect();
    for section in &mesh.sections {
        let Some(converted) = section_mesh(&file, mesh, section) else {
            continue;
        };
        sections += 1;
        let texture = file
            .material(section)
            .ok()
            .and_then(|m| m.used().next().map(|t| t.name.clone()))
            .unwrap_or_default();
        let material = cache
            .entry(texture.clone())
            .or_insert_with(|| {
                let image = index
                    .resolve(&texture)
                    .and_then(|(bytes, label)| textures::decode(&bytes, &label))
                    .map(|image| images.add(image));
                materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    base_color_texture: image,
                    perceptual_roughness: 0.8,
                    reflectance: 0.05,
                    ..default()
                })
            })
            .clone();
        // Its outfit tag (column 42, `look::outfit`): the material id and,
        // for an `.IFL` texture, the frames.
        let outfit = crate::look::outfit::RiderSection {
            index: section.index,
            mesh_ids: mesh_ids.clone(),
            frames: if texture.is_empty() { Vec::new() } else { index.ifl_frames(&texture) },
        };
        commands.spawn((
            Mesh3d(meshes.add(converted)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            outfit,
            skin.clone(),
            // A skinned mesh keeps the bounding box of its bind pose, so once
            // the joints are carried out to the board the renderer culls it
            // against a box that is no longer where the vertices are.
            bevy::camera::visibility::NoFrustumCulling,
        ));
    }

    // What this surfer's own clips are called, falling back to the shared
    // ones where an aux stash is missing.
    let initials = who
        .as_ref()
        .map(|s| s.initials().to_ascii_uppercase())
        .unwrap_or_default();
    let mut pick = |named: String, shared: &str| -> String {
        if !initials.is_empty() && index.exact(&named).is_some() {
            named
        } else {
            shared.to_string()
        }
    };
    let clips = RiderClips {
        paddle: "ALL_LIE_PADDEL.ANMX".to_string(),
        take_off: "ALL_TAKE_OFF_REG_1.ANMX".to_string(),
        // The shared clips the recordings play in these states.
        // What the recordings hold most of their tube time in.
        tube: "ALL_TRK_TUBE_FS_1.ANMX".to_string(),
        // The clips the recordings hold these states in.
        floater: "ALL_TRK_FLOAT_L_C_1.ANMX".to_string(),
        aerial: "ALL_TRK_AERIAL_HOP_DOWN.ANMX".to_string(),
        snap_left: "ALL_TRN_SNAP_L_1.ANMX".to_string(),
        snap_right: "ALL_TRN_SNAP_R_1.ANMX".to_string(),
        slide_left: "ALL_TRN_L_TAILSLIDE_1.ANMX".to_string(),
        slide_right: "ALL_TRN_R_TAILSLIDE_1.ANMX".to_string(),
        falling: "ALL_BAS_FREEFALL_1.ANMX".to_string(),
        stand: pick(
            format!("{initials}_BAS_STAND_1.ANMX"),
            "ALL_W_1_R_GOB.ANMX",
        ),
        carve_left: pick(
            format!("{initials}_TRN_CARVE_L_1.ANMX"),
            "ALL_W_1_L_GOB.ANMX",
        ),
        carve_right: pick(
            format!("{initials}_TRN_CARVE_R_1.ANMX"),
            "ALL_W_1_R_GOB.ANMX",
        ),
    };
    // The board wears this rider's graphics, so it is built here rather than
    // with the wave, which happens before anyone is cast.
    if let Some(board) = board
        && !spawn_board_mesh(board, &initials, index, commands, meshes, materials, images)
    {
        // No BOARD.XBMESH: the generated outline, which is what the viewer
        // rode on before the real one could be reached.
        let stand_in = commands
            .spawn((
                Mesh3d(meshes.add(crate::game_types::board_mesh())),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.98, 0.78, 0.16),
                    unlit: true,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                })),
                Transform::IDENTITY,
            ))
            .id();
        commands.entity(stand_in).insert(ChildOf(board));
    }

    info!(
        "rider poses: paddle {} / stand {} / carve {} {} / snap {} {} / slide {} {}",
        clips.paddle,
        clips.stand,
        clips.carve_left,
        clips.carve_right,
        clips.snap_left,
        clips.snap_right,
        clips.slide_left,
        clips.slide_right,
    );
    commands.insert_resource(clips);

    info!(
        "rider: {who_name} from {mesh_name}, {} bones over {sections} section(s), holding {}; bounds r={:.2} about ({:.2} {:.2} {:.2})",
        rig.bones.len(),
        rig.clip_name,
        mesh.bounds.radius,
        mesh.bounds.center[0],
        mesh.bounds.center[1],
        mesh.bounds.center[2],
    );
    commands.insert_resource(rig);
}
