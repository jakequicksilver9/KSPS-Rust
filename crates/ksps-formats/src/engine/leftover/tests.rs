//! Tests of the leftover family (LEFTOVER.md): the over-the-back exit and
//! its launch, the gate's same-frame first pass, the level-out's constants
//! and table, and free runs from the recorded trials' starts.

use crate::engine::Session;
use crate::engine::limits::acos_table;
use crate::engine::ride::take_counts;
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::{World, step};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The recordings with live entries into `0xf` and `0x57` (plan 7's, in
/// `captures/compare/`), and two of the gate's corpus (`snap/`).
const PLAN7: [&str; 3] = [
    "plan7_slide_ind_0xf.snap",
    "plan7_slide_tre_1.snap",
    "plan7_slide_seb_0xf.snap",
];
const CORPUS: [&str; 2] = ["takeoff_sebastian_1.snap", "coverage_sebastian_1.snap"];

fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    // The live recordings of plans 5..7 are in `captures/compare/`; the
    // corpus in `snap/`.
    let in_compare = crate::engine::testdata::captures().join("compare").join(name);
    let snap = if in_compare.exists() {
        in_compare
    } else {
        crate::engine::testdata::snap_dir().join(name)
    };
    let Ok((header, records)) = crate::snapshot::open(&snap) else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let v = records
        .into_iter()
        .filter_map(|r| crate::engine::frame_from(&header, &r))
        .collect();
    Some((beach, v))
}

/// One step from record `i` to `i + 1` as `stepcheck` scores it (record
/// N+1's rider as the oracle, record N's controller).
fn predict(setups: &mut BTreeMap<u32, WaveSetup>, dir: &std::path::Path, beach: &str, v: &[Frame], i: usize) -> RiderState {
    let (a, b) = (&v[i], &v[i + 1]);
    let rw = u32_at(&b.wave.raw, 32);
    let setup = setups
        .entry(rw)
        .or_insert_with(|| WaveSetup::load(dir, beach, rw).unwrap());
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

/// The acos table `0x6d21c8` is built at 24-bit precision: 1237 of its
/// 16385 entries are one ulp off `f32(acos(x))` (LEFTOVER.md 5), and type
/// 5's constant is the image's f32 bits, one ulp below `f32(0.11936621)`.
#[test]
fn level_out_table_and_constant() {
    let t = acos_table();
    assert_eq!(t.len(), 0x4001);
    let mut off = 0;
    for (i, &e) in t.iter().enumerate() {
        let x = (i as i32 - 0x2000) as f32 / 8192.0;
        let plain = f64::from(x).acos() as f32;
        let d = (e.to_bits() as i64 - plain.to_bits() as i64).abs();
        assert!(d <= 1, "entry {i}: {e} vs {plain}");
        off += usize::from(d == 1);
    }
    assert_eq!(off, 1237);
    assert_eq!(super::LEVEL_K.to_bits(), 0x3df4_7645);
    assert_eq!(0.119_366_21f32.to_bits(), 0x3df4_7646);
}

/// Every recorded `0x57` pair: the next state and mode as recorded. The
/// exit (LEFTOVER.md 3.2 item 2) launches into `0x12`/6 on the game's
/// frame, with `0x461` := 1 before the launch, so the launch takes the
/// over-the-back branch: the momentum, position and `0x461` of record N+1
/// (the exit frame reads nothing from N+1 but the step's inputs).
#[test]
fn over_the_back_launch_chains() {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut pairs, mut exits) = (0, 0);
    for name in PLAN7.iter().chain(CORPUS.iter()) {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups = BTreeMap::new();
        for i in 0..v.len() - 1 {
            let (a, b) = (&v[i], &v[i + 1]);
            if a.rider.state != 0x57 || u32_at(&a.rider.raw_player, 0x34) != 2 || !consecutive(a, b) {
                continue;
            }
            let n = predict(&mut setups, &dir, &beach, &v, i);
            let at = format!("{name} frame {}", a.frame);
            assert_eq!(n.state, b.rider.state, "{at}: state");
            assert_eq!(u32_at(&n.raw_player, 0x34), u32_at(&b.rider.raw_player, 0x34), "{at}: mode");
            pairs += 1;
            if b.rider.state != 0x12 {
                continue;
            }
            exits += 1;
            assert_eq!(n.raw_player[0x461], 1, "{at}: 0x461");
            assert_eq!(b.rider.raw_player[0x461], 1, "{at}: recorded 0x461");
            let m = n.momentum;
            let want = b.rider.momentum;
            let rel = dist(m, want) / dist(want, [0.0; 3]).max(1.0);
            assert!(rel < 1e-5, "{at}: momentum {m:?} vs {want:?}");
            assert!(dist(n.body_pos, b.rider.body_pos) < 1e-4, "{at}: position");
        }
    }
    assert!(exits >= 14 && pairs > exits, "{pairs} pairs, {exits} exits");
}

