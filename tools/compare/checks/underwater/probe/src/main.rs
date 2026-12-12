//! UNDERWATER.md probe: for every record of the given recordings (mode 3 is
//! the wipe-out), the camera's underwater test `FUN_005b6230` as read from
//! the binary, evaluated on record N alone:
//!
//!   depth = eye.y - water(eye.xz)       (stored at 0x92c018[cam])
//!   flag  = depth < 0.2 (DAT_0068402c)  (0x948d70[cam])
//!           and not (the pelvis is still in the air, P+0x1910)
//!
//! `eye` is the view region's eye of record N (the camera entity's position,
//! which the render pass hands to FUN_005b5cd0). `water` is the ported surface
//! query (`surface::solve`, cold, as WIPEBODY.md section 4) at that eye, 0 off
//! the wave's box. The game's own request (FUN_005c0cd0 with flags 0/8/0xc
//! and the per-camera record 0x951710) is not reproduced: the stand-in is the
//! query WIPEOUT_CAM_2 makes, which WIPEBODY.md measured to 0.001.
//!
//! Output, one CSV line per record on stdout (m00, m11: the recorded projection):
//! rec,frame,mode,phase,in_air,ex,ey,ez,lx,ly,lz,water,depth,flag,m00,m11
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ksps_formats::engine::surface::{self, Globals, Request, WaveSetup};
use ksps_formats::engine::{WaveGlobals, frame_from};
use ksps_formats::snapshot;

type V = [f32; 3];

const UNDER: f32 = 0.2; // DAT_0068402c

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn v_at(b: &[u8], o: usize) -> V {
    [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)]
}
fn len(a: V) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The view region: projection at +0, the view matrix (row vectors) at
/// +0x40. eye = -t R^T, look = column 2.
fn eye_look(view: &[u8]) -> (V, V) {
    let m = |i: usize, j: usize| f32_at(view, 0x40 + 4 * (4 * i + j));
    let t = [m(3, 0), m(3, 1), m(3, 2)];
    let mut eye = [0.0; 3];
    for (j, e) in eye.iter_mut().enumerate() {
        *e = -(t[0] * m(j, 0) + t[1] * m(j, 1) + t[2] * m(j, 2));
    }
    (eye, [m(0, 2), m(1, 2), m(2, 2)])
}

/// The wave setup the record's globals belong to (same pick as the
/// wipebody probe: the recorded wave slot first, confirmed on three markers).
struct Setups {
    game: PathBuf,
    beach: String,
    cache: BTreeMap<u32, Option<WaveSetup>>,
}

impl Setups {
    fn get(&mut self, w: &WaveGlobals) -> Option<&WaveSetup> {
        let word = u32_at(&w.raw, 32);
        let extra = w.extra.as_deref()?;
        let mut order = vec![word];
        order.extend((0..8).filter(|&r| r != word));
        let mut pick = None;
        for rw in order {
            let s = self
                .cache
                .entry(rw)
                .or_insert_with(|| WaveSetup::load(&self.game, &self.beach, rw).ok());
            let Some(s) = s.as_ref() else { continue };
            let g = Globals::from_wave(s, w);
            let ok = [0x24usize, 0x28, 0x30].iter().all(|&k| {
                let base = surface::wave2::MARKERS + 32 * k;
                let (c, row) = (f32_at(extra, base), f32_at(extra, base + 4));
                let got = s.marker_point(c, row, g.flip);
                len(sub(got, v_at(extra, base + 8))) < 1e-3
            });
            if ok {
                pick = Some(rw);
                break;
            }
        }
        self.cache.get(&pick?)?.as_ref()
    }
}

fn query_y(setup: &WaveSetup, w: &WaveGlobals, p: V) -> f32 {
    let g = Globals::from_wave(setup, w);
    let cap = w
        .extra
        .as_deref()
        .map_or(surface::ITER_CAP_START, |e| u32_at(e, surface::wave2::ITER_CAP));
    let req = Request {
        point: p,
        warm: false,
        on_water: false,
        verify: false,
        d1: 1.0,
        d2: 0.0,
        prev: None,
        iter_cap: cap,
    };
    let s = surface::solve(setup, &g, &req);
    if s.on_grid { s.point[1] } else { 0.0 }
}

fn run(path: &Path, game: &Path) {
    let (header, recs) = snapshot::open(path).expect("snapshot");
    let mut setups = Setups {
        game: game.to_path_buf(),
        beach: header.beach.to_ascii_uppercase(),
        cache: BTreeMap::new(),
    };
    for (n, r) in recs.enumerate() {
        let Some(f) = frame_from(&header, &r) else { continue };
        let pl = &f.rider.raw_player;
        let mode = u32_at(pl, 0x34);
        let Some(view) = r.region(&header, "view") else { continue };
        let (eye, look) = eye_look(view);
        let (m00, m11) = (f32_at(view, 0), f32_at(view, 20));
        let phase = u32_at(pl, 0x18c8);
        let in_air = pl[0x1910];
        let water = match setups.get(&f.wave) {
            Some(s) => query_y(s, &f.wave, eye),
            None => f32::NAN,
        };
        let depth = eye[1] - water;
        let flag = depth < UNDER && in_air == 0;
        println!(
            "{n},{},{mode},{phase},{in_air},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{water:.5},{depth:.5},{},{m00:.5},{m11:.5}",
            r.frame, eye[0], eye[1], eye[2], look[0], look[1], look[2], flag as u8
        );
    }
}

fn main() {
    let snaps: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let Some(game) = ksps_formats::engine::testdata::game() else {
        ksps_formats::engine::testdata::skip("no game install (KSPS_GAME)");
        return;
    };
    for s in &snaps {
        println!("# {}", s.display());
        run(s, &game);
    }
}
