//! Tests of the trick family (TRICK.md): the table read from the install,
//! the matcher and state 1 on the recorded pairs, and the free run.

use crate::engine::score::consecutive;
use crate::engine::state::{Frame, RiderState};
use crate::engine::step::{World, step_with_timers};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// A recording under `captures/compare` (the `plan6_*` files) or its
/// `snap` folder: its beach and frames.
fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = if name.starts_with("plan6_") {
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

/// The recordings with state 1 (TRICK.md 10).
const STATE1_FILES: [&str; 9] = [
    "plan6_land_seb_trick_cup.snap",
    "plan6_land_seb_trick12_gdown.snap",
    "plan6_land_seb_trick_g.snap",
    "plan6_air_tre_1.snap",
    "plan6_air_ind_1.snap",
    "plan6_air_ind_2.snap",
    "plan6_air_seb_1.snap",
    "plan6_jturn_tre_1.snap",
    "plan6_lip_seb_1.snap",
];

/// The matcher object `T` (`P+0xe2c..0x1004`; the player pointer `T+0x1d8`
/// is left out).
const T: std::ops::Range<usize> = 0xe2c..0x1004;
/// The trick words of TRICK.md 4.2 and 6.
const WORDS: [(usize, usize, &str); 12] = [
    (0x1814, 4, "trick_current"),
    (0x1818, 4, "trick_event_last"),
    (0x181c, 4, "trick_request"),
    (0x1820, 4, "trick_prev_request"),
    (0x1824, 1, "0x1824"),
    (0x1825, 1, "trick_loop_req"),
    (0x1826, 1, "trick_looping"),
    (0x1827, 1, "trick_pending"),
    (0x1828, 1, "0x1828"),
    (0x15d8, 1, "0x15d8"),
    (0x19b4, 4, "trick_clock"),
    (0x1e8, 4, "0x1e8"),
];

fn words_diff(a: &RiderState, b: &RiderState) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = WORDS
        .iter()
        .filter(|(o, n, _)| a.raw_player[*o..o + n] != b.raw_player[*o..o + n])
        .map(|w| w.2)
        .collect();
    if a.raw_player[T] != b.raw_player[T] {
        out.push("matcher");
    }
    out
}

/// AIRFIX.md (e), as `air::tests::played_row` reads it (that module is
/// private to `air`): the wave row whose tables reproduce the most
/// recorded `surface_point`s (every 25th record with a solved query).
fn played_row(game: &std::path::Path, beach: &str, v: &[Frame]) -> u32 {
    let f32_at = |b: &[u8], o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    let setups: Vec<(u32, WaveSetup)> =
        (0..8u32).filter_map(|r| Some((r, WaveSetup::load(game, beach, r).ok()?))).collect();
    let mut hits = [0usize; 8];
    for f in v.iter().step_by(25) {
        let pr = &f.rider.raw_player;
        if f.wave.extra.is_none() || pr[0xcf9] == 0 {
            continue;
        }
        let sp = v3(pr, 0xdf4);
        for (r, setup) in &setups {
            let hit = crate::engine::query(setup, &f.wave, v3(pr, 0xcfc));
            if (hit.surface_point[1] - sp[1]).abs() < 1e-4 && (hit.surface_point[0] - sp[0]).abs() < 1e-4 {
                hits[*r as usize] += 1;
            }
        }
    }
    (0..8u32).max_by_key(|&r| (hits[r as usize], std::cmp::Reverse(r))).unwrap()
}

/// The wave setups by (beach, row). `row` overrides the record's row word
/// (`plan6_land_seb_*`: AIRFIX.md (e), `air::tests::played_row`).
struct Setups(BTreeMap<(String, u32), Option<WaveSetup>>);

impl Setups {
    fn get(&mut self, game: &std::path::Path, beach: &str, f: &Frame, row: Option<u32>) -> Option<&WaveSetup> {
        let w = row.unwrap_or_else(|| u32::from_le_bytes(f.wave.raw[32..36].try_into().unwrap()));
        self.0
            .entry((beach.to_string(), w))
            .or_insert_with(|| WaveSetup::load(game, beach, w).ok())
            .as_ref()
    }
}

/// One recorded pair stepped as `stepcheck` steps it.
fn step_pair(a: &Frame, b: &Frame, setup: &WaveSetup) -> RiderState {
    let world = World {
        setup: Some(setup),
        wave: &b.wave,
        oracle: Some(&b.rider),
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    step_with_timers(&a.rider, &b.inputs, b.h, &world).0
}

/// The exe columns and the install keys read: 95 rows whose id is the
/// row index, and the surfer lists.
#[test]
fn table_reads_from_install() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let t = super::load_table(&game).expect("the trick table");
    assert_eq!(t.rows.len(), super::ROWS);
    for (i, r) in t.rows.iter().enumerate() {
        assert_eq!(r.id, i as i32, "row {i}: id");
    }
    assert!(t.lists.len() > 3, "surfer lists: {}", t.lists.len());
    // Every row has a key read from the install (none of the exe's 0s left
    // in all three columns).
    let keyed = t.rows.iter().filter(|r| r.keys != [0, 0, 0]).count();
    assert!(keyed > 0);
}

