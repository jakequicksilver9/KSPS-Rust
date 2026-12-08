//! Tests of the landing tests (LANDING.md), on the worked examples of
//! LANDING.md 10 and, ignored by default (it reads every recording), the
//! whole touchdown census.

use super::{grade_11f0, grade_19e0, mirror_ref};
use crate::engine::Session;
use crate::engine::ride::{ride_step_timers, take_counts};
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, RiderState};
use crate::engine::step::World;
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const LAND_STATES: [u32; 4] = [0xc, 0xb, 0x59, 1];

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn ref_bits(b: &[u8]) -> [u32; 3] {
    [u32_at(b, 0xdc8), u32_at(b, 0xdcc), u32_at(b, 0xdd0)]
}

fn load(path: &Path) -> Option<(String, Vec<Frame>)> {
    let (header, records) = crate::snapshot::open(path).ok()?;
    let beach = header.beach.to_ascii_uppercase();
    let v = records
        .into_iter()
        .filter_map(|r| crate::engine::frame_from(&header, &r))
        .collect();
    Some((beach, v))
}

/// A recording from `captures/compare/snap/` or (lane L2's landing files)
/// `captures/compare/`, with the game folder; `None` after a skip.
fn data(name: &str) -> Option<(PathBuf, String, Vec<Frame>)> {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let snap = crate::engine::testdata::snap_dir().join(name);
    let path = if snap.exists() {
        snap
    } else {
        crate::engine::testdata::captures().join("compare").join(name)
    };
    let Some((beach, frames)) = load(&path) else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    Some((game, beach, frames))
}

