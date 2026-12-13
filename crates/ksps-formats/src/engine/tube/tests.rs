//! Tests of the tube family (TUBE.md).

use super::ORACLE_READS;

/// Every oracle read of the tube is registered with the step check, so the
/// counts it prints include them.
#[test]
fn oracle_fed_reads_are_listed() {
    let all = crate::engine::step::oracle_reads();
    for name in ORACLE_READS {
        assert!(all.contains(&name), "{name} is not registered");
    }
}

use crate::engine::Session;
use crate::engine::score::consecutive;
use crate::engine::state::Frame;

/// The recordings with natural tube entries (TUBE.md, the census table).
const TUBE_FILES: [&str; 8] = [
    "query_sebastian_1.snap",
    "query_trestles_1.snap",
    "query_wavehouse_1.snap",
    "coverage_sebastian_1.snap",
    "coverage_sebastian_1_lib.snap",
    "coverage_sebastian_3_lib.snap",
    "coverage_wavehouse_1.snap",
    "coverage_wavehouse_1_lib.snap",
];

/// A recording's beach and its frames by record index (`None` where a
/// record has no rider). The one place these tests open a recording.
fn open_frames(path: &std::path::Path) -> Option<(String, Vec<Option<Frame>>)> {
    let Ok((header, records)) = crate::snapshot::open(path) else {
        crate::engine::testdata::skip(&format!("no {}", path.display()));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let v = records.map(|r| crate::engine::frame_from(&header, &r)).collect();
    Some((beach, v))
}

fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    let (beach, v) = open_frames(&crate::engine::testdata::snap_dir().join(name))?;
    Some((beach, v.into_iter().flatten().collect()))
}

