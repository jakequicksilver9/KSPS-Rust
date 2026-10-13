//! A Bevy viewer for the game's own assets.
//!
//! This exists to make the format work falsifiable. A document claiming
//! 216,339 valid vertices is one thing; a correctly shaped, correctly lit
//! model on screen is another, and any residual misreading of the mesh format
//! shows up immediately as geometry that looks wrong.
//!
//! Usage:
//!
//! ```text
//! ksp-viewer                             # Kelly Slater, from the default install
//! ksp-viewer SURFERS/BRUCEIRO.ST2        # the first mesh in another stash
//! ksp-viewer FRONTEND.ST2 ROOM.XBMESH    # a named mesh
//! ```
//!
//! `KSP_DATA` overrides where `Game/Data` is found.

mod textures;

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use ksp_formats::{st2, xbmesh};

/// What the viewer was asked to show, resolved before Bevy starts so a bad
/// path fails immediately with a clear message rather than on a blank window.
#[derive(Resource)]
struct Request {
    stash: PathBuf,
    mesh: Option<String>,
}

/// The model's bounding sphere, used to frame the camera and set orbit scale.
#[derive(Resource)]
struct Framing {
    center: Vec3,
    radius: f32,
}

#[derive(Component)]
struct Orbit;

fn data_root() -> PathBuf {
    if let Some(p) = std::env::var_os("KSP_DATA") {
        return PathBuf::from(p);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(|r| r.join("Kelly Slater's Pro Surfer/Game/Data"))
        .unwrap_or_default()
}

fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let stash_arg = args.next().unwrap_or_else(|| "SURFERS/KELLYSLA.ST2".into());
    let mesh = args.next();

    let root = data_root();
    let stash = if Path::new(&stash_arg).is_file() {
        PathBuf::from(&stash_arg)
    } else {
        root.join(&stash_arg)
    };
    if !stash.is_file() {
        eprintln!(
            "cannot find {}\n\
             Pass a path to a .ST2 file, or set KSP_DATA to the game's Game/Data directory.",
            stash.display()
        );
        return AppExit::error();
    }

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!(
                    "KSP viewer — {}",
                    stash.file_name().unwrap_or_default().to_string_lossy()
                ),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(Request { stash, mesh })
        .insert_resource(GlobalAmbientLight {
            brightness: 220.0,
            ..default()
        })
        .add_systems(Startup, load_mesh)
        .add_systems(Update, orbit)
        .run()
}