/// `0x66c7a0`, the stick bits to the direction key, as the exe has it.
#[test]
fn stick_dirs_match_exe() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let exe = super::find_exe(&game).expect("the executable");
    let b = super::exe_at(&exe, 0x0066_c7a0, 64).expect("0x66c7a0");
    for (i, d) in super::DIRS.iter().enumerate() {
        assert_eq!(u32_at(b, 4 * i), u32::from(*d), "bits {i}");
    }
}

/// Every recorded pair from state 1, and every pair from `0xb`/`0xc` into
/// state 1, stepped from record N (the matcher and the state-1 arm run on
/// the step's own inputs): the next state, the trick words and the matcher
/// object agree with record N+1.
#[test]
fn state1_pairs_match_recordings() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut setups = Setups(BTreeMap::new());
    let (mut n, mut entries, mut bad) = (0, 0, Vec::new());
    for name in STATE1_FILES {
        let Some((beach, v)) = load(name) else { return };
        // AIRFIX.md (e): the `land.py` files ran on another row's tables
        // than their row word says.
        let row = name
            .starts_with("plan6_land_seb_")
            .then(|| played_row(&game, &beach, &v));
        for k in 0..v.len() - 1 {
            let (a, b) = (&v[k], &v[k + 1]);
            if (a.flags | b.flags) & (crate::snapshot::DEMO | crate::snapshot::WRITTEN) != 0 || !consecutive(a, b) {
                continue;
            }
            let into1 = matches!(a.rider.state, 0xb | 0xc) && b.rider.state == 1;
            if a.rider.state != 1 && !into1 {
                continue;
            }
            let Some(setup) = setups.get(&game, &beach, b, row) else {
                panic!("{name}: no setup");
            };
            let e = step_pair(a, b, setup);
            n += 1;
            entries += usize::from(into1);
            let mut d = words_diff(&e, &b.rider);
            if e.state != b.rider.state {
                d.push("state");
            }
            // A touchdown crash (`0x54`) also clears the trick words and
            // flushes nothing: only its state is compared.
            if b.rider.state == 0x54 && e.state == 0x54 {
                d.retain(|x| *x == "state");
            }
            if !d.is_empty() {
                bad.push(format!(
                    "{name} record {k}: {:#x} -> {:#x} (engine {:#x}): {d:?}",
                    a.rider.state, b.rider.state, e.state
                ));
            }
        }
    }
    assert!(n > 900 && entries >= 10, "{n} pairs, {entries} entries");
    assert!(bad.is_empty(), "{} of {n} pairs differ:\n{}", bad.len(), bad.join("\n"));
}


/// The matcher object on every recorded pair of the state-1 recordings
/// that the step runs (a ported state, and the engine reaches record N+1's
/// state and mode): bit-equal with record N+1, the flushes made by the
/// arms that take each transition.
#[test]
fn matcher_matches_recordings() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut setups = Setups(BTreeMap::new());
    let (mut n, mut presses, mut bad) = (0, 0, Vec::new());
    for name in STATE1_FILES {
        let Some((beach, v)) = load(name) else { return };
        let row = name
            .starts_with("plan6_land_seb_")
            .then(|| played_row(&game, &beach, &v));
        for k in 0..v.len() - 1 {
            let (a, b) = (&v[k], &v[k + 1]);
            if (a.flags | b.flags) & (crate::snapshot::DEMO | crate::snapshot::WRITTEN) != 0
                || !consecutive(a, b)
                || !crate::engine::step::ported(a.rider.state)
            {
                continue;
            }
            let Some(setup) = setups.get(&game, &beach, b, row) else {
                panic!("{name}: no setup");
            };
            let e = step_pair(a, b, setup);
            let mode = |r: &RiderState| u32_at(&r.raw_player, 0x34);
            if e.state != b.rider.state || mode(&e) != mode(&b.rider) {
                continue;
            }
            n += 1;
            presses += usize::from(a.rider.raw_player[0xe2c + 0x1c0] != b.rider.raw_player[0xe2c + 0x1c0]);
            if e.raw_player[T] != b.rider.raw_player[T] {
                let d: Vec<usize> = T.filter(|&o| e.raw_player[o] != b.rider.raw_player[o]).map(|o| o - 0xe2c).collect();
                bad.push(format!(
                    "{name} record {k}: {:#x} -> {:#x} mode {}: T+{:x?}",
                    a.rider.state,
                    b.rider.state,
                    mode(&b.rider),
                    &d[..d.len().min(8)]
                ));
            }
        }
    }
    assert!(n > 30000 && presses > 1000, "{n} pairs, {presses} with a new event");
    assert!(bad.is_empty(), "{} of {n} pairs differ:\n{}", bad.len(), bad[..bad.len().min(40)].join("\n"));
}

