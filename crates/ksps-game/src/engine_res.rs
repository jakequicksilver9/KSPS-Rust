//! The session resource and the water-surface queries the look code shares with the ride.
//! The ride that drives it is `ride`.

use std::collections::BTreeMap;

use bevy::prelude::*;
use ksps_formats::engine::session::Session;
use ksps_formats::engine::state::WaveGlobals;
use ksps_formats::engine::surface::{self, Globals, WaveSetup};

/// Present while engine mode is on; the old model's systems run without it.
#[derive(Resource, Default)]
pub struct EngineMode;


/// Run condition: engine mode's systems.
pub fn engine_model(mode: Option<Res<EngineMode>>) -> bool {
    mode.is_some()
}

/// The session and what the viewer needs alongside it. A non-send
/// resource: the session's roll source may hold a closure that is not
/// `Send` (`timeline::Rolls::Fed`), so its systems run on the main thread.
pub struct Engine {
    pub session: Session,
    /// The `.BEACH` id the session runs.
    pub beach: String,
    /// Whether the timeline port was checked on this beach.
    pub checked: bool,
    /// The fixed seed (the viewer's seed variable), if one was given; else the clock seeds.
    pub seed: Option<u32>,
    /// Clip id to clip name: manifest 0 of `DEMOS/REPLAY8.RPL`, the table
    /// the engine's clip ids index (TAKEOFF.md 3.2).
    pub clip_names: BTreeMap<u16, String>,
    /// Clip2 id to board clip name: manifest 1 of the same file, the table
    /// the player's second clip (`P+0x216`) indexes.
    pub board_clip_names: BTreeMap<u16, String>,
    /// What [`load`] has to say, logged once logging is up.
    pub said: Vec<String>,
}

impl Engine {
    /// The clip table's name for a clip id (rider clips).
    pub fn clip_name(&self, id: u16) -> Option<&str> {
        self.clip_names.get(&id).map(String::as_str)
    }

    /// The board clip table's name for a `clip2` id.
    pub fn board_clip_name(&self, id: u16) -> Option<&str> {
        self.board_clip_names.get(&id).map(String::as_str)
    }
}

/// The water height under `p`, for the wipe-out camera. The game asks the
/// surface query `FUN_005c25d0` at the eye; this takes the drawn surface
/// instead (the ported cross-section at `p.x`, the highest crossing of
/// `p.z`), so the eye is placed against the water the picture shows. Off the
/// grid, or with no crossing, the flat sea at 0.
pub fn water_height(engine: &Engine, p: Vec3) -> f32 {
    let s = &engine.session;
    surface_height(s.setup(), s.wave(), p)
}

pub fn surface_height(setup: &WaveSetup, wave: &WaveGlobals, p: Vec3) -> f32 {
    if p.x < setup.xlo || p.x > setup.xhi {
        return 0.0;
    }
    let g = Globals::from_wave(setup, wave);
    let line = surface::breaking_line(setup, &g, p.x);
    let sec = surface::cross_section(setup, &g, p.x, line);
    let (t0, t1) = match (setup.row_knots.first(), setup.row_knots.last()) {
        (Some(a), Some(b)) => (*a, *b),
        _ => return 0.0,
    };
    const STEPS: usize = 96;
    let mut best: Option<f32> = None;
    let mut prev = surface::section_point(setup, &sec, t0);
    for i in 1..=STEPS {
        let t = t0 + (t1 - t0) * i as f32 / STEPS as f32;
        let cur = surface::section_point(setup, &sec, t);
        let (za, zb) = (prev.1, cur.1);
        if (za - p.z) * (zb - p.z) <= 0.0 && za != zb {
            let k = (p.z - za) / (zb - za);
            let y = prev.0 + (cur.0 - prev.0) * k;
            best = Some(best.map_or(y, |b: f32| b.max(y)));
        }
        prev = cur;
    }
    best.unwrap_or(0.0)
}

/// How far the water skirt runs past the wave's grid, in world units.
pub const OPEN_WATER: f32 = 4000.0;

/// Surround the wave's grid (`nx` columns of `nz` vertices, column-major)
/// with a skirt one cell wide on every side, running out to `OPEN_WATER`
/// at the height of the edge it grows from, so the water never ends short of
/// the camera and the sea floor cannot show past it. The skirt's colour is
/// the edge's with the foam taken out. Returns the new `(nx, nz)`.
pub fn pad_to_open_water(
    positions: &mut Vec<[f32; 3]>,
    colors: &mut Vec<[f32; 4]>,
    nx: usize,
    nz: usize,
) -> (usize, usize) {
    pad_to_open_water_in(&crate::look::water::current(), positions, colors, nx, nz)
}

/// [`pad_to_open_water`] with the skirt coloured in `palette`.
pub(crate) fn pad_to_open_water_in(
    palette: &crate::look::water::WaterPalette,
    positions: &mut Vec<[f32; 3]>,
    colors: &mut Vec<[f32; 4]>,
    nx: usize,
    nz: usize,
) -> (usize, usize) {
    let (px, pz) = (nx + 2, nz + 2);
    let mut np = Vec::with_capacity(px * pz);
    let mut nc = Vec::with_capacity(px * pz);
    for ix in 0..px {
        let sx = ix.clamp(1, nx) - 1;
        for iz in 0..pz {
            let sz = iz.clamp(1, nz) - 1;
            let mut p = positions[sx * nz + sz];
            let mut c = colors[sx * nz + sz];
            let (ex, ez) = (ix == 0 || ix == px - 1, iz == 0 || iz == pz - 1);
            if ex {
                p[0] += if ix == 0 { -OPEN_WATER } else { OPEN_WATER };
            }
            if ez {
                p[2] += if iz == 0 { -OPEN_WATER } else { OPEN_WATER };
            }
            if ex || ez {
                c = crate::look::water::vertex_color_in(palette, [1.0; 3], p[1], 0.0);
            }
            np.push(p);
            nc.push(c);
        }
    }
    *positions = np;
    *colors = nc;
    (px, pz)
}