/// The gate `FUN_004cdc80` moves a grounded `0xf` in zone 7 into `0x57` and
/// `0x57`'s first pass runs in the same frame (LEFTOVER.md 2.1): record
/// N+1 holds base `0x57`, clip `0x10f`, the type-5 level-out with its
/// duration to the bit, and the settle words.
#[test]
fn gate_runs_first_pass_same_frame() {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut n_gated = 0;
    for name in PLAN7 {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups = BTreeMap::new();
        for i in 0..v.len() - 1 {
            let (a, b) = (&v[i], &v[i + 1]);
            if a.rider.state != 0xf || b.rider.state != 0x57 || !consecutive(a, b) {
                continue;
            }
            let n = predict(&mut setups, &dir, &beach, &v, i);
            let at = format!("{name} frame {}", a.frame);
            let (pn, pb) = (&n.raw_player, &b.rider.raw_player);
            assert_eq!(n.state, 0x57, "{at}");
            assert_eq!(u32_at(pn, 0x30), 0x57, "{at}: base");
            assert_eq!(u16_at(pn, 0x210), 0x10f, "{at}: clip");
            assert_eq!(u16_at(pn, 0x216), u16_at(pb, 0x216), "{at}: clip2");
            for o in [0x1858, 0x184c, 0x1874, 0x185c, 0x187c, 0x1854, 0x1960, 0x1964, 0x1814, 0x1818, 0xd14] {
                assert_eq!(u32_at(pn, o), u32_at(pb, o), "{at}: {o:#x}");
            }
            assert_eq!(pn[0x1878], pb[0x1878], "{at}: rotation active");
            n_gated += 1;
        }
    }
    assert!(n_gated >= 10, "{n_gated} gated frames");
}

/// The trials of a plan 7 slide recording: each begins with its start
/// written back after a gap in the frame numbers (the recording's log), so
/// a trial is a run of records with consecutive frame numbers.
fn trials(v: &[Frame]) -> Vec<(usize, usize)> {
    let mut starts = vec![0];
    starts.extend((0..v.len() - 1).filter(|&i| v[i + 1].frame != v[i].frame + 1).map(|i| i + 1));
    starts.push(v.len());
    starts.windows(2).filter(|w| w[1] - w[0] >= 10).map(|w| (w[0], w[1])).collect()
}