/// The trials of a `land.py` recording: `(start, end)`, each beginning at
/// a written start S (a break in the frame sequence), at least 10 records.
fn trials(v: &[Frame]) -> Vec<(usize, usize)> {
    let mut starts = vec![0];
    starts.extend((0..v.len() - 1).filter(|&i| !consecutive(&v[i], &v[i + 1])).map(|i| i + 1));
    starts.push(v.len());
    starts.windows(2).filter(|w| w[1] - w[0] >= 10).map(|w| (w[0], w[1])).collect()
}

/// One trial free-run in a `Session` from its first record, on the played
/// row's tables (AIRFIX.md (e)), with the recorded inputs only: no record
/// after the first is read. The engine's rider per record, and every note
/// the session's ticks made.
fn free_run(
    game: &std::path::Path,
    beach: &str,
    v: &[Frame],
    (s0, e): (usize, usize),
    row: u32,
    s_frame: &Frame,
) -> (Vec<RiderState>, Vec<String>) {
    let mut f0 = v[s0].clone();
    // `land.py`'s write-back of S restores the rider and the wave words but
    // not `wave2` (as for `plan6_land_seb_sm2b`, `air::tests`): a start
    // that is S takes S's `wave2` (`plan6_land_seb_jumps` record 0).
    if f0.rider.raw_player[..0x1a54] == s_frame.rider.raw_player[..0x1a54] && f0.wave.raw == s_frame.wave.raw {
        f0.wave.extra = s_frame.wave.extra.clone();
    }
    let mut s = match crate::engine::Session::from_frame(game, beach, &f0, f0.timers.clone(), 1) {
        Ok(s) => s,
        Err(_) => {
            // The start's `wave2` stage starts (0, 35) match no keyframe of
            // the row word's row 0 (the write-back left the word at S's,
            // AIRFIX.md (e)): the timeline takes the first row whose
            // keyframes give them (row 1 in all three files; the tables
            // stay the played row's).
            (0..8u32)
                .find_map(|r| {
                    f0.wave.raw[32..36].copy_from_slice(&r.to_le_bytes());
                    crate::engine::Session::from_frame(game, beach, &f0, f0.timers.clone(), 1).ok()
                })
                .unwrap_or_else(|| panic!("trial at {s0}: no row's timeline"))
        }
    }
    .with_table_row(row as usize);
    let mut out = vec![s.rider().clone()];
    let mut notes = Vec::new();
    for f in &v[s0 + 1..e] {
        s.tick(f.inputs.clone());
        out.push(s.rider().clone());
        notes.extend(s.notes().iter().cloned());
    }
    (out, notes)
}

/// What a trial does with state 1: the record it enters (and the trick id
/// `0x1814` there), the record it leaves to `0xb` (the release exit), the
/// record of the first crash (`0x54`, mode 3) after it and the states up to
/// that crash.
#[derive(Debug, PartialEq)]
struct Trick {
    entry: Option<(usize, u32)>,
    release: Option<usize>,
    crash: Option<usize>,
    states: Vec<u32>,
}

fn trick_of(rs: &[RiderState]) -> Trick {
    let entry = rs.iter().position(|r| r.state == 1);
    let release = entry.and_then(|i| (i..rs.len() - 1).find(|&k| rs[k].state == 1 && rs[k + 1].state == 0xb).map(|k| k + 1));
    let crash = entry.and_then(|i| (i..rs.len()).find(|&k| rs[k].state == 0x54 && u32_at(&rs[k].raw_player, 0x34) == 3));
    let end = crash.map_or(entry.map_or(0, |i| i + 1), |c| c + 1).min(rs.len());
    Trick {
        entry: entry.map(|i| (i, u32_at(&rs[i].raw_player, 0x1814))),
        release,
        crash,
        states: rs[..end].iter().map(|r| r.state).collect(),
    }
}

