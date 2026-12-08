//! Tests of the leftover family (LEFTOVER.md): the over-the-back exit and
//! its launch, the gate's same-frame first pass, the level-out's constants
//! and table, and free runs from the recorded trials' starts.

use crate::engine::Session;
use crate::engine::limits::acos_table;
use crate::engine::ride::take_counts;
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, RiderState};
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
    let snap = if name.starts_with("plan7_") {
        crate::engine::testdata::captures().join("compare").join(name)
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