fn mode(f: &Frame) -> u32 {
    u32::from_le_bytes(f.rider.raw_player[0x34..0x38].try_into().unwrap())
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// How far the lead-in to an entry may drift from the recording before the
/// run is seeded again at the entry record. On all three seeded entries
/// the session's first tick from 30 records back (state `0x3d`) is already
/// further off than this (the session's own seeding, upstream of the
/// tube), so each run is seeded again at the entry record.
const LEAD_IN_POS: f32 = 0.02;

/// How a free run through one recorded entry went.
struct EntryRun {
    /// The engine entered mode 7 on the recorded record.
    entered: bool,
    /// It left the recording (position by [`LEAD_IN_POS`], or the state) before the
    /// entry.
    off_before: bool,
    /// Where and how: the record's frame, recorded and engine state.
    off_at: Option<(u32, u32, u32)>,
    /// Records in the tube where the engine's state is the recorded one.
    agree: usize,
    tube: usize,
}

/// Free-runs a `Session` from record `s0` through the entry at `k -> k + 1`
/// and on while the recording stays in mode 7 (at most 240 ticks), with the
/// recorded inputs only. Every tick: no `oracle:` note (the play-time rules
/// of the tube's reads: depth 0, the kick's sign, ratio 0.8), and a
/// finite rider in mode 7, 3 (a crash) or 2 (the clean exit) once in.
///
/// `None` when no session can be seeded from record `s0` (a record without
/// `wave2`, whose timeline cannot be rebuilt).
fn entry_run(game: &std::path::Path, beach: &str, name: &str, v: &[Frame], s0: usize, k: usize) -> Option<EntryRun> {
    let f0 = &v[s0];
    if f0.wave.extra.is_none() {
        return None;
    }
    let mut s = Session::from_frame(game, beach, f0, f0.timers.clone(), 1).ok()?;
    let mut r = EntryRun { entered: false, off_before: false, off_at: None, agree: 0, tube: 0 };
    let mut i = s0 + 1;
    while i < v.len() && i <= k + 240 && consecutive(&v[i - 1], &v[i]) {
        s.tick(v[i].inputs.clone());
        let at = format!("{name} run from record {s0}, record {i} (frame {})", v[i].frame);
        for note in s.notes() {
            assert!(!note.starts_with("oracle:"), "{at}: {note}");
        }
        let got = s.rider();
        assert!(got.body_pos.iter().all(|x| x.is_finite()), "{at}: position {:?}", got.body_pos);
        let gm = u32::from_le_bytes(got.raw_player[0x34..0x38].try_into().unwrap());
        if i <= k {
            if dist(got.body_pos, v[i].rider.body_pos) >= LEAD_IN_POS || got.state != v[i].rider.state {
                r.off_before = true;
                r.off_at = Some((v[i].frame, v[i].rider.state, got.state));
                return Some(r);
            }
            continue;
        }
        if i == k + 1 {
            r.entered = gm == 7 && got.state == v[i].rider.state;
            if !r.entered {
                return Some(r);
            }
        }
        assert!(matches!(gm, 7 | 3 | 2), "{at}: mode {gm} after the entry");
        if mode(&v[i]) != 7 {
            break;
        }
        r.tube += 1;
        r.agree += usize::from(got.state == v[i].rider.state);
        if gm != 7 {
            break;
        }
        i += 1;
    }
    Some(r)
}

/// Review focus 1: every natural tube entry in the recordings (the `0x47`
/// arm's test, or `0x32` through it) whose records carry `wave2` (a session
/// needs it to rebuild the timeline), free-run in a `Session` from 30
/// records before the entry (or, where another family leaves the recording
/// first, from the record before it) with the recorded inputs only: the
/// engine enters mode 7 in the recorded state on the recorded record, runs
/// the tube pass with its play-time rules, and stays finite in mode 7 until
/// it crashes (mode 3) or leaves (mode 2).
#[test]
fn tube_entry_from_recorded_start() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut entries, mut run, mut whole, mut agree, mut tube) = (0, 0, 0, 0, 0);
    let mut reseeded = Vec::new();
    for name in TUBE_FILES {
        let Some((beach, v)) = load(name) else {
            return;
        };
        for k in 0..v.len() - 1 {
            if mode(&v[k]) != 2 || mode(&v[k + 1]) != 7 || !consecutive(&v[k], &v[k + 1]) {
                continue;
            }
            entries += 1;
            let s0 = (k.saturating_sub(30)..=k)
                .find(|&s| (s..k).all(|j| consecutive(&v[j], &v[j + 1]) && mode(&v[j]) == 2))
                .unwrap_or(k);
            let Some(mut r) = entry_run(&game, &beach, name, &v, s0, k) else {
                continue;
            };
            run += 1;
            if r.off_before {
                reseeded.push((name, v[k].frame, r.off_at));
                r = entry_run(&game, &beach, name, &v, k, k).expect("the entry record seeds");
            } else {
                whole += 1;
            }
            assert!(r.entered, "{name} frame {}: no tube entry on the recorded record", v[k + 1].frame);
            agree += r.agree;
            tube += r.tube;
        }
    }
    eprintln!(
        "{entries} entries, {run} run (records with wave2), {whole} whole; reseeded {reseeded:?}; state agrees on {agree} of {tube} tube records"
    );
    assert!(entries >= 20 && run >= 3, "{entries} entries, {run} run");
}

// ---------------------------------------------------------------------------
// The trick-table rows in the tube (TUBE.md 13)
// ---------------------------------------------------------------------------