/// What one free run met.
#[derive(Default)]
struct Run {
    /// The engine left the recording (by more than 0.02, or in the bonus
    /// byte `0x1574`) before the first `0xf` record: the frame of the first
    /// such record.
    off_before: Option<(u32, &'static str)>,
    backs: usize,
    kicks_out: usize,
    collisions: usize,
    worst: f32,
}

/// Free-runs records `s0..e` of `v` in a `Session` seeded from record `s0`
/// with the recorded inputs only. Every tick: no `oracle:` note and no
/// unported chain to `0x57` or `0xf`. Once the engine is on the recording
/// at the first `0xf` record (or from the start, when `strict`), every
/// entry into `0xf`, `0x57` and `0x12` and every exit from `0xf` and `0x57`
/// comes on the recorded record, and the position stays within 0.02
/// through `0xf` and `0x57`. The run ends when both have left those states.
fn free_run(game: &std::path::Path, beach: &str, name: &str, v: &[Frame], s0: usize, e: usize) -> Run {
    let f0 = &v[s0];
    let mut s = Session::from_frame(game, beach, f0, f0.timers.clone(), 1).unwrap();
    let _ = take_counts();
    let mut r = Run::default();
    for i in s0 + 1..e {
        s.tick(v[i].inputs.clone());
        let at = format!("{name} run from record {s0}, record {i} (frame {})", v[i].frame);
        for note in s.notes() {
            assert!(!note.starts_with("oracle:"), "{at}: {note}");
            assert!(!note.contains("chain to 0x57") && !note.contains("chain to 0xf"), "{at}: {note}");
        }
        let (got, want) = (s.rider().state, v[i].rider.state);
        let prev = v[i - 1].rider.state;
        let d = dist(s.rider().body_pos, v[i].rider.body_pos);
        // The stats' bonus byte `0x1574` (read by the forces' scale) is set
        // when the meter `0x1570` fills; that meter's writer is not ported
        // (no account reads it): a run whose bonus left the recording's is
        // off it too.
        let bonus_off = s.rider().raw_player[0x1574] != v[i].rider.raw_player[0x1574];
        if r.off_before.is_none() && (d >= 0.02 || bonus_off) && !matches!(want, 0xf | 0x57) && !matches!(prev, 0xf | 0x57) {
            r.off_before = Some((v[i].frame, if d >= 0.02 { "position" } else { "bonus" }));
        }
        if r.off_before.is_some() {
            // Another family's divergence upstream: only the notes count.
            if !matches!(want, 0xe | 0xf | 0x57) && !matches!(got, 0xe | 0xf | 0x57) {
                break;
            }
            continue;
        }
        if prev == 0xf && want == 0x54 && u32_at(&v[i].rider.raw_player, 0xda0) == 0xc {
            // The collision test `FUN_004ab790` (crash 0xc at `0x4b1137`),
            // which reads the scene's objects: no account ports it
            // (LEFTOVER.md 13). The run ends here.
            r.collisions += 1;
            break;
        }
        if matches!(want, 0xf | 0x57 | 0x12) && prev != want || matches!(prev, 0xf | 0x57) {
            assert_eq!(got, want, "{at}: state {got:#x}, recorded {want:#x}");
        }
        if matches!(want, 0xf | 0x57) {
            r.worst = r.worst.max(d);
            assert!(d < 0.02, "{at}: position off by {d}");
        }
        r.backs += usize::from(prev == 0x57 && want == 0x12);
        r.kicks_out += usize::from(prev == 0xf && want == 0x4a);
        if !matches!(want, 0xe | 0xf | 0x57) && !matches!(prev, 0xe | 0xf | 0x57) {
            break;
        }
    }
    r
}

/// Play without a recording (plan 6's lesson): each plan 7 trial that
/// reaches `0xf` is free-run in a `Session` from its start record with the
/// recorded inputs only ([`free_run`]). No step reads record N+1 and none
/// ends in an unported chain. Where the engine stays on the recording
/// through `0xe` the whole trial is held to the recorded states and
/// positions. Where the take-off family leaves it in `0xe` first (a jump
/// of the recorded body the port does not make, e.g.
/// `plan7_slide_ind_0xf` frame 10765; or the bonus byte `0x1574`, which
/// the unported meter `0x1570` sets on filling in `0xe` on Trestles), the run is seeded again from the
/// last record before `0xf` (LEFTOVER.md 11.3's seed) and held to them
/// from there. The `0xf` clip-end exit to `0x4a` (the clip test's play-time
/// behaviour: the session's own controller) and the `0x57` exit to `0x12`
/// come on the recorded records.
#[test]
fn leftover_runs_without_oracle() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut runs, mut whole, mut backs, mut kicks_out, mut collisions) = (0, 0, 0, 0, 0);
    let mut upstream = Vec::new();
    let mut worst = 0.0f32;
    for name in PLAN7 {
        let Some((beach, v)) = load(name) else {
            return;
        };
        for (s0, e) in trials(&v) {
            let Some(k) = (s0..e).find(|&k| v[k].rider.state == 0xf) else {
                continue;
            };
            runs += 1;
            let mut r = free_run(&game, &beach, name, &v, s0, e);
            if let Some(f) = r.off_before {
                upstream.push((name, f));
                r = free_run(&game, &beach, name, &v, k - 1, e);
                assert!(r.off_before.is_none(), "{name}: the run from record {} left the recording", k - 1);
            } else {
                whole += 1;
            }
            backs += r.backs;
            kicks_out += r.kicks_out;
            collisions += r.collisions;
            worst = worst.max(r.worst);
        }
    }
    eprintln!("{runs} runs, {whole} whole, {backs} 0x57 exits, {kicks_out} 0xf clip ends, {collisions} collisions; upstream divergences {upstream:?}; worst {worst}");
    assert!(collisions <= 1, "{collisions} collision crashes");
    assert!(
        runs >= 20 && whole >= 10 && backs >= 10 && kicks_out >= 5,
        "{runs} runs ({whole} whole), {backs} 0x57 exits, {kicks_out} 0xf clip ends; upstream {upstream:?}"
    );
}

