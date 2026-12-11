//! Tests of the tube family (TUBE.md).

use super::ORACLE_READS;

/// Every `ORACLE-FED:` read in tube.rs is listed, and every listed one is
/// read.
#[test]
fn oracle_fed_reads_are_listed() {
    let src = include_str!("../tube.rs");
    let tag = concat!("ORACLE", "-FED: ");
    let mut seen = Vec::new();
    for line in src.lines() {
        if let Some(i) = line.find(tag) {
            let name: String = line[i + tag.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                continue;
            }
            assert!(ORACLE_READS.contains(&name.as_str()), "{name} is read ORACLE-FED but not listed");
            seen.push(name);
        }
    }
    for name in ORACLE_READS {
        assert!(seen.iter().any(|s| s == name), "{name} listed but never read");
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
    super::hold_generator(None);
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