use super::{clip_offset, start_clips};
use crate::engine::state::RiderState;
use crate::engine::step::{World, step, step_with_timers};
use crate::engine::surface::WaveSetup;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn put_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// The clip offset `X` from the asm rule (`0x4da6a5..0x4da7c9`, TUBE.md
/// 13.2). Only `X = 7` (column 7 set, regular) is recorded; the `X = 0`
/// branch of the direction rows (`col7 xor goofy` false) and the goofy
/// `+-1` of `0x51`/`0x52` are pinned here from the asm alone.
#[test]
fn clip_offset_follows_the_asm() {
    const NONE: u32 = u32::MAX;
    for id in [0x47, 0x48, 0x4a, 0x4c] {
        // Running or requested, either word.
        for (run, req) in [(id, NONE), (NONE, id)] {
            assert_eq!(clip_offset(run, req, true, false), 7, "{id:#x}");
            assert_eq!(clip_offset(run, req, false, true), 7, "{id:#x}");
            assert_eq!(clip_offset(run, req, true, true), 0, "{id:#x}");
            assert_eq!(clip_offset(run, req, false, false), 0, "{id:#x}");
        }
    }
    for (col7, goofy) in [(false, false), (true, false), (false, true), (true, true)] {
        let n = i32::from(goofy);
        assert_eq!(clip_offset(0x51, NONE, col7, goofy), n);
        assert_eq!(clip_offset(NONE, 0x51, col7, goofy), n);
        assert_eq!(clip_offset(0x52, NONE, col7, goofy), -n);
        assert_eq!(clip_offset(NONE, 0x52, col7, goofy), -n);
        for id in [0x45, 0x46, 0x49, 0x4b, 0x4d, 0x4e, 0x4f, 0x50] {
            assert_eq!(clip_offset(id, NONE, col7, goofy), 0, "{id:#x}");
        }
        assert_eq!(clip_offset(NONE, NONE, col7, goofy), 0);
    }
    // The direction rows' test comes first (`0x4da773` before `0x4da711`).
    assert_eq!(clip_offset(0x51, 0x47, false, true), 7);
}

/// The start's clips from the asm rule (`0x4db17f..0x4db2b9`, TUBE.md
/// 13.3): the pose term only with flag `0x40` (asm-only beyond the
/// recorded starts); the second clip is the row's own second clip column,
/// moved by `X` for `0x51`/`0x52` only, never the first clip.
#[test]
fn start_clip2_is_the_rows_own() {
    // Flag 0x40 rows (0x45..0x4d): clip + pose + X; clip2 unmoved.
    assert_eq!(start_clips(100, 200, 0x54, 2, 7, false), (109, 200));
    assert_eq!(start_clips(100, 200, 0xd4, -1, 0, false), (99, 200));
    // No pose term without 0x40 (0x4e..0x50, 0x51/0x52).
    assert_eq!(start_clips(100, 200, 0xa4, 3, 0, false), (100, 200));
    // 0x51/0x52: clip + X and clip2 + X (goofy), the row's own clip2.
    assert_eq!(start_clips(100, 200, 0x20424, 3, 1, true), (101, 201));
    assert_eq!(start_clips(100, 200, 0x20424, 3, -1, true), (99, 199));
    assert_eq!(start_clips(100, 200, 0x20424, 0, 0, true), (100, 200));
}

fn wavehouse() -> Option<(std::path::PathBuf, String, Vec<Frame>)> {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let (beach, v) = load("coverage_wavehouse_1.snap")?;
    Some((game, beach, v))
}