// ---------------------------------------------------------------------------
// Plan 9 F1/F2 (small ports): the picks' clip calls (`0x2d`, `0x33`, `0x26`,
// `0x27`; ride.rs), the `0x11` zone-7 keel (ride.rs), the jump's range list
// (takeoff.rs), mode 5's exit to `0x57` (jturn.rs) and the `0x58` launch
// with `0x461` set (air/flip.rs). They live here for this file's loader.
// ---------------------------------------------------------------------------

/// One step from `a` to `b` as `stepcheck` scores it.
fn predict_pair(setups: &mut BTreeMap<u32, WaveSetup>, dir: &std::path::Path, beach: &str, a: &Frame, b: &Frame) -> RiderState {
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
            let next = predict_pair(&mut setups, &game, &beach, a, b);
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

/// Play: random input from a fresh session (no recording) on the three
/// recorded beaches reaches the turns through the picks, and each pick's clip is one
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
    for name in ["query_sebastian_1.snap", "query_trestles_1.snap", "query_wavehouse_1.snap"] {
        let Some((beach, _)) = load(name) else {
            return;
        };
        let mut s = Session::with_seed(&data, &beach, 7).unwrap();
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
        let next = predict_pair(&mut setups, &game, &beach, a, b);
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

/// TAKEOFF.md 5.4, the range list (`0x4b525c..0x4b52fb`): on every recorded
/// `0xe` pair the step's range test agrees with the recording, where record
/// N+1's `M+0x990` (`P+0xcfc`) equals its surface point `P+0xdf4` exactly
/// when the surface point replaced the query point.
#[test]
fn jump_range_list_matches_recording() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut n, mut hits, mut same) = (0usize, 0usize, 0usize);
    let mut bad = Vec::new();
    for name in [
        "takeoff_sebastian_1.snap",
        "takeoff_sebastian_2.snap",
        "takeoff_trestles_1.snap",
        "takeoff_wavehouse_1.snap",
        "plan7_slide_ind_0xf.snap",
        "plan7_slide_tre_1.snap",
        "plan7_slide_seb_0xf.snap",
    ] {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups = BTreeMap::new();
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if !consecutive(a, b) || a.rider.state != 0xe || a.timers.is_none() {
                continue;
            }
            let _ = crate::engine::ride::take_counts();
            let _ = predict_pair(&mut setups, &game, &beach, a, b);
            let c = crate::engine::ride::take_counts();
            assert!(!c.contains_key("unported:jump range list (no level index)"), "{c:?}");
            let hit = c.contains_key("jump:surface point (range list)");
            let r = &b.rider.raw_player;
            let rec = (0..12).all(|k| r[0xcfc + k] == r[0xdf4 + k]);
            n += 1;
            hits += usize::from(hit);
            same += usize::from(rec);
            if hit != rec {
                bad.push(format!("{name} frame {}: step {hit}, recorded {rec}", b.frame));
            }
        }
    }
    eprintln!("{n} 0xe pairs, {hits} range hits, {same} recorded with the surface point; {} disagree", bad.len());
    for x in bad.iter().take(10) {
        eprintln!("{x}");
    }
    assert!(n >= 400, "{n}");
    assert!(bad.is_empty());
}

