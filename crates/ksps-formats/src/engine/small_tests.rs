//! Plan 9's small ports (F1, F2): the picks' clip calls (`0x2d`, `0x33`,
//! `0x26`, `0x27`) against record N+1 and in play; the `0x11` zone-7 keel.

use crate::engine::Session;
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::{World, step};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}

fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = if name.starts_with("plan") {
        crate::engine::testdata::captures().join("compare").join(name)
    } else {
        crate::engine::testdata::snap_dir().join(name)
    };
    let Ok((header, records)) = crate::snapshot::open(&snap) else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let v = records.into_iter().filter_map(|r| crate::engine::frame_from(&header, &r)).collect();
    Some((beach, v))
}

fn predict(setups: &mut BTreeMap<u32, WaveSetup>, dir: &std::path::Path, beach: &str, a: &Frame, b: &Frame) -> RiderState {
    let rw = u32_at(&b.wave.raw, 32);
    let setup = setups.entry(rw).or_insert_with(|| WaveSetup::load(dir, beach, rw).unwrap());
    let w = World {
        setup: Some(setup),
        wave: &b.wave,
        oracle: Some(&b.rider),
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    step(&a.rider, &b.inputs, b.h, &w)
}

/// FUN_004cf580 `0x4d101f`/`0x4d18cf`/`0x4d1954`/`0x4d1ad3`: every pair
/// whose step chains a pick into `0x1c`/`0x3d` sets the recorded clip and
/// clip2 of record N+1 (inputs: lean step, `0x190c`, zone and the clip
/// bases from record N; no read of N+1 for the clip).
#[test]
fn pick_clips_match_recording() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut per: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
    for name in [
        "takeoff_sebastian_1.snap",
        "takeoff_trestles_1.snap",
        "takeoff_wavehouse_1.snap",
        "query_sebastian_1.snap",
        "query_trestles_1.snap",
        "query_wavehouse_1.snap",
        "plan6_carve_seb_a_carve.snap",
        "plan6_carve_tre_a_carve.snap",
        "plan6_air_ind_1.snap",
        "plan7_face_seb_up2.snap",
    ] {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups = BTreeMap::new();
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let turn = |s: u32| matches!(s, 0x1c | 0x3d);
            if !consecutive(a, b) || turn(a.rider.state) || !turn(b.rider.state) {
                continue;
            }
            let next = predict(&mut setups, &game, &beach, a, b);
            if next.state != b.rider.state {
                continue;
            }
            let man = u32_at(&b.rider.raw_player, 0xdd4);
            let e = per.entry(man).or_default();
            e.0 += 1;
            let (g, r) = (&next.raw_player, &b.rider.raw_player);
            if u16_at(g, 0x210) == u16_at(r, 0x210) && u16_at(g, 0x216) == u16_at(r, 0x216) {
                e.1 += 1;
            } else {
                eprintln!(
                    "{name} frame {}: maneuver {man:#x} zone {} clip {:#x} recorded {:#x}",
                    b.frame,
                    u32_at(r, 0xdb4),
                    u16_at(g, 0x210),
                    u16_at(r, 0x210)
                );
            }
        }
    }
    eprintln!("picks by maneuver (pairs, clip and clip2 as recorded): {per:x?}");
    let total: usize = per.values().map(|x| x.0).sum();
    let ok: usize = per.values().map(|x| x.1).sum();
    assert!(total >= 100, "{total} picks");
    assert!(per.get(&0xf).map_or(0, |x| x.0) >= 20, "{per:x?}");
    assert_eq!(ok, total, "{per:x?}");
}

/// Play: random input from a fresh session (no recording) on three
/// beaches reaches the turns through the picks, and each pick's clip is one
/// of the surfer's turn clips (from the bases `0x170`/`0x194`
/// FUN_004cba60 writes), never the `-1` an unwritten base would give.
#[test]
fn pick_clips_in_play() {
    let Some(root) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let data = root.join("Game/Data");
    let mut seen = BTreeMap::<u32, usize>::new();
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR"] {
        let mut s = Session::with_seed(&data, beach, 7).unwrap();
        let mut x = 12345u32;
        let mut cur = Inputs { stick_x: 0.0, stick_y: 0.0, buttons: 0 };
        let mut prev = s.rider().state;
        for t in 0..6000u32 {
            if t % 40 == 0 {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let pick = |v: u32| [-1.0, 0.0, 1.0][(v % 3) as usize];
                cur = Inputs { stick_x: pick(x >> 8), stick_y: pick(x >> 12), buttons: (x >> 16) & 0x3f };
            }
            s.tick(cur.clone());
            for note in s.notes() {
                assert!(!note.contains("clip -1"), "{beach} tick {t}: {note}");
            }
            let r = s.rider();
            if matches!(r.state, 0x1c | 0x3d) && !matches!(prev, 0x1c | 0x3d) {
                let c = u16_at(&r.raw_player, 0x210);
                let man = u32_at(&r.raw_player, 0xdd4);
                if man != 0 {
                    assert!((0x170..0x1b0).contains(&c) || (0x8f..0xa8).contains(&c), "{beach} tick {t}: maneuver {man:#x} clip {c:#x}");
                    *seen.entry(man).or_default() += 1;
                }
            }
            prev = r.state;
        }
    }
    eprintln!("picks in play by maneuver: {seen:x?}");
    assert!(seen.values().sum::<usize>() >= 10, "{seen:x?}");
}

/// LEFTOVER.md 6.3 (`0x4b366b`): every recorded `0x11` pair in zone 7
/// (`plan6_air_tre_1`, 12) steps to record N+1's body position and
/// momentum.
#[test]
fn keel_0x11_zone7_matches_recording() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load("plan6_air_tre_1.snap") else {
        return;
    };
    let mut setups = BTreeMap::new();
    let (mut n, mut worst_p, mut worst_m) = (0, 0f32, 0f32);
    for w in v.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if !consecutive(a, b) || a.rider.state != 0x11 || u32_at(&a.rider.raw_player, 0xdb4) != 7 {
            continue;
        }
        let _ = crate::engine::ride::take_counts();
        let next = predict(&mut setups, &game, &beach, a, b);
        let counts = crate::engine::ride::take_counts();
        assert!(!format!("{counts:?}").contains("zone-7 keel"), "{counts:?}");
        n += 1;
        let d = |x: [f32; 3], y: [f32; 3]| ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt();
        let (ep, em) = (d(next.body_pos, b.rider.body_pos), d(next.momentum, b.rider.momentum));
        eprintln!("frame {}: state {:#x} -> {:#x}, pos {ep:e}, momentum {em:e}", b.frame, next.state, b.rider.state);
        worst_p = worst_p.max(ep);
        worst_m = worst_m.max(em);
    }
    eprintln!("{n} pairs, worst position {worst_p:e}, momentum {worst_m:e}");
    assert_eq!(n, 12);
    assert!(worst_p < 1e-4 && worst_m < 1e-3, "{worst_p} {worst_m}");
}
