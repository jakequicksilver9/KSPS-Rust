//! Loading a beach, or a single mesh, from the game's data into the world.
//!
//! Every read goes through [`Data`](crate::data::Data); nothing here touches a
//! file system or an asset folder. The ride (the rider, its handling, the surfer's start)
//! is the viewer's, and joins in through [`RideHooks`].
use std::collections::{BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::text::FontSize;
use ksps_formats::install::Install;
use ksps_formats::{anmx, chunk, scene, st2, xbmesh};

use crate::data::{Data, beachdata_in};
use crate::viewer_types::*;
use crate::{anim, demo, level, prepare, spray, textures, wave};

/// The texture index a beach prepared elsewhere brings, taken by [`load_mesh`]
/// instead of building its own.
#[derive(Resource, Default)]
pub struct ProvidedIndex(pub Option<textures::TextureIndex>);

/// What a loader needs to put the rider on the beach: the rider
/// ([`RideHooks::game`]), and the viewer's old-model pieces beside it.
/// Without the resource a beach loads with no rider.
#[derive(Resource, Clone, Copy)]
pub struct RideHooks {
    /// Insert the beach's per-beach ride resources (the handling), given the
    /// install, the stash path and the break direction.
    pub beach: fn(&mut Commands, &dyn Install, &str, bool),
    /// Insert the surfer's start (`x`, wave rows).
    pub surfer_start: fn(&mut Commands, f32, f32),
    /// Draw the rider and the board.
    pub spawn_rider: fn(RiderSpawn<'_, '_, '_>),
}

impl RideHooks {
    /// The game's own hooks: the rider and his board
    /// ([`crate::rider::spawn_rider`]), and none of the viewer's old-model
    /// resources or sounds.
    pub fn game() -> RideHooks {
        RideHooks {
            beach: |_, _, _, _| {},
            surfer_start: |_, _, _| {},
            spawn_rider: |a| {
                crate::rider::spawn_rider(
                    a.surfer_id,
                    a.board,
                    a.index,
                    a.commands,
                    a.meshes,
                    a.materials,
                    a.images,
                    a.bindposes,
                )
            },
        }
    }
}

/// What [`RideHooks::spawn_rider`] is handed.
pub struct RiderSpawn<'a, 'w, 's> {
    pub surfer_id: Option<usize>,
    pub board: Option<Entity>,
    pub assets: &'a AssetServer,
    pub index: &'a mut textures::TextureIndex,
    pub commands: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
    pub images: &'a mut Assets<Image>,
    pub bindposes: &'a mut Assets<SkinnedMeshInverseBindposes>,
}

/// Convert one XBMESH section into a Bevy mesh.
///
/// Sections share a vertex buffer and differ only in their slice of the index
/// buffer, but Bevy wants one mesh per material, so each section gets its own
/// mesh over just the vertices it references. The remap keeps those meshes
/// small instead of carrying the whole buffer each time.
pub fn section_mesh(
    file: &xbmesh::MeshFile,
    mesh: &xbmesh::Mesh,
    section: &xbmesh::Section,
) -> Option<Mesh> {
    // A beach prepared off the main thread answers from its record
    // (`beach_switch::preparation`).
    if !prepare::active() {
        return section_mesh_built(file, mesh, section);
    }
    let key = prepare::mesh_key(mesh, section);
    if let Some(m) = prepare::replayed_mesh(&key) {
        return Some(m);
    }
    let built = section_mesh_built(file, mesh, section)?;
    prepare::record_mesh(&key, &built);
    Some(built)
}

fn section_mesh_built(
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
    let mut joints: Vec<[u16; 4]> = Vec::new();
    let mut weights: Vec<[f32; 4]> = Vec::new();
    let mut indices = Vec::with_capacity(triangles.len() * 3);

    for tri in &triangles {
        for &i in tri {
            let slot = &mut remap[usize::from(i)];
            if *slot == u32::MAX {
                let v = file.vertex(mesh, geom, u32::from(i)).ok()?;
                *slot = positions.len() as u32;
                positions.push(v.position);
                normals.push(v.normal);
                if mesh.skinned() {
                    // A vertex names up to three influences, and its bone
                    // bytes index the *section's* palette, so they have to be
                    // resolved to mesh bone indices here. Bevy takes four.
                    let mut index = [0u16; 4];
                    let mut weight = [0f32; 4];
                    for (k, &(palette_slot, raw)) in v.skin.iter().enumerate() {
                        if raw == 0 {
                            continue;
                        }
                        index[k] = section
                            .palette
                            .get(usize::from(palette_slot))
                            .copied()
                            .unwrap_or(0);
                        weight[k] = f32::from(raw);
                    }
                    // The stored weights sum to 255 (254 or 256 with the
                    // exporter's rounding); the shader wants them summing to 1.
                    let total: f32 = weight.iter().sum();
                    if total > 0.0 {
                        for w in &mut weight {
                            *w /= total;
                        }
                    }
                    joints.push(index);
                    weights.push(weight);
                }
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

    let mut converted = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    if !joints.is_empty() {
        converted.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(joints),
        );
        converted.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    }
    Some(converted)
}

/// Why a beach would not load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The stash is not in the install: the path that was asked for.
    Missing(String),
    /// The stash is there but is not a beach (or could not be read as one).
    NotABeach(String),
    /// A beach whose session cannot start: the beach id and why.
    NoSession(String, String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Missing(p) => write!(f, "{p}: not in the install"),
            LoadError::NotABeach(p) => write!(f, "{p}: not a beach the loader can read"),
            LoadError::NoSession(b, why) => write!(f, "no session on {b}: {why}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// A beach read, decoded and converted, ready to be put into a world by
/// [`spawn_beach`] without touching the install again.
pub struct LoadedBeach {
    /// The stash's path in the install.
    pub stash: String,
    /// The texture index the load built (with the payloads it read).
    pub index: textures::TextureIndex,
    /// Every texture and section mesh the load decoded or converted.
    pub record: prepare::Record,
}

/// Read and decode the beach in `stash` through `data`: every file it needs
/// is opened here, through `data` and nothing else, so a recording install
/// lists them. The rider is not drawn (no [`RideHooks`]); see
/// [`load_beach_in`] to include it.
pub fn load_beach(data: std::sync::Arc<dyn crate::data::GameData>, stash: &str) -> Result<LoadedBeach, LoadError> {
    if !data.ready(stash) {
        return Err(LoadError::Missing(stash.to_string()));
    }
    let mut app = App::new();
    app.add_plugins((
        bevy::app::TaskPoolPlugin::default(),
        bevy::asset::AssetPlugin::default(),
    ));
    let index = textures::TextureIndex::build(&data, stash);
    load_beach_in(&mut app, data, stash, None, index)
}

/// [`load_beach`] into `app`, which the caller has given the asset plugins it
/// wants (and, with `hooks`, whatever the ride's hook needs). `index` is the
/// beach's texture index.
pub fn load_beach_in(
    app: &mut App,
    data: std::sync::Arc<dyn crate::data::GameData>,
    stash: &str,
    hooks: Option<RideHooks>,
    index: textures::TextureIndex,
) -> Result<LoadedBeach, LoadError> {
    app.init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>();
    app.insert_resource(Request {
        stash: stash.to_string(),
        mesh: None,
        clip: None,
    })
    .insert_resource(Data(data))
    .insert_resource(ProvidedIndex(Some(index)))
    .init_resource::<View>()
    .init_resource::<Palette>();
    if let Some(h) = hooks {
        app.insert_resource(h);
    }
    let record = prepare::with_record(|| {
        use bevy::ecs::system::RunSystemOnce;
        if let Err(e) = app.world_mut().run_system_once(load_mesh) {
            warn!("preparing {stash}: {e}");
        }
    });
    let world = app.world_mut();
    let loaded = world.contains_resource::<Framing>();
    let index = world
        .remove_resource::<AssetIndex>()
        .map(|i| i.0)
        .or_else(|| world.remove_resource::<ProvidedIndex>().and_then(|p| p.0))
        .unwrap_or_default();
    if !loaded {
        return Err(LoadError::NotABeach(stash.to_string()));
    }
    Ok(LoadedBeach {
        stash: stash.to_string(),
        index,
        record,
    })
}

/// Put a [`LoadedBeach`] into `world`: the same loader, answered from the
/// record, so nothing is read or decoded again.
pub fn spawn_beach(world: &mut World, loaded: LoadedBeach) {
    use bevy::ecs::system::RunSystemOnce;
    let LoadedBeach { stash, index, record } = loaded;
    if let Some(mut req) = world.get_resource_mut::<Request>() {
        req.stash = stash;
    }
    world.insert_resource(ProvidedIndex(Some(index)));
    prepare::with_replay(record, || {
        if let Err(e) = world.run_system_once(load_mesh) {
            error!("beach load: {e}");
        }
    });
    world.remove_resource::<ProvidedIndex>();
}

// Same reason as `input`: a Bevy system names every resource it uses.
#[allow(clippy::too_many_arguments)]
pub fn load_mesh(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut palette: ResMut<Palette>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut view: ResMut<View>,
    assets: Res<AssetServer>,
    request: Res<Request>,
    data: Res<Data>,
    provided: Option<ResMut<ProvidedIndex>>,
    hooks: Option<Res<RideHooks>>,
) {
    let data = data.0.clone();
    let stash_path = request.stash.as_str();
    let Some(bytes) = prepare::memo_take("stash", || data.read(stash_path)) else {
        error!("{stash_path}: not in the install");
        return;
    };
    let stash = match st2::Stash::parse(&bytes) {
        Ok(s) => s,
        Err(err) => {
            error!("{stash_path}: {err}");
            return;
        }
    };

    // A texture is usually not in the stash that references it, so index every
    // stash. Only headers and indexes are read, so this is cheap.
    // A beach prepared off the main thread brings its own index.
    let mut index = provided
        .and_then(|mut p| p.0.take())
        .unwrap_or_else(|| textures::TextureIndex::build(&data, stash_path));
    info!(
        "indexed {} texture assets across the data directory",
        index.len()
    );

    // A stash holding a .SCN is a level: assemble it from the scene's placed
    // entities rather than showing one mesh. Naming a mesh explicitly still
    // takes the single-mesh path, which is how you inspect one piece of a
    // level.
    if request.mesh.is_none()
        && let Some(scn) = stash
            .entries
            .iter()
            .find(|e| e.name().is_ok_and(|n| n.ends_with(".SCN")))
    {
        let text = String::from_utf8_lossy(stash.payload(scn).expect("payload")).into_owned();
        match scene::Scene::parse(&text) {
            Ok(parsed) => {
                // The terrain file is named by the scene and lives in the same
                // stash. For a beach its region mesh is the distant sea plane,
                // and without it the level has no ground at all.
                let terrain = stash
                    .find(&parsed.terrain.to_ascii_uppercase())
                    .and_then(|e| stash.payload(e).ok())
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .and_then(|t| {
                        scene::Terrain::parse(&t)
                            .inspect_err(|err| warn!("terrain: {err}"))
                            .ok()
                    })
                    .unwrap_or_default();
                let breaks_right =
                    beach_breaks_right(&*data, stash_path);
                let lights = beach_lights(&*data, stash_path);
                if let Some(BeachLighting { sky, .. }) = lights {
                    // The sky colour lights everything that is not facing the
                    // sun; the ground colour is the bounce. Bevy has no
                    // hemisphere light, so the ambient takes the sky and the
                    // directional takes the ground-lit warmth of the two.
                    commands.insert_resource(GlobalAmbientLight {
                        color: Color::linear_rgb(sky[0], sky[1], sky[2]),
                        brightness: AMBIENT_BRIGHTNESS,
                        ..default()
                    });
                }
                // The row itself, for the look's per-row branches, and the
                // beach's lens flare file (LOOK_COLUMNS.md 3).
                let row = beach_row(&*data, stash_path);
                let flare = stash
                    .find("LENSFLARE.ENT")
                    .and_then(|e| stash.payload(e).ok())
                    .map(|b| crate::look::flare::FlareFile::parse(&String::from_utf8_lossy(b)));
                commands.insert_resource(crate::look::flare::FlareSource::new(&row, flare));
                commands.insert_resource(row);
                // The camera's own per-beach numbers, so the in-ride view
                // sits where this beach puts it.
                view.cam_breaks_right = breaks_right;
                view.cam_columns = beach_camera(&*data, stash_path)
                    .map_or((1.0 * 0.97, 1.15 * 0.667 * 1.1), |c| {
                        (c[0] * 0.97, c[1] * 0.667 * 1.1)
                    });
                let mut loaded = level::load(
                    &stash,
                    &parsed,
                    &terrain,
                    breaks_right,
                    &mut index,
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &*data,
                );
                // The beach's own turn: column 19's factor, signed, and the
                // break direction. Inserted after the level's default.
if let Some(h) = hooks.as_deref() {
                    (h.beach)(&mut commands, &*data, stash_path, breaks_right);
                }
                if let Some((start_x, rows)) = loaded.wave.as_ref().and_then(|w| w.surfer_start) {
                    if let Some(h) = hooks.as_deref() {
                        (h.surfer_start)(&mut commands, start_x, rows);
                    }
                }
                let size = loaded.max - loaded.min;
                let centre = (loaded.min + loaded.max) * 0.5;
                info!(
                    "{}: terrain {} ({} region(s)), {} placements, {} drawn, \
                     {} sections, {} triangles",
                    scn.name().unwrap_or_default(),
                    parsed.terrain,
                    terrain.regions.len(),
                    loaded.placements,
                    loaded.drawn,
                    loaded.sections,
                    loaded.triangles
                );
                info!(
                    "framed on {:.1} x {:.1} x {:.1} about ({:.1} {:.1} {:.1});                          {} backdrop piece(s) over {:.0} units excluded",
                    size.x,
                    size.y,
                    size.z,
                    centre.x,
                    centre.y,
                    centre.z,
                    loaded.backdrops,
                    loaded.cutoff
                );
                if !loaded.missing.is_empty() {
                    warn!(
                        "{} unresolved: {}",
                        loaded.missing.len(),
                        loaded
                            .missing
                            .iter()
                            .take(6)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                // Frame the whole level. The play area is reported too, and
                // zooming works properly now, so this is the more useful
                // default: it shows how a scene is put together.
                let radius = size.length() * 0.5;
                info!(
                    "play area at ({:.0} {:.0} {:.0}) radius {:.0}; scroll in for it",
                    loaded.play_centre.x,
                    loaded.play_centre.y,
                    loaded.play_centre.z,
                    loaded.play_radius
                );
                if let Some(w) = &loaded.wave {
                    info!(
                        "wave from {}: {} at scale {:.2}, {} triangles, height {:.2}, duration {:.2}s",
                        w.beach, w.grid, w.scale, w.triangles, w.height, w.duration
                    );
                    info!(
                        "wave spans x {:.0}..{:.0}  y {:.2}..{:.2}  z {:.0}..{:.0}; [F3] frames it, [w] recolours it",
                        w.min.x, w.max.x, w.min.y, w.max.y, w.min.z, w.max.z
                    );
                    info!(
                        "the wave itself occupies x {:.0}..{:.0}  z {:.0}..{:.0} of that \
                         -- the rest is flat water, and [F3] frames this part",
                        w.active_min.x, w.active_max.x, w.active_min.z, w.active_max.z
                    );
                    // Measured against Kelly's own posed height of 1.59 units,
                    // which is where the claim that these grids are correctly
                    // scaled comes from: the shipped heights rank the real
                    // spots in the real order, Mav Big and Cortes Bank at the
                    // top and Sebastian Inlet last.
                    info!(
                        "wave life {:.0} s{}; breaks fire at wave-clock seconds",
                        w.life,
                        if w.life >= 1000.0 {
                            " (a sentinel: the ride ends by other means)"
                        } else {
                            ""
                        }
                    );
                    info!(
                        "that is {:.1} surfers tall, about {:.0} ft of face",
                        w.height / 1.59,
                        w.height / 1.59 * 5.8
                    );
                }
                // Who to draw. A shipped demo names its own surfer; without
                // one the title character rides.
                let mut recorded_surfer: Option<usize> = None;
                if let Some(region) = &loaded.skipped_region {
                    info!(
                        "drawing the region mesh {region}: the fogged far-sea plane (look::sky)"
                    );
                }
                if let Some(script) = loaded.wave.as_mut().and_then(|w| w.script.take()) {
                    let name = loaded
                        .wave
                        .as_ref()
                        .map_or_else(String::new, |w| w.script_name.clone());
                    let timeline = wave::Timeline::new(script, name, 0x2545_f491);
                    info!(
                        "break timeline, rolled with the engine's own generator:\n{}",
                        timeline.report()
                    );
                    spawn_timeline_overlay(&mut commands, &timeline);
                    commands.insert_resource(timeline);
                    // Keyed by what they are read for, so a prepared value
                    // for another wave or beach is never taken.
                    let wavedata = loaded.wave.as_ref().map_or("", |w| w.wavedata.as_str());
                    commands.insert_resource(prepare::memo_take(
                        &oscillators_key(wavedata),
                        || load_oscillators(&*data, wavedata),
                    ));
                    // A shipped demo for this beach, if there is one. It is
                    // the only ride in the project that is not invented.
                    let beach = loaded.wave.as_ref().map_or("", |w| w.beach.as_str());
                    if let Some(d) =
                        prepare::memo_take(&demo_key(beach), || demo::load_for(&*data, beach))
                    {
                        recorded_surfer = Some(d.replay.surfer as usize);
                        commands.insert_resource(d);
                    }
                }
                if let Some(h) = hooks.as_deref() {
                    (h.spawn_rider)(RiderSpawn {
                        surfer_id: recorded_surfer,
                        board: loaded.wave.as_ref().and_then(|w| w.board),
                        assets: &assets,
                        index: &mut index,
                        commands: &mut commands,
                        meshes: &mut meshes,
                        materials: &mut materials,
                        images: &mut images,
                        bindposes: &mut bindposes,
                    });
                }
                // The sheet the board throws. One entity, one mesh rebuilt
                // each frame from the board's recent path.
                {
                    let texture = index
                        .resolve("FX_BSPRAY_G")
                        .and_then(|(bytes, label)| textures::decode(&bytes, &label))
                        .map(|image| images.add(image));
                    if let Some(texture) = texture {
                        // Added rather than blended, as water spray is light
                        // over whatever is behind it: the engine's own render
                        // flags for the sheet are 0x1011 and it draws over the
                        // wave without occluding it.
                        let material = materials.add(StandardMaterial {
                            base_color_texture: Some(texture),
                            alpha_mode: AlphaMode::Add,
                            unlit: true,
                            cull_mode: None,
                            ..default()
                        });
                        let mesh = meshes.add(Mesh::new(
                            bevy::render::mesh::PrimitiveTopology::TriangleList,
                            bevy::asset::RenderAssetUsages::default(),
                        ));
                        commands.spawn((
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(material.clone()),
                            Transform::IDENTITY,
                            Visibility::Hidden,
                            spray::SpraySheet,
                        ));
                        commands.insert_resource(spray::Spray::new(mesh, material));
                    } else {
                        warn!("no FX_BSPRAY_G in this stash; the board throws no spray");
                    }
                }
                if let Some(w) = &loaded.wave {
                    // Frame the part of the grid the wave occupies, not the
                    // whole sheet: most of a .WAVE is flat water, and over
                    // the full extent an 8.7-unit wave on a 210x60 plate
                    // reads as a flat sheet with a bump.
                    commands.insert_resource(WaveFraming {
                        center: (w.active_min + w.active_max) * 0.5,
                        radius: (w.active_max - w.active_min).length() * 0.5,
                        scene_center: centre,
                        scene_radius: radius,
                    });
                }
                // Start on the wave when there is one. It is the point of
                // this viewer, and from the whole-scene framing it is a few
                // pixels of a 1325-unit beach card.
                let (start_centre, start_radius) = match &loaded.wave {
                    Some(w) => (
                        (w.active_min + w.active_max) * 0.5,
                        (w.active_max - w.active_min).length() * 0.5,
                    ),
                    None => (centre, radius),
                };
                commands.insert_resource(Framing {
                    center: start_centre,
                    radius: start_radius,
                });
                view.distance = start_radius * 1.6;
                if loaded.wave.is_some() {
                    // A wave is wide and shallow -- about 75 units of crest
                    // and 23 offshore against 9 of height -- so the default
                    // near-horizontal view looks at it edge-on and it reads
                    // as a flat sliver. Look down on it from off the
                    // shoulder, and hold still: a spinning camera over a
                    // moving surface makes it impossible to see what the
                    // wave itself is doing.
                    // Chosen by rendering the same geometry through this
                    // camera's own maths and looking at the result: from here
                    // the lip pitches over with the hollow under it, and the
                    // break is visibly travelling along the crest. The
                    // default near-horizontal angle looked at the wave
                    // edge-on, where 9 units of height across 75 of crest is
                    // a flat sliver.
                    view.yaw = 2.50;
                    view.pitch = 0.30;
                    view.spinning = false;
                        view.distance = start_radius * 1.5;
                }
                info!(
                    "camera: yaw {:.2} pitch {:.2} distance {:.1} spinning {}  |                       wave view {} ({}), speed {:.1}x",
                    view.yaw,
                    view.pitch,
                    view.distance,
                    view.spinning,
                    view.wave_surface,
                    match view.wave_surface {
                        1 => "region ids",
                        2 => "engine surface",
                        3 => "breaking wave",
                        _ => "flat grid",
                    },
                    view.time_scale
                );
                info!("{CONTROLS}");
                // The beach's own ground colour warms the sun; white where
                // the beach is not in the table.
                let sun = lights.map_or(Color::WHITE, |l| {
                    Color::linear_rgb(
                        l.ground[0].max(l.sky[0] * 0.5),
                        l.ground[1].max(l.sky[1] * 0.5),
                        l.ground[2].max(l.sky[2] * 0.5),
                    )
                });
                // Columns 64 to 66, which the engine normalises and hands to
                // a direction setter. Taken as the direction *to* the light.
                let toward = lights.map_or(Vec3::new(0.0, 0.3, 1.0).normalize(), |l| {
                    Vec3::from(l.direction)
                });
                spawn_viewpoint(
                    &mut commands,
                    centre,
                    radius,
                    loaded.full_radius,
                    sun,
                    toward,
                );
                // Kept past startup so clips can be loaded on demand: a demo
                // names a different one every few frames, and the free ride
                // picks one from the turn rate.
                commands.insert_resource(AssetIndex(index));
                return;
            }
            Err(err) => warn!("scene: {err}"),
        }
    }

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
        error!("no .XBMESH found in {}", request.stash);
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
        // The entity file in this stash declares which animation node drives
        // which bone. Without it a skinned mesh still renders, in bind pose.
        // The entity file is named after the mesh: KELLYSLATER.XBMESH is
        // described by KELLYSLATER.ENT. Taking the first .ENT in the index
        // instead picks an unrelated entity from some other stash.
        let entity_name = format!(
            "{}.ENT",
            mesh.name.trim_end_matches(|c: char| c.is_ascii_digit())
        );
        let entity = index.exact(&entity_name).and_then(|bytes| {
            chunk::parse_entity(&String::from_utf8_lossy(&bytes))
                .inspect_err(|err| warn!("entity file: {err}"))
                .ok()
        });
        let clip_name = request
            .clip
            .clone()
            .unwrap_or_else(|| "ALL_AIR_ALLEY_OOP_1.ANMX".to_string());
        let clip_name = if clip_name.to_ascii_uppercase().ends_with(".ANMX") {
            clip_name.to_ascii_uppercase()
        } else {
            format!("{}.ANMX", clip_name.to_ascii_uppercase())
        };
        let clip = index.exact(&clip_name).and_then(|bytes| {
            anmx::Animation::parse(&bytes)
                .inspect_err(|err| warn!("{clip_name}: {err}"))
                .ok()
        });
        let built = anim::build(
            &file,
            mesh,
            entity.as_ref(),
            clip,
            clip_name.clone(),
            &mut commands,
        );
        let rig = built.as_ref().map(|(rig, inverse)| SkinnedMesh {
            inverse_bindposes: bindposes.add(SkinnedMeshInverseBindposes::from(inverse.clone())),
            joints: rig.joints.clone(),
        });
        if let Some((built_rig, _)) = built {
            let posed = built_rig.bones.iter().filter(|b| b.node.is_some()).count();
            info!(
                "rig: {} bones, {posed} driven by {}{}",
                built_rig.bones.len(),
                built_rig.clip_name,
                if built_rig.clip.is_none() {
                    " (clip not found - holding bind pose)"
                } else {
                    ""
                }
            );
            commands.insert_resource(built_rig);
        }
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
                        let image_handle = index
                            .resolve(name)
                            .and_then(|(bytes, label)| textures::decode(&bytes, &label))
                            .map(|image| images.add(image));
                        if image_handle.is_none() {
                            missing.insert(name.clone());
                        }
                        let handle = materials.add(StandardMaterial {
                            base_color: Color::WHITE,
                            base_color_texture: image_handle.clone(),
                            perceptual_roughness: 0.8,
                            // The game is a fixed-function D3D8 title with no
                            // specular on world geometry; leaving it on makes
                            // everything look wet.
                            reflectance: 0.05,
                            ..default()
                        });
                        palette.materials.push((handle.clone(), image_handle));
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

            let entity = commands
                .spawn((
                    Mesh3d(meshes.add(converted)),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                ))
                .id();
            if let Some(rig) = &rig {
                commands.entity(entity).insert(rig.clone());
            }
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
    commands.insert_resource(AssetIndex(index));
    view.distance = radius * 3.0;
    info!("{CONTROLS}");

    // A single mesh has no backdrop, so its own radius is the whole reach.
    spawn_viewpoint(
        &mut commands,
        center,
        radius,
        radius * 3.0,
        Color::WHITE,
        Vec3::new(1.0, 2.0, 1.0),
    );
}

/// The sun and the camera.
///
/// The scene's own lights are read but not used: in `JAWS.SCN` every one has a
/// colour of (0, 0, 0, 1), so honouring them would render a black beach. The
/// game evidently lights levels some other way, which is its own question.
pub fn spawn_viewpoint(
    commands: &mut Commands,
    center: Vec3,
    radius: f32,
    reach_to: f32,
    sun: Color,
    toward_light: Vec3,
) {
    let reach = radius.max(1.0);
    // Bevy's default far plane is 1000, which is useless here: a beach spans
    // about 2,800 units and its sky domes reach past 12,000, so most of the
    // level was simply being clipped away -- the mountains vanished when the
    // orbit put them on the far side. The near plane scales with it to keep
    // depth precision usable across that range.
    let far = (reach_to.max(reach) * 2.5).max(100.0);
    let projection = Projection::Perspective(PerspectiveProjection {
        // The near plane is small and fixed. It used to scale with `far`
        // (about 1.5 units on a beach), and the chase camera sits closer
        // than that to the water when paddling, so the water under the
        // bottom of the frame was clipped and the sea floor showed through.
        // Bevy's depth is reversed-Z float, so a small near costs no range.
        near: 0.02,
        far,
        // The engine's own field of view: `DAT_0067bc94` times a right angle,
        // and that global is 0.8, so 72 degrees. `FUN_00514110` writes it on
        // every camera install -- 0.62 in split-screen and on OPENSEA, 0.6 in
        // the front end -- and **no writer of it depends on speed**, so the
        // view does not open up as a rider goes faster.
        //
        // That 72 degrees is the **horizontal** angle; Bevy's is vertical.
        // The recorded projection is `m00 = 1.3764`, `m11 = 1.8352`
        // (CAMERA.md 11.4), a 4:3 window: horizontal 71.9, vertical 57.2
        // degrees. So the vertical angle is that of 72 horizontal at 4:3,
        // and it stays so at other window shapes (the recording does not
        // say how the game widens its view; this keeps the height of the
        // picture).
        fov: 2.0 * ((CAM_FOV_SHARE * std::f32::consts::FRAC_PI_4).tan() * 0.75).atan(),
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: SUN_ILLUMINANCE,
            shadow_maps_enabled: false,
            color: sun,
            ..default()
        },
        // The beach's own light direction, placed far enough out that the
        // whole level is lit from it.
        Transform::from_translation(center + toward_light.normalize_or(Vec3::Y) * reach * 2.0)
            .looking_at(center, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        projection,
        Transform::from_translation(center + Vec3::new(0.0, 0.0, reach * 3.0))
            .looking_at(center, Vec3::Y),
        Orbit,
    ));
}

/// A text panel reporting the rolled break timeline.
pub fn spawn_timeline_overlay(commands: &mut Commands, timeline: &wave::Timeline) {
    commands.spawn((
        Text::new(timeline.report()),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.9, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left: Val::Px(10.0),
            ..default()
        },
        wave::TimelineText,
        // The host's `no_overlay` switch hides it, for captures compared pixel for pixel
        // against the real game, which has no such panel.
        if crate::dev_env::flags().no_overlay {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
    ));
}

/// Which way this beach's wave breaks, from `BEACHDATA.DAT` column 7.
///
/// That column is the engine's `DAT_00952a20`: `FUN_005bafcb` sets the flag
/// from a per-beach record and `FUN_005be2b0` uses it to mirror the breaking
/// line. See [`ksps_formats::beachdata::BREAK_DIRECTION_COLUMN`] for how the
/// column was identified, since the engine reads it through a runtime table
/// rather than from the file directly.
///
/// Defaults to a left when the beach is not in the table, which is what the
/// viewer did for every beach before this was known.
/// The beach's own lighting, from `BEACHDATA` columns 47 and 48.
///
/// Ground colour then sky colour, already scaled the way the engine scales
/// them. `None` when the beach is not in the table.
pub fn beach_lights(data: &dyn Install, stash_path: &str) -> Option<BeachLighting> {
    let stem = beach_stem(stash_path);
    let table = beachdata_in(data)?;
    let row = table
        .iter()
        .find(|b| b.stash().eq_ignore_ascii_case(&stem))
        .or_else(|| ksps_formats::beachdata::find(&table, &stem))?;
    let ground = row.light_colour(0)?;
    let sky = row.light_colour(1)?;
    let direction = row.light_direction().unwrap_or([0.0, 0.3, 1.0]);
    info!(
        "{} lights: ground ({:.2} {:.2} {:.2}) sky ({:.2} {:.2} {:.2})",
        row.id(),
        ground[0],
        ground[1],
        ground[2],
        sky[0],
        sky[1],
        sky[2],
    );
    info!(
        "{} light direction ({:+.2} {:+.2} {:+.2})",
        row.id(),
        direction[0],
        direction[1],
        direction[2],
    );
    Some(BeachLighting {
        ground,
        sky,
        direction,
    })
}

/// A beach's own lighting, from `BEACHDATA` columns 47, 48 and 64 to 66.
#[derive(Clone, Copy)]
pub struct BeachLighting {
    /// Columns 47 and 48, already scaled the way the engine scales them.
    ground: [f32; 4],
    sky: [f32; 4],
    /// Columns 64 to 66, normalised as the engine normalises them.
    direction: [f32; 3],
}

/// A stash path's beach stem, uppercased.
pub fn beach_stem(stash_path: &str) -> String {
    stash_path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(stash_path)
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase()
}

/// The beach's camera columns, 16 and 17, or nothing if it is not in the
/// table.
///
/// `FUN_004e2770` scales the camera's distance by column 16 and
/// `FUN_004e1620` takes its position spring's rate from column 17. Bells is
/// 1.0 and 1.15; Cortes, at 1.4 and 2.8, puts the camera further out and
/// chases harder.
pub fn beach_camera(data: &dyn Install, stash_path: &str) -> Option<[f32; 4]> {
    let stem = beach_stem(stash_path);
    let table = beachdata_in(data)?;
    let row = table
        .iter()
        .find(|b| b.stash().eq_ignore_ascii_case(&stem))
        .or_else(|| ksps_formats::beachdata::find(&table, &stem))?;
    let cols = row.camera()?;
    info!(
        "camera: distance x{:.2}, spring rate {:.2} (BEACHDATA 16 and 17)",
        cols[0] * 0.97,
        cols[1] * 0.667 * 1.1
    );
    Some(cols)
}



/// The stash's `BEACHDATA.DAT` row and its index (the level word), matched
/// as [`beach_camera`] matches it.
pub fn beach_row(data: &dyn Install, stash_path: &str) -> BeachRow {
    let stem = beach_stem(stash_path);
    let Some(table) = beachdata_in(data) else {
        return BeachRow::default();
    };
    let at = table
        .iter()
        .position(|b| b.stash().eq_ignore_ascii_case(&stem))
        .or_else(|| table.iter().position(|b| b.id().eq_ignore_ascii_case(&stem)));
    match at {
        Some(i) => BeachRow { index: Some(i as u32), row: Some(table[i].clone()) },
        None => BeachRow::default(),
    }
}

pub fn beach_breaks_right(data: &dyn Install, stash_path: &str) -> bool {
    let stem = beach_stem(stash_path);
    let Some(table) = beachdata_in(data) else {
        return false;
    };
    // A beach's stash stem is its `stash` column, not its id.
    let row = table
        .iter()
        .find(|b| b.stash().eq_ignore_ascii_case(&stem))
        .or_else(|| ksps_formats::beachdata::find(&table, &stem));
    match row {
        Some(b) => {
            info!(
                "{} breaks {}",
                b.id(),
                if b.breaks_right() { "right" } else { "left" }
            );
            b.breaks_right()
        }
        None => {
            warn!("{stem} is not in BEACHDATA.DAT; assuming it breaks left");
            false
        }
    }
}


/// Find this beach's `WAVEDATA.DAT` record and read its two oscillators.
///
/// The table lives in `SYSTEM.ST2`, not in the beach's own stash, which is
/// why this is done by the caller rather than inside the level loader.
/// The record key of [`load_oscillators`]'s answer for `wavedata`.
pub fn oscillators_key(wavedata: &str) -> String {
    format!("oscillators/{wavedata}")
}

/// The record key of [`demo::load_for`]'s answer for the `.BEACH` entry
/// `beach`.
pub fn demo_key(beach: &str) -> String {
    format!("demo/{beach}")
}

pub fn load_oscillators(data: &dyn Install, wanted: &str) -> wave::WaveOscillators {
    use ksps_formats::wavemode::Oscillators;
    if wanted.is_empty() {
        return wave::WaveOscillators(None, None);
    }
    for path in data.files() {
        if !path.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("SYSTEM.ST2")) {
            continue;
        }
        let Some(bytes) = data.read(&path) else {
            continue;
        };
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        {
            for entry in &stash.entries {
                if !entry
                    .name()
                    .is_ok_and(|n| n.ends_with("WAVEDATA.DAT"))
                {
                    continue;
                }
                let Ok(payload) = stash.payload(entry) else {
                    continue;
                };
                let Ok(table) = ksps_formats::wavedata::parse(payload) else {
                    continue;
                };
                let Some(record) = ksps_formats::wavedata::find(&table, wanted) else {
                    warn!("no WAVEDATA.DAT record named {wanted}");
                    return wave::WaveOscillators(None, None);
                };
                let osc = Oscillators::from_record(record);
                if let Some(o) = osc {
                    info!(
                        "surface oscillators for {wanted}: scale 1.0 +/- {:.3} at rate {:.2}, \
                         offset {:+.3} at rate {:.2}{}",
                        o.scale_amp,
                        o.scale_rate,
                        o.offset_amp,
                        o.offset_rate,
                        if o.is_inert() {
                            "  (inert: this beach does not move)"
                        } else {
                            ""
                        }
                    );
                }
                let velocity = ksps_formats::wavemode::WaveVelocity::from_record(record);
                if let Some(v) = velocity {
                    info!(
                        "wave velocity for {wanted}: SpeedZ {:+.1} (ease {:.1}), \
                         SpeedX {:+.1} (ease {:.1}){}",
                        v.speed_x,
                        v.ease_x,
                        v.speed_z,
                        v.ease_z,
                        if v.is_still() {
                            "  (still: this wave does not travel)"
                        } else {
                            ""
                        }
                    );
                }
                return wave::WaveOscillators(osc, velocity);
            }
        }
    }
    wave::WaveOscillators(None, None)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ksps_formats::engine::testdata;
    use ksps_formats::install::{DirInstall, Install, MemInstall, RecordingInstall};

    use super::*;
    use crate::data::GameData;

    const BEACH: &str = "BEACHES/SEBASTIA.ST2";

    #[test]
    fn load_beach_from_mem() {
        let Some(game) = testdata::game() else {
            return testdata::skip("the game folder");
        };
        let dir = DirInstall::new(&game.join("Game/Data"));
        if !dir.files().iter().any(|f| f.eq_ignore_ascii_case(BEACH)) {
            return testdata::skip("BEACHES/SEBASTIA.ST2");
        }
        // The first run reads from disk and notes every file it opens.
        let rec = Arc::new(RecordingInstall::new(dir));
        let first = load_beach(rec.clone() as Arc<dyn GameData>, BEACH).expect("loads from disk");
        let opened = rec.opened();
        assert!(opened.iter().any(|f| f.eq_ignore_ascii_case(BEACH)));
        // The second sees only those files, in memory.
        let mut mem = MemInstall::new();
        for f in &opened {
            mem.insert(f, rec.read(f).expect("an opened file reads"));
        }
        let second = load_beach(Arc::new(mem), BEACH).expect("loads from the opened set alone");
        assert_eq!(second.record.images.len(), first.record.images.len());
        assert_eq!(second.record.meshes.len(), first.record.meshes.len());
        assert!(!second.record.meshes.is_empty());
    }

    #[test]
    fn load_beach_names_the_missing_stash() {
        let mem = MemInstall::new();
        match load_beach(Arc::new(mem), BEACH) {
            Err(LoadError::Missing(p)) => assert_eq!(p, BEACH),
            Err(e) => panic!("wrong error {e}"),
            Ok(_) => panic!("loaded from nothing"),
        }
    }
}