/// Review Focus 2 (plan 7): a trick pressed in the air. Every trial of the
/// three `plan6_land_seb_trick_*` recordings is free-run in a `Session`
/// from its first record with the recorded stick, buttons and nothing
/// else: the mode, base, airborne, zone, `0x45d..0x462`, `0xd78`, `0x19c8`
/// and `0x1e4` come from the engine's own families, the `0x12`/`0x25`
/// hand-over from the air arms with the install's clip lengths, the
/// flushes and clears from the arms' own sites, the touchdown from the
/// board update. The rider enters state 1 on the recorded record with the
/// recorded trick, takes the release exit where the recording does, and
/// crashes on touchdown where the recording does (live: every state-1
/// touchdown crashed through the trick branch); the `trick_g` trials (a
/// button with no direction) never enter.
#[test]
fn trick_in_air_enters_state_1() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut entered, mut crashed, mut none, mut bad) = (0, 0, 0, Vec::new());
    for name in [
        "plan6_land_seb_trick_cup.snap",
        "plan6_land_seb_trick12_gdown.snap",
        "plan6_land_seb_trick_g.snap",
    ] {
        let Some((beach, v)) = load(name) else { return };
        let row = played_row(&game, &beach, &v);
        let Some((_, j)) = load("plan6_land_seb_jumps.snap") else { return };
        for (s0, e) in trials(&v) {
            let rec: Vec<RiderState> = v[s0..e].iter().map(|f| f.rider.clone()).collect();
            let (eng, _) = free_run(&game, &beach, &v, (s0, e), row, &j[0]);
            let (tr, te) = (trick_of(&rec), trick_of(&eng));
            if tr != te {
                bad.push(format!("{name} trial at {s0}: engine {te:?}\n  recorded {tr:?}"));
            }
            entered += usize::from(tr.entry.is_some());
            crashed += usize::from(tr.crash.is_some());
            none += usize::from(tr.entry.is_none());
        }
    }
    assert!(bad.is_empty(), "{} trials differ:\n{}", bad.len(), bad.join("\n"));
    eprintln!("trick free run: {entered} entries, {crashed} crashes, {none} trials without");
    assert!(entered >= 17 && crashed >= 12 && none >= 12, "{entered} entries, {crashed} crashes, {none} without");
}


/// Play has no recording: the matcher, the trick table and state 1 read
/// nothing from a next record. Each `plan6_land_seb_trick12_gdown` trial
/// free-run in a `Session` (no oracle) reaches state 1 and makes no
/// `oracle:` note, and no note of a missing trick table, row or clip.
#[test]
fn trick_runs_without_oracle() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load("plan6_land_seb_trick12_gdown.snap") else { return };
    let Some((_, j)) = load("plan6_land_seb_jumps.snap") else { return };
    let row = played_row(&game, &beach, &v);
    let mut n = 0;
    for t in trials(&v) {
        let (eng, notes) = free_run(&game, &beach, &v, t, row, &j[0]);
        assert!(eng.iter().any(|r| r.state == 1), "trial at {}: no state 1", t.0);
        let bad: Vec<&String> = notes
            .iter()
            .filter(|x| x.starts_with("oracle:") || (x.starts_with("unported:") && x.contains("trick")))
            .collect();
        assert!(bad.is_empty(), "trial at {}: {bad:?}", t.0);
        n += 1;
    }
    assert!(n >= 6, "{n} trials");
}

/// A session from nothing (play) starts with the matcher object as
/// `FUN_004f1000` builds it: the window scale 1/60 (`0x3c888889`), so the
/// windows are the install's frames, and no trick queued last (-1).
#[test]
fn fresh_session_matcher_has_its_scale() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let s = crate::engine::Session::with_seed(&game, "SEBASTIAN", 11).unwrap();
    let pl = &s.rider().raw_player;
    assert_eq!(u32_at(pl, 0xe2c + 0x1d0), 0x3c88_8889);
    assert_eq!(u32_at(pl, 0xe2c + 0x1cc), u32::MAX);
}

/// Diagnostic (play-test: the trick's clip keeps looping): every
/// `plan6_land_seb_trick_*` trial free-run; after state 1 is left, the
/// first record where the engine's clip, clip2 or loop flag part from the
/// recording's.
#[test]
#[ignore]
fn clip_after_state1_diagnostic() {
    let Some(game) = install() else { return };
    use crate::engine::limits::Track;
    let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let Some((_, j)) = load("plan6_land_seb_jumps.snap") else { return };
    for name in ["plan6_land_seb_trick_cup.snap", "plan6_land_seb_trick12_gdown.snap"] {
        let Some((beach, v)) = load(name) else { return };
        let row = played_row(&game, &beach, &v);
        for (s0, e) in trials(&v) {
            let mut f0 = v[s0].clone();
            if f0.rider.raw_player[..0x1a54] == j[0].rider.raw_player[..0x1a54] && f0.wave.raw == j[0].wave.raw {
                f0.wave.extra = j[0].wave.extra.clone();
            }
            let mut s = match crate::engine::Session::from_frame(&game, &beach, &f0, f0.timers.clone(), 1) {
                Ok(s) => s,
                Err(_) => (0..8u32)
                    .find_map(|r| {
                        f0.wave.raw[32..36].copy_from_slice(&r.to_le_bytes());
                        crate::engine::Session::from_frame(&game, &beach, &f0, f0.timers.clone(), 1).ok()
                    })
                    .unwrap(),
            }
            .with_table_row(row as usize);
            let (mut was1, mut out) = (false, None);
            for k in s0 + 1..e {
                s.tick(v[k].inputs.clone());
                let (ep, rp) = (&s.rider().raw_player, &v[k].rider.raw_player);
                let lp = |t: Option<&[u8]>| t.and_then(Track::read).map(|t| t.flags & 4);
                let eng = (s.rider().state, u16_at(ep, 0x210), u16_at(ep, 0x216), lp(s.timers()));
                let rec = (v[k].rider.state, u16_at(rp, 0x210), u16_at(rp, 0x216), lp(v[k].timers.as_deref()));
                if was1 && v[k].rider.state != 1 && eng != rec && out.is_none() {
                    out = Some(format!("rec {k}: engine {eng:x?} recorded {rec:x?}"));
                }
                was1 |= v[k].rider.state == 1;
            }
            eprintln!("{name} trial {s0}: {}", out.unwrap_or_else(|| if was1 { "same".into() } else { "no state 1".into() }));
        }
    }
}


