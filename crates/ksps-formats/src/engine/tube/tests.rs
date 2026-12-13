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

fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = crate::engine::testdata::snap_dir().join(name);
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

// TODO(plan 10 L1): `tube_rows_from_l1_recordings`: the same free run from
// L1's indoor-level recordings (rows 0x46, 0x49, the specials 0x4d..0x50
// with the meter full, the 0x4f -> 0x4c exits) and from the barrel break
// (column 7 clear: the X = 0 branch), once they are recorded.
