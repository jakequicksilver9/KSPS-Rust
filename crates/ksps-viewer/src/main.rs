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
//! ksps-viewer                             # Kelly Slater, from the default install
//! ksps-viewer SURFERS/BRUCEIRO.ST2        # the first mesh in another stash
//! ksps-viewer FRONTEND.ST2 ROOM.XBMESH    # a named mesh
//! ```
//!
//! `KSPS_DATA` overrides where `Game/Data` is found.

mod anim;
mod beach_switch;
mod board_anim;
mod chase_cam;
mod demo;
mod engine_mode;
mod fall;
mod level;
mod look;
mod pause;
mod mirror;
mod pad;
mod spray;
mod surf;
mod frame_log;
mod telemetry;
mod textures;
mod underwater;
mod wave;
mod wavefit;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::text::FontSize;
use bevy::prelude::*;

use ksps_formats::{anmx, chunk, scene, st2, surferdata, xbmesh};

/// What the viewer was asked to show, resolved before Bevy starts so a bad
/// path fails immediately with a clear message rather than on a blank window.
#[derive(Resource)]
struct Request {
    stash: PathBuf,
    mesh: Option<String>,
    clip: Option<String>,
}

/// The asset index, kept past startup so clips can be loaded on demand.
///
/// A demo names a different clip every few frames, and they are spread across
/// stashes, so they cannot all be loaded up front.
#[derive(Resource)]
struct AssetIndex(textures::TextureIndex);

/// The clips the free ride picks between, named for whoever is riding.
///
/// The names come from the game's own scheme — `{II}_BAS_STAND_n` and
/// `{II}_TRN_CARVE_{L,R}_n`, with the shared `ALL_W_1_{L,R}_GOB` stance as a
/// fallback for surfers who ship no aux stash. **Which clip the engine plays
/// in which state is not recovered**; this reads the naming, not the state
/// machine, and a recording is always preferred to it.
#[derive(Resource)]
struct RiderClips {
    stand: String,
    carve_left: String,
    carve_right: String,
    paddle: String,
    take_off: String,
    tube: String,
    floater: String,
    aerial: String,
    snap_left: String,
    snap_right: String,
    slide_left: String,
    slide_right: String,
    falling: String,
}


/// Pose the player's own ride from the turn rate.
///
/// Only when no recording is playing: a demo says exactly which clip the
/// original held, and that is always better than inferring one.
fn rider_pose(
    demo: Option<Res<demo::Demo>>,
    clips: Option<Res<RiderClips>>,
    rider_state: Res<surf::Rider>,
    mut index: Option<ResMut<AssetIndex>>,
    rig: Option<ResMut<anim::Rig>>,
    mut missing: Local<HashSet<String>>,
) {
    if demo.is_some_and(|d| d.playing) {
        return;
    }
    let (Some(clips), Some(index), Some(mut rig)) = (clips, index.as_mut(), rig) else {
        return;
    };

    // The pose follows the rider's state, which is the engine's own idea of
    // what he is doing. Within a turning state the rate still picks the side.
    use ksps_formats::state::{Activity, Side};
    let want = match rider_state.activity() {
        Some(Activity::Paddling) | Some(Activity::Lying) => &clips.paddle,
        Some(Activity::TakeOff) => &clips.take_off,
        Some(Activity::Falling) | Some(Activity::Air) => &clips.falling,
        Some(Activity::TubeTrick) => &clips.tube,
        Some(Activity::Floater) => &clips.floater,
        Some(Activity::Aerial) => &clips.aerial,
        Some(Activity::Snap(Side::Right)) => &clips.snap_right,
        Some(Activity::Snap(Side::Left)) => &clips.snap_left,
        Some(Activity::TailSlide(Side::Right)) => &clips.slide_right,
        Some(Activity::TailSlide(Side::Left)) => &clips.slide_left,
        Some(a) => match a.side() {
            Some(Side::Right) => &clips.carve_right,
            Some(Side::Left) => &clips.carve_left,
            None => &clips.stand,
        },
        None => &clips.stand,
    };
    if rig.clip_name == *want || missing.contains(want) {
        return;
    }
    match index.0.exact(want) {
        Some(bytes) => match anmx::Animation::parse(&bytes) {
            Ok(clip) => rig.set_clip(clip, want.clone()),
            Err(err) => {
                warn!("{want}: {err}");
                missing.insert(want.clone());
            }
        },
        None => {
            missing.insert(want.clone());
        }
    }
}

/// Hold whatever clip the recording says the surfer is holding.
///
/// The replay's per-frame record carries the animation channel's clip id and
/// the file's own table names it, so this is the original's own choice of
/// animation rather than anything inferred. Only while a demo plays: with the
/// player riding there is no state machine to pick from.
fn rider_clip(
    demo: Option<Res<demo::Demo>>,
    mut index: Option<ResMut<AssetIndex>>,
    rig: Option<ResMut<anim::Rig>>,
    mut missing: Local<HashSet<String>>,
) {
    let (Some(demo), Some(index), Some(mut rig)) = (demo, index.as_mut(), rig) else {
        return;
    };
    if !demo.playing {
        return;
    }
    let Some(name) = demo.clip() else { return };
    let name = if name.to_ascii_uppercase().ends_with(".ANMX") {
        name.to_ascii_uppercase()
    } else {
        format!("{}.ANMX", name.to_ascii_uppercase())
    };
    if rig.clip_name == name || missing.contains(&name) {
        return;
    }
    match index.0.exact(&name) {
        Some(bytes) => match anmx::Animation::parse(&bytes) {
            Ok(clip) => rig.set_clip(clip, name),
            Err(err) => {
                warn!("{name}: {err}");
                missing.insert(name);
            }
        },
        None => {
            // Expected for a few: the recordings name clips this build does
            // not ship. Remember them so the index is not asked every frame.
            missing.insert(name);
        }
    }
}

/// What the rider's bones hang from, so the whole rig follows the board.
///
/// Translation and rotation only. The board is a generated stand-in drawn at
/// `surf::BOARD_SCALE`, and inheriting that would scale the surfer with it.
///
/// The value is how far to lift him along the board's up axis so that he
/// stands on it, and it corrects itself: the mesh's origin is at his pelvis
/// rather than his feet, and how far below it they are depends entirely on
/// what he is doing. Standing, lying down paddling and carving each put his
/// lowest point somewhere different, so the lift follows the lowest bone
/// instead of assuming a pose.
#[derive(Component)]
struct RiderAnchor(f32);