/// One engine step from record `i` in record `i + 1`'s world (record N+1's
/// rider as the oracle the shared query falls back on).
fn step(game: &Path, beach: &str, frames: &[Frame], i: usize, now: &RiderState) -> RiderState {
    let (a, b) = (&frames[i], &frames[i + 1]);
    let rw = u32_at(&b.wave.raw, 32);
    let setup = WaveSetup::load(game, beach, rw).unwrap();
    let w = World {
        setup: Some(&setup),
        wave: &b.wave,
        oracle: Some(&b.rider),
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    ride_step_timers(now, &b.inputs, b.h, &w).expect("a step").0
}

fn at_frame(frames: &[Frame], frame: u32) -> usize {
    frames
        .iter()
        .position(|f| f.frame == frame)
        .unwrap_or_else(|| panic!("no frame {frame}"))
}

fn crashed(r: &RiderState) -> bool {
    r.state == 0x54 && u32_at(&r.raw_player, 0x34) == 3
}

/// The bands and the rewrite on their own (LANDING.md 3, 4, 13): every
/// band edge belongs to the side the binary's compares give it.
#[test]
fn bands_and_mirror() {
    assert_eq!(grade_19e0(0.9781477), Some(1));
    assert_eq!(grade_19e0(0.978_147_6), Some(0));
    assert_eq!(grade_19e0(0.8670786), Some(0));
    assert_eq!(grade_19e0(0.8648164), Some(2));
    assert_eq!(grade_19e0(0.5), None);
    assert_eq!(grade_19e0(-0.5), None);
    assert_eq!(grade_19e0(-0.3216278), None);
    assert_eq!(grade_19e0(-0.6), Some(0x12));
    assert_eq!(grade_19e0(-0.9), Some(0x10));
    assert_eq!(grade_19e0(-0.99), Some(0x11));
    assert_eq!(grade_11f0(0.9), Some(0));
    assert_eq!(grade_11f0(-0.9), Some(0x10));
    assert_eq!(grade_11f0(0.0), None);
    // takeoff_sebastian_1 record 7025: Sebastian breaks, |y| >= |z|.
    let (r, z0) = mirror_ref([0.7638407, 0.5264512, 0.3733585], true);
    assert!(z0);
    let want = [-0.8233818f32, -0.5674879, 0.0];
    assert!(r.iter().zip(want).all(|(x, y)| (x - y).abs() < 1e-7), "{r:?}");
}

/// LANDING.md 10, worked example 1 (takeoff_sebastian_1 record 7025, frame
/// 909121): the heading lands in the crash band, `FUN_004b1520` gives code
/// 6, and `FUN_004b0520` launches. Record N+1 bit for bit in the crash
/// code, `landing_ref_dir` and the grade (not written); state `0x54`/3,
/// steer_mode 8 and airborne kept (the board update returned at once).
#[test]
fn landing_crash_on_bad_grade() {
    let Some((game, beach, frames)) = data("takeoff_sebastian_1.snap") else {
        return;
    };
    let i = at_frame(&frames, 909121);
    let (a, b) = (&frames[i], &frames[i + 1]);
    assert_eq!((a.rider.state, a.rider.airborne), (0xb, true));
    let _ = take_counts();
    let n = step(&game, &beach, &frames, i, &a.rider);
    let notes = take_counts();
    assert!(!notes.keys().any(|k| k.contains("landing")), "{notes:?}");
    let pl = &n.raw_player;
    assert!(crashed(&n), "state {:#x}", n.state);
    assert_eq!(u32_at(pl, 0xda0), 6);
    assert_eq!(u32_at(pl, 0xda0), u32_at(&b.rider.raw_player, 0xda0));
    assert_eq!(ref_bits(pl), ref_bits(&b.rider.raw_player));
    assert_eq!(u32_at(pl, 0xd9c), u32_at(&a.rider.raw_player, 0xd9c));
    assert_eq!(u32_at(pl, 0xd14), 8);
    assert!(n.airborne);
    assert!(pl[0x19d0..0x19f0].iter().all(|&x| x == 0));
}

/// LANDING.md 10, `plan6_land_seb_spin12` record 87 (frame 61836): the
/// touchdown frame's own auto-yaw step puts `dot` at 0.8670786, grade 0
/// and a clean landing (momentum.y quartered, airborne cleared), the ref
/// rewritten bit for bit as record N+1's. The next step, from the engine's
/// own result, takes the landing exit to `0x11`: back on the face.
#[test]
fn clean_landing_returns_to_face() {
    let Some((game, beach, frames)) = data("plan6_land_seb_spin12.snap") else {
        return;
    };
    let i = at_frame(&frames, 61836);
    let (a, b) = (&frames[i], &frames[i + 1]);
    assert_eq!((a.rider.state, a.rider.airborne), (0xb, true));
    assert_ne!(ref_bits(&a.rider.raw_player), ref_bits(&b.rider.raw_player));
    let n = step(&game, &beach, &frames, i, &a.rider);
    let pl = &n.raw_player;
    assert!(!crashed(&n) && !n.airborne, "state {:#x}", n.state);
    assert_eq!(n.state, 0xb);
    assert_eq!(u32_at(pl, 0xd9c), 0);
    assert_eq!(u32_at(pl, 0xd9c), u32_at(&b.rider.raw_player, 0xd9c));
    assert_eq!(ref_bits(pl), ref_bits(&b.rider.raw_player));
    assert_eq!(f32_at(pl, 0xdd8), 0.0);
    assert!(consecutive(&frames[i + 1], &frames[i + 2]));
    let n2 = step(&game, &beach, &frames, i + 1, &n);
    assert_eq!(n2.state, 0x11);
    assert_eq!(n2.state, frames[i + 2].rider.state);
}

/// Play has no recording: a session seeded at takeoff_sebastian_1 record
/// 7025 and fed the recorded inputs crashes on touchdown with code 6, and
/// the landing reads no oracle (the session has none).
#[test]
fn session_replays_crash_touchdown() {
    let Some((game, beach, frames)) = data("takeoff_sebastian_1.snap") else {
        return;
    };
    let i = at_frame(&frames, 909121);
    let seed = &frames[i];
    let mut s = Session::from_frame(&game, &beach, seed, seed.timers.clone(), 1).unwrap();
    let mut k = i + 1;
    while s.rider().state == 0xb {
        s.tick(frames[k].inputs.clone());
        k += 1;
        assert!(k <= i + 30, "no touchdown");
    }
    let r = s.rider();
    assert!(crashed(r), "{:#x} after {} ticks: {:?}", r.state, k - i - 1, s.notes());
    assert_eq!(u32_at(&r.raw_player, 0xda0), 6, "after {} ticks", k - i - 1);
    assert!(
        !s.notes().iter().any(|n| n.starts_with("oracle:") || n.contains("landing")),
        "{:?}",
        s.notes()
    );
}

/// The touchdown census of LANDING.md 10 (`check_landing.py --all
/// --land`): record N in mode 6, a landing state, airborne; record N+1
/// grounded or crashed. The engine steps record N (record N+1's rider is
/// the shared query's oracle) and must agree on outcome, grade,
/// `landing_ref_dir` bit for bit, and on a crash the code, steer_mode and
/// airborne. Reads every recording: run with `--ignored --nocapture`.
/// 334 touchdowns, 18 crashes; 333 agree on every line, and the engine
/// makes no contact on the other (the query, not the test).
#[test]
#[ignore]
fn touchdown_census() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let compare = crate::engine::testdata::captures().join("compare");
    let mut files: Vec<PathBuf> = Vec::new();
    for e in std::fs::read_dir(compare.join("snap")).unwrap().flatten() {
        let p = e.path();
        let big = e.metadata().is_ok_and(|m| m.len() > 1 << 20);
        let demo = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("fm_demo"));
        if p.extension().is_some_and(|x| x == "snap") && big && !demo {
            files.push(p);
        }
    }
    for e in std::fs::read_dir(&compare).unwrap().flatten() {
        let p = e.path();
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        if n.starts_with("plan6_land_seb_") && n.ends_with(".snap") {
            files.push(p);
        }
    }
    files.sort();
    let mut setups: BTreeMap<(String, u32), Option<WaveSetup>> = BTreeMap::new();
    let (mut n_all, mut n_crash) = (0, 0);
    let mut miss: BTreeMap<&str, usize> = BTreeMap::new();
    let mut lines = Vec::new();
    for f in &files {
        let Some((beach, frames)) = load(f) else {
            continue;
        };
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        // AIRFIX.md (e): `land.py`'s write-back leaves the row word at S's
        // while the game runs another row's tables; take the row it ran.
        let played = name
            .starts_with("plan6_land_seb_")
            .then(|| crate::engine::air::tests::played_row(&game, &beach, &frames));
        for i in 0..frames.len().saturating_sub(1) {
            let (a, b) = (&frames[i], &frames[i + 1]);
            let mode = u32_at(&a.rider.raw_player, 0x34);
            if mode != 6
                || !LAND_STATES.contains(&a.rider.state)
                || !a.rider.airborne
                || !(!b.rider.airborne || crashed(&b.rider))
                || !consecutive(a, b)
            {
                continue;
            }
            let rw = played.unwrap_or(u32_at(&b.wave.raw, 32));
            let Some(setup) = setups
                .entry((beach.clone(), rw))
                .or_insert_with(|| WaveSetup::load(&game, &beach, rw).ok())
                .as_ref()
            else {
                continue;
            };
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let Some((n, _)) = ride_step_timers(&a.rider, &b.inputs, b.h, &w) else {
                continue;
            };
            n_all += 1;
            let (pl, ql) = (&n.raw_player, &b.rider.raw_player);
            let c = crashed(&b.rider);
            n_crash += usize::from(c);
            let mut bad = Vec::new();
            if n.airborne && !crashed(&n) && n.state == a.rider.state {
                // No contact: the wave query (FLIP.md 8), not the test.
                *miss.entry("contact").or_default() += 1;
                lines.push(format!("{name} frame {} {:#x}: no contact", a.frame, a.rider.state));
                continue;
            }
            if crashed(&n) != c {
                bad.push("outcome");
            }
            if u32_at(pl, 0xd9c) != u32_at(ql, 0xd9c) {
                bad.push("grade");
            }
            if ref_bits(pl) != ref_bits(ql) {
                bad.push("ref");
            }
            if c && u32_at(pl, 0xda0) != u32_at(ql, 0xda0) {
                bad.push("code");
            }
            if c && (u32_at(pl, 0xd14) != u32_at(ql, 0xd14) || n.airborne != b.rider.airborne) {
                bad.push("steer/airborne");
            }
            for k in &bad {
                *miss.entry(k).or_default() += 1;
            }
            if !bad.is_empty() {
                lines.push(format!("{name} frame {} {:#x}: {bad:?}", a.frame, a.rider.state));
            }
        }
    }
    println!("touchdowns {n_all} (crashes {n_crash}); misses {miss:?}");
    for l in lines.iter().take(40) {
        println!("{l}");
    }
    assert!(n_all > 0);
    // Every touchdown is made and agrees. plan6_land_seb_steer frame 18484
    // missed contact on its recorded row word, not the query: AIRFIX.md (e).
    assert!(miss.is_empty(), "{miss:?}");
}