/// Convert one XBMESH section into a Bevy mesh.
///
/// Sections share a vertex buffer and differ only in their slice of the index
/// buffer, but Bevy wants one mesh per material, so each section gets its own
/// mesh over just the vertices it references. The remap keeps those meshes
/// small instead of carrying the whole buffer each time.
fn section_mesh(
    file: &xbmesh::MeshFile,
    mesh: &xbmesh::Mesh,
    section: &xbmesh::Section,
) -> Option<Mesh> {
    let geom = file.geometry(section)?;
    let triangles = file.triangles(section).ok()?;
    if triangles.is_empty() {
        return None;
    }

    let mut remap = vec![u32::MAX; geom.vertex_count as usize];
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::with_capacity(triangles.len() * 3);

    for tri in &triangles {
        for &i in tri {
            let slot = &mut remap[usize::from(i)];
            if *slot == u32::MAX {
                let v = file.vertex(mesh, geom, u32::from(i)).ok()?;
                *slot = positions.len() as u32;
                positions.push(v.position);
                normals.push(v.normal);
                // No V flip: Bevy's UV origin is top-left, the same as the
                // D3D convention the game authored against. Flipping here is
                // what turned the face upside down.
                uvs.push(v.uv);
                // Stored as a D3DCOLOR: alpha in the high byte, then R, G, B.
                let c = v.color;
                colors.push([
                    ((c >> 16) & 0xFF) as f32 / 255.0,
                    ((c >> 8) & 0xFF) as f32 / 255.0,
                    (c & 0xFF) as f32 / 255.0,
                    ((c >> 24) & 0xFF) as f32 / 255.0,
                ]);
            }
            indices.push(*slot);
        }
    }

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

fn load_mesh(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    request: Res<Request>,
) {
    let bytes = match std::fs::read(&request.stash) {
        Ok(b) => b,
        Err(err) => {
            error!("{}: {err}", request.stash.display());
            return;
        }
    };
    let stash = match st2::Stash::parse(&bytes) {
        Ok(s) => s,
        Err(err) => {
            error!("{}: {err}", request.stash.display());
            return;
        }
    };

    // A texture is usually not in the stash that references it, so index every
    // stash. Only headers and indexes are read, so this is cheap.
    let mut index = textures::TextureIndex::build(&data_root(), &request.stash);
    info!(
        "indexed {} texture assets across the data directory",
        index.len()
    );

    // Either the mesh the user named, or the largest one in the stash, which is
    // almost always the thing worth looking at.
    let entry = match &request.mesh {
        Some(name) => stash.find(name),
        None => stash
            .entries
            .iter()
            .filter(|e| e.name().is_ok_and(|n| n.ends_with(".XBMESH")))
            .max_by_key(|e| e.size),
    };
    let Some(entry) = entry else {
        error!("no .XBMESH found in {}", request.stash.display());
        return;
    };
    let payload = match stash.payload(entry) {
        Ok(p) => p,
        Err(err) => return error!("{err}"),
    };
    let file = match xbmesh::MeshFile::parse(payload) {
        Ok(f) => f,
        Err(err) => {
            error!("{}: {err}", entry.name().unwrap_or_default());
            return;
        }
    };

    let mut sections = 0usize;
    let mut triangles = 0usize;
    let mut center = Vec3::ZERO;
    let mut radius = 1.0f32;
    // Many sections share one texture — the frontend room has 95 sections over
    // far fewer images — so cache by name rather than decoding per section.
    let mut cache: HashMap<String, Handle<StandardMaterial>> = HashMap::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();

    for mesh in &file.meshes {
        center = Vec3::from(mesh.bounds.center);
        radius = mesh.bounds.radius.max(0.001);
        for section in &mesh.sections {
            let Some(converted) = section_mesh(&file, mesh, section) else {
                continue;
            };
            triangles += converted.indices().map_or(0, |i| i.len()) / 3;
            sections += 1;

            let texture = file
                .material(section)
                .ok()
                .and_then(|m| m.used().next().map(|t| t.name.clone()));
            let material = match &texture {
                Some(name) if !name.is_empty() => match cache.get(name) {
                    Some(handle) => handle.clone(),
                    None => {
                        let image = index
                            .resolve(name)
                            .and_then(|(bytes, label)| textures::decode(&bytes, &label))
                            .map(|image| images.add(image));
                        if image.is_none() {
                            missing.insert(name.clone());
                        }
                        let handle = materials.add(StandardMaterial {
                            base_color: Color::WHITE,
                            base_color_texture: image,
                            perceptual_roughness: 0.8,
                            // The game is a fixed-function D3D8 title with no
                            // specular on world geometry; leaving it on makes
                            // everything look wet.
                            reflectance: 0.05,
                            ..default()
                        });
                        cache.insert(name.clone(), handle.clone());
                        handle
                    }
                },
                _ => cache
                    .entry(String::new())
                    .or_insert_with(|| {
                        materials.add(StandardMaterial {
                            base_color: Color::srgb(0.82, 0.80, 0.78),
                            perceptual_roughness: 0.8,
                            reflectance: 0.05,
                            ..default()
                        })
                    })
                    .clone(),
            };

            commands.spawn((
                Mesh3d(meshes.add(converted)),
                MeshMaterial3d(material),
                Transform::IDENTITY,
            ));
        }
    }

    info!(
        "{}: {} mesh(es), {sections} section(s), {triangles} triangles, {} bones, {} texture(s)",
        entry.name().unwrap_or_default(),
        file.meshes.len(),
        file.meshes.iter().map(|m| m.bone_count).sum::<usize>(),
        cache.len(),
    );
    if !missing.is_empty() {
        // Named but unresolvable textures are expected for a few assets: the
        // game prefixes some board and fin names per surfer at runtime.
        warn!(
            "{} texture(s) not found: {}",
            missing.len(),
            missing
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    commands.insert_resource(Framing { center, radius });

    commands.spawn((
        DirectionalLight {
            illuminance: 9_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        Transform::from_translation(center + Vec3::new(0.0, 0.0, radius * 3.0))
            .looking_at(center, Vec3::Y),
        Orbit,
    ));
}

/// Slowly orbit the model, so its silhouette can be read from every side.
fn orbit(
    time: Res<Time>,
    framing: Option<Res<Framing>>,
    mut camera: Query<&mut Transform, With<Orbit>>,
) {
    let Some(framing) = framing else { return };
    let angle = time.elapsed_secs() * TAU / 12.0;
    for mut transform in &mut camera {
        let distance = framing.radius * 3.0;
        transform.translation = framing.center
            + Vec3::new(
                angle.sin() * distance,
                framing.radius * 0.35,
                angle.cos() * distance,
            );
        transform.look_at(framing.center, Vec3::Y);
    }
}