/// The clip the rider holds while surfing.
///
/// `ALL_W_1_R_GOB` is what the Bells recording plays at rest -- W for wave, R
/// for right, GOB for goofy-on-backside -- so it is the game's own choice of
/// pose for this situation rather than one picked by eye.
const RIDING_CLIP: &str = "ALL_W_1_R_GOB.ANMX";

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
fn spawn_rider(
    surfer_id: Option<usize>,
    board: Option<Entity>,
    assets: &AssetServer,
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
        commands.spawn((
            Mesh3d(meshes.add(converted)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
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
                Mesh3d(meshes.add(surf::board_mesh())),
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

    // The trick table, which lives in SYSTEM with the rest of the data
    // tables and is reachable now that .DAT files are indexed.
    match index
        .exact("TRICKDATA.DAT")
        .and_then(|b| ksps_formats::trickdata::parse(&b).ok())
    {
        Some(table) => {
            info!("tricks: {} rows", table.len());
            commands.insert_resource(Tricks {
                table,
                combo: ksps_formats::scoring::Combo::new(),
                score: 0,
                last: None,
            });
        }
        None => warn!("TRICKDATA.DAT not found; no scoring"),
    }

    // The ride's sound. The files sit loose under SOUNDS/english rather than
    // in a stash, so they load through Bevy's asset server by path.
    {
        let wav = |name: &str| assets.load(format!("SOUNDS/english/{name}.wav"));
        let sounds = Sounds {
            face: wav("WAVE_face01"),
            tube: wav("WAVE_tube01"),
            splash: (1..=5)
                .map(|i| wav(&format!("hitwater_splash0{i}")))
                .collect(),
        };
        info!("sound: WAVE_face01 riding, WAVE_tube01 in the barrel, 5 splashes");
        commands.insert_resource(sounds);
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

/// Carry the rider with the board.
///
/// The anchor takes the board's place and heading but not its scale, and the
/// clip poses the bones under it.
fn carry_rider(
    demo: Option<Res<demo::Demo>>,
    surfer: Option<Res<surf::Surfer>>,
    rig: Option<Res<anim::Rig>>,
    globals: Query<&GlobalTransform>,
    board: Query<&Transform, (With<surf::Board>, Without<RiderAnchor>)>,
    mut anchor: Query<(&mut Transform, &mut RiderAnchor)>,
) {
    // While a demo plays the surfer has his own recorded node, which is a
    // better answer than anything derived from the board.
    if demo.is_some_and(|d| d.playing) {
        return;
    }
    let Some(board) = board.iter().next() else {
        return;
    };
    let airborne = surfer.is_some_and(|s| s.airborne);

    // Where his lowest bone ended up last frame. Reading it back rather than
    // predicting it is what makes this work for any clip.
    let lowest = rig.as_ref().and_then(|rig| {
        rig.joints
            .iter()
            .filter_map(|&j| globals.get(j).ok().map(|g| g.translation().y))
            .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
    });

    for (mut t, mut lift) in &mut anchor {
        // Only plant his feet while he is standing on the board. The plant
        // chases the lowest bone, and in a freefall or an air clip the lowest
        // bone is an outstretched arm -- which drove the lift until the
        // surfer came away from the board entirely.
        if let Some(lowest) = lowest
            && !airborne
        {
            // Corrected outright, not eased. The plant measures where his
            // lowest bone actually ended up last frame, so a full correction
            // settles in one frame and cannot overshoot; easing it left him
            // hanging in the air for a third of a second every time the clip
            // changed, which is every time he starts a turn.
            lift.0 += board.translation.y - lowest;
        }
        t.rotation = board.rotation;
        // Lifted along **world** up, not the board's. The board banks hard in
        // a turn, and a lift along its own up swings out sideways with it and
        // takes the surfer off the deck.
        t.translation = board.translation + Vec3::Y * lift.0;
    }
}

/// A scripted ride, for measuring this viewer's own numbers.
///
/// Set by `KSPS_RIDESTATS=<seconds>`. It drives the board rather than the
/// player so the result can be put beside the `ridestats` example's
/// measurements of the shipped demos, which are what "feels like the
/// original" has to mean in numbers.
#[derive(Resource)]
struct RideStats {
    /// How long to ride before reporting.
    seconds: f32,
    elapsed: f32,
    /// Samples, one a frame.
    speed: Vec<f32>,
    turn: Vec<f32>,
    row: Vec<f32>,
    along: Vec<f32>,
    /// The velocity's own two components, and the rate his grid row changes.
    ///
    /// The crossing rate above is `|dz|/dt` of where the board is, and on the
    /// upper face that is nearly nothing however hard he is climbing: rows 6
    /// to 10 of Bells all sit at z -23 to -22, so the face is near vertical
    /// there and the cross-section projection absorbs the across-wave push.
    /// These say what the velocity actually is before the surface answers.
    vel_along: Vec<f32>,
    vel_across: Vec<f32>,
    row_rate: Vec<f32>,
    height: Vec<f32>,
    rows: Vec<f32>,
    off: Vec<f32>,
    heading: Vec<f32>,
    /// Last frame's row, for the rate above.
    prev_row_for_rate: Option<f32>,
    /// The crossing rate over the frames he actually has control on.
    row_steering: Vec<f32>,
    /// How long he holds a direction across the face before reversing it,
    /// which is the one measure of feel the recordings pin down directly:
    /// theirs reverse every 0.60 seconds at the median, 1.34 at the mean.
    reversals: Vec<f32>,
    cross_sign: i32,
    held_since: f32,
    /// Whether he was riding on the water last frame -- placed, not falling,
    /// not airborne -- so a rate spanning a take-off, a landing or a fall is
    /// not counted as on-water motion. This was `was_airborne` alone, and a
    /// fall leaves `Surfer::airborne` false: the thrown rider's flight was
    /// counted as riding, which put this harness's speed at 11.98 where
    /// `diff.py` over the same run's telemetry gave 12.12.
    was_on_water: bool,
    /// Frames he was riding (on the water or in the air), the airborne
    /// share's denominator. Falls are neither.
    riding_frames: usize,
    /// How fast the rider's own position moves, in three dimensions: the
    /// same quantity `takeoff` measures on the recordings.
    travelled: Vec<f32>,
    /// The x span of each ride, and the current ride's extremes.
    ride_spans: Vec<f32>,
    ride_lo: f32,
    ride_hi: f32,
    /// Frames where there is no wave at his x: the tallest water in the
    /// cross-section there is under `ON_THE_WAVE`. This is the test
    /// `demozones` applies to the recordings, which fail it 0.0% of the time.
    off_face: usize,
    /// Frames spent off the water.
    air: usize,
    /// Frames with a break in effect, rather than flat water.
    breaking: usize,
    /// Frames with the wave over his head.
    tubed: usize,
    /// Frames spent in each state, against which the demos can be compared.
    states: std::collections::BTreeMap<u8, usize>,
    /// The box the board actually covered, and how far it travelled in it.
    box_lo: Vec3,
    box_hi: Vec3,
    path: f32,
    /// Where the wave is standing up, and how fast that travels.
    peak_x: Option<f32>,
    /// Where the tallest water is, frame by frame. If the pilot sits 9 units
    /// from the break and still spends a third of the ride on flat water,
    /// the break is sweeping out past the part of the wave that is tall.
    pocket: Vec<f32>,
    /// How tall the water is there, so a sweep into the flats is told apart
    /// from a wave that has gone flat everywhere between breaks.
    pocket_y: Vec<f32>,
    /// Where the rider himself is along the crest. The bounding box says he
    /// covers 167 units of a 98-unit wave, but a box is set by its extremes;
    /// this says whether he lives out there or only visits.
    rider_x: Vec<f32>,
    peak_rate: Vec<f32>,
    path_turn: Vec<f32>,
    path_radius: Vec<f32>,
    prev_xz: Option<Vec2>,
    prev_ang: Option<f32>,
    wipeouts: Vec<(surf::Wipeout, f32)>,
    looked: bool,
    on_rows: Vec<f32>,
    on_crest: Vec<f32>,
    up_face: Vec<f32>,
    /// How high the rider is, in world units, every frame.
    ///
    /// The recordings give this directly -- it is in every sample -- so it is
    /// the one claim about where a surfer sits on a wave that can be checked
    /// without reconstructing the water. The invented "off the face" share
    /// cannot: it is a slope threshold of this project's own making, and the
    /// recordings cannot be scored on it.
    world_y: Vec<f32>,
    /// Which half of the surf cycle the pilot is in: climbing or dropping.
    ///
    /// A sine on the trim line never committed to either. Surfing is a cycle
    /// of two deliberate halves -- climb the face to the lip, then turn and
    /// drop the whole of it -- and the drop is where the speed for a big air
    /// comes from. Holding a smooth trim line and taking that drop are
    /// opposites, so a pilot that does one can never show the other.
    climbing: bool,
    /// How often the rider is pushed back from the edge of the ridable wave.
    ///
    /// A ride that needs the redirect constantly is a ride whose steering is
    /// pointing it off the wave the rest of the time, which is a different
    /// fault from the redirect itself.
    redirects: u32,
    frames: u32,
    /// How fast the water itself moves, at a point that never changes.
    ///
    /// Separate from the rider's own rise, and the one way to tell a jumpy
    /// reconstruction from a fast ride: this is the surface's motion with no
    /// rider in it at all. If it runs faster than the recordings' fastest
    /// rider, the wave is the thing that is wrong.
    surface: Vec<f32>,
    prev_surface: Option<f32>,
    /// When the pilot last changed its mind, on the ride clock.
    turned_at: f32,
    /// And how fast that height changes, which is the climbing and dropping.
    rise: Vec<f32>,
    prev_y: Option<f32>,
    slope: Vec<f32>,
    /// How far the rider is from it.
    gap: Vec<f32>,
    /// Where the board was last frame, for the rates.
    last: Option<Vec3>,
    /// The board's whole orientation last frame, for the angle it swings
    /// through -- the quantity the recordings give.
    prev_rot: Option<Quat>,
    /// That angle, in degrees a second.
    swing: Vec<f32>,
    /// Frames since the last orientation was kept.
    frames_since_rot: u32,
    /// How many climbs the pilot has started, so it can reach for the lip
    /// on some of them rather than every one.
    climbs: u32,
    /// Where the pilot is holding the stick, which it moves at a thumb's pace
    /// rather than recomputing from scratch every frame.
    stick: f32,
    /// Recorded inputs driving the rider in place of the pilot, from
    /// `KSPS_INPUT_REPLAY`. See [`telemetry::InputReplay`].
    inputs: Option<telemetry::InputReplay>,
}

impl RideStats {
    fn from_env() -> Option<RideStats> {
        // `KSPS_INPUT_REPLAY` runs the same harness, on the same fixed step,
        // with the file's inputs in the pilot's place and for as long as the
        // file lasts unless `KSPS_RIDESTATS` asks for less. The half step
        // keeps the accumulated clock from landing a frame either side of the
        // file's last row.
        let mut inputs = telemetry::InputReplay::from_env();
        // `KSPS_REPLAY_RESEED=02` (or `02>4a`, comma-separated): put the rider
        // back where the file has him at the start of every ride, so each
        // ride of a many-ride recording is measured from the same start.
        // `KSPS_REPLAY_WAVE=<offset>` or `restart:<clock>`: the wave clock to
        // seed with, for a file that does not record the wave (the real
        // game's). Neither does anything without `KSPS_INPUT_REPLAY`.
        if let Some(r) = inputs.as_mut() {
            if let Ok(spec) = std::env::var("KSPS_REPLAY_RESEED") {
                let n = r.set_reseed(&spec);
                let at: Vec<String> = r
                    .reseed_rows()
                    .iter()
                    .map(|(i, t)| format!("row {i} (t {t:.2})"))
                    .collect();
                info!("input replay: re-seeding on {spec}: {n} rows: {}", at.join(", "));
            }
            if let Some(d) = std::env::var("KSPS_REPLAY_DATUM").ok().and_then(|s| s.parse().ok()) {
                r.datum = d;
                info!("input replay: real rows lowered by {d} before seeding");
            }
            if let Ok(spec) = std::env::var("KSPS_REPLAY_WAVE") {
                r.wave_seed = telemetry::WaveSeed::parse(&spec);
                info!("input replay: wave seeded as {:?}", r.wave_seed);
            }
            if r.variable {
                info!(
                    "input replay: stepping on the file's own clock ({}), {:.2} s",
                    if r.real { "a real-game file" } else { "a variable-step file" },
                    r.seconds(SCRIPTED_STEP)
                );
            }
        }
        let asked: Option<f32> = std::env::var("KSPS_RIDESTATS").ok().and_then(|s| s.parse().ok());
        let seconds = match (&inputs, asked) {
            (Some(r), Some(s)) => s.min(r.seconds(SCRIPTED_STEP) - 0.5 * SCRIPTED_STEP),
            (Some(r), None) => r.seconds(SCRIPTED_STEP) - 0.5 * SCRIPTED_STEP,
            (None, Some(s)) => s,
            (None, None) => return None,
        };
        Some(RideStats {
            inputs,
            seconds,
            elapsed: 0.0,
            speed: Vec::new(),
            turn: Vec::new(),
            row: Vec::new(),
            along: Vec::new(),
            vel_along: Vec::new(),
            vel_across: Vec::new(),
            row_rate: Vec::new(),
            prev_row_for_rate: None,
            row_steering: Vec::new(),
            reversals: Vec::new(),
            cross_sign: 0,
            held_since: 0.0,
            was_on_water: false,
            riding_frames: 0,
            travelled: Vec::new(),
            ride_spans: Vec::new(),
            ride_lo: f32::MAX,
            ride_hi: f32::MIN,
            height: Vec::new(),
            rows: Vec::new(),
            off: Vec::new(),
            heading: Vec::new(),
            off_face: 0,
            air: 0,
            breaking: 0,
            tubed: 0,
            states: std::collections::BTreeMap::new(),
            box_lo: Vec3::splat(f32::MAX),
            box_hi: Vec3::splat(f32::MIN),
            path: 0.0,
            peak_x: None,
            pocket: Vec::new(),
            pocket_y: Vec::new(),
            rider_x: Vec::new(),
            peak_rate: Vec::new(),
            path_turn: Vec::new(),
            path_radius: Vec::new(),
            prev_xz: None,
            prev_ang: None,
            wipeouts: Vec::new(),
            looked: false,
            on_rows: Vec::new(),
            on_crest: Vec::new(),
            up_face: Vec::new(),
            world_y: Vec::new(),
            climbing: true,
            surface: Vec::new(),
            redirects: 0,
            frames: 0,
            prev_surface: None,
            turned_at: 0.0,
            rise: Vec::new(),
            prev_y: None,
            slope: Vec::new(),
            gap: Vec::new(),
            last: None,
            climbs: 0,
            prev_rot: None,
            swing: Vec::new(),
            frames_since_rot: 0,
            stick: 0.0,
        })
    }

    fn report(&self) {
        fn pct(v: &mut [f32], p: f32) -> f32 {
            if v.is_empty() {
                return 0.0;
            }
            v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            // `takeoff`'s and `diff.py`'s index, floor((n - 1) * p), so the
            // same samples give the same printed figure on every side.
            v[(((v.len() - 1) as f32) * p) as usize]
        }
        let line = |name: &str, v: &[f32]| {
            let mut v = v.to_vec();
            info!(
                "  {name:<22} p10 {:7.2}  p50 {:7.2}  p90 {:7.2}  max {:7.2}",
                pct(&mut v, 0.10),
                pct(&mut v, 0.50),
                pct(&mut v, 0.90),
                pct(&mut v, 1.0),
            );
        };
        info!(
            "scripted ride over {:.0} s, {} frames",
            self.elapsed,
            self.speed.len()
        );
        line("speed (the state variable |v|)", &self.speed);
        // **And measured the way the recordings are.** Theirs is a
        // displacement rate: the distance between two recorded positions over
        // the time between them. Ours has always been `surfer.vel.length()`,
        // the state variable, and the two are not the same number if the
        // surface projection does not let him travel as fast as his velocity
        // says. Their dx, dy and dz on Bells are 7.12, 1.44 and 6.48, which
        // compose to 9.73 against their reported 10.51, so theirs is
        // self-consistent; ours compose to about 6.4 against a reported
        // 10.22, which is not.
        line("speed (how fast he actually moves)", &self.travelled);
        line("board swing, deg/s", &self.swing);
        line("steer yaw rate, deg/s", &self.turn);
        line("crossing rate /s", &self.row);
        line("crossing, steering only", &self.row_steering);
        if !self.reversals.is_empty() {
            let mut v = self.reversals.clone();
            v.sort_by(f32::total_cmp);
            let q = |p: f32| v[((v.len() - 1) as f32 * p) as usize];
            info!(
                "  reverses across the face every  p10 {:.2}s  p50 {:.2}s  p90 {:.2}s  max {:.2}s  ({} of them)",
                q(0.1),
                q(0.5),
                q(0.9),
                v[v.len() - 1],
                v.len()
            );
            info!("    the Bells demo: p10 0.33  p50 0.60  p90 1.27  max 5.13  (52 of them in 70s)");
        }
        line("along-crest rate /s", &self.along);
        line("|v| along the crest", &self.vel_along);
        line("|v| across the face", &self.vel_across);
        line("rows crossed /s", &self.row_rate);
        let span = |v: &[f32]| {
            (
                v.iter().cloned().fold(f32::MAX, f32::min),
                v.iter().cloned().fold(f32::MIN, f32::max),
            )
        };
        let (lo, hi) = span(&self.height);
        info!("  height {lo:.2} to {hi:.2}");
        let (lo, hi) = span(&self.rows);
        info!("  row {lo:.2} to {hi:.2}");
        if !self.on_rows.is_empty() {
            let (lo, hi) = span(&self.on_rows);
            let (clo, chi) = span(&self.on_crest);
            // **This is a slope test, and it was labelled as two different
            // things.** `slope < 0.15` was printed both as "off the face" and
            // as "on flat water beside the wave", and the recordings' 0.0%
            // that it was compared against is neither: that figure comes from
            // `demozones` applying the real test -- the tallest water
            // anywhere in the cross-section at the rider's x, against
            // `ON_THE_WAVE` -- so it asks whether there is a wave where he is,
            // not whether the patch under him is tilted.
            //
            // The two differ most exactly where this project has been trying
            // to put the rider. The zone the recordings' rider spends 30.9%
            // of his frames in is 0x0e, the trough, and a trough is flat, so
            // a rider who is correctly down there fails the slope test and
            // passes the real one. The real share is printed below.
            let behind = self.slope.iter().filter(|s| **s < 0.15).count();
            info!(
                "  on a standing wave: row {lo:.2}..{hi:.2}, crest {clo:.1}..{chi:.1},                  no slope under him {:.1}% of the time",
                100.0 * behind as f32 / self.slope.len().max(1) as f32
            );
            line("height up the face", &self.up_face);
            line("height", &self.world_y);
            line("|change in height| /s", &self.rise);
            line("the water's own |rise| /s", &self.surface);
            info!(
                "  pushed back from the edge {:.1}% of frames",
                100.0 * self.redirects as f32 / self.frames.max(1) as f32
            );
            // What the recordings hold, for the same two lines. A rider is
            // low on the face most of the time and high in bursts, and is
            // climbing or dropping at a few units a second throughout.
            info!(
                "  the demos:           height  p10 -1.6..-0.5  p50  0.1..2.1  p90  5.3..7.8  max 10.9..11.6"
            );
            info!(
                // **Bells, on-water frames only, the same formula.** The
                // range this used to print -- p50 2.1..3.6 -- was pooled over
                // Mundaka, Pipeline and Bells and counted airborne frames,
                // so it was never ours to match and it sent this project
                // hunting for a climb that was not missing. `takeoff` reports
                // each replay on its own; these are REPLAY8's, the wave this
                // harness rides.
                "  the Bells demo:  |change in height| /s  p10 0.07  p50 1.44  p90 5.54   (crossing /s p10 1.14  p50 6.48  p90 13.19)"
            );
            line("slope under him", &self.slope);
            info!(
                "  off the face {:.1}% of the time -- no wave at his x at all (the demos: 0.0%)",
                100.0 * self.off_face as f32 / self.slope.len().max(1) as f32
            );
            let flat = self.slope.iter().filter(|s| **s < 0.15).count();
            info!(
                "  and on water with no slope under him {:.1}% of the time",
                100.0 * flat as f32 / self.slope.len().max(1) as f32
            );
        }
        let (lo, hi) = span(&self.off);
        info!("  off_line {lo:.2} to {hi:.2}");
        line("|sin heading|", &self.heading);
        info!(
            // 37.2% is Bells alone; the 39.2% this used to print was pooled
            // over the three replays.
            "  airborne {:.1}% of riding frames (the Bells demo: 37.2%, and 21 take-offs)",
            // Of the frames he is riding, as `diff.py` counts it: a fall is
            // neither on the water nor in the air.
            100.0 * self.air as f32 / self.riding_frames.max(1) as f32
        );
        info!(
            // The 4.6% this used to compare against is the share of demo
            // *frames in a tube-trick state*, which is a different quantity
            // from this one: ours counts frames whose authored zone is 1,
            // under the lip. Inverting the recordings' own positions onto the
            // zone grid (`demozones`) puts them in zone 1 for **none** of the
            // 872 on-surface samples at Bells, so our 1.6% is already above
            // theirs, not a fifth of it. The state share is the thing to
            // match once tricks exist; the zone share is this.
            "  in the barrel {:.1}% of frames (zone 1; the recordings: 0.0%)",
            100.0 * self.tubed as f32 / self.speed.len().max(1) as f32
        );
        info!(
            "  a break was in effect {:.1}% of the time (stage past 0)",
            100.0 * self.breaking as f32 / self.speed.len().max(1) as f32
        );
        // The share of time in each state, beside the share the recordings
        // spend there. This is the directest measure of whether the ride
        // plays like the original: the recordings say what a real rider
        // spends his time doing.
        // Where he actually went. The recordings cover a box about 78 by 29
        // units at Bells and walk 669 units of path through it; a rider who
        // turns on the spot covers no box at all.
        let size = self.box_hi - self.box_lo;
        info!(
            // **Per ride, not per run.** This box spans the whole run, and a
            // 180-second run holds four or five rides with a respawn between
            // each, so it grew with the run length while the recordings' 78
            // is one continuous ride of about seventy seconds. The per-ride
            // figure below is the comparable one.
            "  covered {:.0} x {:.0} units over the whole run, path {:.0}  (the demos: 78 x 29, path 669, in one ride)",
            size.x, size.z, self.path
        );
        line("path turn, deg/s", &self.path_turn);
        line("path radius", &self.path_radius);
        if !self.ride_spans.is_empty() {
            let mut spans = self.ride_spans.clone();
            spans.sort_by(f32::total_cmp);
            let q = |p: f32| spans[((spans.len() - 1) as f32 * p) as usize];
            info!(
                "  covered per ride: {} rides, x span p10 {:.0}  p50 {:.0}  p90 {:.0}  max {:.0}  (the demos: 78)",
                spans.len(),
                q(0.1),
                q(0.5),
                q(0.9),
                spans[spans.len() - 1]
            );
        }
        // **Recomputed, because "26-72" was not this quantity either.**
        // That was a hardcoded string from another example. `takeoff` now
        // runs the harness's own formula over the recordings: on Bells the
        // path turns at p50 94.5 on water and 85.6 over every frame, with a
        // radius of 6.89 and 6.55. Mundaka and Pipeline turn harder still,
        // p50 124.8 and 161.8 on water.
        //
        // So the path's turn was never out of band -- ours is 83 against
        // their 85.6 on the same basis -- and what is off is the radius,
        // which is tighter than theirs rather than looser.
        info!(
            "    the Bells demo: path turn p50 94.5 on water, 85.6 over every frame, p90 245.8; radius p50 6.89"
        );
        line("break travels /s", &self.peak_rate);
        line("distance from break", &self.gap);
        line("where the rider is (x)", &self.rider_x);
        line("where the tallest water is (x)", &self.pocket);
        line("how tall it is there", &self.pocket_y);
        // How often the ride ended. A ride that keeps ending is unplayable
        // however good its numbers look.
        let mut why: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for (w, _) in &self.wipeouts {
            *why.entry(format!("{w:?}")).or_default() += 1;
        }
        let mean = if self.wipeouts.is_empty() {
            self.elapsed
        } else {
            self.wipeouts.iter().map(|(_, t)| t).sum::<f32>()
                / self.wipeouts.len() as f32
        };
        info!(
            "  {} ride(s) ended in {:.0} s, mean length {:.1} s  {:?}",
            self.wipeouts.len(),
            self.elapsed,
            mean,
            why
        );
        info!("  what he spent his time doing, against the recordings:");
        let frames = self.speed.len().max(1) as f32;
        let mut rows: Vec<(u8, usize)> =
            self.states.iter().map(|(s, n)| (*s, *n)).collect();
        rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (state, n) in rows.iter().take(8) {
            let mine = 100.0 * *n as f32 / frames;
            let theirs = ksps_formats::state::share(*state);
            info!(
                "    {state:#04x} {:<22} {mine:5.1}%   demos {theirs:5.1}%",
                format!("{:?}", ksps_formats::state::activity(*state)),
                );
        }
        // **Pooled over three waves, and not measured the way the harness
        // measures itself.** These are kept for scale only. The figures this
        // run should be read against are the Bells ones printed above, which
        // `takeoff` produces from REPLAY8 with the harness's own formulas
        // over on-water frames.
        info!("the demos, pooled over all three waves (ridestats, for scale only):");
        info!("  speed                  p10    1.9-4.1  p50   8.7-10.4  p90  16.8-19.3  max  23.9-30.0");
        info!("  crossing rate /s       p10    0.2-0.4  p50    2.1-3.9  p90  11.6-21.8  max  21.4-45.3");
        info!("  along-crest rate /s    p10    0.7-1.5  p50    4.9-6.1  p90  15.4-23.3  max  31.7-52.5");
        // The board's own yaw, measured from the recorded rotations rather
        // than quoted. The string here used to read "p50 172-293, p90
        // 298-489, max 829-968", pooled; Bells alone turns at p50 124 to 150
        // and p90 217 to 235, by the two candidate readings of the
        // quaternion's component order.
        info!("  the Bells demo: board yaw p50 124-150, p90 217-235, max 494-500 deg/s");
    }
}

/// The trick table, and what the player has pending and scored.
///
/// The combos and scores are the game's, from `TRICKDATA.DAT`. The policy for
/// when a combo is evaluated is `ksps_formats::scoring`'s, and is the viewer's
/// own: nothing recovered says how the engine opens or closes one.
#[derive(Resource)]
struct Tricks {
    table: Vec<ksps_formats::trickdata::Trick>,
    combo: ksps_formats::scoring::Combo,
    score: i64,
    /// The last trick landed, and how long ago, for the readout.
    last: Option<(usize, i32, f32)>,
}

/// Score the player's buttons against the trick table.
fn score_tricks(
    time: Res<Time>,
    demo: Option<Res<demo::Demo>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&bevy::input::gamepad::Gamepad>,
    tricks: Option<ResMut<Tricks>>,
) {
    let Some(mut tricks) = tricks else { return };
    if demo.is_some_and(|d| d.playing) {
        return;
    }
    if let Some((_, _, age)) = tricks.last.as_mut() {
        *age += time.delta_secs();
    }
    let controls = pad::read(&pads, &keys);
    if controls.pressed.is_empty() {
        return;
    }
    // A direction held while the button goes down is part of the combo, which
    // is how the table spells its two- and three-token rows.
    let mut tokens = controls.pressed.clone();
    if let Some(d) = controls.direction {
        tokens.insert(0, d);
    }
    for token in tokens {
        let table = std::mem::take(&mut tricks.table);
        let outcome = tricks.combo.press(token, &table);
        tricks.table = table;
        if let ksps_formats::scoring::Scored::Trick { index, score } = outcome {
            tricks.score += i64::from(score);
            tricks.last = Some((index, score, 0.0));
            info!("trick {index} for {score}; total {}", tricks.score);
        }
    }
}

/// The ride's sounds, from `SOUNDS/english`.
///
/// The files are plain RIFF/WAVE, so they play as they are. **Which sound the
/// engine plays when is not recovered**: `SOUNDDATA.DAT` is 105 groups played
/// by index and nothing read calls an index, and the per-beach `.ENX` banks
/// are not decoded. The mapping is from the names, which are plain, and is
/// the viewer's own.
#[derive(Resource)]
struct Sounds {
    face: Handle<AudioSource>,
    tube: Handle<AudioSource>,
    splash: Vec<Handle<AudioSource>>,
}

/// Marks the looping surf bed, so it can be swapped in the barrel.
#[derive(Component)]
struct SurfLoop;

/// Start the surf, and swap it for the tube when the wave closes over.
#[allow(clippy::too_many_arguments)]
fn run_sound(
    mut commands: Commands,
    sounds: Option<Res<Sounds>>,
    surfer: Option<Res<surf::Surfer>>,
    rider_state: Res<surf::Rider>,
    mut was_airborne: Local<bool>,
    mut in_tube: Local<bool>,
    mut started: Local<bool>,
    loops: Query<Entity, With<SurfLoop>>,
) {
    let (Some(sounds), Some(surfer)) = (sounds, surfer) else {
        return;
    };
    let tubed = surfer.tubed;
    if !*started || tubed != *in_tube {
        for e in &loops {
            commands.entity(e).despawn();
        }
        let clip = if tubed { &sounds.tube } else { &sounds.face };
        commands.spawn((
            AudioPlayer(clip.clone()),
            PlaybackSettings::LOOP,
            SurfLoop,
        ));
        *in_tube = tubed;
        *started = true;
    }

    // A splash on landing, which is the one event with an obvious sound.
    let airborne = rider_state.activity().is_some_and(|a| a.is_airborne());
    if *was_airborne && !airborne && !sounds.splash.is_empty() {
        let i = (surfer.ridden * 7.0) as usize % sounds.splash.len();
        commands.spawn((
            AudioPlayer(sounds.splash[i].clone()),
            PlaybackSettings::DESPAWN,
        ));
    }
    *was_airborne = airborne;
}

/// `KSPS_WINDOW=WxH+X+Y` (or `WxH`): the client area's size in physical
/// pixels, and optionally where its top-left corner goes on the screen.
/// Either offset may be negative (`+-8`).
fn parse_window_spec(spec: &str) -> Option<(UVec2, Option<IVec2>)> {
    let spec = spec.trim();
    let (size, at) = match spec.find('+') {
        Some(i) => (&spec[..i], Some(&spec[i + 1..])),
        None => (spec, None),
    };
    let (w, h) = size.split_once(['x', 'X'])?;
    let size = UVec2::new(w.trim().parse().ok()?, h.trim().parse().ok()?);
    if size.x == 0 || size.y == 0 {
        return None;
    }
    let at = match at {
        None => None,
        Some(at) => {
            let (x, y) = at.split_once('+')?;
            Some(IVec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        }
    };
    Some((size, at))
}

/// The primary window, with `KSPS_WINDOW` applied when it is set.
///
/// When it is, the scale factor is pinned to 1 so the size is physical
/// pixels whatever the display scaling, and the window is undecorated: winit
/// places a window by its outer frame, so only a frameless window puts the
/// client area's corner exactly where asked. Unset, this is the window the
/// viewer has always had.
fn primary_window(title: String) -> Window {
    let mut window = Window { title, ..default() };
    let Ok(spec) = std::env::var("KSPS_WINDOW") else {
        return window;
    };
    match parse_window_spec(&spec) {
        Some((size, at)) => {
            window.resolution =
                bevy::window::WindowResolution::new(size.x, size.y).with_scale_factor_override(1.0);
            window.decorations = false;
            if let Some(at) = at {
                window.position = bevy::window::WindowPosition::At(at);
            }
        }
        None => eprintln!("KSPS_WINDOW: cannot read {spec:?}; expected WxH+X+Y, e.g. 640x480+16+64"),
    }
    window
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    fn count(mut t: ResMut<engine_mode::TickRecord>) {
        t.tick += 1;
    }

    /// With a scripted run the frames are taken every N engine ticks on a
    /// manual clock, whatever the machine's frame rate, and the app exits
    /// after the last.
    #[test]
    fn capture_is_by_tick() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        engine_mode::configure_fixed_step(&mut app);
        let step = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
        app.init_resource::<engine_mode::TickRecord>();
        app.insert_resource(Capture {
            dir: std::env::temp_dir(),
            every: 300.0,
            count: 3,
            taken: 0,
            next: 300.0,
            by_tick: true,
        });
        app.add_systems(FixedUpdate, count);
        app.add_systems(Update, capture_frames);
        let mut at = Vec::new();
        let mut seen = 0;
        let mut exited_at = None;
        for _ in 0..2000 {
            app.update();
            let c = app.world().resource::<Capture>();
            if c.taken > seen {
                seen = c.taken;
                at.push(app.world().resource::<engine_mode::TickRecord>().tick);
            }
            if app.should_exit().is_some() {
                exited_at = Some(app.world().resource::<engine_mode::TickRecord>().tick);
                break;
            }
        }
        assert_eq!(at, [300, 600, 900], "one tick a frame, a capture every 300");
        assert_eq!(exited_at, Some(1200));
    }
}

#[cfg(test)]
mod window_spec_tests {
    use super::*;

    #[test]
    fn reads_size_and_position() {
        assert_eq!(
            parse_window_spec("640x480+16+64"),
            Some((UVec2::new(640, 480), Some(IVec2::new(16, 64))))
        );
        assert_eq!(parse_window_spec("800X600"), Some((UVec2::new(800, 600), None)));
        assert_eq!(
            parse_window_spec("640x480+-8+0"),
            Some((UVec2::new(640, 480), Some(IVec2::new(-8, 0))))
        );
    }

    #[test]
    fn rejects_what_it_cannot_read() {
        for bad in ["", "640", "0x480", "640x480+16", "axb+1+2", "640x480+1+b"] {
            assert_eq!(parse_window_spec(bad), None, "{bad:?}");
        }
    }
}

/// The camera's time constant for following a turn, in seconds.
///
/// Long enough that a hard carve happens in front of the camera rather than
/// dragging it round, short enough that the camera is behind him again by the
/// time he has finished.
/// The step a scripted ride advances by, in seconds.
///
/// Fixed, so a measured ride is the same ride every time. With the real frame
/// time two runs of one build reported 71.3% and 95.9% of the ride off the
/// face: every statistic the harness prints depends on how long a frame took,
/// and tuning against that fits the frame rate rather than the game.
const SCRIPTED_STEP: f32 = 1.0 / 60.0;

/// Whether the scripted-ride harness is driving, rather than a player.
fn measuring() -> bool {
    std::env::var("KSPS_RIDESTATS").is_ok()
}

const CAMERA_TRAIL: f32 = 0.55;

/// The field of view, as `DAT_0067bc94` times a right angle.
///
/// 0.8, so 72 degrees, written by `FUN_00514110` on every camera install;
/// 0.62 in split-screen and on OPENSEA. **No writer depends on speed**, so
/// the field of view does not open up as a rider goes faster.
const CAM_FOV_SHARE: f32 = 0.8;

/// How bright the ambient is, before the beach's own colour tints it.
///
/// **Invented**, like the sun's illuminance below -- the beach data gives the
/// light's direction and colour but no intensity, so both are chosen here.
/// They were 220 and 9,000 lux, which is a heavily overcast sky, and against
/// a capture of the real game at Sebastian the rider came out a silhouette
/// where the original is bright daylight. Raised to something nearer a sunny
/// beach: Bevy's own `AMBIENT_DAYLIGHT` is 20,000 lux and full sun is
/// 100,000.
const AMBIENT_BRIGHTNESS: f32 = 900.0;

/// The sun's illuminance, in lux. **Invented**; see [`AMBIENT_BRIGHTNESS`].
const SUN_ILLUMINANCE: f32 = 32_000.0;

/// The model's bounding sphere, used to frame the camera and set orbit scale.
#[derive(Resource)]
struct Framing {
    center: Vec3,
    radius: f32,
}

/// The wave's own framing, kept aside so `[F3]` can swap to it.
///
/// A level is mostly backdrop -- Jaws' beach card is radius 1,325 and its sky
/// domes 12,000 -- while the wave is radius 110. Framed on the whole scene the
/// wave is a correctly-sized speck, so there has to be a way to go to it.
#[derive(Resource)]
struct WaveFraming {
    center: Vec3,
    radius: f32,
    scene_center: Vec3,
    scene_radius: f32,
}

#[derive(Component)]
struct Orbit;

/// One drawn piece of a level, labelled so it can be isolated.
///
/// Reasoning about which entity a visual artefact belongs to turned out to be
/// unreliable -- several rounds of inference about some black rectangles got
/// nowhere. Being able to show one piece at a time answers it in seconds.
#[derive(Component)]
pub struct Piece(pub String);

/// Camera state, and the display toggles.
///
/// The toggles exist to tell one kind of artefact from another. A line on the
/// model could be a texture seam, a lighting seam from mismatched normals, or
/// vertex colour; turning each contribution off in isolation answers which,
/// which is far more reliable than reasoning about it from the data alone.
#[derive(Resource)]
struct View {
    yaw: f32,
    pitch: f32,
    distance: f32,
    spinning: bool,
    textured: bool,
    unlit: bool,
    play_clip: bool,
    /// Which wave surface to show: 0 authored tint, 1 region ids, 2 the
    /// engine's own interpolated surface.
    wave_surface: u8,
    /// Show the wave's region ids instead of its authored tint.
    wave_regions: bool,
    /// Show the marker-plane overlay: the fitted marker-1 path and the
    /// marker 2 and 3 positions.
    wave_markers: bool,
    /// Show the moving band where the recovered curve puts the break.
    wave_break_band: bool,
    /// Follow the board instead of orbiting the wave.
    ///
    /// On by default when there is a board: a surfboard is about 2 units long
    /// on a wave 210 units wide, so from a camera framing the whole wave it is
    /// a few pixels, which is correct and unplayable.
    chase: bool,
    /// The player's free look on top of the chase camera (yaw, pitch),
    /// zero by default. Kept apart from `yaw`/`pitch`, which frame the wave
    /// in orbit mode and are set to 2.50/0.30 when a beach loads: the chase
    /// camera used to read those, which swung its eye 50 degrees round the
    /// rider (bearing -175 instead of -125 on a right) and lifted it 0.9.
    chase_look: Vec2,
    /// The player's camera: BEACH_CAM and the wipe-out camera
    /// (`chase_cam::ChaseCam`, CAMERA.md).
    cam: chase_cam::ChaseCam,
    /// Whether this beach breaks right, which flips the camera's yaw.
    cam_breaks_right: bool,
    /// The beach's camera distance scale and spring rate: BEACHDATA columns
    /// 16 and 17, as `col16 * 0.97` and `col17 * 0.667 * 1.1`.
    cam_columns: (f32, f32),
    /// How fast the wave clock runs against real time.
    ///
    /// Purely a viewing aid. `1.0` is the engine's own rate, which is real
    /// seconds — a break cycle is 23.5 s on Rush — and that is slow to watch
    /// while working on it. The default here is faster so the motion reads at
    /// a glance; `[1]` snaps it back to the true rate.
    time_scale: f32,
    /// `None` shows everything; otherwise the index of the only piece shown.
    isolate: Option<usize>,
}

impl Default for View {
    fn default() -> Self {
        View {
            yaw: 0.0,
            pitch: 0.2,
            distance: 3.0,
            spinning: true,
            textured: true,
            unlit: false,
            play_clip: true,
            // The breaking wave is the point of this viewer, so it is what
            // you get. 0 and 1 are the flat authored grid, 2 the engine's
            // interpolated surface, 3 the wave actually breaking.
            wave_surface: 3,
            wave_regions: false,
            wave_markers: false,
            wave_break_band: false,
            // Captures are compared frame to frame, and a camera that
            // follows the board makes every pixel move whether the water
            // does or not. KSPS_ORBIT pins it so a capture measures the
            // surface and nothing else.
            chase: std::env::var_os("KSPS_ORBIT").is_none(),
            chase_look: Vec2::ZERO,
            cam: chase_cam::ChaseCam::default(),
            cam_breaks_right: true,
            // Bells' own columns, until a beach says otherwise.
            cam_columns: (1.0 * 0.97, 1.15 * 0.667 * 1.1),
            // **The engine's own rate.** This defaulted to 3.0, which was a
            // convenience for watching a wave break while the geometry was
            // being recovered -- and only the wave's clock is scaled by it,
            // never the rider's, so for the whole time a board has been
            // rideable the water has been animating three times faster than
            // the surfer on it. The break swept past at three times its
            // speed, the oscillators ran three times fast, and the mode's
            // stages lasted a third as long. That is most of what made the
            // wave look like something other than the game's.
            //
            // `[2]` and `[3]` still halve and double it for inspection, and
            // `[1]` snaps back here.
            time_scale: 1.0,
            isolate: None,
        }
    }
}

/// Keeps each material's texture so it can be put back after a toggle.
#[derive(Resource, Default)]
struct Palette {
    materials: Vec<(Handle<StandardMaterial>, Option<Handle<Image>>)>,
}

const CONTROLS: &str = "controls: drag to orbit, scroll to zoom, [space] pause spin, [t] texture, \n                        [u] unlit, [p] play clip, [n] isolate next piece, 
                        [b] show all, [w] cycle wave surface, [m] marker path, [F2] break band, \n                        [F3] frame the wave, [k] re-roll the break, [h] hold the clock, \n                        [-]/[=] wave speed, [1] real time, [v] chase/orbit, [F4] play the demo, [r] reset
                        arrows ride: left/right turn, up/down paddle; [shift] carve, [x] grab turn, [z] tail slide\n                        pad: left stick turns, up or [A] for speed, [X] carve, [B] grab turn, [Y] tail slide, right stick looks, [start] resets";

fn data_root() -> PathBuf {
    if let Some(p) = std::env::var_os("KSPS_DATA") {
        return PathBuf::from(p);
    }
    ksps_formats::engine::testdata::game()
        .map(|g| g.join("Game/Data"))
        .unwrap_or_default()
}

fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let stash_arg = args.next().unwrap_or_else(|| "SURFERS/KELLYSLA.ST2".into());
    let mesh = args.next();
    let clip = args.next();

    let root = data_root();
    let stash = if Path::new(&stash_arg).is_file() {
        PathBuf::from(&stash_arg)
    } else {
        root.join(&stash_arg)
    };
    if !stash.is_file() {
        eprintln!(
            "cannot find {}\n\
             Pass a path to a .ST2 file, or set KSPS_DATA to the game's Game/Data directory.",
            stash.display()
        );
        return AppExit::error();
    }

    let beach = stash
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase());
    // Engine mode, the default: the ported engine's session rides this beach
    // (`engine_mode`). `KSPS_OLD_RIDER=1` keeps the viewer's own rider model.
    let old_rider =
        engine_mode::wants_old_rider(std::env::var(engine_mode::OLD_RIDER_ENV).ok().as_deref());
    let engine = if old_rider {
        None
    } else {
        engine_mode::load(&root, &stash)
    };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins
        .set(AssetPlugin {
            // The game's own data directory, so the loose .wav files under
            // SOUNDS can be loaded by path. Everything else comes out of the
            // stashes through the texture index instead.
            file_path: data_root().to_string_lossy().into_owned(),
            ..default()
        })
        .set(WindowPlugin {
            primary_window: Some(primary_window(format!(
                "KSPS viewer — {}",
                stash.file_name().unwrap_or_default().to_string_lossy()
            ))),
            ..default()
        }))
        .insert_resource(Request { stash, mesh, clip })
        .insert_resource(GlobalAmbientLight {
            brightness: AMBIENT_BRIGHTNESS,
            ..default()
        })
        .init_resource::<View>()
        .init_resource::<surf::Rider>()
        .init_resource::<Watch>()
        .init_resource::<Palette>()
        // Flip the finished picture to the real game's left-handed sense.
        .add_plugins(mirror::MirrorPlugin)
        .add_plugins(look::LookPlugin)
        .add_plugins(pause::PausePlugin)
        // The beach switch reads `Request` and the data root; it marks what
        // `load_mesh` spawns so a beach can be taken away again.
        .add_plugins(beach_switch::BeachSwitchPlugin)
        .add_plugins(underwater::UnderwaterPlugin)
        .add_systems(Startup, beach_switch::first_load)
        .add_systems(Update, capture_frames)
        .add_systems(
            Update,
            (
                input,
                engine_mode::pin_wave_view.run_if(engine_mode::engine_model),
                orbit,
                isolate,
                wave_view,
                // The old rider model's systems; engine mode replaces them.
                // The old timeline also draws the wave under a playing demo.
                run_timeline.run_if(engine_mode::old_wave),
                break_band,
                warp_surface.run_if(engine_mode::old_wave),
                ride.run_if(engine_mode::old_model),
                score_tricks.run_if(engine_mode::old_model),
                play_demo,
                carry_rider.run_if(engine_mode::old_model),
                rider_clip,
                rider_pose.run_if(engine_mode::old_model),
                pad::announce,
                pad::trace.run_if(engine_mode::old_model),
                wave::run_foam,
                run_spray.run_if(engine_mode::old_model),
                run_sound,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (anim::follow_view, anim::pose)
                .chain()
                .run_if(resource_exists::<anim::Rig>),
        );
    // The harness, telemetry and `KSPS_INPUT_REPLAY` as the old model reads
    // it; engine mode reads `KSPS_INPUT_REPLAY` itself.
    let stats = if engine.is_none() {
        RideStats::from_env()
    } else {
        None
    };
    // Telemetry, when asked for. Opened after the harness so the header can
    // say what drove the ride and on what step.
    if engine.is_none()
        && let Some(t) = telemetry::Telemetry::from_env(
        &beach,
        stats.is_some(),
        stats
            .as_ref()
            .and_then(|s| s.inputs.as_ref())
            .map(|r| r.path.as_path()),
    ) {
        app.insert_resource(t);
    }
    if let Some(stats) = stats {
        app.insert_resource(stats);
    }
    if let Some(engine) = engine {
        let beach = engine.beach.clone();
        engine_mode::install(&mut app, engine);
        telemetry::install_engine(&mut app, &beach);
    }
    // `KSPS_WAVE_FIT=<real csv>`: fit the wave clock to a real recording and
    // exit. See `wavefit`.
    if let Some(fit) = wavefit::WaveFit::from_env() {
        app.insert_resource(fit);
        app.add_systems(
            Update,
            wavefit::run_wave_fit.run_if(resource_exists::<wavefit::WaveFit>),
        );
    }
    frame_log::install(&mut app);
    if let Some(dir) = std::env::var_os("KSPS_CAPTURE") {
        // With a scripted engine-mode run the capture counts engine ticks
        // and the clock is manual, one fixed step a frame, so the run does
        // not depend on how fast the machine renders (the drift guard).
        let by_tick = std::env::var_os("KSPS_INPUT_REPLAY").is_some()
            && app.world().contains_resource::<engine_mode::EngineMode>();
        if by_tick {
            let step = app.world().resource::<Time<Fixed>>().timestep();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step));
        }
        let every = std::env::var("KSPS_CAPTURE_EVERY")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(if by_tick { 300.0 } else { 2.0f32 });
        let count = std::env::var("KSPS_CAPTURE_COUNT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(6usize);
        // Bevy's screenshot writer does not create the directory, and when it
        // is missing it fails once per frame with an IO error rather than
        // stopping, so a capture run looks like it worked and produces
        // nothing. Make it here instead.
        let dir = std::path::PathBuf::from(dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            error!("cannot make the capture directory {}: {e}", dir.display());
        }
        app.insert_resource(Capture {
            dir,
            every,
            count,
            taken: 0,
            next: if by_tick { every } else { 1.5 },
            by_tick,
        });
    }
    app.run()
}

/// Mouse and keyboard: orbit, zoom, and the display toggles.
// A Bevy system declares every resource it touches as a parameter, so the
// argument count reflects the framework rather than a function doing too much.
#[allow(clippy::too_many_arguments)]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut motion: MessageReader<bevy::input::mouse::MouseMotion>,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    mut view: ResMut<View>,
    mirror: Res<mirror::Mirror>,
    mut framing: Option<ResMut<Framing>>,
    wave_framing: Option<Res<WaveFraming>>,
    mut timeline: Option<ResMut<wave::Timeline>>,
    mut demo: Option<ResMut<demo::Demo>>,
    pads: Query<&bevy::input::gamepad::Gamepad>,
    palette: Res<Palette>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if buttons.pressed(MouseButton::Left) {
        for moved in motion.read() {
            // The picture may be flipped, so a drag to screen-right is
            // world-left; the sign keeps the orbit following the cursor.
            if view.chase {
                view.chase_look = chase_cam::free_look(
                    view.chase_look,
                    Vec2::new(-moved.delta.x * mirror.sign() * 0.01, moved.delta.y * 0.01),
                );
            } else {
                view.yaw -= moved.delta.x * mirror.sign() * 0.01;
                view.pitch = (view.pitch + moved.delta.y * 0.01).clamp(-1.5, 1.5);
            }
            view.spinning = false;
        }
    } else {
        motion.clear();
    }
    for scrolled in wheel.read() {
        // Clamp relative to what is being looked at. A fixed 0.2..40 range
        // suited a 1.6-unit surfer and broke completely on a level framed at
        // around 2,250 units: the first scroll snapped to 40 and there was
        // effectively one zoom setting.
        let framed = framing.as_ref().map_or(10.0, |f| f.radius).max(0.1);
        view.distance =
            (view.distance * (1.0 - scrolled.y * 0.12)).clamp(framed * 0.004, framed * 12.0);
    }

    if keys.just_pressed(KeyCode::Space) {
        view.spinning = !view.spinning;
    }
    if keys.just_pressed(KeyCode::KeyN) {
        view.isolate = Some(view.isolate.map_or(0, |i| i + 1));
    }
    if keys.just_pressed(KeyCode::KeyB) {
        view.isolate = None;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        view.play_clip = !view.play_clip;
        info!(
            "clip {}",
            if view.play_clip {
                "playing"
            } else {
                "stopped (bind pose)"
            }
        );
    }
    if keys.just_pressed(KeyCode::KeyW) {
        view.wave_surface = (view.wave_surface + 1) % 4;
        view.wave_regions = view.wave_surface == 1;
        info!(
            "wave {}",
            match view.wave_surface {
                1 => "region ids",
                2 => "the engine's interpolated surface (FUN_005be520)",
                3 => "warped by the breaking line (FUN_005c0030)",
                _ => "authored tint, flat-shaded grid",
            }
        );
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::Equal) {
        if keys.just_pressed(KeyCode::Minus) {
            view.time_scale = (view.time_scale * 0.5).max(0.125);
        } else {
            view.time_scale = (view.time_scale * 2.0).min(32.0);
        }
        info!(
            "wave clock {:.3}x real time{}",
            view.time_scale,
            if (view.time_scale - 1.0).abs() < 1e-3 {
                "  (the engine's own rate)"
            } else {
                ""
            }
        );
    }
    // [back] on the pad does the same as [F4]; [start] pauses (pause.rs).
    let controls = pad::read(&pads, &keys);
    if (keys.just_pressed(KeyCode::F4) || controls.toggle_demo)
        && let Some(d) = demo.as_mut()
    {
        d.playing = !d.playing;
        if !d.playing {
            info!("demo {} paused at {:.1} s", d.name, d.clock);
        }
    }
    if keys.just_pressed(KeyCode::KeyV) {
        view.chase = !view.chase;
        info!(
            "camera {}",
            if view.chase {
                "follows the board"
            } else {
                "orbits the wave (drag to look around)"
            }
        );
    }
    if keys.just_pressed(KeyCode::Digit1) {
        view.time_scale = 1.0;
        info!("wave clock 1x -- the engine's own rate, 1/60 s per frame");
    }
    if keys.just_pressed(KeyCode::F2) {
        view.wave_break_band = !view.wave_break_band;
        info!(
            "break band {}",
            if view.wave_break_band { "shown" } else { "hidden" }
        );
    }
    if keys.just_pressed(KeyCode::KeyM) {
        view.wave_markers = !view.wave_markers;
        info!(
            "marker path {}",
            if view.wave_markers { "shown" } else { "hidden" }
        );
    }
    if keys.just_pressed(KeyCode::F3)
        && let (Some(wave), Some(framing)) = (wave_framing.as_ref(), framing.as_mut())
    {
        // Swap by distance to whichever centre we are not at.
        let at_wave = framing.center.distance(wave.center) < 1.0;
        let (center, radius) = if at_wave {
            (wave.scene_center, wave.scene_radius)
        } else {
            (wave.center, wave.radius)
        };
        framing.center = center;
        framing.radius = radius;
        view.distance = radius * 2.2;
        info!(
            "framed on {} at ({:.0} {:.0} {:.0}) radius {:.0}",
            if at_wave {
                "the whole scene"
            } else {
                "the wave"
            },
            center.x,
            center.y,
            center.z,
            radius
        );
    }
    if let Some(timeline) = timeline.as_mut() {
        if keys.just_pressed(KeyCode::KeyK) {
            // A fresh seed is a fresh wave: the engine rolls every keyframe
            // once when the wave starts, so this is the same operation.
            let seed = timeline.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            timeline.reroll(seed);
            info!("re-rolled the break timeline\n{}", timeline.report());
        }
        if keys.just_pressed(KeyCode::KeyH) {
            timeline.running = !timeline.running;
        }
    }
    if keys.just_pressed(KeyCode::KeyR) || controls.reset {
        // Reset the framing, but scaled to this model: a fixed distance would
        // put a surfboard off screen and bury a level in the camera.
        // Keep the wave framing on reset. Restoring the generic default put
        // the camera back to yaw 0 / pitch 0.2, which looks at a wave
        // edge-on, and left the spin running over it.
        let distance = framing.as_ref().map_or(3.0, |f| f.radius * 1.5);
        *view = View {
            spinning: false,
            distance,
            yaw: 2.50,
            pitch: 0.30,
            ..default()
        };
        info!("view reset: yaw 2.50 pitch 0.30, spin off");
    }
    let textured = keys.just_pressed(KeyCode::KeyT);
    let unlit = keys.just_pressed(KeyCode::KeyU);
    if textured || unlit {
        if textured {
            view.textured = !view.textured;
        }
        if unlit {
            view.unlit = !view.unlit;
        }
        for (handle, texture) in &palette.materials {
            let Some(mut material) = materials.get_mut(handle) else {
                continue;
            };
            material.base_color_texture = if view.textured { texture.clone() } else { None };
            material.unlit = view.unlit;
            // Without a texture, white-on-white hides the geometry, so fall
            // back to a neutral grey that still shows shading.
            material.base_color = if view.textured {
                Color::WHITE
            } else {
                Color::srgb(0.75, 0.74, 0.72)
            };
        }
        info!(
            "texture {}, lighting {}",
            if view.textured { "on" } else { "off" },
            if view.unlit { "off" } else { "on" }
        );
    }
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
    // (`beach_switch::prepare`).
    if !beach_switch::prepare::active() {
        return section_mesh_built(file, mesh, section);
    }
    let key = beach_switch::prepare::mesh_key(mesh, section);
    if let Some(m) = beach_switch::prepare::replayed_mesh(&key) {
        return Some(m);
    }
    let built = section_mesh_built(file, mesh, section)?;
    beach_switch::prepare::record_mesh(&key, &built);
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

// Same reason as `input`: a Bevy system names every resource it uses.
#[allow(clippy::too_many_arguments)]
fn load_mesh(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut palette: ResMut<Palette>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut view: ResMut<View>,
    assets: Res<AssetServer>,
    request: Res<Request>,
    provided: Option<ResMut<beach_switch::prepare::ProvidedIndex>>,
) {
    let bytes = match beach_switch::prepare::memo_take("stash", || std::fs::read(&request.stash)) {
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
    // A beach prepared off the main thread brings its own index.
    let mut index = provided
        .and_then(|mut p| p.0.take())
        .unwrap_or_else(|| textures::TextureIndex::build(&data_root(), &request.stash));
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
                    beach_breaks_right(&data_root(), &request.stash.to_string_lossy());
                let lights = beach_lights(&data_root(), &request.stash.to_string_lossy());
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
                // The camera's own per-beach numbers, so the in-ride view
                // sits where this beach puts it.
                view.cam_breaks_right = breaks_right;
                view.cam_columns = beach_camera(&data_root(), &request.stash.to_string_lossy())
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
                );
                // The beach's own turn: column 19's factor, signed, and the
                // break direction. Inserted after the level's default.
                let handling = beach_handling(
                    &data_root(),
                    &request.stash.to_string_lossy(),
                    breaks_right,
                );
                commands.insert_resource(handling);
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
                    commands.insert_resource(beach_switch::prepare::memo_take("oscillators", || {
                        load_oscillators(
                            &data_root(),
                            loaded.wave.as_ref().map_or("", |w| w.wavedata.as_str()),
                        )
                    }));
                    // A shipped demo for this beach, if there is one. It is
                    // the only ride in the project that is not invented.
                    let beach = loaded.wave.as_ref().map_or("", |w| w.beach.as_str());
                    if let Some(d) =
                        beach_switch::prepare::memo_take("demo", || demo::load_for(&data_root(), beach))
                    {
                        recorded_surfer = Some(d.replay.surfer as usize);
                        commands.insert_resource(d);
                    }
                }
                spawn_rider(
                    recorded_surfer,
                    loaded.wave.as_ref().and_then(|w| w.board),
                    &assets,
                    &mut index,
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &mut bindposes,
                );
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
fn spawn_viewpoint(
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

/// Show one labelled piece at a time, so an artefact can be attributed.
fn isolate(mut view: ResMut<View>, mut pieces: Query<(&Piece, &mut Visibility)>) {
    let Some(wanted) = view.isolate else {
        for (_, mut visibility) in &mut pieces {
            if *visibility != Visibility::Inherited {
                *visibility = Visibility::Inherited;
            }
        }
        return;
    };
    // Collect and sort by name so the cycle order is stable between runs.
    let mut names: Vec<String> = pieces.iter().map(|(p, _)| p.0.clone()).collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return;
    }
    let wanted = wanted % names.len();
    if view.isolate != Some(wanted) {
        view.isolate = Some(wanted);
        info!("showing only {}", names[wanted]);
    }
    let shown = &names[wanted];
    for (piece, mut visibility) in &mut pieces {
        let want = if piece.0 == *shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

/// Slowly orbit the model, so its silhouette can be read from every side.
#[allow(clippy::too_many_arguments)]
fn orbit(
    time: Res<Time>,
    framing: Option<Res<Framing>>,
    board: Query<&Transform, (With<surf::Board>, Without<Orbit>)>,
    demo: Option<Res<demo::Demo>>,
    pads: Query<&bevy::input::gamepad::Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
    mut view: ResMut<View>,
    engine: Option<NonSend<engine_mode::Engine>>,
    mut camera: Query<&mut Transform, With<Orbit>>,
    bones: Option<Res<underwater::UnderBones>>,
    fixed: Res<Time<Fixed>>,
    mut stepped: Local<chase_cam::Lockstep>,
) {
    // The right stick swings the camera, the same way dragging does.
    let controls = pad::read(&pads, &keys);
    if controls.look != Vec2::ZERO {
        let dt = time.delta_secs();
        if view.chase {
            view.chase_look = chase_cam::free_look(
                view.chase_look,
                Vec2::new(controls.look.x * 2.5 * dt, controls.look.y * 1.5 * dt),
            );
        } else {
            view.yaw += controls.look.x * 2.5 * dt;
            view.pitch = (view.pitch + controls.look.y * 1.5 * dt).clamp(-1.2, 1.4);
        }
    }
    // Chase the board when there is one. Dragging still steers the camera:
    // yaw and pitch swing it around the rider rather than around the wave.
    if view.chase && let Ok(target) = board.single() {
        // **The engine's player camera** (`tools/compare/CAMERA.md`):
        // BEACH_CAM (`FUN_004e1620` / `FUN_004e2770`) while riding, with its
        // default branch (a world bearing, -125 deg on a right, eased as a
        // 3-D unit offset with its length eased apart), the curl branch near
        // the break at speed, the prone branch, the spring `FUN_004df3e0`;
        // WIPEOUT_CAM_2 from the crash to the respawn, then a snapped
        // BEACH_CAM. Cinematic cameras (fly-by, buoy, photo) never drive it.
        //
        // In engine mode the camera follows the rider node, as the game's
        // does (`C+0x1f8`), and reads the player's mode, zone, `P+0xe00`,
        // board node and wipe-out phase and the wave markers from the
        // session. Otherwise (the old model, a demo) it follows the board
        // with the default branch only.
        let engine = engine.filter(|_| !demo.as_ref().is_some_and(|d| d.playing));
        let mut inp = match &engine {
            Some(e) => engine_mode::cam_inputs(e),
            None => chase_cam::CamInputs::riding(target.translation),
        };
        // WIPEOUT_CAM_2 aims at the `BIP01 PELVIS` bone (UNDERWATER.md 2).
        if engine.is_some()
            && let Some(p) = bones.as_ref().and_then(|b| b.pelvis)
        {
            inp.pelvis = p;
        }
        let (scale, rate) = view.cam_columns;
        let beach = chase_cam::CamBeach { right: view.cam_breaks_right, scale, rate };
        // The player's step is clamped at 0.1 s; the camera gets the same.
        let h = time.delta_secs().min(0.1);
        let look_free = view.chase_look;
        let rider_at = inp.rider;
        // In engine mode the camera steps once per engine tick, at the
        // game's own 1/60 (CAMERA.md 3: `h` was 1/60 on every record), not
        // once per rendered frame at the frame's length: the rider moves in
        // whole ticks, so a frame that ran two ticks (or none) while the
        // camera took the frame's own `h` made the spring's lag, which is
        // rider speed times a time, wobble from frame to frame.
        let steps = engine
            .is_some()
            .then(|| stepped.steps((fixed.elapsed().as_secs_f64() * engine_mode::TICK_HZ).round() as u64));
        let h = if steps.is_some() { (1.0 / engine_mode::TICK_HZ) as f32 } else { h };
        let mut step = |h: f32| {
            view.cam.frame(
                &inp,
                h,
                &beach,
                // The camera's own water: the session's cold query at the eye,
                // 0 off the wave (UNDERWATER.md 1.1, WIPEBODY.md 4).
                |p| engine.as_ref().map_or(0.0, |e| underwater::query_water(e, p)),
                // The player's own free look applies on top (zero unless dragged
                // or the right stick is used).
                |t| chase_cam::eye_want(rider_at, t - rider_at, look_free),
            )
        };
        let mut placed = None;
        for _ in 0..steps.unwrap_or(1) {
            placed = Some(step(h));
        }
        // No tick this frame: the eye stays where the last tick put it.
        let (eye, look) = match (placed, stepped.last) {
            (Some(p), _) | (None, Some(p)) => p,
            (None, None) => step(h),
        };
        if steps.is_some() {
            stepped.last = Some((eye, look));
        }
        for mut transform in &mut camera {
            transform.translation = eye;
            transform.look_at(look, Vec3::Y);
            chase_cam::log(time.elapsed_secs(), rider_at, eye, look);
            chase_cam::trace(time.elapsed_secs(), h, steps.unwrap_or(9), view.cam.beach.last_branch(), rider_at, eye);
        }
        return;
    }
    let Some(framing) = framing else { return };
    if view.spinning {
        view.yaw += time.delta_secs() * TAU / 12.0;
    }
    // Spherical about the model's bounding-sphere centre, so zooming and
    // dragging both stay framed on the subject whatever its size.
    let (yaw, pitch, distance) = (view.yaw, view.pitch, view.distance);
    let offset = Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    ) * distance;
    for mut transform in &mut camera {
        transform.translation = framing.center + offset;
        transform.look_at(framing.center, Vec3::Y);
    }
}

/// Draw the spray the board throws.
///
/// The engine samples the board's rail into a ring and draws a strip from it
/// (`FUN_005af3d0`); this follows the board's own position, which is the
/// centre line rather than a rail, and rebuilds the strip each frame. See
/// `spray.rs` for what that costs in fidelity.
fn run_spray(
    mut spray: Option<ResMut<spray::Spray>>,
    rider: Option<Res<surf::Surfer>>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sheets: Query<&mut Visibility, With<spray::SpraySheet>>,
) {
    let Some(spray) = spray.as_mut() else { return };
    let Some(rider) = rider else { return };
    /// How long a segment lasts, in seconds. The engine takes a segment's
    /// alpha from its age without naming a lifetime, so this is set to about
    /// the length of a carve.
    const FADE: f32 = 1.2;

    let dt = time.delta_secs().min(0.05);
    // Only while he is on the water and moving: spray comes off a board that
    // is cutting, and the engine skips any sample pair below -2 in height.
    let riding = rider.placed
        && !rider.airborne
        && rider.speed > 1.0
        && spray::Spray::rides_high_enough(rider.at.y);
    if riding {
        let along = Vec3::new(rider.travel.cos(), 0.0, rider.travel.sin());
        spray.follow(rider.at, along, rider.up, dt, FADE);
    } else {
        // Let what is drawn fade rather than vanish.
        spray.follow(rider.at, Vec3::X, Vec3::Y, dt, FADE);
    }
    let shown = spray.drawable();
    if shown {
        let mesh = spray.sheet(FADE);
        let _ = meshes.insert(&spray.mesh, mesh);
    }
    for mut visibility in &mut sheets {
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

/// Pick which of the two wave surfaces is shown.
///
/// This runs after `isolate`, which revives every labelled piece when nothing
/// is isolated -- including both wave views at once. While a piece *is*
/// isolated, leave the choice alone: the user asked for exactly that one.
/// Visibility of the three wave overlays, in one query.
///
/// Three separate queries would each have to exclude the other two to be
/// provably disjoint, which Bevy requires; one query with optional markers
/// says the same thing and reads better.
type OverlayVisibility<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Visibility,
        Option<&'static wave::MarkerOverlay>,
        Option<&'static wave::EngineSurface>,
        Option<&'static wave::WarpedSurface>,
    ),
    Without<wave::WaveSurface>,
>;

fn wave_view(
    view: Res<View>,
    mut surfaces: Query<(&wave::WaveSurface, &mut Visibility)>,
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

/// A text panel reporting the rolled break timeline.
fn spawn_timeline_overlay(commands: &mut Commands, timeline: &wave::Timeline) {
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
        // `KSPS_NO_OVERLAY=1` hides it, for captures compared pixel for pixel
        // against the real game, which has no such panel.
        if std::env::var("KSPS_NO_OVERLAY").is_ok_and(|v| v.trim() == "1") {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
    ));
}

/// Advance the break clock, and show which break is in effect.
///
/// The wave's geometry does **not** change here, and that is deliberate: the
/// sampling and the schedule are recovered, but what a break does to the grid
/// is in the engine's update path and has not been read. Tinting the surface
/// by the current mode shows the state honestly without inventing a
/// deformation. The clock rate is a viewer choice too -- see
/// `wave::CLOCK_RATE`.
/// Tinting the water by which break is in effect was a debugging aid from
/// before the geometry moved. Now that the wave actually breaks, recolouring
/// it every few seconds only obscures the shape, so the tint is off unless
/// a grid view is selected.
#[allow(clippy::too_many_arguments)]
fn run_timeline(
    time: Res<Time>,
    view: Res<View>,
    mut timeline: Option<ResMut<wave::Timeline>>,
    warp: Option<Res<wave::WarpState>>,
    oscillators: Option<Res<wave::WaveOscillators>>,
    demo: Option<Res<demo::Demo>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&bevy::input::gamepad::Gamepad>,
    surfer: Option<Res<surf::Surfer>>,
    rider_state: Res<surf::Rider>,
    rig: Option<Res<anim::Rig>>,
    tricks: Option<Res<Tricks>>,
    stats: Option<Res<RideStats>>,
    mut text: Query<&mut Text, With<wave::TimelineText>>,
    surfaces: Query<(&wave::WaveSurface, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(timeline) = timeline.as_mut() else {
        return;
    };
    let was = timeline.current();
    if timeline.running {
        let life = warp.as_ref().map_or(60.0, |w| w.life);
        let velocity = oscillators.as_ref().and_then(|o| o.1);
        // On the fixed step while measuring, so the rider and the water keep
        // one clock. Stepping the rider at 1/60 and the wave at the real
        // frame time rides a differently posed wave every run, which is why
        // two runs of the same build still disagreed by fifteen points after
        // the rider's own step was fixed.
        // A replay on a file's own clock steps the wave by the same dt the
        // rider is about to take.
        let step = match stats.as_ref() {
            Some(s) => s
                .inputs
                .as_ref()
                .and_then(|r| r.peek_dt())
                .unwrap_or(SCRIPTED_STEP),
            None => time.delta_secs(),
        };
        // Not while someone is riding it.
        let riding = surfer.as_ref().is_some_and(|s| s.placed && s.ridden > 0.0);
        // A replay whose file recorded the wave starts on that wave: until
        // the rider is seeded, the timeline is held at the seed row's clock
        // and phase instead of advancing, so the seed frame rides the surface
        // the recorded one did. See `telemetry::InputReplay::pending_wave`.
        if let Some(pending) = stats
            .as_ref()
            .and_then(|s| s.inputs.as_ref())
            .and_then(|r| r.pending_wave())
        {
            match pending {
                telemetry::PendingWave::Exact(clock, phase) => {
                    timeline.clock = clock;
                    timeline.phase = phase;
                }
                // Only a clock: integrate the phase accumulator up to it the
                // way `advance` would have, from a fresh wave.
                telemetry::PendingWave::Clock(clock) => {
                    timeline.clock = clock;
                    timeline.phase = wave::phase_at(clock, life, velocity);
                }
            }
        } else {
            timeline.advance(
                step * wave::CLOCK_RATE * view.time_scale,
                life,
                velocity,
                !riding,
            );
        }
    }
    let now = timeline.current();
    if now != was {
        info!(
            "t {:.0}: break is now {}",
            timeline.clock,
            now.map_or("none", |m| m.name())
        );
    }
    // What the player is asking for, what the board is doing about it, and
    // what the pad is actually reporting. The last matters because a
    // controller with no SDL mapping still connects and still reports axes --
    // just not under the names `left_stick` looks up.
    let controls = pad::read(&pads, &keys);
    let ride = surfer.as_ref().map_or(String::new(), |s| {
        format!(
            "
turn {:+.2}  thrust {:+.2}{}   speed {:.1}  heading {:.0}deg  rate {:+.0}deg/s  {}
state {:#04x} {:?}",
            controls.turn,
            controls.thrust,
            if controls.from_pad { " [pad]" } else { " [keys]" },
            s.speed,
            s.heading.to_degrees().rem_euclid(360.0),
            s.turn.rate,
            // What the rider is actually holding, which is not the same as
            // what a paused recording last named.
            rig.as_ref().map_or("", |r| r.clip_name.as_str()),
            rider_state.state,
            rider_state.activity(),
        )
    });
    let score = tricks.as_ref().map_or(String::new(), |t| {
        let recent = match t.last {
            Some((index, score, age)) if age < 3.0 => {
                format!("   trick {index} +{score}")
            }
            _ => String::new(),
        };
        format!("
score {}{}", t.score, recent)
    });
    let raw = pads.iter().next().map_or(String::new(), |p| {
        let mut live: Vec<String> = p
            .analog()
            .all_axes_and_values()
            .filter(|(_, v)| v.abs() > 0.2)
            .map(|(a, v)| format!("{a:?} {v:+.2}"))
            .collect();
        live.sort();
        if live.is_empty() {
            "
pad: nothing over 0.2".to_string()
        } else {
            format!("
pad: {}", live.join("  "))
        }
    });

    for mut t in &mut text {
        t.0 = ride.clone() + &score + &raw + "\n" + &match &demo {
            // With a demo playing, the clock on screen is the recording's, and
            // the state is the rider's own state id out of the file -- so what
            // is shown is what the original game did, not what this viewer
            // computed.
            Some(d) => format!(
                "{}    demo {} {:.0}/{:.0} s  state {:#04x}{}
{}",
                timeline.report(),
                d.name,
                d.clock,
                d.duration(),
                d.state(),
                if d.playing { "" } else { "  [paused]" },
                // What the recorded surfer is actually doing, from the clip
                // the recording plays.
                d.clip().unwrap_or("")
            ),
            None => timeline.report(),
        };
    }
    // Retint only the water view; the region view stays as the region ids.
    for (surface, material) in &surfaces {
        if surface.regions {
            continue;
        }
        if let Some(mut m) = materials.get_mut(&material.0) {
            m.base_color = wave::mode_tint(now);
        }
    }
}

/// Move the band to wherever the recovered curve currently puts the break.
///
/// Everything here comes from the engine: which mode is in effect is the
/// rolled `.BREAK` keyframe, the stage and progress come from the mode's own
/// durations, and the plateau's position comes from its curve. The band's
/// opacity and thickness are presentation; its **position and width are not**.
///
/// The band is not a deformation of the water. The engine feeds this curve
/// into an array whose consumer is still unidentified, so the surface stays
/// as authored and the band marks where the break is.
fn break_band(
    timeline: Option<Res<wave::Timeline>>,
    curves: Option<Res<wave::BreakCurves>>,
    view: Res<View>,
    mut band: Query<(&mut Transform, &mut Visibility), With<wave::BreakBand>>,
) {
    let (Some(timeline), Some(curves)) = (timeline, curves) else {
        return;
    };
    for (mut transform, mut visibility) in &mut band {
        let want = view.wave_break_band && view.isolate.is_none();
        // No mode in effect means no break to show.
        let Some((curve, at)) = timeline.current().and_then(|m| {
            let c = curves.get(m)?;
            Some((c, timeline.stage_of(m)))
        }) else {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
            continue;
        };
        if at.stage == 0 || at.stage > 5 {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
            continue;
        }
        let (lo, hi) = curve.plateau(at);
        // Clip the band to the wave: the plateau starts and ends off the end
        // of the crest, which is the point of the easing stages.
        let (b4, b8) = curve.extent;
        let (lo, hi) = (lo.max(b4), hi.min(b8));
        let shown = if want && hi > lo {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != shown {
            *visibility = shown;
        }
        if hi <= lo {
            continue;
        }
        let (zlo, zhi) = curves.z_range;
        let (ylo, yhi) = curves.y_range;
        transform.translation = Vec3::new((lo + hi) * 0.5, (ylo + yhi) * 0.5, (zlo + zhi) * 0.5);
        transform.scale = Vec3::new(hi - lo, (yhi - ylo).max(1.0) * 1.2, zhi - zlo);
    }
}

/// Rebuild the warped wave each frame from the break currently in effect.
///
/// This is the only view whose **geometry** moves. Every vertex position comes
/// from the engine's own chain: the rolled `.BREAK` keyframe picks a mode, the
/// mode's constants give its stage schedule, the stage gives the breaking
/// line, and the line says where on the crest to sample the surface profile.
/// With no break in effect the line is the identity and the surface is the
/// resting one, so nothing is invented when nothing is breaking.
fn warp_surface(
    timeline: Option<Res<wave::Timeline>>,
    curves: Option<Res<wave::BreakCurves>>,
    warp: Option<Res<wave::WarpState>>,
    oscillators: Option<Res<wave::WaveOscillators>>,
    view: Res<View>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(warp) = warp else {
        return;
    };
    if view.wave_surface != 3 {
        return;
    }
    let current = timeline
        .as_ref()
        .and_then(|t| t.current().map(|m| (m, t.stage_of(m))));
    let curve = match (&curves, current) {
        (Some(c), Some((m, at))) => c.get(m).map(|c| (c, at, warp.mirrored)),
        _ => None,
    };
    // The wave's own phase, which sweeps the whole breaking line in and out
    // and is the largest motion in the system. Its arithmetic is the
    // engine's; the fraction of the ride spent building and closing is this
    // viewer's choice, because the phase duration tables are unread.
    let phase = timeline
        .as_ref()
        .map_or(ksps_formats::wavemode::WavePhase::STANDING, |t| {
            wave::wave_phase(t.clock, warp.life)
        });
    // The ripple's phase accumulator, DAT_00938758, is a running total that
    // also drives the two surface oscillators -- one accumulator for all
    // three. It is NOT the clock: it advances at the wave's velocity, which
    // eases up to the beach's SpeedZ. The shipped demos record it per frame,
    // which is how its rate was recovered.
    let accum = timeline.as_ref().map_or(0.0, |t| t.phase);
    let ripple = warp.ripple.as_ref().map(|r| (r, accum));
    let osc = oscillators
        .as_ref()
        .and_then(|o| o.0)
        .map_or((1.0, 0.0), |o| (o.scale(accum), o.offset(accum)));
    // How far the water has flowed. The accumulator advances at the wave's
    // own velocity, so scrolling the surface by it moves the water at the
    // speed the wave is going rather than at a rate picked by eye.
    let flow = oscillators
        .as_ref()
        .and_then(|o| o.1.as_ref())
        .map_or(Vec2::ZERO, |v| {
            // Wrapped to one tile. The accumulator runs for the whole ride,
            // so an unwrapped offset reaches thousands of units and the
            // texture coordinates lose the precision that keeps the water
            // sharp -- it smears into streaks.
            // The along-crest component goes on x. `wavemode`'s fields are
            // named from the engine's debug-menu label order, which pairs
            // "SpeedZ, SpeedX" with the two globals in that sequence -- but
            // the global fed from slot 6 (12 at Bells) is the one scaled by
            // `TileU / (xmax - xmin)`, an **x** factor, and the one that
            // drives the wave clock in crest units a second. So slot 6 is the
            // along-crest speed whatever it is labelled, and this project
            // reads it into `speed_x`. Putting it on x here scrolls the water
            // along the crest rather than across it.
            //
            // The names are left alone: resolving which label belongs to
            // which global needs the menu's registration order read properly,
            // and renaming the fields on a guess would make the next reader
            // trust the wrong one.
            // `accum` already integrates speed_x: it is the x distance flowed.
            let fz = if v.speed_x.abs() > 1e-6 { accum * v.speed_z / v.speed_x } else { 0.0 };
            let f = Vec2::new(accum, fz);
            Vec2::new(
                f.x.rem_euclid(wave::WATER_TILE),
                f.y.rem_euclid(wave::WATER_TILE),
            )
        });
    let mesh = wave::rebuild_warped(
        &warp.grid,
        &warp.surface,
        curve,
        phase,
        ripple,
        osc,
        warp.scale,
        flow,
    );
    if let Some(mut slot) = meshes.get_mut(&warp.mesh) {
        *slot = mesh;
    }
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
fn beach_lights(root: &Path, stash_path: &str) -> Option<BeachLighting> {
    let stem = beach_stem(stash_path);
    let table = find_beachdata(root)?;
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
struct BeachLighting {
    /// Columns 47 and 48, already scaled the way the engine scales them.
    ground: [f32; 4],
    sky: [f32; 4],
    /// Columns 64 to 66, normalised as the engine normalises them.
    direction: [f32; 3],
}

/// A stash path's beach stem, uppercased.
fn beach_stem(stash_path: &str) -> String {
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
fn beach_camera(root: &Path, stash_path: &str) -> Option<[f32; 4]> {
    let stem = beach_stem(stash_path);
    let table = find_beachdata(root)?;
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

/// The rider's per-beach handling: `BEACHDATA.DAT` column 19 (the turn
/// factor, kept signed) and the break direction. Bells' row if the beach is
/// not in the table.
fn beach_handling(root: &Path, stash_path: &str, breaks_right: bool) -> surf::Handling {
    let stem = beach_stem(stash_path);
    let factor = find_beachdata(root).and_then(|table| {
        table
            .iter()
            .find(|b| b.stash().eq_ignore_ascii_case(&stem))
            .or_else(|| ksps_formats::beachdata::find(&table, &stem))
            .and_then(|b| b.turn_factor())
    });
    let handling = match factor {
        Some(f) => surf::Handling::for_beach(f, breaks_right),
        None => {
            warn!("{stem}: no turn factor in BEACHDATA.DAT; using Bells' handling");
            surf::Handling::default()
        }
    };
    info!(
        "turn factor {:.2}, breaks {}: a stick turns the board by stick x {:+.0} (Left {} the yaw)",
        handling.turn_factor,
        if handling.breaks_right { "right" } else { "left" },
        handling.turn_hand(),
        if handling.turn_hand() < 0.0 { "raises" } else { "lowers" }
    );
    handling
}

fn beach_breaks_right(root: &Path, stash_path: &str) -> bool {
    let stem = beach_stem(stash_path);
    let Some(table) = find_beachdata(root) else {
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

fn find_beachdata(root: &Path) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    // Read once per data root: the search reads whole stashes until it finds
    // the table, and a beach load asks for it a dozen times.
    type Table = Option<Vec<ksps_formats::beachdata::Beach>>;
    static FOUND: std::sync::Mutex<Vec<(PathBuf, Table)>> = std::sync::Mutex::new(Vec::new());
    if let Ok(found) = FOUND.lock()
        && let Some((_, t)) = found.iter().find(|(r, _)| r == root)
    {
        return t.clone();
    }
    let t = find_beachdata_uncached(root);
    if let Ok(mut found) = FOUND.lock() {
        found.push((root.to_path_buf(), t.clone()));
    }
    t
}

fn find_beachdata_uncached(root: &Path) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(stash) = st2::Stash::parse(&bytes) else {
                continue;
            };
            for entry in &stash.entries {
                if entry
                    .name()
                    .is_ok_and(|n| n.to_ascii_uppercase().ends_with("BEACHDATA.DAT"))
                {
                    return ksps_formats::beachdata::parse(stash.payload(entry).ok()?).ok();
                }
            }
        }
    }
    None
}

/// Find this beach's `WAVEDATA.DAT` record and read its two oscillators.
///
/// The table lives in `SYSTEM.ST2`, not in the beach's own stash, which is
/// why this is done by the caller rather than inside the level loader.
fn load_oscillators(root: &std::path::Path, wanted: &str) -> wave::WaveOscillators {
    use ksps_formats::wavemode::Oscillators;
    if wanted.is_empty() {
        return wave::WaveOscillators(None, None);
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if !path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("SYSTEM.ST2"))
            {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok(stash) = st2::Stash::parse(&bytes) else {
                continue;
            };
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

/// Capture frames from the running viewer, so what is on screen can be looked
/// at rather than inferred.
///
/// Set `KSPS_CAPTURE=<dir>` to write `frame_00.png` onward, one every
/// `KSPS_CAPTURE_EVERY` seconds (default 2), then exit after
/// `KSPS_CAPTURE_COUNT` (default 6). Without the variable this does nothing.
///
/// With `KSPS_INPUT_REPLAY` in engine mode the clock is manual (one fixed
/// step per frame) and `KSPS_CAPTURE_EVERY` counts engine ticks, default 300,
/// so two runs of the same script take their frames on the same ticks.
///
/// This exists because offline renders of the same geometry kept disagreeing
/// with what the viewer actually showed, and there is no way to settle that
/// except by photographing the window.
#[derive(Resource)]
struct Capture {
    dir: std::path::PathBuf,
    every: f32,
    count: usize,
    taken: usize,
    /// Seconds, or engine ticks when `by_tick`.
    next: f32,
    by_tick: bool,
}

/// Where a capture's clock stands: engine ticks when it counts them, else
/// seconds of the app's time.
fn capture_now(by_tick: bool, ticks: u64, seconds: f32) -> f32 {
    if by_tick { ticks as f32 } else { seconds }
}

fn capture_frames(
    mut commands: Commands,
    time: Res<Time>,
    ticks: Option<Res<engine_mode::TickRecord>>,
    capture: Option<ResMut<Capture>>,
    mut writer: MessageWriter<AppExit>,
) {
    let Some(mut capture) = capture else {
        return;
    };
    let now = capture_now(
        capture.by_tick,
        ticks.map_or(0, |t| t.tick),
        time.elapsed_secs(),
    );
    if now < capture.next {
        return;
    }
    if capture.taken >= capture.count {
        writer.write(AppExit::Success);
        return;
    }
    let path = capture.dir.join(format!("frame_{:02}.png", capture.taken));
    commands
        .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
        .observe(bevy::render::view::screenshot::save_to_disk(path.clone()));
    info!("captured {}", path.display());
    capture.taken += 1;
    capture.next = now + capture.every;
}

/// Ride the board: read the keys, drive it, and place it on the wave.
///
/// Runs after `warp_surface` so the board is sampled from the same breaking
/// Put the board where a shipped demo recorded it.
///
/// This runs after [`ride`] and overrides it, so **while the demo is playing**
/// the player's input does nothing and the board follows the recording
/// instead. That is the point: the ride applies the recovered handling, and
/// this applies none at all.
///
/// It has to stop overriding when the demo is paused rather than merely stop
/// advancing. `advance` already no-ops while paused, but writing the frozen
/// node transforms every frame still pins the board to the recording's first
/// pose — which reads as a board that will not move and controls that do
/// nothing, since `ride` runs first and is overwritten regardless. Pinning the
/// wave's phase the same way freezes the water with it.
///
/// The wave is driven from the recording too — the demo's per-frame track is
/// the engine's own phase accumulator, so the water is in exactly the state it
/// was in when the ride happened rather than in whatever state the viewer's
/// clock would produce.
fn play_demo(
    time: Res<Time>,
    view: Res<View>,
    demo: Option<ResMut<demo::Demo>>,
    timeline: Option<ResMut<wave::Timeline>>,
    mut board: Query<&mut Transform, (With<surf::Board>, Without<RiderAnchor>)>,
    mut anchor: Query<&mut Transform, With<RiderAnchor>>,
) {
    let Some(mut demo) = demo else {
        return;
    };
    if !demo.playing {
        return;
    }
    if view.wave_surface != 3 || view.isolate.is_some() {
        return;
    }
    demo.advance(time.delta_secs().min(0.05) * view.time_scale);
    if let Some(mut timeline) = timeline {
        timeline.phase = demo.phase();
    }
    // Node B is the board and node A is the surfer. The two are recorded
    // separately and are not rigidly related, so both are placed from the
    // recording rather than one being hung off the other.
    if let Some((surfer_node, board_node)) = demo.nodes() {
        for mut transform in &mut board {
            transform.translation = board_node.translation;
            transform.rotation = board_node.rotation;
            transform.scale = Vec3::splat(surf::BOARD_SCALE);
        }
        for mut transform in &mut anchor {
            transform.translation = surfer_node.translation;
            transform.rotation = surfer_node.rotation;
        }
    }
}

/// line the mesh was just built from. Sampling it from anything else would
/// leave the board floating above the water or buried in it.
// A Bevy system takes its dependencies as parameters, so the count is set by
// what the board needs to be placed on the wave, not by anything that could be
// factored out.
#[allow(clippy::too_many_arguments)]
/// The measuring run's accumulator, as a resource.
#[derive(Resource, Default)]
struct Watch(surf::Watch);

fn ride(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&bevy::input::gamepad::Gamepad>,
    view: Res<View>,
    timeline: Option<Res<wave::Timeline>>,
    curves: Option<Res<wave::BreakCurves>>,
    warp: Option<Res<wave::WarpState>>,
    oscillators: Option<Res<wave::WaveOscillators>>,
    handling: Option<Res<surf::Handling>>,
    surfer: Option<ResMut<surf::Surfer>>,
    mut rider_state: ResMut<surf::Rider>,
    mut stats: Option<ResMut<RideStats>>,
    mut watch: ResMut<Watch>,
    mut telemetry: Option<ResMut<telemetry::Telemetry>>,
    mut exit: MessageWriter<AppExit>,
    mut board: Query<(&mut Transform, &mut Visibility), With<surf::Board>>,
) {
    let (Some(warp), Some(handling), Some(mut surfer)) = (warp, handling, surfer) else {
        // **Say so, loudly, when there is nothing to ride.** Without a beach
        // there is no warped surface and no handling, so this system returns
        // here on every frame; and because the harness only prints at the end
        // of a ride that never starts, the app sat there for a quarter of an
        // hour looking busy and printing nothing. That happened repeatedly,
        // and each time it looked like slow physics rather than a missing
        // argument. A measuring run with no wave is a mistake, not a state to
        // wait in.
        if stats.is_some() {
            error!(
                "nothing to ride: no wave is loaded, so KSPS_RIDESTATS has                  nothing to measure. Pass a beach, e.g.                  Data/BEACHES/BELLS.ST2 -- the default stash is the rider's,                  which has no wave in it."
            );
            exit.write(AppExit::error());
        }
        return;
    };
    // The board belongs on the breaking surface; on the other views it would
    // sit on geometry that is not what it is riding.
    let shown = view.wave_surface == 3 && view.isolate.is_none();
    for (_, mut visibility) in &mut board {
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    if !shown {
        return;
    }

    let current = timeline
        .as_ref()
        .and_then(|t| t.current().map(|m| (m, t.stage_of(m))));
    let curve = match (&curves, current) {
        (Some(c), Some((m, at))) => c.get(m).map(|c| (c, at, warp.mirrored)),
        _ => None,
    };
    // Two different quantities, and they stopped being the same number when
    // the accumulator started running at the wave's speed: the wave's place
    // in its life comes from the clock, the oscillators and ripple from the
    // accumulator. Mixing them puts the board on a surface the mesh was not
    // built from, and the board floats.
    let accum = timeline.as_ref().map_or(0.0, |t| t.phase);
    let clock = timeline.as_ref().map_or(0.0, |t| t.clock);
    // What telemetry records of the wave, so a replay can put it back.
    let wave_now = timeline.as_ref().map(|t| (t.clock, t.phase));
    // How fast the wave is moving, which is what carries a rider along when
    // he is not steering. From `WAVEDATA.DAT`, not chosen here; taken here
    // because the oscillators are consumed on the next line.
    // The wave's own velocity, by component. The debug menu's registration
    // settles which slot is which: at 0x5baa94 it pushes "SpeedX" with
    // `0x6842bc`, which is WAVEDATA slot 6, and at 0x5baad6 "SpeedZ" with
    // `0x6842c0`, slot 7. So slot 6 is **SpeedX** -- 12 at Bells -- and slot
    // 7 is SpeedZ, the -7 every beach shares. `wavedata.rs` had those two
    // names the wrong way round for a while, from reading the order of the
    // label block instead of the order of the calls; both it and this now
    // say the same thing, and `speed_x` is the along-crest component.
    //
    // The along-crest sign follows the mirror flag, which is the same thing
    // as the wave breaking right.
    let wave_along = oscillators
        .as_ref()
        .and_then(|o| o.1)
        // **Negated.** The engine's water velocity is `W = (-SpeedX, 0,
        // -SpeedZ)` (`FUN_005c1d80`, `DAT_00948cc8` / `DAT_00948cac`), so the
        // along-crest current is minus SpeedX, not plus it. Taken the other
        // way the drag carries the rider down the line instead of holding him
        // against the break, which is the most likely reason he covers 167
        // units of crest where the recordings cover 78.
        // **And negated again by the break direction**, which makes it
        // `+SpeedX` on a right-breaking wave: `0x948cc8` is the wave rate,
        // which `FUN_005beac0` negates when `DAT_00952a20` is set (`rw_rate`
        // reads -5.5 standing at Sebastian, where SpeedX is 5.5), so
        // `W.x = -0x948cc8` is +SpeedX there. This had only the first
        // negation, so the water ran the wrong way along the crest.
        //
        // Measured three ways in the real game. Its wiped-out rider (0x54)
        // floats at exactly (5.50, 0, 5.00) in the grid at Sebastian
        // (`real_sebastian_live2.csv`, `PROBES.md`); the demos' prone riders
        // drift +x on Bells (vx +10.4, vz +7.05 in state 6) and -x on Mundaka
        // and Pipeline, which break the other way; and a rider who stands up
        // and touches nothing drifts **+x at a steady 2.7-2.8 units a
        // second** (`real_sebastian_probe_coast.csv`, ten rides) -- which is
        // `0.5 * SpeedX`, the halved along-crest current of the rider's drag.
        // Replaying that probe, this sign tracks the real rider to 5 units
        // for a median 6.9 s of the ten rides; the old sign drifted him -x
        // and parted at 1.06 s.
        .map_or(0.0, |v| if view.cam_breaks_right { v.speed_x } else { -v.speed_x });
    // Negated: the solver's scale is `f = (-1.0 / s'(u)) * 948cac` with
    // `948cac = SpeedZ`, so a SpeedZ of -7 gives a flow of **+7** along the
    // profile's tangent. Taking it unnegated drove the rider down into the
    // trough and left him off the face 76% of a ride.
    let wave_across = oscillators
        .as_ref()
        .and_then(|o| o.1)
        // **Eased, not raw.** `FUN_005beac0` writes the wave's current
        // velocity from its phase -- ramping in over the build, holding, then
        // ramping out -- and `0x948cac` is that eased value converted back
        // into world units. We were taking the table's figure straight, so
        // the flow ran at full strength through stages where the engine has
        // it at a fraction. `WaveVelocity::at` is that easing, already
        // recovered and checked against the demos' recorded phase to within
        // 0.02.
        .map_or(0.0, |v| -v.at(wave::wave_phase(clock, warp.life)).1);
    let wave_speed = oscillators
        .as_ref()
        .and_then(|o| o.1)
        .map_or(0.0, |v| Vec2::new(v.speed_z, v.speed_x).length());
    let sample = wave::WaveSample {
        surface: &warp.surface,
        curve,
        phase: wave::wave_phase(clock, warp.life),
        ripple: warp.ripple.as_ref().map(|r| (r, accum)),
        osc: oscillators
            .and_then(|o| o.0)
            .map_or((1.0, 0.0), |o| (o.scale(accum), o.offset(accum))),
    };

    // In the engine one analog input feeds either the thrust or the turn
    // depending on the rider state; this viewer has no state machine, so it
    // splits them across two axes. See `pad` for where the mapping comes from.
    let mut controls = pad::read(&pads, &keys);
    // Recorded inputs in place of the pilot and the controller, when
    // `KSPS_INPUT_REPLAY` asks for them. The first frame only seeds the rider
    // from the file's first row; see `telemetry::InputReplay` for why.
    if let Some(stats) = stats.as_mut()
        && let Some(inputs) = stats.inputs.as_mut()
    {
        let step = inputs.next();
        // On a file's own clock, each row is stepped with its own dt, and the
        // copy written out carries the source's `t` and `frame` so the two
        // files line up row for row.
        let replay_dt = if inputs.variable {
            inputs.last_dt()
        } else {
            SCRIPTED_STEP
        };
        if inputs.variable
            && let (Some(t), Some((frame, at))) = (telemetry.as_mut(), inputs.last_clock())
        {
            t.align(at, frame.unwrap_or(0).max(0) as u64);
        }
        let real = inputs.real;
        match step {
            Some(telemetry::Step::Seed(seed, input)) => {
                telemetry::seed(&mut surfer, &mut rider_state, &sample, &seed);
                stats.elapsed += replay_dt;
                if let Some(t) = telemetry.as_mut() {
                    let c = telemetry::controls_from(input);
                    t.write(
                        replay_dt,
                        &telemetry::row(&surfer, &rider_state, &sample, &c, c.turn, c.thrust, wave_now),
                    );
                }
                return;
            }
            Some(telemetry::Step::Drive(input)) => {
                controls = telemetry::controls_from(input);
                // The real game's `@T` key (F) is the stand-up press while
                // the rider is down, which this model has no input for: its
                // take-off comes from speed, and a replay re-seeds the state
                // instead. Taken as the tail-slide modifier there, it would
                // put the grab rail's loose fin on a rider taking off. It
                // keeps its modifier meaning once he is standing.
                if real && !rider_state.can_turn() {
                    controls.move_held = None;
                    controls.turn_gain = pad::STEER_GAIN;
                    controls.lean_max = pad::STEER_LEAN;
                }
                stats.elapsed += replay_dt;
            }
            None => {
                if let Some(t) = telemetry.as_mut() {
                    t.flush();
                }
                stats.report();
                exit.write(AppExit::Success);
                return;
            }
        }
    }
    // A scripted ride, when one is asked for: paddle until the wave has him,
    // then pump the face the way a surfer does. The period is about what the
    // recordings show -- they reverse often enough to cover sixteen to
    // twenty-two times more path than progress.
    if let Some(stats) = stats.as_mut().filter(|s| s.inputs.is_none()) {
        // A fixed step while measuring. Two runs of the same build came back
        // 71.3% and 95.9% off the face, because every number here depends on
        // how long a frame took and a scripted ride is 35 seconds of them.
        // Calibrating against that fits the frame rate, not the game.
        stats.elapsed += SCRIPTED_STEP;
        // Pump down the line, not through the carve. Holding it the whole
        // time pins him at the ceiling and the measured spread collapses --
        // the recordings run from a tenth percentile of 2 to a maximum of 30.
        controls.thrust = if (stats.elapsed / 2.2).fract() < 0.62 {
            1.0
        } else {
            0.0
        };
        // A closed loop, because open-loop input does not ride a wave: a sine
        // sits near centre and measures the ramp, a square wave pins the turn
        // at its clamp and spins the board in circles. A player steers
        // *towards* something. This aims the board alternately up and down
        // the face and lets the recovered turn do the work, which is what
        // produces an oscillation rather than a spin.
        // Stay with the breaking part of the wave. A surfer does not sweep
        // blindly: the wave is flat except where it is breaking, and riding
        // the flat is not riding. So look along the crest for the tallest
        // water and aim at it, weaving up and down the face on the way --
        // which is what the recordings do, covering far more path than
        // progress while staying in one stretch of wave.
        // **The shoulder, not the peak.** Aiming at the tallest water is not
        // what a surfer does and the recordings say so. Inverting every demo
        // sample onto the authored zone grid (`demozones`) gives, for Bells:
        //
        // ```text
        //          real rider   this model
        //   0x03       25.1%          1.6%
        //   0x0e       24.9%         11.3%
        //   0x06       24.0%          0.6%
        //   0x0b       20.6%         20.3%
        //   0x09        1.9%         20.0%
        //   0x07        1.0%          8.7%
        // ```
        //
        // and the reading does not depend on which way the crest is mirrored:
        // both give the same four zones. Those four are grid columns 9 to 13 --
        // x of 12 to 107 at Bells -- while zone 9 is the pocket at columns 2
        // to 8 and zone 7 is the lip above it. So a real rider sits out on the
        // shoulder *ahead* of the breaking section, and this pilot was steering
        // into the part of the wave that is already breaking, which is where
        // the whitewater is.
        //
        // So it stations itself on the zones the recordings actually occupy,
        // nearest first. The wave's own authoring picks the line, rather than a
        // distance chosen here.
        const RIDDEN_ZONES: [u8; 4] = [3, 6, 0x0b, 0x0e];
        // Tried and reverted: keeping the pilot on its current patch when
        // that patch is already a ridden zone, searching only thirty units
        // either way. The reasoning was that the recordings cover 78 units of
        // crest against our 167. It measured worse on nearly everything --
        // path 1443 against 1117, off the face 29.3% against 9.1%, zone 9 up
        // to 30.3% from 18.2% -- because a rider who stops looking is carried
        // into the pocket by the water rather than staying put. The roaming
        // is a symptom of being carried, not of the search.
        // **Station on the pocket, not on the nearest ridden zone.** The
        // nearest-ridden-zone search did not keep station at all: on Bells
        // those four zones span columns 9 to 14, which is x 12 to 140, so the
        // nearest one is wherever he already is and nothing ever pulled him
        // back. He covered 167 units of crest against the recordings' 78, and
        // the wave itself is only 98 wide -- x -20 to 78 -- so he spent 15.7%
        // of the ride out on flat water beside it, and sat a median of 43.5
        // units from the tallest water.
        //
        // The pocket is a single well-defined place: the x where the
        // cross-section is tallest. A surfer stays with it, which is why the
        // recordings cover 78 units in seventy seconds while riding 669 units
        // of path. The ridden zones still decide the line *across* the face
        // further down; this only decides where along the crest to be.
        // Over the **whole wave**, not a window around him. Scanning ninety
        // units either side of the rider makes the target follow the rider:
        // once he had drifted out to x 116 the tallest water within reach was
        // still out there with him, so nothing pulled him home and two rides
        // ended off the lip at x 116 and 135, well outside the wave's own
        // x -20 to 78. The pocket does not move because he does.
        let rows_here = sample.rows();
        let (scan_lo, scan_hi) = (
            sample.surface.index_to_x.eval(0.0),
            sample
                .surface
                .index_to_x
                .eval((sample.surface.x_samples - 1) as f32),
        );
        let mut best_x = surfer.x;
        let mut best_y = f32::MIN;
        let mut probe = scan_lo;
        while probe <= scan_hi {
            let mut top = f32::MIN;
            let mut r = 0.0;
            while r <= rows_here {
                top = top.max(sample.at(probe, r).y);
                r += 2.0;
            }
            // Tall enough to be a wave. See `surf::RIDABLE_HEIGHT`: while a
            // wave builds, its break is out at x 139 over water a fifth of
            // the crest's height, and following it put the rider in the flats
            // for a quarter of every run.
            if top > best_y && top >= surf::RIDABLE_HEIGHT {
                best_y = top;
                best_x = probe;
            }
            probe += 4.0;
        }
        // Nothing tall anywhere -- the wave is between breaks -- so fall
        // back on the tallest water there is. Holding station instead was
        // tried and is worse: the target then flips between held and found
        // from frame to frame and the path's turn went to 116 degrees a
        // second against the recordings' 26 to 72, with the speed down to
        // 6.77 from 8.06.
        // **No wave anywhere: wait where he is.** Tracing the break once a
        // second over three minutes shows it standing at x 91 to 104 for the
        // whole of each wave -- and then, every sixty seconds, the wave goes
        // completely flat for a few seconds between breaks. The fallback was
        // "the tallest water there is", and on a flat sheet that is whatever
        // the scan probes first, which is the grid's left edge at x -36. So
        // three times in a run the rider was sent charging from x 60 to x -31
        // and back, which is the whole of the 164 units of crest he covered
        // against the recordings' 78.
        //
        // A surfer between waves waits. Holding his own x was tried once
        // before and measured worse, but that was with the target flipping
        // between held and found every frame; the test is now on the water's
        // height rather than on whether a search succeeded, so it holds for
        // the whole flat spell instead of chattering.
        if best_y < surf::RIDABLE_HEIGHT {
            best_x = surfer.x;
        }
        // **Inside the break, not on it.** Tracing the break once a second
        // shows it standing still at x 91 to 104 -- a jitter of six units,
        // not a drift -- while the rider swings from 86 to 135 around it. So
        // the 168 units of crest he covers against the recordings' 78 is his
        // own overshoot, and the two rides that ended off the lip at x 116
        // and 135 are him crossing the breaking section into the whitewater.
        //
        // The Bells recording says where he should be instead. Its rider runs
        // x 21.9 to 96.1 with a median of 63.1, and our break sits at 95.6:
        // his upper limit *is* the break, because a surfer cannot ride past
        // the part that is breaking. He works the open face down the line
        // from it, a median of 32 units inside.
        let break_x = best_x;
        let best_x = (break_x - surf::INSIDE_THE_BREAK).max(scan_lo);
        // Along-crest component towards the break, plus a weave across the
        // face so the ride works the wave instead of sitting on one line.
        let toward = if (best_x - surfer.x).abs() < 2.0 {
            // Already there: hold station and just weave.
            0.0
        } else if best_x > surfer.x {
            0.0
        } else {
            std::f32::consts::PI
        };
        // Drive, then carve, then drive. A pilot that turns without pause
        // never lets speed build, and the measurement then says the rider
        // cannot go fast when it is the pilot that will not let him. The
        // recordings' riders spend most of a ride driving down the line.
        let cycle = (stats.elapsed / 2.2).fract();
        let weave = if cycle < 0.62 {
            // Down the line, holding whatever he has.
            0.15 * (stats.elapsed * std::f32::consts::TAU / 2.2).sin()
        } else {
            1.2 * ((cycle - 0.62) / 0.38 * std::f32::consts::PI).sin()
        };
        // Trim: hold a line part-way up the face, which is the thing a stick
        // is actually for. Without it the pilot drove and carved on a timer
        // and never once climbed, so every ride ended on the flat in front of
        // the wave and the measurement blamed the physics for it. A player
        // pushes up the face when he is low and eases off when he is high,
        // and the ride is the balance of that against gravity.
        let want = match surf::face_z_band(&sample, surfer.x) {
            Some((lo, hi)) => {
                // Where he should sit, as a **height** on the face rather
                // than a distance across the wave. Aiming part-way along the
                // z band put him in the trough in front of the wave: at Bells
                // the face is three units of z out of twenty-seven, so a
                // third of the way across the band is flat water. A surfer
                // trims part-way up the face, and that is a height.
                let crest = surf::crest_row(&sample, surfer.x);
                let lip = sample.at(surfer.x, crest);
                // And the trim moves, because that is what a pump is: climb
                // to the lip, turn down the face, drive, climb again. Swinging
                // the *heading* a radian and a bit instead threw him off the
                // face altogether and left him climbing in brief bursts with
                // the median of his ride spent below the water line.
                // Climb to the lip, then commit to the whole drop. The two
                // halves swap when he arrives or when he has plainly stopped
                // getting there, which is what a surfer does and what a sine
                // on the trim line could not: it was always part-way between
                // the two and never took the drop that buys an air.
                // Both ends of the cycle stay **on the face**. Dropping to
                // the water line walks the target out onto the flat in front
                // of the wave, and an undamped pilot commits to it and then
                // cannot climb back before it gives up -- which spent 90% of
                // a ride off the face. The bottom of a bottom turn is the
                // foot of the face, not the trough.
                // **Under the lip, not into it.** With the zone lookup
                // fixed, a target of 0.95 of the lip's height actually lands
                // the pilot in zone 7 -- the lip's own no-control state --
                // for 27% of a ride, where the three recordings play the
                // floater for 1.7% of their frames. A real rider trims below
                // the lip and visits it; this was living there.
                // **Where a real rider actually sits**, from `demozones`,
                // which inverts every demo sample onto the authored zone
                // grid. For Bells the recordings give 0x03 25.1%, 0x0e 24.9%,
                // 0x06 24.0% and 0x0b 20.6% -- and on that wave 0x0e is rows
                // 1 to 3, 0x06 is row 3, 0x03 is row 4 and 0x0b is rows 5 to
                // 8. So a real ride lives in the **lower half** of the face
                // and visits the upper part.
                //
                // Trimming at 0.75 of the lip's height put this pilot in
                // 0x0b for 39.5% of a ride against their 20.6%, with 0x03 at
                // 4.8% against 25.1% and 0x06 at 4.4% against 24.0%. He was
                // riding high and staying there.
                //
                // Matching where the ride happens has to come before
                // comparing how it moves: the zone picks the force regime,
                // so a rider in the wrong zones is running different physics
                // and every speed and turn number is measured against the
                // wrong thing.
                // **A short pump was tried and is not it.** `takeoff`
                // measures how often a real rider reverses across the face:
                // every 0.60 seconds on Bells, with a height rate of 1.44, so
                // about 0.86 units of face per half cycle. This band spans
                // 3.15 units and takes about three seconds, so our rider
                // makes one slow traverse where theirs makes five short
                // pumps -- and since each climb yields at most one take-off,
                // that is why the air share stops near 30% however low the
                // launch gate goes.
                //
                // Narrowing it to 0.86 units does what it should to two
                // numbers and wrecks three. At 0.02..0.26 of the lip the
                // speed comes to 10.25 against their 10.51 and the air share
                // to 33.7%, the best either has been; but the crossing rate
                // falls from 5.88 to 4.65, the radius from 5.88 to 4.90, the
                // height rate from 1.19 to 0.27 against their 1.44, and the
                // zones collapse downward -- 0x0e 56.1% against their 31%,
                // with 0x03 at 2.6% against their 17% and 0x0b at 4.8%
                // against their 13%. A middle band, 0.00..0.42, is worse
                // again: speed 7.77, crossing 3.73.
                //
                // So the recordings' rider is not pumping in a narrow band
                // low on the face. He reverses every 0.6 seconds *and* covers
                // the zones up to 0x0b, which means his reversals are not
                // what his traverses are -- something inside the ride turns
                // his across-wave velocity over much faster than a pump
                // cycle, and this pilot has nothing that does that.
                const LIP: f32 = 0.55;
                // **Down into the trough, not to a fifth of the face.** On
                // Bells the zone the recordings' rider spends most of his
                // time in is 0x0e, 30.9% of his on-water frames, and that is
                // rows 1 and 2 -- y of -0.3 to -0.9, below the still water.
                // A bottom target of 0.22 of the lip's height puts the
                // bottom of the pump at y 1.0, row 3.7, which is zone 3, so
                // he could never reach the trough at all: we had 2.0% of
                // frames in 0x0e against his 30.9%, and 42.3% in 0x0b
                // against his 12.9%.
                //
                // The top of the cycle stays where it is. 0x0b is rows 5 to
                // 7, y 2.5 to 4.0, which 0.55 of the lip reaches -- and 0x0b
                // is where 44.6% of his take-offs come from on 12.9% of his
                // frames. He rides low and goes up to leave, which is what
                // this cycle now does.
                const FOOT: f32 = -0.15;
                // **These have to sit inside the targets, not outside
                // them.** `AT_THE_LIP` was 0.6 while `LIP` is 0.5, so the
                // climb could never report arriving and the cycle only ever
                // turned over on the 2.5-second give-up timer. A pump driven
                // by a timeout rather than by getting there is why the rider
                // goes straight: he is not working the face, he is waiting.
                const AT_THE_LIP: f32 = 0.48;
                const AT_THE_BOTTOM: f32 = -0.05;
                const GIVE_UP: f32 = 2.5;
                let share = (surfer.at.y / lip.y.max(0.1)).clamp(-0.5, 1.5);
                let arrived = if stats.climbing {
                    share >= AT_THE_LIP
                } else {
                    share <= AT_THE_BOTTOM
                };
                // **A landing starts a bottom turn.** The pump cycle used
                // to carry straight through an air: he lands still in the
                // climbing half, climbs, and launches again, so his water
                // time became a chain of take-offs with no descent in it --
                // airborne 47.8% against their 39.2%, with the on-water
                // crossing rate at 2.23 and the height rate at 0.58 against
                // their 6.48 and 1.44. A real rider lands and goes to the
                // bottom. So a landing puts the cycle back to the bottom half
                // whatever it was doing.
                if surfer.landing > 0.0 && stats.climbing {
                    stats.climbing = false;
                    stats.turned_at = stats.elapsed;
                }
                if arrived || stats.elapsed - stats.turned_at > GIVE_UP {
                    stats.climbing = !stats.climbing;
                    stats.turned_at = stats.elapsed;
                    if stats.climbing {
                        stats.climbs = stats.climbs.wrapping_add(1);
                    }
                }
                // Every wipeout in a forty-five second run is the same
                // shape: out at x of 31 to 43, where the wave has tapered
                // down the line and its crest sits at row 9, the rider climbs
                // to row 9.5 to 9.8 and zone 0 -- over the back -- catches
                // him. Clamping the aim and damping the climb harder (0.7
                // instead of 0.35) was tried: it cut zone 9 from 18.2% to
                // 10.6% and raised 0x0e from 3.7% to 8.6%, but put him off
                // the face 24.6% of the time against 9.1% and took the median
                // speed to 12.83 against the recording's 10.39. Holding a
                // rider down is not the same as keeping him on the wave.
                // Reaching for the lip on every third climb was tried, to
                // get the air cycle to fire at all. It was the wrong fix for
                // the right problem: the launch was gated on zones the
                // recordings never visit, so no aim could have reached it,
                // and `takeoff` shows real riders leaving the water from the
                // upper face -- zones 0x0b, 0x03 and 0x06 -- rather than off
                // the lip. The pump cycle already goes there.
                let aim = lip.y * if stats.climbing { LIP } else { FOOT };
                // Walk down the steep side until the water is that high.
                let down = (lip.z - lo).abs() > (lip.z - hi).abs();
                // Starting this walk below the crest was tried and is a
                // no-op: it descends until the water is `aim` high, so a
                // lower start only skips iterations and lands in the same
                // place. The overshoot that kills every ride is in the
                // rider's motion past the target, not in the target.
                let mut want_z = lip.z;
                let mut r = crest;
                let rows = sample.rows();
                loop {
                    let next = if down { r - 0.25 } else { r + 0.25 };
                    if next < 0.0 || next > rows {
                        break;
                    }
                    r = next;
                    let p = sample.at(surfer.x, r);
                    want_z = p.z;
                    if p.y <= aim {
                        break;
                    }
                }
                // Along the crest towards the break, with a push across the
                // face sized by how far off that line he is.
                // **Proportional, not flat out.** This was `+-1` whatever
                // the distance, so the pilot drove at the pocket at full tilt
                // and sailed past it: his x has a p90 of 97 and a max of 135
                // against a target of 63 and the Bells recording's own 82 and
                // 96. There was also no hold-station case at all -- `toward`
                // is 0 both when the target is to the right and when he is
                // already on it, so standing on the pocket drove him off it
                // to the right until he was far enough away to turn round.
                //
                // Easing it off over the last `SETTLE` units gives him
                // somewhere to stop. At the target the along-crest component
                // goes to zero and the heading points straight across the
                // face, which is a surfer pumping on the spot.
                const SETTLE: f32 = 24.0;
                // Anticipated, the way the across-face term is. Without it
                // the pilot holds station well at the median -- 38.6 units
                // from the break against an intended 32 -- and badly in the
                // tail, p90 73.7, because an air carries him for a second
                // with no steering and he only starts correcting once he has
                // landed. A second and a half of lead is about one air.
                const LEAD: f32 = 1.5;
                let along = (((best_x - surfer.x) - LEAD * surfer.vel.x) / SETTLE)
                    .clamp(-1.0, 1.0);
                // Damped on how fast he is already crossing, not just on
                // where he is. With the whole of gravity driving him down the
                // face the dynamics are quick, and a pilot that only reacts
                // to its error overshoots the trim line and ends up in the
                // trough -- which is a limitation of the pilot, not of the
                // ride. A player anticipates; so does this.
                let error = want_z - surfer.at.z;
                // Damped while climbing, so he settles under the lip instead
                // of sailing over it; undamped on the way down, because the
                // point of a drop is to commit to it.
                // Damped either way, but less on the way down: the point of
                // a drop is to commit to it, and the point of a climb is to
                // settle under the lip rather than sail over it.
                // Damped more on the way up than down: overshooting a climb puts
        // him over the back and ends the ride, where overshooting a drop
        // only costs height. At 0.7 this held him too low and the off-face
        // share tripled, so 0.5 is the middle of the two measurements.
        let closing = surfer.vel.y * if stats.climbing { 0.35 } else { 0.15 };
                let across = ((error - closing) / 1.5).clamp(-1.0, 1.0);
                // With `along` fixed at one, `atan2` can only aim
                // forty-five degrees off the crest however far off the trim
                // the rider is. Letting it point steeper when the error is
                // large -- shrinking the along-crest component by up to 0.75
                // of the error -- was measured: it took the path radius to
                // 6.51, inside the recordings' 4 to 7 where this sits at
                // 8.49, and zone 0x0e from 4.8% to 13.9% against their 24.9%.
                // It also doubled the off-the-face share to 16.8%, and at a
                // shrink of 0.5 that went to 22.5% while the zones got no
                // better, so the response is not even monotonic in it.
                //
                // Off the face is the one measure here validated against the
                // recordings directly -- they fail it 0.0% of the time -- so
                // it wins the trade until the reason he climbs is found
                // rather than steered against.
                across.atan2(along)
            }
            None => toward + weave,
        };
        let error = {
            let mut e = want - surfer.heading;
            while e > std::f32::consts::PI {
                e -= std::f32::consts::TAU;
            }
            while e < -std::f32::consts::PI {
                e += std::f32::consts::TAU;
            }
            e
        };
        // **A thumb, not a solver.** The proportional term above is
        // recomputed every frame from a target that is itself moving, so the
        // demand jitters; feeding that straight to the stick makes the pilot
        // do something no player can. It also defeats the engine's own carve,
        // which drives the board only on frames where the lean step has not
        // changed: a stick that will not sit still keeps the lean moving, the
        // clip is re-picked, and the thrust never lands. The first ride
        // measured after the carve gate went in had a median speed of 4.55
        // against the recordings' 8.7 to 10.4 and a median turn rate of zero,
        // which was the instrument and not the model.
        //
        // So the stick moves at a thumb's pace and holds where it is put. A
        // tenth of a second from centre to full lock is about as fast as a
        // hand goes, and a small dead band keeps the last fraction of the
        // demand from wiggling it.
        // **And a player slams it, rather than trimming it.** The demos say
        // so directly. Every turn clip's name ends in its lean step, the
        // ninth of maximum bank the clip was picked at, and across 4225
        // turn-clip frames of the three recordings the distribution is
        // bimodal:
        //
        // ```text
        // step 1   24.9%        step 6    6.2%
        // step 2    4.6%        step 7    8.9%
        // step 3    3.8%        step 8   13.6%
        // step 4    3.4%        step 9   29.5%
        // step 5    5.1%
        // ```
        //
        // 43% of it at steps 8 and 9 and a quarter at step 1, with the middle
        // thin -- a hand that goes to full lock and holds, or rests. A
        // proportional demand puts the stick in precisely the middle the
        // recordings avoid, which is why the steering yaw's median sat at
        // 22.5 against a clamp of 189: the engine's rider is near his clamp
        // most of the time because his stick is near its stop most of the
        // time.
        //
        // So: commit past a few degrees of heading error, rest otherwise. The
        // thumb rate below still carries it through the steps in between,
        // which is where the recordings' thin middle comes from.
        const STICK_RATE: f32 = 10.0;
        const STICK_STEADY: f32 = 0.08;
        // **And it lets go.** Resting at 0.15 rather than zero meant the
        // stick was never centred, and `FUN_004cd180`'s bucket is zero only
        // at exactly zero -- so the rider was in a turn state 64.5% of the
        // time where the recordings' turn and carve states cover about 45%
        // and standing covers 6%. The carve thrust runs only in those
        // states, so holding the stick permanently over fed him thrust on
        // half again as many frames as a real rider gets, and his median
        // speed came out at 13.47 against the recording's 10.39.
        const COMMIT: f32 = 0.12;
        let demand = if error.abs() > COMMIT {
            error.signum()
        } else {
            0.0
        };
        if (demand - stats.stick).abs() > STICK_STEADY {
            let step = STICK_RATE * SCRIPTED_STEP;
            stats.stick += (demand - stats.stick).clamp(-step, step);
        }
        // The pilot steers the heading; the stick that does that on this
        // beach is the heading's demand through `turn_hand` (which is its own
        // inverse, being +-1).
        controls.turn = stats.stick * handling.turn_hand();
        // Nothing the pilot does is a button, whatever the real pad says.
        controls.cross = false;
        // **And it holds the grab rail while it carves.**
        //
        // The top clip of state 0x1c across the three demos is
        // `ALL_TRN_GRAB_R_9`, against `NF_TRN_R_9` and `NF_TRN_BOTTOM_R_9`,
        // so a real rider carves on maneuver code 4 or 5 about half the time.
        // That rail turns at a gain of 12 against riding's 6, banks three
        // degrees instead of fifty-two, and -- the part that was missing --
        // cuts the fin's lateral coefficient to 0.22 while leaving the drag
        // alone. See the grip chain in `surf::drive`.
        // Held on a committed turn. The rail cuts the fin's lateral
        // coefficient to 0.22 and leaves the drag alone, which is how a real
        // rider turns hard without scrubbing: at a fin of 4.0 every turn
        // costs speed, and ours turns constantly, which is why the median sat
        // at 13.2 while the maximum never passed 18.3 against recordings that
        // reach 30.
        // **`Move::GrabTurn` is mapped to the wrong states**, which is why
        // holding the rail cannot work yet. The rail is maneuver codes 4 and
        // 5, which the engine sets from states 0x30 and 0x31 -- states this
        // model does not have. Our state machine sends `GrabTurn` to 0x14 and
        // 0x35, the *snaps*, which take a full-strength turn and carry no
        // thrust at all. So holding it collapsed the carve thrust from 34.6%
        // of frames to 2.3% and the rider coasted.
        //
        // It still produced the best path radius yet, 5.16 against their 4 to
        // 7, and the lowest off-the-face at 3.8% -- because a fin at 0.22
        // really is how a rider turns tightly without scrubbing. The rail is
        // worth having; it needs 0x30 and 0x31 modelled first, so that
        // holding it reaches the codes rather than the snaps.
        // with the slip in place and the rail held on every committed turn the
        // ride measured *worse* again -- speed 6.6, swing median 41, off the
        // face 27% -- because a fin at 0.22 for the whole ride cannot hold any
        // line at all, and the rider slides out into the flat. A real rider is
        // on the rail for about half his carving, not all of it, and what
        // picks the half is not yet known. It waits on the bigger problem
        // below.
        //
        // **Recorded, from when the rail was tried without its slip.**
        //
        // The top clip of state 0x1c across the three demos is
        // `ALL_TRN_GRAB_R_9` -- a *grab* turn at full lean step -- against
        // `NF_TRN_R_9` and `NF_TRN_BOTTOM_R_9`, so a real rider carves on the
        // grab rail for something like half of it. That rail is maneuver code
        // 4 or 5: a turn gain of 12 against riding's 6, the 1.35 speed gain as
        // well, and a clamp near 378 degrees a second instead of 189. Ours was
        // pinned at exactly 189, which is the plain preset and no other, while
        // the recordings' board swing reaches a ninetieth percentile of 298 to
        // 489 -- so the preset is certainly being used.
        //
        // Holding it was tried twice and measured both times. On every
        // committed turn it put the swing's ninetieth percentile at 389,
        // inside their range, and took the median *down* from 133 to 63 and
        // the speed from 12.6 to 7.0. On large redirects only it was worse
        // again: speed 4.6, radius 2.0, path turn median 116 against their
        // 26 to 72. Both are the same story -- the board pivots hard, the fin
        // fights it, and the ride scrubs off its speed.
        //
        // In the engine it does not, and the reason is almost certainly a
        // branch this project has not read. `+0xdc` and `+0xe0` are a pair, so
        // the rail banks three degrees rather than fifty-two, and the board
        // physics is known to branch on the maneuver code in at least two
        // places -- `0x4b29a8` for code 0xf's thrust and `0x4b3bef` for code 7
        // -- neither of which has been audited for the others. Until the
        // rail's own fin and drag are known, holding it is guesswork that
        // measures worse, so the pilot stays on the plain preset and the
        // finding sits here.
    }
    // The stick as pressed, for the telemetry row, and the turn it asks for
    // in the model's sense: which way a stick turns the board is the beach's
    // (its turn factor's sign and its break direction; `Handling::turn_hand`).
    let stick = controls.turn;
    let steer = stick * handling.turn_hand();
    let thrust = controls.thrust;

    let dt = match stats.as_ref() {
        // A replay on a file's own clock takes that row's step.
        Some(s) => match s.inputs.as_ref() {
            Some(r) if r.variable => r.last_dt(),
            _ => SCRIPTED_STEP,
        },
        None => time.delta_secs().min(0.05),
    };
    // The first ride starts on the wave as well, not wherever the level
    // loader happened to put him before any wave existed.
    if !surfer.placed {
        surfer.x = surf::breaking_x(&sample);
    }
    // The rider's state gates the thrust and the turn, as the engine's does.
    let paddling = rider_state.can_thrust();
    // Airborne counts as steering: the engine's spin path is what runs
    // there, and it is a different formula rather than no control.
    let steering = rider_state.can_turn() || surfer.airborne;
    // The hold-modifiers tighten the turn, in the order the game's own
    // tutorial text ranks them.
    let handling = surf::Handling {
        // The beach's own "Carving" factor, unmodified. A held modifier does
        // **not** scale this: it changes which `+0xe0` preset the maneuver
        // loads, which `controls.turn_gain` carries instead.
        turn_factor: handling.turn_factor,
        ..*handling
    };
    let ended = surf::drive(
        &mut surfer,
        &handling,
        &sample,
        warp.ride_line.as_ref(),
        steer,
        thrust,
        // How fast the wave is moving, which is what carries him along when
        // he is not steering. From `WAVEDATA.DAT`, not chosen here.
        wave_along,
        wave_across,
        dt,
        paddling,
        steering,
        // In a carve: the engine's along-board thrust lives in the carve
        // animation states, so it is asked of the state machine rather than
        // of the stick.
        matches!(
            rider_state.activity(),
            Some(ksps_formats::state::Activity::Turning(_))
        ),
        controls.turn_gain,
        controls.lean_max,
        stats.as_ref().map(|_| &mut watch.0),
        // Lying on the board, which is the engine's paddle regime (board mode
        // 4) and is narrower than `paddling` above.
        rider_state
            .activity()
            .is_some_and(|a| a.is_prone()),
        controls.move_held.is_some(),
    );
    // A ride that ended throws him, and he is out of play until the fall is
    // over: thrown clear, falling, hitting the water, tumbling, drifting.
    // About four seconds, all of it set by the lengths of the clips the engine
    // plays. He used to be placed back out the back on the same frame he fell,
    // which is both nothing like the game and a quiet licence to go anywhere
    // on the wave, since the only cost of being somewhere impossible was a
    // teleport.
    if let Some(mut fall) = surfer.fall.take() {
        let (_, _, normal) = sample.project(fall.at);
        let (surface, _) = sample.height_at(fall.at.x, fall.at.z);
        let water = Vec3::new(wave_along, 0.0, 0.0);
        // The engine's impact test has a second half this cannot ask: the
        // pelvis against wave marker 0x30, the trough. There are no markers
        // here, so the surface test carries it alone and the floor is passed
        // low enough never to fire.
        let going = fall.step(dt, surface, normal, water, f32::MIN);
        surfer.at = fall.at;
        if going {
            surfer.fall = Some(fall);
        } else {
            let rows = sample.rows();
            // Inside the break, where the pilot wants to be, not on it.
            *surfer = surf::Surfer::new(
                surf::breaking_x(&sample) - surf::INSIDE_THE_BREAK,
                rows,
            );
            *rider_state = surf::Rider::default();
        }
    } else if let Some(why) = ended {
        info!(
            "wipeout: {why:?} after {:.1} s  at row {:.2} (crest {:.1}) x {:.1} -> column {:.2} zone {:#04x} height {:.2} speed {:.1}",
            surfer.ridden,
            surfer.row,
            surf::crest_row(&sample, surfer.x),
            surfer.x,
            // The warped column his x lands on. Every ride ends over the back
            // at about row 9.5, and on the authored Bells grid zone 0 starts
            // at row 11 for the columns he rides -- so either the warp is
            // putting him on the grid's edge, where everything reads zone 0,
            // or the row solve is.
            sample.surface.column_of(sample.line(surfer.x)),
            sample.zone(surfer.x, surfer.row),
            surfer.at.y,
            surfer.speed,
        );
        if let Some(stats) = stats.as_mut() {
            stats.wipeouts.push((why, surfer.ridden));
            // Close this ride's x span. The whole-run box is not comparable
            // with the recordings', which are one ride each.
            if stats.ride_hi > stats.ride_lo {
                let span = stats.ride_hi - stats.ride_lo;
                stats.ride_spans.push(span);
            }
            stats.ride_lo = f32::MAX;
            stats.ride_hi = f32::MIN;
        }
        // Table row 0, the forward fall: flags 0x11, `(0, 6, -5)`.
        let normal = sample.normal_at(surfer.at.x, surfer.at.z);
        surfer.fall = Some(fall::Fall::begin(
            surfer.at,
            Vec3::new(surfer.vel.x, surfer.vertical, surfer.vel.y),
            Vec3::new(0.0, 6.0, -5.0),
            normal,
        ));
    } else {
        surfer.ridden += dt;
    }
    rider_state.step(
        surfer.speed,
        surfer.turn.rate,
        steer,
        dt,
        controls.move_held,
        surfer.airborne,
        surfer.tubed,
        surfer.vertical > 0.0,
        surfer.on_the_lip,
    );
    if let Some(t) = telemetry.as_mut() {
        t.write(
            dt,
            &telemetry::row(&surfer, &rider_state, &sample, &controls, stick, thrust, wave_now),
        );
    }

    // Riding, the way the telemetry row decides it: placed and not in a
    // fall. A fall leaves `airborne` false, so without this the thrown
    // rider's flight counted as on-water riding in every rate below.
    let riding = surfer.fall.is_none() && surfer.placed;
    let on_water = riding && !surfer.airborne;
    if let Some(stats) = stats.as_mut() {
        stats.speed.push(surfer.speed.abs());
        stats.turn.push(surfer.turn.rate.abs());
        stats.height.push(surfer.at.y);
        if riding {
            stats.riding_frames += 1;
            if surfer.airborne {
                stats.air += 1;
            }
        }
        // A break is in effect when the stage machine is past stage 0, not
        // merely when a mode is installed. This counted the latter and so
        // read 100% of every ride by construction -- which I reported as the
        // wave always breaking when it was the metric that was wrong.
        if sample
            .curve
            .is_some_and(|(_, at, _)| at.stage != 0)
        {
            stats.breaking += 1;
        }
        if surfer.tubed {
            stats.tubed += 1;
        }
        *stats.states.entry(rider_state.state).or_default() += 1;
        // One look at the face, where the wave is actually standing.
        if !stats.looked && surf::wave_height_at(&sample, surf::breaking_x(&sample)) > 4.5 {
            stats.looked = true;
            let rows = sample.rows();
            // At the breaking section, which is the only place worth riding.
            let surfer_x = surf::breaking_x(&sample);
            let crest = surf::crest_row(&sample, surfer_x);
            let line = warp
                .ride_line
                .as_ref()
                .and_then(|s| sample.ride_row(s, surfer_x));
            let mut profile = String::new();
            let mut r = 0.0;
            while r <= rows {
                let q = sample.at(surfer_x, r);
                profile.push_str(&format!(" {r:.0}:(y{:.1} z{:.0})", q.y, q.z));
                r += 1.0;
            }
            info!("breaking face at x {surfer_x:.0}: crest row {crest:.1}, line {line:?}, rider at x {:.0} row {:.1}", surfer.x, surfer.row);
            info!("  heights:{profile}");
            // How wide the rideable part of the wave actually is, in x.
            let (s_from, s_to) = surf::standing_section(&sample);
            let mut tall_from = f32::MAX;
            let mut tall_to = f32::MIN;
            let mut x = s_from;
            while x <= s_to {
                if surf::wave_height_at(&sample, x) > 2.0 {
                    tall_from = tall_from.min(x);
                    tall_to = tall_to.max(x);
                }
                x += 1.0;
            }
            info!(
                "  standing {s_from:.0}..{s_to:.0} ({:.0} wide); over 2 units tall                  {tall_from:.0}..{tall_to:.0} ({:.0} wide); rider {:.0} from the peak",
                s_to - s_from,
                tall_to - tall_from,
                (surfer.x - surfer_x).abs()
            );
        }
        // Where the wave is actually standing up, and how fast that moves.
        {
            let rows = sample.rows();
            let (mut best_x, mut best_y) = (0.0f32, f32::MIN);
            let (b4, b8) = (
                sample.surface.index_to_x.eval(0.0),
                sample
                    .surface
                    .index_to_x
                    .eval((sample.surface.x_samples - 1) as f32),
            );
            let mut probe = b4;
            while probe <= b8 {
                let mut top = f32::MIN;
                let mut r = 0.0;
                while r <= rows {
                    top = top.max(sample.at(probe, r).y);
                    r += 2.0;
                }
                if top > best_y {
                    best_y = top;
                    best_x = probe;
                }
                probe += 4.0;
            }
            // Where the breaking line is, which is what travels. Scanning
            // for the tallest water in four-unit steps quantises the answer
            // to those steps, so it measured zero until the peak jumped a
            // whole step and then a spike of 4/dt -- which is the 0.00 median
            // and 10560 maximum I mistook for a break that never travels.
            let line_now = sample.line(surfer.x);
            if let Some(prev) = stats.peak_x {
                stats.peak_rate.push((line_now - prev).abs() / dt.max(1e-4));
            }
            stats.peak_x = Some(line_now);
            stats.gap.push((best_x - surfer.x).abs());
            stats.pocket.push(best_x);
            stats.rider_x.push(surfer.x);
            stats.ride_lo = stats.ride_lo.min(surfer.x);
            stats.ride_hi = stats.ride_hi.max(surfer.x);
            if surf::wave_height_at(&sample, surfer.x) < surf::ON_THE_WAVE {
                stats.off_face += 1;
            }
            stats.pocket_y.push(best_y);
            // A distribution cannot tell a break that drifts from one that
            // jitters, and the two want different answers: a drift is the
            // wave model, a jitter the pilot chasing a ripple it should
            // ignore. So print the series once a second.
            if stats.pocket.len() % 60 == 1 {
                info!(
                    "    t {:>5.1}s  break at x {:>7.1}  tall {:.2}  rider at x {:>7.1}  v ({:>6.2}, {:>6.2})  heading {:>6.0} deg  air {}",
                    stats.elapsed,
                    best_x,
                    best_y,
                    surfer.x,
                    surfer.vel.x,
                    surfer.vel.y,
                    surfer.heading.to_degrees(),
                    surfer.airborne,
                );
            }
        }
        {
            // The path's own turning, measured the way the demos were: the
            // rate the direction of travel changes, and the radius that
            // implies. The demos give p50 26-72 deg/s and a radius of 4-7.
            let here = Vec2::new(surfer.at.x, surfer.at.z);
            if let Some(prev) = stats.prev_xz {
                let step = here - prev;
                if step.length() > 1e-3 {
                    let ang = step.y.atan2(step.x);
                    if let Some(was) = stats.prev_ang {
                        let mut d = ang - was;
                        while d > std::f32::consts::PI {
                            d -= std::f32::consts::TAU;
                        }
                        while d < -std::f32::consts::PI {
                            d += std::f32::consts::TAU;
                        }
                        let rate = d.abs().to_degrees() / dt.max(1e-4);
                        if rate < 2000.0 {
                            stats.path_turn.push(rate);
                            if d.abs() > 1e-4 {
                                stats
                                    .path_radius
                                    .push(step.length() / dt.max(1e-4) / (d.abs() / dt.max(1e-4)));
                            }
                        }
                    }
                    stats.prev_ang = Some(ang);
                }
            }
            stats.prev_xz = Some(here);
        }
        stats.box_lo = stats.box_lo.min(surfer.at);
        stats.box_hi = stats.box_hi.max(surfer.at);
        if let Some(last) = stats.last {
            stats.path += surfer.at.distance(last);
        }
        stats.rows.push(surfer.row);
        stats.world_y.push(surfer.at.y);
        stats.frames += 1;
        if surfer.redirected {
            stats.redirects += 1;
        }
        {
            // A fixed probe: the middle of the standing section, a row under
            // the crest, which is water a rider would be on.
            let (b4, b8) = surf::standing_section(&sample);
            let px = (b4 + b8) * 0.5;
            let probe = sample.at(px, surf::crest_row(&sample, px) - 1.0).y;
            if let Some(was) = stats.prev_surface {
                stats.surface.push((probe - was).abs() / SCRIPTED_STEP);
            }
            stats.prev_surface = Some(probe);
        }
        // Both frames on the water and the whole step under the teleport
        // limit, as for the other rates and as `diff.py` filters it. This
        // tested only this frame's airborne flag and the height alone.
        if let (Some(was), Some(last)) = (stats.prev_y, stats.last) {
            let rate = (surfer.at.y - was).abs() / SCRIPTED_STEP;
            let step = (surfer.at - last).length() / SCRIPTED_STEP;
            if step < 60.0 && on_water && stats.was_on_water {
                stats.rise.push(rate);
            }
        }
        stats.prev_y = Some(surfer.at.y);
        // Where he is across the face while there IS a face: on flat water
        // the row means nothing, so the whole-run range tells you nothing
        // about whether he ends up behind the wave.
        let tall = surf::wave_height_at(&sample, surfer.x);
        if tall > 1.0 {
            stats.on_rows.push(surfer.row);
            stats.on_crest.push(surf::crest_row(&sample, surfer.x));
            // How far up the face he is, as a share of the wave's height
            // there. On the face this is a real fraction; sitting on the flat
            // water beside the wave it is nothing, however near the wave he
            // happens to be.
            stats.up_face.push((surfer.at.y / tall).clamp(-0.5, 1.5));
            // And how steep the water is under him. A face is steep; the flat
            // either side of it is not.
            let a = sample.at(surfer.x, (surfer.row - 0.5).max(0.0));
            let b = sample.at(surfer.x, (surfer.row + 0.5).min(sample.rows()));
            let run = ((b.x - a.x).powi(2) + (b.z - a.z).powi(2)).sqrt();
            stats.slope.push(if run > 1e-3 {
                ((b.y - a.y) / run).abs()
            } else {
                0.0
            });
        }
        stats.off.push(surfer.off_line);
        stats.heading.push(surfer.heading.sin().abs());
        stats.vel_along.push(surfer.vel.x.abs());
        stats.vel_across.push(surfer.vel.y.abs());
        if let Some(prev) = stats.prev_row_for_rate {
            stats.row_rate.push((surfer.row - prev).abs() / dt.max(1e-4));
        }
        stats.prev_row_for_rate = Some(surfer.row);
        // Rates, as `ridestats` measures them: world units a second across
        // the face and along the crest, from where the board actually is
        // rather than from the query.
        if let Some(last) = stats.last {
            // **The same filter the recordings get.** `takeoff` and
            // `demozones` drop any step over 60 units a second as a frame
            // boundary rather than a motion, and a respawn puts the rider
            // somewhere else entirely -- which showed up here as maxima of
            // 10010 units a second and pulled the upper percentiles with it.
            // Both sides now reject the same thing.
            const TELEPORT: f32 = 60.0;
            let step = (surfer.at - last).length() / dt.max(1e-4);
            // **On the water only, because that is what they measure.**
            // `takeoff` skips any pair of frames where either one is clear of
            // the water, so the recordings' 7.12 along and 6.48 across are
            // on-water figures. Ours counted the airborne frames too, and
            // `0x12`'s entry sets the across-wave velocity to zero -- so with
            // a quarter of the ride in the air, a quarter of the samples were
            // zero across-face motion by construction. That is most of the
            // gap this project has been reading as a rider who will not cross
            // the face.
            if step < TELEPORT && on_water && stats.was_on_water {
                stats.travelled.push(step);
                let cross = (surfer.at.z - last.z).abs() / dt.max(1e-4);
                stats.row.push(cross);
                stats.along
                    .push((surfer.at.x - last.x).abs() / dt.max(1e-4));
                // Split out the frames he has control on. The landing state
                // takes it away for a third of a second, and a rider who is
                // airborne half the time spends a fifth of his water time in
                // it -- so if that is what holds the crossing rate down, this
                // says so.
                if surfer.landing <= 0.0 {
                    stats.row_steering.push(cross);
                }
                // The same reversal test `takeoff` runs on the recordings:
                // the sign of the across-face step, with a dead band so a
                // stationary rider does not count as reversing.
                let dz = surfer.at.z - last.z;
                let now = if dz > 0.05 {
                    1
                } else if dz < -0.05 {
                    -1
                } else {
                    stats.cross_sign
                };
                stats.held_since += dt;
                if now != 0 && stats.cross_sign != 0 && now != stats.cross_sign {
                    let held = stats.held_since;
                    stats.reversals.push(held);
                    stats.held_since = 0.0;
                }
                stats.cross_sign = now;
            }
        }
        stats.was_on_water = on_water;
        stats.last = Some(surfer.at);
        if stats.elapsed >= stats.seconds {
            info!(
                "  across the face he asked for {:.1} units and the water gave him {:.1} ({:.0}% kept)",
                watch.0.want_across,
                watch.0.kept_across,
                100.0 * watch.0.kept_across / watch.0.want_across.max(1e-4),
            );
            info!(
                "    of which {:.1} was height and {:.1} was z; his own height moved {:.1}",
                watch.0.kept_y, watch.0.kept_z, watch.0.moved_y,
            );
            info!(
                "  pre-launch {} frames, {} launches, best tip {:.3} (needs > {})",
                watch.0.saw_prelaunch,
                watch.0.saw_launch,
                watch.0.best_tip,
                surf::LAUNCH_TIP
            );
            info!(
                "  rows the wave moved him through while he was still: {:.1} over {} frames ({:.4}/frame); rows he moved himself: {:.1}",
                watch.0.drift_rows,
                watch.0.drift_frames,
                watch.0.drift_rows / watch.0.drift_frames.max(1) as f32,
                watch.0.own_rows,
            );
            info!(
                "  drag coefficient: mean {:.2} over {} frames, above 1.1 on {} of them ({:.1}%)",
                watch.0.drag_sum / watch.0.drag_frames.max(1) as f32,
                watch.0.drag_frames,
                watch.0.drag_engaged,
                100.0 * watch.0.drag_engaged as f32 / watch.0.drag_frames.max(1) as f32,
            );
            info!(
                "  speed budget along travel, units/s over the run:  gravity {:+.0}  thrust {:+.0}  drag {:+.0}  fin {:+.0}",
                watch.0.w_gravity, watch.0.w_thrust, watch.0.w_drag, watch.0.w_fin,
            );
            let d = watch.0.riding.max(1) as f32;
            info!(
                "  of {} riding frames: carve drove {} ({:.1}%), gate withheld {} ({:.1}%), no control {} ({:.1}%)",
                watch.0.riding,
                watch.0.carving,
                100.0 * watch.0.carving as f32 / d,
                watch.0.carve_withheld,
                100.0 * watch.0.carve_withheld as f32 / d,
                watch.0.no_control,
                100.0 * watch.0.no_control as f32 / d,
            );
            let total: u32 = watch.0.zone_seen.iter().sum();
            let mut seen: Vec<(usize, u32)> = watch
                .0
                .zone_seen
                .iter()
                .enumerate()
                .filter(|(_, n)| **n > 0)
                .map(|(z, n)| (z, *n))
                .collect();
            seen.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            for (z, n) in seen {
                info!(
                    "    zone {z:#04x}  {n:>5}  {:>5.1}%",
                    100.0 * n as f32 / total.max(1) as f32
                );
            }
            if let Some(t) = telemetry.as_mut() {
                t.flush();
            }
            stats.report();
            exit.write(AppExit::Success);
        }
    }
    let placed = surf::transform(&surfer, &sample);
    // **Measured the way the recordings are measured.** `ridestats` reads the
    // demos' turn rate as the full angle between successive recorded
    // orientations, which carries the board pitching and rolling to follow the
    // wave and its bank as well as any steering. This used to report the turn
    // function's own yaw rate instead and compare the two, which is not the
    // same quantity: the internal rate is exactly zero whenever the stick is
    // centred, so its tenth percentile was 0.00 against the recordings' 4.9,
    // and I read that as a board that would not turn. It was the metric.
    // Over the same window, too. A `.RPL` keeps one orientation every four
    // frames (`replay::SAMPLE_EVERY`), so the recordings' figure is an average
    // over a sixtieth times four and a per-frame one here is not the same
    // statistic: averaging cannot raise a median but it does flatten peaks,
    // and comparing a per-frame rate against a four-frame one reads every
    // single-frame wobble as something the recordings lack.
    if let Some(stats) = stats.as_mut() {
        stats.frames_since_rot += 1;
        if stats.frames_since_rot >= ksps_formats::replay::SAMPLE_EVERY {
            if let Some(was) = stats.prev_rot {
                let d = placed.rotation.dot(was).abs().min(1.0);
                let window = SCRIPTED_STEP * ksps_formats::replay::SAMPLE_EVERY as f32;
                stats.swing.push(2.0 * d.acos().to_degrees() / window);
            }
            stats.prev_rot = Some(placed.rotation);
            stats.frames_since_rot = 0;
        }
    }
    for (mut transform, _) in &mut board {
        *transform = placed;
    }
}
