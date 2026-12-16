//! The viewer's shared resources: what was asked for, the camera state and display toggles, the
//! asset index, and the framing a beach load computes. The look, level and asset code read them.
use bevy::prelude::*;

use crate::{chase_cam, textures};

/// Ordering anchors the viewer's systems join, so game systems can run after them.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewSystems {
    /// The orbit camera.
    Orbit,
    /// The wave's view toggles and clock.
    WaveView,
}

/// Marks every entity a beach load spawned, so a switch can take the beach
/// away again.
#[derive(Component, Default)]
pub struct BeachOwned;

/// Bumped by every switch: systems that load something once per beach watch
/// it change (`look::sky`, `look::spray`).
#[derive(Resource, Default)]
pub struct BeachGen(pub u64);

/// The loaded beach's `BEACHDATA.DAT` row and its index in the table, the
/// session's level word `[*0x71bff4 + 0x268]` (LOOK_COLUMNS.md). Inserted by
/// every beach load (`assets::load_mesh`); both `None` for a stash the table
/// does not list. The look reads its per-row branches from it.
#[derive(Resource, Clone, Debug, Default)]
pub struct BeachRow {
    pub index: Option<u32>,
    pub row: Option<ksps_formats::beachdata::Beach>,
}

impl BeachRow {
    /// Column `n` as the parser reads a `%d` column.
    pub fn int(&self, n: usize) -> Option<i32> {
        match self.row.as_ref()?.fields.get(n)? {
            ksps_formats::beachdata::Field::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// Column `n` as the parser reads a `%f` column.
    pub fn float(&self, n: usize) -> Option<f32> {
        self.row.as_ref()?.float(n)
    }
}


/// What the viewer was asked to show, resolved before Bevy starts so a bad
/// path fails immediately with a clear message rather than on a blank window.
#[derive(Resource)]
pub struct Request {
    pub stash: String,
    pub mesh: Option<String>,
    pub clip: Option<String>,
}

/// The asset index, kept past startup so clips can be loaded on demand.
///
/// A demo names a different clip every few frames, and they are spread across
/// stashes, so they cannot all be loaded up front.
#[derive(Resource)]
pub struct AssetIndex(pub textures::TextureIndex);

/// The field of view, as `DAT_0067bc94` times a right angle.
///
/// 0.8, so 72 degrees, written by `FUN_00514110` on every camera install;
/// 0.62 in split-screen and on OPENSEA. **No writer depends on speed**, so
/// the field of view does not open up as a rider goes faster.
pub const CAM_FOV_SHARE: f32 = 0.8;

/// How bright the ambient is, before the beach's own colour tints it.
///
/// **Invented**, like the sun's illuminance below -- the beach data gives the
/// light's direction and colour but no intensity, so both are chosen here.
/// They were 220 and 9,000 lux, which is a heavily overcast sky, and against
/// a capture of the real game at Sebastian the rider came out a silhouette
/// where the original is bright daylight. Raised to something nearer a sunny
/// beach: Bevy's own `AMBIENT_DAYLIGHT` is 20,000 lux and full sun is
/// 100,000.
pub const AMBIENT_BRIGHTNESS: f32 = 900.0;

/// The sun's illuminance, in lux. **Invented**; see [`AMBIENT_BRIGHTNESS`].
pub const SUN_ILLUMINANCE: f32 = 32_000.0;

/// The model's bounding sphere, used to frame the camera and set orbit scale.
#[derive(Resource)]
pub struct Framing {
    pub center: Vec3,
    pub radius: f32,
}

/// The wave's own framing, kept aside so `[F3]` can swap to it.
///
/// A level is mostly backdrop -- Jaws' beach card is radius 1,325 and its sky
/// domes 12,000 -- while the wave is radius 110. Framed on the whole scene the
/// wave is a correctly-sized speck, so there has to be a way to go to it.
#[derive(Resource)]
pub struct WaveFraming {
    pub center: Vec3,
    pub radius: f32,
    pub scene_center: Vec3,
    pub scene_radius: f32,
}

#[derive(Component)]
pub struct Orbit;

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
pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub spinning: bool,
    pub textured: bool,
    pub unlit: bool,
    pub play_clip: bool,
    /// Which wave surface to show: 0 authored tint, 1 region ids, 2 the
    /// engine's own interpolated surface.
    pub wave_surface: u8,
    /// Show the wave's region ids instead of its authored tint.
    pub wave_regions: bool,
    /// Show the marker-plane overlay: the fitted marker-1 path and the
    /// marker 2 and 3 positions.
    pub wave_markers: bool,
    /// Show the moving band where the recovered curve puts the break.
    pub wave_break_band: bool,
    /// Follow the board instead of orbiting the wave.
    ///
    /// On by default when there is a board: a surfboard is about 2 units long
    /// on a wave 210 units wide, so from a camera framing the whole wave it is
    /// a few pixels, which is correct and unplayable.
    pub chase: bool,
    /// The player's free look on top of the chase camera (yaw, pitch),
    /// zero by default. Kept apart from `yaw`/`pitch`, which frame the wave
    /// in orbit mode and are set to 2.50/0.30 when a beach loads: the chase
    /// camera used to read those, which swung its eye 50 degrees round the
    /// rider (bearing -175 instead of -125 on a right) and lifted it 0.9.
    pub chase_look: Vec2,
    /// The player's camera: BEACH_CAM and the wipe-out camera
    /// (`chase_cam::ChaseCam`, CAMERA.md).
    pub cam: chase_cam::ChaseCam,
    /// Whether this beach breaks right, which flips the camera's yaw.
    pub cam_breaks_right: bool,
    /// The beach's camera distance scale and spring rate: BEACHDATA columns
    /// 16 and 17, as `col16 * 0.97` and `col17 * 0.667 * 1.1`.
    pub cam_columns: (f32, f32),
    /// How fast the wave clock runs against real time.
    ///
    /// Purely a viewing aid. `1.0` is the engine's own rate, which is real
    /// seconds — a break cycle is 23.5 s on Rush — and that is slow to watch
    /// while working on it. The default here is faster so the motion reads at
    /// a glance; `[1]` snaps it back to the true rate.
    pub time_scale: f32,
    /// `None` shows everything; otherwise the index of the only piece shown.
    pub isolate: Option<usize>,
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
            // does or not. The host's `orbit` switch pins it so a capture measures the
            // surface and nothing else.
            chase: !crate::dev_env::flags().orbit,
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
pub struct Palette {
    pub materials: Vec<(Handle<StandardMaterial>, Option<Handle<Image>>)>,
}

pub const CONTROLS: &str = "controls: drag to orbit, scroll to zoom, [space] pause spin, [t] texture, \n                        [u] unlit, [p] play clip, [n] isolate next piece, 
                        [b] show all, [w] cycle wave surface, [m] marker path, [F2] break band, \n                        [F3] frame the wave, [k] re-roll the break, [h] hold the clock, \n                        [-]/[=] wave speed, [1] real time, [v] chase/orbit, [F4] play the demo, [r] reset
                        arrows ride: left/right turn, up/down paddle; [shift] carve, [x] grab turn, [z] tail slide\n                        pad: left stick turns, up or [A] for speed, [X] carve, [B] grab turn, [Y] tail slide, right stick looks, [start] resets";