/// One step from `now` in record `i + 1`'s world, with `buttons`.
fn step_from(game: &std::path::Path, beach: &str, v: &[Frame], i: usize, now: &RiderState, buttons: u32) -> RiderState {
    let (a, b) = (&v[i], &v[i + 1]);
    let setup = WaveSetup::load(game, beach, u32_at(&b.wave.raw, 32)).unwrap();
    let w = World {
        setup: Some(&setup),
        wave: &b.wave,
        oracle: Some(&b.rider),
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    let mut inputs = b.inputs.clone();
    inputs.buttons = buttons;
    step(now, &inputs, b.h, &w)
}

/// `0x4daf59..0x4daf67`: the `0x4e` arm drops a pending request (asm; no
/// recording holds one there, TUBE.md 13.1 item 3). On recorded `0x4e`
/// pairs with a request planted in record N, `P+0x1974` is -1 at N+1 and
/// the rider is not in `0x4f`.
#[test]
fn request_dropped_in_4e() {
    let Some((game, beach, v)) = wavehouse() else {
        return;
    };
    let mut n = 0;
    for i in 0..v.len() - 1 {
        if n == 5 {
            break;
        }
        if v[i].rider.state != 0x4e || mode(&v[i]) != 7 || mode(&v[i + 1]) != 7 || !consecutive(&v[i], &v[i + 1]) {
            continue;
        }
        let mut now = v[i].rider.clone();
        put_u32(&mut now.raw_player, super::w::REQ_ID, 0x45);
        let got = step_from(&game, &beach, &v, i, &now, v[i + 1].inputs.buttons);
        assert_eq!(u32_at(&got.raw_player, super::w::REQ_ID), u32::MAX, "frame {}", v[i].frame);
        assert_ne!(got.state, 0x4f, "frame {}", v[i].frame);
        n += 1;
    }
    assert_eq!(n, 5, "recorded 0x4e pairs");
}

/// TUBE.md 13.1 item 3, 13.5: N in `0x4c` outside zone 9 (the out-of-tube
/// clock running) queues row `0x51` like any row (asm-only; the 22
/// recorded N/M requests are in zone 9): one queue entry holding the row's
/// address, no tube request. In zone 9 the same step requests it.
#[test]
fn nm_outside_zone_9_is_queued() {
    let Some((game, beach, v)) = wavehouse() else {
        return;
    };
    use crate::engine::trick::o as tr;
    let quiet = super::BTN_N | super::BTN_M | crate::engine::ride::BTN_G;
    let i = (0..v.len() - 1)
        .find(|&i| {
            v[i].rider.state == 0x4c
                && v[i + 1].rider.state == 0x4c
                && consecutive(&v[i], &v[i + 1])
                && u32_at(&v[i].rider.raw_player, super::w::REQ_ID) == u32::MAX
                && u32_at(&v[i].rider.raw_player, super::w::TRICK) == u32::MAX
                && u32_at(&v[i].rider.raw_player, tr::COUNT) == 0
                && (v[i].inputs.buttons | v[i + 1].inputs.buttons) & quiet == 0
        })
        .expect("a quiet 0x4c pair");
    let buttons = v[i + 1].inputs.buttons | super::BTN_N;
    // In zone 9: the tube request.
    let got = step_from(&game, &beach, &v, i, &v[i].rider, buttons);
    assert_eq!(u32_at(&got.raw_player, super::w::REQ_ID), 0x51);
    // Outside zone 9: queued.
    let mut now = v[i].rider.clone();
    put_u32(&mut now.raw_player, crate::engine::ride::p::ZONE, 5);
    put_u32(&mut now.raw_player, super::w::OUT_CLOCK, 0);
    let got = step_from(&game, &beach, &v, i, &now, buttons);
    assert_eq!(got.state, 0x4c, "after the zone-5 step");
    let pl = &got.raw_player;
    assert_eq!(u32_at(pl, super::w::REQ_ID), u32::MAX);
    assert_eq!(u32_at(pl, tr::COUNT), 1);
    let head = u32_at(pl, tr::HEAD) % 10;
    assert_eq!(u32_at(pl, tr::QUEUE + 16 * head as usize), super::ROW0 + 0x51 * super::ROW_STRIDE);
    assert_eq!(u32_at(pl, tr::LAST), 0x51);
}

/// Review focus 4 (Task 6): a free run from each recorded tube-trick start
/// (`0x4c -> 0x4f`) in coverage_wavehouse_1, record N written or not (as
/// `check_tuberows.py --after-write`). The file has neither `wave2` nor
/// `timers`, so no `Session` can be seeded there (the timeline cannot be
/// rebuilt): the run carries the engine's own rider (and its `timers`)
/// from record N, with the recorded inputs and each record's wave globals.
/// Without `wave2` the shared wave query reads record N+1's query block
/// (`World::oracle`, as stepcheck does on such files), and the tube's depth
/// read takes it too: the tube's `oracle:` reads are counted and printed,
/// and their play-time rules are pinned by `tube_entry_from_recorded_start`
/// (a `Session`, no oracle). No `tube trick row` note may fire. The first
/// step starts the recorded trick with the recorded clip and second clip
/// (`X` and the row's own clip2 in); the run goes on while the recording
/// stays in mode 7 and the engine's state agrees (at most 120 steps),
/// counting state, trick and clip agreement.
#[test]
fn tube_rows_from_recording() {
    let Some((game, beach, v)) = wavehouse() else {
        return;
    };
    let clip = crate::engine::limits::q::CLIP;
    let clip2 = crate::engine::takeoff::t::CLIP2;
    let (mut starts, mut agree, mut ticks) = (0, 0, 0);
    let mut ids = Vec::new();
    let mut oracle = std::collections::BTreeMap::new();
    let mut setups = std::collections::HashMap::new();
    for k in 0..v.len() - 1 {
        if v[k].rider.state != 0x4c || v[k + 1].rider.state != 0x4f || !consecutive(&v[k], &v[k + 1]) {
            continue;
        }
        starts += 1;
        let mut now = v[k].rider.clone();
        let mut timers = v[k].timers.clone();
        let _ = crate::engine::ride::take_counts();
        let mut i = k + 1;
        while i < v.len() && i <= k + 120 && consecutive(&v[i - 1], &v[i]) {
            let (a, b) = (&v[i - 1], &v[i]);
            let slot = u32_at(&b.wave.raw, 32);
            let setup = setups.entry(slot).or_insert_with(|| WaveSetup::load(&game, &beach, slot).unwrap());
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: timers.as_deref(),
            };
            let (got, t) = step_with_timers(&now, &b.inputs, b.h, &w);
            let at = format!("start at record {k} (frame {}), record {i}", v[k].frame);
            for (note, n) in crate::engine::ride::take_counts() {
                assert!(!note.contains("tube trick row"), "{at}: {note}");
                if note.starts_with("oracle:") {
                    *oracle.entry(note).or_insert(0) += n;
                }
            }
            let (g, r) = (&got.raw_player, &b.rider.raw_player);
            let same = got.state == b.rider.state
                && u32_at(g, super::w::TRICK) == u32_at(r, super::w::TRICK)
                && u16_at(g, clip) == u16_at(r, clip)
                && u16_at(g, clip2) == u16_at(r, clip2);
            if i == k + 1 {
                assert!(
                    same,
                    "{at}: state {:#x}/{:#x}, trick {:#x}/{:#x}, clip {}/{}, clip2 {}/{}",
                    got.state,
                    b.rider.state,
                    u32_at(g, super::w::TRICK),
                    u32_at(r, super::w::TRICK),
                    u16_at(g, clip),
                    u16_at(r, clip),
                    u16_at(g, clip2),
                    u16_at(r, clip2)
                );
                ids.push(u32_at(r, super::w::TRICK));
            }
            ticks += 1;
            agree += usize::from(same);
            if mode(b) != 7 || got.state != b.rider.state {
                break;
            }
            now = got;
            timers = t;
            i += 1;
        }
    }
    eprintln!("{starts} starts; ids {ids:x?}; state, trick and clips agree on {agree} of {ticks} steps; oracle reads {oracle:?}");
    assert!(starts >= 30, "{starts} starts");
}