/// JTURN.md 2 item 6: mode 5's `FUN_004cdc80` exit to `0x57` calls
/// FUN_004c8f00 (`0x4cdce7`, the routine mode 2 calls too). The exit is
/// never recorded, so recorded grounded mode-5 frames are stepped with
/// record N's zone set to 7 (the prologue reads record N's zone) and
/// `0x1814`/`0x1818` set to 0: each
/// leaves mode 5 for `0x57` with `0x1814` and `0x1818` at -1. (Mode 2's
/// prologue, which runs next in the frame, calls FUN_004cdc80 again in zone
/// 7, so the frame's end does not tell the two calls apart.)
#[test]
fn mode5_exit_clears_trick_words() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load("plan5_jturn_1.snap") else {
        return;
    };
    let mut setups = BTreeMap::new();
    let mut n = 0;
    for w in v.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let p = &a.rider.raw_player;
        if !consecutive(a, b) || u32_at(p, 0x34) != 5 || p[0x454] != 0 {
            continue;
        }
        let mut a2 = a.clone();
        a2.rider.raw_player[0xdb4..0xdb8].copy_from_slice(&7u32.to_le_bytes());
        a2.rider.raw_player[0x1814..0x181c].fill(0);
        let next = predict_pair(&mut setups, &game, &beach, &a2, b);
        assert_eq!(next.state, 0x57, "frame {}", b.frame);
        for o in [0x1814, 0x1818] {
            assert_eq!(u32_at(&next.raw_player, o), u32::MAX, "frame {}: {o:#x}", b.frame);
        }
        n += 1;
        if n == 50 {
            break;
        }
    }
    eprintln!("{n} mode-5 frames sent to 0x57");
    assert!(n >= 10, "{n}");
}

/// FLIP.md 3.1, `0x4af9e2`: a `0x58` launch with `0x461` set takes the
/// launch's general path (`LAB_004afece`, air/flip.rs `launch58`). Every
/// recorded `0x58` entry comes from mode 2, whose prologue clears `0x461`
/// before the upside-down test (`0x4cf6b1`): each recorded entry stepped
/// again with `0x461` set in record N still gives the recorded momentum, so
/// the branch needs an entry the recordings do not have.
#[test]
fn launch58_entries_clear_461_first() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load("plan6_hunt58_tre_2.snap") else {
        return;
    };
    let mut setups = BTreeMap::new();
    let mut n = 0;
    for w in v.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if !consecutive(a, b) || a.rider.state == 0x58 || b.rider.state != 0x58 {
            continue;
        }
        assert_eq!(u32_at(&a.rider.raw_player, 0x34), 2, "frame {}: entry not from mode 2", b.frame);
        let mut a2 = a.clone();
        a2.rider.raw_player[0x461] = 1;
        let _ = crate::engine::ride::take_counts();
        let next = predict_pair(&mut setups, &game, &beach, &a2, b);
        let c = crate::engine::ride::take_counts();
        assert!(!c.keys().any(|k| k.contains("0x58")), "{c:?}");
        assert_eq!(next.state, 0x58);
        let (m, r) = (next.momentum, b.rider.momentum);
        let e = (0..3).map(|k| (m[k] - r[k]).abs()).fold(0f32, f32::max);
        assert!(e < 1e-4, "frame {}: {m:?} vs {r:?}", b.frame);
        n += 1;
    }
    eprintln!("{n} 0x58 entries");
    assert!(n >= 5, "{n}");
}

/// score.rs `placed_node`: the `0x57`/`0x59` pairs the scorer drops as a
/// recording artefact are the placed coverage trials' 696 on the wave house
/// corpus (`mask57.py`: every `0x57` pair there over 0.02 in position) and
/// none of the live recordings', where the rider node always sits on the
/// board node's up axis.
#[test]
fn placed_node_mask_only_in_placed_trials() {
    for (name, want) in [
        ("coverage_wavehouse_1.snap", Some(696)),
        ("coverage_wavehouse_1_lib.snap", Some(0)),
        ("query_trestles_1.snap", Some(0)),
        ("plan6_hunt58_tre_2.snap", Some(0)),
        ("plan7_slide_seb_0xf.snap", Some(0)),
    ] {
        let Some((_, v)) = load(name) else {
            return;
        };
        let (mut pairs, mut masked) = (0usize, 0usize);
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if matches!(a.rider.state, 0x57 | 0x59) && b.frame == a.frame + 1 {
                pairs += 1;
                masked += usize::from(crate::engine::score::placed_node(a, b));
            }
        }
        eprintln!("{name}: {pairs} 0x57/0x59 pairs, {masked} masked");
        if let Some(n) = want {
            assert_eq!(masked, n, "{name}");
        }
    }
}