// ---------------------------------------------------------------------------
// Plan 10 T2 (TRICK.md 12): the meter gate, type 6, the second request and
// the clip-end exit. No recording has any of them (`check_trick.py`,
// `need-L1`: no `0x462`, no type-6 pass, no state-1 `0x1827`, no clip-end
// exit, no flag-0x80 request), so each test is built from a recorded frame
// of `plan6_land_seb_trick12_gdown` with the words the account's asm rule
// reads set by hand, then stepped (or free-run in a `Session`) with no
// oracle. L1 TODO: replace each with a free run from plan 10's L1 trial
// starts (specials with the meter full, type 6 after `0x27`, a second
// request in state 1, the clip-end exit in the air) once they are recorded.
// ---------------------------------------------------------------------------

use super::o;
use crate::engine::state::Inputs;

fn put32(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}
fn putf(b: &mut [u8], off: usize, v: f32) {
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}
fn f32_at(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes(b[off..off + 4].try_into().unwrap())
}
fn u16_at(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

const NEUTRAL: Inputs = Inputs { stick_x: 0.0, stick_y: 0.0, buttons: 0 };
/// Player words of state 1 (TRICK.md 6).
const MODE: usize = 0x34;
const CLIP: usize = 0x210;
const P1826: usize = 0x1826;
const P1E8: usize = 0x1e8;
/// The rider track in a `timers` region (`limits::Track::read`).
const TR_TIME: usize = 8 + 0x48;
const TR_END: usize = 8 + 0x50;
const TR_FLAGS: usize = 8 + 0x60;

/// The recording, its played row's setup and the trick table.
struct Fixture {
    game: PathBuf,
    beach: String,
    v: Vec<Frame>,
    row: u32,
    setup: WaveSetup,
    table: std::sync::Arc<super::TrickTable>,
}

fn fixture() -> Option<Fixture> {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let (beach, v) = load("plan6_land_seb_trick12_gdown.snap")?;
    let row = played_row(&game, &beach, &v);
    let setup = WaveSetup::load(&game, &beach, row).expect("setup");
    let table = super::load_table(&game).expect("the trick table");
    Some(Fixture { game, beach, v, row, setup, table })
}

impl Fixture {
    /// Records `k` where `ok(k)` holds for `k..k+4` consecutive, written
    /// and demo records left out.
    fn frames(&self, ok: impl Fn(&Frame) -> bool) -> Vec<usize> {
        let v = &self.v;
        (0..v.len().saturating_sub(4))
            .filter(|&k| {
                (k..k + 4).all(|i| {
                    ok(&v[i])
                        && v[i].timers.is_some()
                        && v[i].flags & (crate::snapshot::DEMO | crate::snapshot::WRITTEN) == 0
                        && consecutive(&v[i], &v[i + 1])
                })
            })
            .collect()
    }

    /// Mid-air state-1 records with a looping trick (every recorded one).
    fn state1(&self) -> Vec<usize> {
        self.frames(|f| f.rider.state == 1 && f.rider.raw_player[0x454] != 0 && f.rider.raw_player[P1826] != 0)
    }

    /// One step from `a` (record `k`, changed by the test) with record
    /// `k+1`'s inputs-free world and no oracle.
    fn step(&self, k: usize, a: &RiderState, timers: Option<&[u8]>) -> RiderState {
        let (f, b) = (&self.v[k], &self.v[k + 1]);
        let world = World {
            setup: Some(&self.setup),
            wave: &b.wave,
            oracle: None,
            prev_buttons: 0,
            prev_wave: Some(&f.wave),
            timers,
        };
        step_with_timers(a, &NEUTRAL, b.h, &world).0
    }

    /// A play session from a (changed) record.
    fn session(&self, f: &Frame) -> crate::engine::Session {
        let mut f0 = f.clone();
        let s = crate::engine::Session::from_frame(&self.game, &self.beach, &f0, f0.timers.clone(), 1)
            .or_else(|e| {
                (0..8u32)
                    .find_map(|r| {
                        f0.wave.raw[32..36].copy_from_slice(&r.to_le_bytes());
                        crate::engine::Session::from_frame(&self.game, &self.beach, &f0, f0.timers.clone(), 1).ok()
                    })
                    .ok_or(e)
            })
            .expect("session");
        s.with_table_row(self.row as usize)
    }

    fn list(&self, f: &Frame) -> Vec<super::TrickRow> {
        let s = u32_at(&f.rider.raw_player, o::SURFER) as usize;
        self.table.lists[s].iter().filter_map(|&i| self.table.rows.get(usize::try_from(i).ok()?).copied()).collect()
    }
}

/// The matcher with nothing queued, no request and the ring holding only
/// `keys`, pressed in that order just before the clock; no key down (the
/// neutral step appends no event).
fn press_ring(pl: &mut [u8], keys: &[u8]) {
    for i in 0..32 {
        pl[o::EVENTS + 8 * i] = 0;
        pl[o::EVENTS + 8 * i + 1] = 0;
    }
    pl[o::KEY_STATE..o::KEY_STATE + 0x11].fill(0);
    let clock = f32_at(pl, o::CLOCK);
    for (i, &k) in keys.iter().enumerate() {
        pl[o::EVENTS + 8 * i] = k;
        pl[o::EVENTS + 8 * i + 1] = 1;
        putf(pl, o::EVENTS + 8 * i + 4, clock - 0.004 * (keys.len() - i) as f32);
    }
    put32(pl, o::INDEX, keys.len() as u32);
    for w in [o::COUNT, o::HEAD] {
        put32(pl, w, 0);
    }
    for w in [o::LAST, o::REQUEST, o::CURRENT, o::EVENT_LAST] {
        put32(pl, w, u32::MAX);
    }
    pl[o::PENDING] = 0;
    pl[o::B15D8] = 0;
    pl[o::HOLD_KEY] = 0;
    pl[o::MATCHED] = 0;
}

/// The keys a row's presses come in (TRICK.md 2.2 step 4: a three-key
/// row's first key is pressed last-but-two).
fn row_presses(r: &super::TrickRow) -> Vec<u8> {
    let [k1, k2, k3] = r.keys;
    if k3 != 0xff { vec![k1, k2, k3] } else { vec![k1, k2] }
}

/// Each flag-0x80 row of the recorded surfer's list, its presses put in the
/// ring of a record its type gate admits (air: a mid-air `0xb` record, with
/// `0x462` for type 6; ground: a riding mode-2 record), one play tick with
/// the meter's full byte `0x1574` = `full` and the session's gate `gate`:
/// the rows requested (`0x181c` or `0x1814` = the row), and the rows tried.
fn special_requests(fx: &Fixture, full: bool, gate: bool) -> (Vec<i32>, Vec<i32>) {
    let air = fx.frames(|f| f.rider.state == 0xb && f.rider.raw_player[0x454] != 0 && u32_at(&f.rider.raw_player, MODE) == 6);
    let ground = fx.frames(|f| f.rider.raw_player[0x454] == 0 && u32_at(&f.rider.raw_player, MODE) == 2);
    assert!(!air.is_empty() && !ground.is_empty(), "{} air, {} ground records", air.len(), ground.len());
    let (mut hit, mut tried) = (Vec::new(), Vec::new());
    for r in fx.list(&fx.v[air[0]]) {
        if r.flags & 0x80 == 0 || r.flags & 0x400 != 0 || r.keys[0] == 0xff {
            continue;
        }
        let k = match r.ty {
            0 | 9 | 6 => air[air.len() / 2],
            8 | 5 | 1 => ground[ground.len() / 2],
            _ => continue,
        };
        let mut f = fx.v[k].clone();
        let pl = &mut f.rider.raw_player;
        press_ring(pl, &row_presses(&r));
        pl[o::BONUS] = u8::from(full);
        if r.ty == 6 {
            pl[o::P462] = 1;
        }
        let mut s = fx.session(&f);
        s.set_meter_gate(gate);
        s.tick(NEUTRAL);
        let pl = &s.rider().raw_player;
        tried.push(r.id);
        if u32_at(pl, o::REQUEST) == r.id as u32 || u32_at(pl, o::CURRENT) == r.id as u32 {
            hit.push(r.id);
        }
    }
    (hit, tried)
}

/// Review Focus 1, the game's rule (TRICK.md 12.3, `0x4f167b`): with the
/// gate on (the default) a flag-0x80 row is requested with the meter's full
/// byte and never without it. L1 TODO: free-run from L1's special trials.
#[test]
fn special_row_gate_on_needs_full_meter() {
    let Some(fx) = fixture() else { return };
    let (full, tried) = special_requests(&fx, true, true);
    let (empty, _) = special_requests(&fx, false, true);
    eprintln!("flag-0x80 rows: {} tried, {} requested with the meter full", tried.len(), full.len());
    assert!(!full.is_empty(), "no flag-0x80 row requested with the meter full ({tried:?})");
    assert!(empty.is_empty(), "requested with the meter empty, gate on: {empty:?}");
}

/// Review Focus 1, play (owner's choice): with the gate off the same rows
/// are requested at any meter level (the unlock test still applies; it is
/// on in the tests). L1 TODO: free-run from L1's special trials.
#[test]
fn special_row_gate_off_always() {
    let Some(fx) = fixture() else { return };
    let (full, _) = special_requests(&fx, true, true);
    let (off_empty, _) = special_requests(&fx, false, false);
    let (off_full, _) = special_requests(&fx, true, false);
    assert!(!full.is_empty());
    assert_eq!(off_empty, full, "gate off, meter empty");
    assert_eq!(off_full, full, "gate off, meter full");
}

/// Review Focus 2 (TRICK.md 12.1): a type-6 trick has the loop flag 0, so
/// the release exit never fires; at its clip's end it plays its `+1` clip
/// and holds; the only exit is the touchdown. From each mid-air state-1
/// record with the running trick made a type-6 row of the list, `0x462`
/// set, the clip ended, then a play session with no key held (released):
/// state 1 until the rider lands. L1 TODO: free-run from L1's type-6
/// trials (after request `0x27`).
#[test]
fn held_trick_follows_recording() {
    let Some(fx) = fixture() else { return };
    let ks = fx.state1();
    assert!(!ks.is_empty());
    let k = ks[0];
    let six: Vec<super::TrickRow> = fx
        .list(&fx.v[k])
        .into_iter()
        .filter(|r| r.ty == 6 && r.flags & 0x400 == 0 && r.clip >= 0 && !matches!(r.id, 0x29 | 0x2c | 0x2f))
        .collect();
    assert!(!six.is_empty(), "no type-6 row in the list");
    let (mut landed, mut runs) = (0, 0);
    for r in &six {
        let mut f = fx.v[k].clone();
        let pl = &mut f.rider.raw_player;
        put32(pl, o::CURRENT, r.id as u32);
        put32(pl, o::EVENT_LAST, r.id as u32);
        put32(pl, o::REQUEST, r.id as u32);
        pl[P1826] = 0;
        pl[o::P462] = 1;
        pl[o::B15D8] = 1;
        pl[o::PENDING] = 0;
        // A hold key with its release in the ring: the release exit would
        // fire with the loop flag (TRICK.md 6 step 3).
        pl[o::HOLD_KEY] = 9;
        let clock = f32_at(pl, o::CLOCK);
        putf(pl, o::HOLD_TIME, clock - 1.0);
        let wi = (u32_at(pl, o::INDEX) % 32) as usize;
        pl[o::EVENTS + 8 * wi] = 9;
        pl[o::EVENTS + 8 * wi + 1] = 0;
        putf(pl, o::EVENTS + 8 * wi + 4, clock - 0.01);
        put32(pl, o::INDEX, ((wi + 1) % 32) as u32);
        let mut t = f.timers.clone().unwrap();
        let end = f32_at(&t, TR_END).max(0.1);
        putf(&mut t, TR_END, end);
        putf(&mut t, TR_TIME, end);
        let fl = u32_at(&t, TR_FLAGS) & !(4 | 2 | 0x800);
        put32(&mut t, TR_FLAGS, fl);
        f.timers = Some(t.clone());
        // The clip end: its +1 clip, state 1 kept.
        let e = fx.step(k, &f.rider, Some(&t));
        assert_eq!(e.state, 1, "row {}: clip end left state 1", r.id);
        assert_eq!(i32::from(u16_at(&e.raw_player, CLIP)), r.clip + 1, "row {}: loop clip", r.id);
        // Released keys, to the touchdown.
        let mut s = fx.session(&f);
        let mut last_air = true;
        for _ in 0..900 {
            s.tick(NEUTRAL);
            runs += 1;
            let rd = s.rider();
            if rd.state != 1 {
                assert!(
                    !last_air || rd.raw_player[0x454] == 0 || u32_at(&rd.raw_player, MODE) == 3,
                    "row {}: left state 1 in the air (state {:#x})",
                    r.id,
                    rd.state
                );
                landed += 1;
                break;
            }
            assert_eq!(u32_at(&rd.raw_player, o::CURRENT), r.id as u32, "row {}: trick changed", r.id);
            last_air = rd.raw_player[0x454] != 0;
        }
    }
    assert_eq!(landed, six.len(), "{landed} of {} type-6 runs reached the touchdown ({runs} ticks)", six.len());
}

/// Review Focus 3 (TRICK.md 12.4): a queued trick met in state 1. Same
/// trick: dropped by `FUN_004c8e40`. Another, `0x1e8` inside [0.07, 0.5]:
/// it waits (`0x1827`), the running trick goes on. `0x1e8 < 0.07`: it
/// starts at once (one clip, `0x1814` the new one). Behind `0x15d8`
/// nothing is taken; a stale entry (3 s) is dropped. L1 TODO: free-run from
/// L1's second-request trials.
#[test]
fn second_request_in_state_1() {
    let Some(fx) = fixture() else { return };
    let ks = fx.state1();
    assert!(!ks.is_empty());
    let mut n = 0;
    for &k in ks.iter().step_by(7) {
        let a = &fx.v[k];
        let cur = u32_at(&a.rider.raw_player, o::CURRENT);
        let Some(other) = fx
            .list(a)
            .into_iter()
            .find(|r| matches!(r.ty, 0 | 9) && r.flags & 0x10 != 0 && r.flags & 0x4a0 == 0 && r.id as u32 != cur && r.clip >= 0)
        else {
            panic!("no other air loop row");
        };
        let queued = |id: u32, e8: f32, b15d8: bool, age: f32| {
            let mut r = a.rider.clone();
            let pl = &mut r.raw_player;
            for i in 0..32 {
                pl[o::EVENTS + 8 * i] = 0;
            }
            pl[o::KEY_STATE..o::KEY_STATE + 0x11].fill(0);
            let clock = f32_at(pl, o::CLOCK);
            put32(pl, o::COUNT, 1);
            put32(pl, o::HEAD, 0);
            put32(pl, o::QUEUE, super::ROW0 + id * super::STRIDE);
            pl[o::QUEUE + 4] = 9;
            putf(pl, o::QUEUE + 8, clock);
            putf(pl, o::QUEUE + 0xc, clock - age);
            pl[o::PENDING] = 0;
            pl[o::B15D8] = u8::from(b15d8);
            putf(pl, P1E8, e8);
            fx.step(k, &r, a.timers.as_deref())
        };
        let w = |r: &RiderState| (u32_at(&r.raw_player, o::CURRENT), r.raw_player[o::PENDING], u32_at(&r.raw_player, o::COUNT));
        let id = other.id as u32;
        // The same trick: dropped.
        let e = queued(cur, 0.2, false, 0.0);
        assert_eq!((e.state, w(&e)), (1, (cur, 0, 0)), "record {k}: same trick");
        // Another, inside [0.07, 0.5]: waits.
        let e = queued(id, 0.2, false, 0.0);
        assert_eq!((e.state, w(&e)), (1, (cur, 1, 0)), "record {k}: waiting");
        assert_eq!(u32_at(&e.raw_player, o::REQUEST), id);
        // Another, 0x1e8 < 0.07: starts at once, 0x1e8 restarted.
        let e = queued(id, 0.0, false, 0.0);
        assert_eq!((e.state, w(&e)), (1, (id, 0, 0)), "record {k}: restart");
        assert_eq!(f32_at(&e.raw_player, P1E8), fx.v[k + 1].h, "record {k}: 0x1e8");
        // Behind 0x15d8: kept in the queue.
        let e = queued(id, 0.0, true, 0.0);
        assert_eq!((e.state, w(&e)), (1, (cur, 0, 1)), "record {k}: behind 0x15d8");
        // Stale: dropped.
        let e = queued(id, 0.0, false, 3.5);
        assert_eq!((e.state, w(&e)), (1, (cur, 0, 0)), "record {k}: stale");
        n += 1;
    }
    assert!(n >= 3, "{n} records");
}

/// TRICK.md 12.5: a trick without the loop flag (`0x1826` clear, not type
/// 6) leaves state 1 for `0xb` when its clip ends in the air (`0x1814`,
/// `0x1818` := -1, `0x15d8` := 0), and not before. L1 TODO: free-run from
/// L1's clip-end trials (a flag-0x80 air row, a flags-0x28 row).
#[test]
fn state1_ends_on_clip_length() {
    let Some(fx) = fixture() else { return };
    let ks = fx.state1();
    assert!(!ks.is_empty());
    let mut n = 0;
    for &k in &ks {
        let mut r = fx.v[k].rider.clone();
        r.raw_player[P1826] = 0;
        r.raw_player[o::PENDING] = 0;
        r.raw_player[o::B15D8] = 1;
        let cur = u32_at(&r.raw_player, o::CURRENT);
        let mut t = fx.v[k].timers.clone().unwrap();
        let fl = u32_at(&t, TR_FLAGS) & !(4 | 2 | 0x800);
        put32(&mut t, TR_FLAGS, fl);
        let end = f32_at(&t, TR_END).max(0.1);
        putf(&mut t, TR_END, end);
        // Before the end: stays.
        putf(&mut t, TR_TIME, 0.0);
        let e = fx.step(k, &r, Some(&t));
        assert_eq!((e.state, u32_at(&e.raw_player, o::CURRENT)), (1, cur), "record {k}: before the end");
        // At the end: 0xb.
        putf(&mut t, TR_TIME, end);
        let e = fx.step(k, &r, Some(&t));
        let pl = &e.raw_player;
        assert_eq!(e.state, 0xb, "record {k}: at the end");
        assert_eq!((u32_at(pl, o::CURRENT), u32_at(pl, o::EVENT_LAST), pl[o::B15D8]), (u32::MAX, u32::MAX, 0), "record {k}");
        n += 1;
    }
    assert!(n >= 10, "{n} records");
}