// ---------------------------------------------------------------------------
// Plan 10 L1's tube recordings (LIVE_NOTES, plan-10 section)
// ---------------------------------------------------------------------------

/// The L1 tube recordings: Wave House (the indoor level, column 40 clear,
/// column 7 set) and the reef-break level, one surfer, triggered rides with no write
/// during the trials. `Some(n)`: only the trials ending before record `n`
/// (ind_c's cut `H0x49x70` trial, records 199 on, has no RESULT line and
/// is skipped). ind_a ran without `--tube-full`: its `0x46` starts are at
/// partial meter (`0x46` is no special, so the meter does not gate it).
const L1_FILES: [(&str, Option<usize>); 7] = [
    ("ind_a", None),
    ("ind_c", Some(199)),
    ("ind_d", None),
    ("ind_e", None),
    ("ind_f", None),
    ("tea_a", None),
    ("tea_b", None),
];

/// The completed trials of one L1 log: each RESULT line without `ABORTED`,
/// as (the trial, first record = the trigger, last record).
fn l1_trials(log: &str) -> Vec<(String, usize, usize)> {
    log.lines()
        .filter(|l| l.trim_start().starts_with("RESULT ") && !l.contains("ABORTED"))
        .map(|l| {
            let mut w = l.split_whitespace();
            let kind = format!("{} rep {}", w.nth(1).unwrap(), w.nth(1).unwrap());
            let recs = l.split(" recs ").nth(1).unwrap().split_whitespace().next().unwrap();
            let (a, b) = recs.trim_end_matches(':').split_once('-').unwrap();
            (kind, a.parse().unwrap(), b.parse().unwrap())
        })
        .collect()
}