/// Play for the `0x11` zone-7 keel: a session seeded on the record before
/// `plan6_air_tre_1`'s first `0x11` zone-7 record, ticked with the recorded
/// inputs only, stays on the recorded body position and momentum through
/// the zone-7 flight (no record N+1 read; the keel's momentum projection
/// is what keeps it there).
#[test]
fn keel_0x11_zone7_free_run() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load("plan6_air_tre_1.snap") else {
        return;
    };
    let z7 = |f: &Frame| f.rider.state == 0x11 && u32_at(&f.rider.raw_player, 0xdb4) == 7;
    let k = v.iter().position(z7).expect("a 0x11 zone-7 record");
    let s0 = k - 1;
    let mut s = Session::from_frame(&game, &beach, &v[s0], v[s0].timers.clone(), 1).unwrap();
    let mut n = 0;
    for i in s0 + 1..v.len() {
        if !consecutive(&v[i - 1], &v[i]) {
            break;
        }
        s.tick(v[i].inputs.clone());
        for note in s.notes() {
            assert!(!note.starts_with("oracle:") && !note.contains("zone-7 keel"), "record {i}: {note}");
        }
        let r = s.rider();
        let (dp, dm) = (dist(r.body_pos, v[i].rider.body_pos), dist(r.momentum, v[i].rider.momentum));
        assert!(dp < 0.02 && dm < 0.02, "frame {}: position {dp}, momentum {dm}", v[i].frame);
        n += 1;
        if !z7(&v[i]) && i > k {
            break;
        }
    }
    eprintln!("{n} free-run ticks through the zone-7 flight");
    assert!(n >= 12, "{n}");
}

/// Play for the jump's range list: sessions seeded on each recorded `0xe`
/// entry of the take-off and plan 7 slide recordings, ticked with the recorded inputs while
/// the recording stays in `0xe`, leave the surface point in `P+0xcfc` on
/// exactly the records where the recording does (record N+1's `P+0xcfc` equals its
/// `P+0xdf4`), with the session's own query and break-segment table.
#[test]
fn jump_range_list_free_run() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut ticks, mut hits, mut runs) = (0usize, 0usize, 0usize);
    for name in ["takeoff_sebastian_1.snap", "takeoff_trestles_1.snap", "takeoff_wavehouse_1.snap"]
        .into_iter()
        .chain(PLAN7)
    {
        let Some((beach, v)) = load(name) else {
            return;
        };
        for k in 1..v.len() {
            // A run's first 0xe record (plan 7's trials start on a written one).
            if v[k].rider.state != 0xe || (v[k - 1].rider.state == 0xe && consecutive(&v[k - 1], &v[k])) {
                continue;
            }
            runs += 1;
            let mut s = Session::from_frame(&game, &beach, &v[k], v[k].timers.clone(), 1).unwrap();
            for i in k + 1..v.len() {
                if !consecutive(&v[i - 1], &v[i]) || v[i - 1].rider.state != 0xe || s.rider().state != 0xe {
                    break;
                }
                s.tick(v[i].inputs.clone());
                let g = &s.rider().raw_player;
                let hit = (0..12).all(|j| g[0xcfc + j] == g[0xdf4 + j]);
                let r = &v[i].rider.raw_player;
                let rec = (0..12).all(|j| r[0xcfc + j] == r[0xdf4 + j]);
                assert_eq!(hit, rec, "{name} frame {}", v[i].frame);
                ticks += 1;
                hits += usize::from(hit);
            }
        }
    }
    eprintln!("{runs} 0xe runs, {ticks} ticks, {hits} with the surface point");
    assert!(runs >= 5 && hits >= 1, "{runs} {hits}");
}