/// Plan 10 H3: every completed L1 tube trial, free-run in a `Session` from
/// its first record (the trigger, before the tube entry) with the recorded
/// inputs only (no `oracle:` read may fire: the tube's depth and the kick's
/// sign take their play-time rules). Each trial is labelled by the row it
/// actually started (`P+0x1990` on the record that enters `0x4f`), not by
/// the keys its plan pressed.
///
/// - Each recorded start: the engine enters `0x4f` on the same record with
///   the same trick, clip and second clip; the recorded clip is the
///   request's clip plus `X` (TUBE.md 13.2). L1 has no direction-row start
///   at Wave House; its direction rows are on the reef-break level (column
///   7 clear, regular rider), all with `X = 0`.
/// - Each recorded request made in `0x4e` (`P+0x1978` or `P+0x198c`
///   rewritten by `FUN_004da580` while `P+0x1974` reads -1 and no trick
///   starts): the engine writes the same words and drops the request too
///   (TUBE.md 13.1 item 3, the `0x4e` arm's drop; L1 recorded it live).
/// - The exit: only `0x4d` reaches riding (`0x4f`, then `0x4a` mode 2, on
///   the recorded record, no crash). Every other trial ends in `0x54`: the
///   engine is never in mode 2 after the entry, and run on with no input
///   past the trial (at most 600 ticks) it leaves mode 7 by `0x54`.
/// - State: the engine's state is the recorded one on every record of the
///   trial except where one side has crashed (`0x54`) and the other not
///   yet. The crash record is not matched: the balance's first kick takes
///   its sign from the rider generator (not recorded; the session's own
///   LCG), and on every trial whose crash record differs the first kick's
///   sign at the entry differs.
#[test]
fn tube_rows_from_l1_recordings() {
    let Some(game) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let clip = crate::engine::limits::q::CLIP;
    let clip2 = crate::engine::takeoff::t::CLIP2;
    let dir = crate::engine::testdata::captures().join("compare");
    let logs = dir.join("live/plan10-L1/logs");
    let mut starts = std::collections::BTreeMap::new();
    let mut drops = Vec::new();
    let mut no_start = Vec::new();
    let mut xs = std::collections::BTreeSet::new();
    let (mut trials, mut exits_4d, mut crash_same, mut crash_runs) = (0, 0, 0, 0);
    for (name, cut) in L1_FILES {
        let path = dir.join(format!("plan10_{name}.snap"));
        let Some(log) = crate::engine::testdata::read_text(&logs.join(format!("{name}.log"))) else {
            crate::engine::testdata::skip(&format!("no {name}.log"));
            return;
        };
        let Some((beach, v)) = open_frames(&path) else { return };
        let v: Vec<Frame> = v.into_iter().map(|f| f.expect("a rider record")).collect();
        for (kind, a, b) in l1_trials(&log) {
            if cut.is_some_and(|n| b >= n) {
                continue;
            }
            trials += 1;
            let tag = format!("{name} {kind} (records {a}-{b})");
            assert!((a..b).all(|i| consecutive(&v[i], &v[i + 1])), "{tag}: not consecutive");
            let f0 = &v[a];
            let mut s = Session::from_frame(&game, &beach, f0, f0.timers.clone(), 1).expect("a session from the trigger");
            let col7 = s.setup().beach_row.as_ref().expect("a beach row").breaks_right();
            let (mut entered, mut started, mut eng_crash, mut rec_crash) = (false, false, None, None);
            let mut exit_4d = None;
            // The first kick's sign (the first non-zero `P+0x10` after the
            // entry), engine and recorded: negative = true.
            let (mut eng_kick, mut rec_kick) = (None, None);
            for i in a + 1..=b {
                let (n, r) = (&v[i - 1], &v[i]);
                s.tick(r.inputs.clone());
                let at = format!("{tag}, record {i} (frame {})", r.frame);
                for note in s.notes() {
                    assert!(!note.starts_with("oracle:"), "{at}: {note}");
                }
                let g = s.rider();
                let (gp, rp, np) = (&g.raw_player, &r.rider.raw_player, &n.rider.raw_player);
                let gm = u32_at(gp, 0x34);
                entered |= mode(r) == 7;
                // Either side's first crash counts, before the entry too, so
                // the state check below cannot let one side crash unseen.
                if eng_crash.is_none() && g.state == 0x54 {
                    eng_crash = Some(i);
                }
                if rec_crash.is_none() && r.rider.state == 0x54 {
                    rec_crash = Some(i);
                }
                let (gb, rb) = (f32_at(gp, super::w::BAL_VALUE), f32_at(rp, super::w::BAL_VALUE));
                if entered && eng_kick.is_none() && gb != 0.0 {
                    eng_kick = Some(gb < 0.0);
                }
                if entered && rec_kick.is_none() && rb != 0.0 {
                    rec_kick = Some(rb < 0.0);
                }
                assert!(
                    g.state == r.rider.state || g.state == 0x54 || r.rider.state == 0x54,
                    "{at}: state {:#x}, recorded {:#x}",
                    g.state,
                    r.rider.state
                );
                // A recorded start (0x4c -> 0x4f).
                if r.rider.state == 0x4f && n.rider.state != 0x4f {
                    let id = u32_at(rp, super::w::TRICK);
                    started = true;
                    *starts.entry(id).or_insert(0) += 1;
                    let goofy = rp[super::w::STANCE] != 0;
                    let x = clip_offset(id, u32::MAX, col7, goofy);
                    xs.insert((beach.clone(), col7, id, x));
                    assert_eq!(
                        (g.state, u32_at(gp, super::w::TRICK), u16_at(gp, clip), u16_at(gp, clip2)),
                        (0x4f, id, u16_at(rp, clip), u16_at(rp, clip2)),
                        "{at}: start of {id:#x} (state, trick, clip, clip2)"
                    );
                    assert_eq!(
                        i32::from(u16_at(rp, clip)) - u32_at(rp, super::w::REQ_CLIP) as i32,
                        x,
                        "{at}: recorded start clip of {id:#x} less the request's clip (X)"
                    );
                }
                // A request made and dropped in 0x4e.
                let rewrote = [super::w::REQ_CLIP, super::w::REQ_CLIP2].iter().any(|&o| u32_at(np, o) != u32_at(rp, o));
                if n.rider.state == 0x4e && rewrote {
                    assert_eq!(u32_at(rp, super::w::REQ_ID), u32::MAX, "{at}: recorded request kept");
                    assert_ne!(r.rider.state, 0x4f, "{at}");
                    assert_eq!(
                        (u32_at(gp, super::w::REQ_ID), u32_at(gp, super::w::REQ_CLIP), u32_at(gp, super::w::REQ_CLIP2)),
                        (u32::MAX, u32_at(rp, super::w::REQ_CLIP), u32_at(rp, super::w::REQ_CLIP2)),
                        "{at}: 0x4e request (P+0x1974, P+0x1978, P+0x198c)"
                    );
                    assert_ne!(g.state, 0x4f, "{at}: the engine started a trick in 0x4e");
                    drops.push((name, i, u32_at(rp, super::w::REQ_CLIP)));
                }
                // 0x4d's exit to riding.
                if mode(n) == 7 && mode(r) == 2 {
                    assert_eq!(u32_at(np, super::w::TRICK), 0x4d, "{at}: only 0x4d exits to riding");
                    assert_eq!(n.rider.state, 0x4f, "{at}");
                    assert_eq!((g.state, gm), (0x4a, 2), "{at}: 0x4d's exit (state, mode)");
                    exit_4d = Some(i);
                }
                if entered && exit_4d.is_none() {
                    assert_ne!(gm, 2, "{at}: the engine reached riding without 0x4d");
                }
            }
            if !started {
                no_start.push(format!("{name} {kind}"));
            }
            if exit_4d.is_some() {
                exits_4d += 1;
                assert!(eng_crash.is_none() && rec_crash.is_none(), "{tag}: a crash in a 0x4d run");
                continue;
            }
            assert!(rec_crash.is_some(), "{tag}: the recording does not end in 0x54");
            crash_runs += 1;
            crash_same += usize::from(eng_crash == rec_crash);
            if eng_crash != rec_crash {
                // TUBE.md 13: every crash-record difference comes with the
                // other first-kick sign at the entry (the rider generator).
                assert!(
                    eng_kick.is_some() && rec_kick.is_some() && eng_kick != rec_kick,
                    "{tag}: crash on record {eng_crash:?}, recorded {rec_crash:?}, with first kick negative {eng_kick:?}, recorded {rec_kick:?}"
                );
            }
            // No input past the trial: the engine leaves the tube by a crash.
            let mut n = 0;
            while u32_at(&s.rider().raw_player, 0x34) == 7 && n < 600 {
                s.tick(crate::engine::state::Inputs { stick_x: 0.0, stick_y: 0.0, buttons: 0 });
                n += 1;
            }
            let g = s.rider();
            assert_eq!((g.state, u32_at(&g.raw_player, 0x34)), (0x54, 3), "{tag}: the engine's exit ({n} ticks past the trial)");
        }
    }
    eprintln!(
        "{trials} trials; rows started {starts:x?}; no start {no_start:?}; dropped in 0x4e (file, record, clip) {drops:x?}; 0x4d exits {exits_4d}; crash on the recorded record {crash_same} of {crash_runs}; (beach, column 7, row, X) {xs:x?}"
    );
    // The review of L1 (review-L1.md, the re-review's tube table), plus
    // the ?tube rides with no row.
    let want: std::collections::BTreeMap<u32, i32> =
        [(0x46, 7), (0x47, 4), (0x48, 1), (0x49, 7), (0x4a, 3), (0x4c, 4), (0x4d, 6), (0x4e, 5), (0x4f, 3), (0x50, 2)].into();
    assert_eq!(starts, want, "rows started");
    assert_eq!(exits_4d, 6);
    // OPEN: the crash record agrees on 26 of the 47 crash runs; the rest
    // differ by the first kick's sign (asserted above), which play draws
    // from the session's own generator. A floor, not a match.
    assert_eq!(crash_runs, 47, "trials ending in 0x54");
    assert!(crash_same >= 26, "crash on the recorded record: {crash_same} of {crash_runs} (floor 26)");
    // Five trials with no start (the keys pressed in 0x4e, review-L1.md)
    // and two 0x4d trials whose first press fell in 0x4e.
    assert_eq!(drops.len(), 7, "requests dropped in 0x4e");
    assert_eq!(no_start.len(), 11, "trials with no start (5 dropped, 6 plain rides)");
}
