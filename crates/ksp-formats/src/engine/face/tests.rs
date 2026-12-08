//! Tests of the face family (FACETRICK.md): the face tricks free-run in a
//! `Session` from the `plan7_face_*` trials' starts with the recorded
//! inputs only, and the F-release jump after a face trick.

use super::*;
use crate::engine::score::{consecutive, score_pair};
use crate::engine::state::{Frame, RiderState};
use crate::engine::step::{World, step_with_timers};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// A `plan7_face_*` recording under `captures/compare`: its beach and its
/// records (by record index, `None` for a record with no rider), and the
/// trial starts its `.log` names (`trial ...: rec N`).
struct Rec {
    beach: String,
    v: Vec<Option<Frame>>,
    starts: Vec<usize>,
}

fn load(name: &str) -> Option<Rec> {
    let dir = crate::engine::testdata::captures().join("compare");
    let path = dir.join(format!("{name}.snap"));
    let Ok((header, records)) = crate::snapshot::open(&path) else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let v: Vec<Option<Frame>> = records.map(|r| crate::engine::frame_from(&header, &r)).collect();
    let log = std::fs::read_to_string(dir.join(format!("{name}.log"))).unwrap_or_default();
    let mut starts: Vec<usize> = log
        .lines()
        .filter(|l| l.starts_with("trial "))
        .filter_map(|l| l.split(": rec ").nth(1)?.split_whitespace().next()?.parse().ok())
        .collect();
    starts.sort_unstable();
    starts.dedup();
    Some(Rec { beach, v, starts })
}

/// One ordinary step `k -> k + 1` (both records live, consecutive frames).
fn pair_ok(v: &[Option<Frame>], k: usize) -> bool {
    match (v.get(k).and_then(Option::as_ref), v.get(k + 1).and_then(Option::as_ref)) {
        (Some(a), Some(b)) => a.flags == 0 && b.flags == 0 && consecutive(a, b),
        _ => false,
    }
}

/// The wave row whose tables reproduce the most recorded `surface_point`s
/// (AIRFIX.md (e), as `trick::tests::played_row`).
fn played_row(game: &Path, beach: &str, v: &[Option<Frame>]) -> u32 {
    let f32_at = |b: &[u8], o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    let setups: Vec<(u32, WaveSetup)> =
        (0..8u32).filter_map(|r| Some((r, WaveSetup::load(game, beach, r).ok()?))).collect();
    let mut hits = [0usize; 8];
    for f in v.iter().flatten().step_by(25) {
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

/// The trials of a recording: `(first live record, end)`, the first live
/// record being the first of the trial's ordinary pairs (the start record
/// itself is the one the live lane wrote).
fn trials(r: &Rec) -> Vec<(usize, usize)> {
    let mut bounds = r.starts.clone();
    bounds.push(r.v.len());
    bounds
        .windows(2)
        .filter_map(|w| {
            let a = (w[0]..w[1].saturating_sub(1)).find(|&k| pair_ok(&r.v, k))?;
            let mut e = a;
            while e + 1 < w[1] && pair_ok(&r.v, e) {
                e += 1;
            }
            (e > a).then_some((a, e + 1))
        })
        .collect()
}

/// One trial free-run in a `Session` from its first live record, on the
/// played row's tables, with the recorded inputs only: no record after the
/// first is read. The engine's rider per record, and every note.
fn free_run(game: &Path, r: &Rec, (a, e): (usize, usize), row: u32) -> (Vec<RiderState>, Vec<String>) {
    let mut f0 = r.v[a].clone().unwrap();
    // The live lane's write-back restores the rider and the wave words but
    // can leave the row word at another wave's (AIRFIX.md (e)): when the
    // word's keyframes do not give the recorded stage starts, the timeline
    // takes the first row whose keyframes do (the tables stay the played
    // row's), as `trick::tests::free_run`.
    let mut s = match crate::engine::Session::from_frame(game, &r.beach, &f0, f0.timers.clone(), 1) {
        Ok(s) => s,
        Err(_) => (0..8u32)
            .find_map(|w| {
                f0.wave.raw[32..36].copy_from_slice(&w.to_le_bytes());
                crate::engine::Session::from_frame(game, &r.beach, &f0, f0.timers.clone(), 1).ok()
            })
            .unwrap_or_else(|| panic!("trial at {a}: no row's timeline")),
    }
    .with_table_row(row as usize);
    let mut out = vec![s.rider().clone()];
    let mut notes = Vec::new();
    for f in &r.v[a + 1..e] {
        let f = f.as_ref().unwrap();
        s.tick(f.inputs.clone());
        out.push(s.rider().clone());
        notes.extend(s.notes().iter().cloned());
    }
    (out, notes)
}

/// The face family's states, `0x2e` included.
fn in_family(st: u32) -> bool {
    STATES.contains(&st) || st == 0x2e
}

/// What a trial does with the face family: the first record in a family
/// state and that state, and the first record after it outside the family
/// and its state.
#[derive(Debug, PartialEq)]
struct Face {
    entry: Option<(usize, u32)>,
    exit: Option<(usize, u32)>,
}

fn face_of(rs: &[RiderState]) -> Face {
    let entry = rs.iter().position(|x| in_family(x.state));
    let exit = entry.and_then(|i| (i..rs.len()).find(|&k| !in_family(rs[k].state)));
    Face {
        entry: entry.map(|i| (i, rs[i].state)),
        exit: exit.map(|i| (i, rs[i].state)),
    }
}

/// Diagnostic: every ordinary pair of the `plan7_face_*` files stepped as
/// `stepcheck` steps it, on the played row; the worst pairs per family
/// state.
#[test]
#[ignore]
fn face_pairs_diagnostic() {
    let Some(game) = install() else { return };
    for name in FILES {
        let Some(r) = load(name) else { return };
        let row = played_row(&game, &r.beach, &r.v);
        let setup = WaveSetup::load(&game, &r.beach, row).unwrap();
        let mut worst: BTreeMap<u32, Vec<(f32, f32, usize, u32)>> = BTreeMap::new();
        for k in 0..r.v.len() - 1 {
            if !pair_ok(&r.v, k) {
                continue;
            }
            let (a, b) = (r.v[k].as_ref().unwrap(), r.v[k + 1].as_ref().unwrap());
            let w = World {
                setup: Some(&setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let p = step_with_timers(&a.rider, &b.inputs, b.h, &w).0;
            let sc = score_pair(a, b, &p);
            worst.entry(a.rider.state).or_default().push((sc.pos_err, sc.speed_err_rel, k, p.state));
        }
        eprintln!("{name}: row {row} (word {})", u32_at(&r.v.iter().flatten().next().unwrap().wave.raw, 32));
        for (st, mut l) in worst {
            l.sort_by(|x, y| y.0.total_cmp(&x.0));
            let n = l.len();
            let p95 = l[n / 20].0;
            let mut sp: Vec<f32> = l.iter().map(|x| x.1).collect();
            sp.sort_by(|x, y| y.total_cmp(x));
            eprintln!("  {st:#x}: {n} pairs, pos p95 {p95:.4}, speed p95 {:.4}, worst {:?}", sp[n / 20], &l[..3.min(n)]);
        }
    }
}

/// The `plan7_face_*` recordings with records (`plan7_face_seb_below`
/// has none, FACETRICK.md 9).
const FILES: [&str; 11] = [
    "plan7_face_seb_pilot",
    "plan7_face_seb_lip",
    "plan7_face_seb_away",
    "plan7_face_tre_lip",
    "plan7_face_tre_away",
    "plan7_face_tre_highmarker",
    "plan7_face_seb_up",
    "plan7_face_seb_up2",
    "plan7_face_tre_up",
    "plan7_face_seb_row1574",
    "plan7_face_seb_row1574b",
];

/// The states of a run, run-length coded: `state@first record xcount`.
fn rle(rs: &[RiderState]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < rs.len() {
        let mut j = i;
        while j < rs.len() && rs[j].state == rs[i].state {
            j += 1;
        }
        out += &format!("{:#x}@{} x{} ", rs[i].state, i, j - i);
        i = j;
    }
    out
}

/// Diagnostic: every trial's recorded and free-run state sequences.
#[test]
#[ignore]
fn face_freerun_diagnostic() {
    let Some(game) = install() else { return };
    for name in FILES {
        let Some(r) = load(name) else { return };
        let row = played_row(&game, &r.beach, &r.v);
        for t in trials(&r) {
            let rec: Vec<RiderState> = r.v[t.0..t.1].iter().map(|f| f.as_ref().unwrap().rider.clone()).collect();
            let (eng, notes) = free_run(&game, &r, t, row);
            let same = face_of(&rec) == face_of(&eng);
            if !same || std::env::var_os("FACE_ALL").is_some() {
                let mut nn: BTreeMap<&str, usize> = BTreeMap::new();
                for n in &notes {
                    *nn.entry(n.as_str()).or_default() += 1;
                }
                eprintln!("{name} trial {t:?} same {same}\n  rec {}\n  eng {}\n  notes {nn:?}", rle(&rec), rle(&eng));
            }
        }
    }
}

/// The face states a trial enters and leaves, recorded and free-run, for
/// `files`: the differing trials, and (trials, entries, snaps).
fn compare_trials(game: &Path, files: &[&str]) -> (Vec<String>, usize, usize, usize, Vec<String>) {
    let (mut bad, mut n, mut entries, mut snaps, mut notes_bad) = (Vec::new(), 0, 0, 0, Vec::new());
    for name in files {
        let Some(r) = load(name) else { continue };
        let row = played_row(game, &r.beach, &r.v);
        for t in trials(&r) {
            let rec: Vec<RiderState> = r.v[t.0..t.1].iter().map(|f| f.as_ref().unwrap().rider.clone()).collect();
            let (eng, notes) = free_run(game, &r, t, row);
            let (fr, fe) = (face_of(&rec), face_of(&eng));
            if fr != fe {
                bad.push(format!("{name} trial at {}: engine {fe:?}\n  recorded {fr:?}\n  rec {}\n  eng {}", t.0, rle(&rec), rle(&eng)));
            }
            n += 1;
            if let Some((_, st)) = fr.entry {
                entries += 1;
                snaps += usize::from(matches!(st, 0x14 | 0x35));
            }
            for x in notes {
                if x.starts_with("oracle:") || x.contains("chain to 0x2e") || x.contains("0x5f") || x.contains("length") {
                    notes_bad.push(format!("{name} trial at {}: {x}", t.0));
                }
            }
        }
    }
    (bad, n, entries, snaps, notes_bad)
}

/// The owner's report: a double tap of SQUARE near the lip did nothing.
/// Every trial of `plan7_face_seb_up`, `_seb_up2` and `_tre_up` (request 3
/// riding up the face, the stick neutral or an arrow held from before the
/// first tap) is free-run in a `Session` from its first live record with
/// the recorded stick and buttons only: the double tap enters the face
/// state the recording enters (the snap `0x14`/`0x35`, or `0x18`/`0x39`)
/// on the recorded record, and leaves the family where the recording does.
#[test]
fn face_trick_snap_near_lip() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (bad, n, entries, snaps, _) =
        compare_trials(&game, &["plan7_face_seb_up", "plan7_face_seb_up2", "plan7_face_tre_up"]);
    assert!(bad.is_empty(), "{} of {n} trials differ:\n{}", bad.len(), bad.join("\n"));
    eprintln!("face snap free run: {n} trials, {entries} entries, {snaps} snaps");
    assert!(n >= 30 && entries >= 20 && snaps >= 15, "{n} trials, {entries} entries, {snaps} snaps");
}

/// Play has no recording: every trial of the eleven `plan7_face_*` files
/// with records is free-run in a `Session` from its first live record
/// (zone, body z against marker `0x2b`, the node's rows, `e`, the clip
/// lengths and the states before the entry all from the engine's own
/// families): the entry and the exit on the recorded records, no
/// `oracle:` note, no chain ending in `0x2e`, no clip without a length.
#[test]
fn face_tricks_run_without_oracle() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (bad, n, entries, snaps, notes) = compare_trials(&game, &FILES);
    assert!(bad.is_empty(), "{} of {n} trials differ:\n{}", bad.len(), bad.join("\n"));
    assert!(notes.is_empty(), "{} notes:\n{}", notes.len(), notes[..notes.len().min(20)].join("\n"));
    eprintln!("face free run: {n} trials, {entries} entries, {snaps} snaps");
    assert!(n >= 400 && entries >= 100, "{n} trials, {entries} entries");
}

/// A face trick no longer blocks the next F-release jump. The request a
/// double tap leaves (`0x15d8`, `0x1827`) used to stay set in mode 2, and
/// the jump test needs `0x15d8` clear (TAKEOFF.md 5.3). From a recorded
/// F-release jump (`k -> k + 1` enters `0xe`): record `k - 1` is made a
/// face trick at its clip's end (state and base `0x14`, `0x15d8`, the
/// trick words of its entry, the clip ended) and stepped with record `k`'s
/// inputs: the arm exits and clears `0x15d8`; the next step with record
/// `k + 1`'s inputs (the F release) jumps. With `0x15d8` put back to 1 the
/// same step does not. Then every face trick of the `up` free runs leaves
/// `0x15d8` and `0x1827` clear when it exits.
#[test]
fn face_trick_does_not_block_jump() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let name = "plan7_face_seb_row1574";
    let Some(r) = load(name) else { return };
    let row = played_row(&game, &r.beach, &r.v);
    let setup = WaveSetup::load(&game, &r.beach, row).unwrap();
    let fr = |k: usize| r.v[k].as_ref().unwrap();
    let mut checked = 0;
    for k in 1..r.v.len() - 1 {
        if !(pair_ok(&r.v, k - 1) && pair_ok(&r.v, k)) {
            continue;
        }
        let (a, b, c) = (fr(k - 1), fr(k), fr(k + 1));
        if !(c.rider.state == 0xe
            && b.rider.state != 0xe
            && u32_at(&b.rider.raw_player, p::MODE) == 2
            && u32_at(&a.rider.raw_player, p::MODE) == 2)
        {
            continue;
        }
        // Record k - 1 as a face trick whose clip has ended.
        let mut now = a.rider.clone();
        now.state = 0x14;
        let pl = &mut now.raw_player;
        crate::engine::ride::wu(pl, p::STATE, 0x14);
        crate::engine::ride::wu(pl, p::BASE_STATE, 0x14);
        crate::engine::ride::wu(pl, p::MANEUVER, 7);
        crate::engine::ride::wb(pl, p::B15D8, 1);
        crate::engine::ride::wb(pl, t::B1827, 0);
        for o in [0x1814, 0x1818, 0x181c] {
            crate::engine::ride::wu(pl, o, 3);
        }
        let mut timers = a.timers.clone().expect("a controller");
        let mut tr = crate::engine::limits::Track::read(&timers).expect("a track");
        tr.flags &= !4;
        tr.time = tr.end;
        tr.elapsed = tr.blend;
        tr.write(&mut timers);
        let w1 = World {
            setup: Some(&setup),
            wave: &b.wave,
            oracle: None,
            prev_buttons: a.inputs.buttons,
            prev_wave: Some(&a.wave),
            timers: Some(&timers),
        };
        let (mid, mid_timers) = step_with_timers(&now, &b.inputs, b.h, &w1);
        assert!(!STATES.contains(&mid.state), "record {k}: the arm did not exit ({:#x})", mid.state);
        assert_eq!(mid.raw_player[p::B15D8], 0, "record {k}: 0x15d8 left set");
        let step2 = |from: &RiderState| {
            let w2 = World {
                setup: Some(&setup),
                wave: &c.wave,
                oracle: None,
                prev_buttons: b.inputs.buttons,
                prev_wave: Some(&b.wave),
                timers: mid_timers.as_deref(),
            };
            step_with_timers(from, &c.inputs, c.h, &w2).0
        };
        assert_eq!(step2(&mid).state, 0xe, "record {k}: no jump after the face trick");
        let mut blocked = mid.clone();
        crate::engine::ride::wb(&mut blocked.raw_player, p::B15D8, 1);
        assert_ne!(step2(&blocked).state, 0xe, "record {k}: jumped with 0x15d8 set");
        checked += 1;
    }
    assert!(checked >= 2, "{checked} jumps checked");

    // The free runs: every exit out of the family clears both words.
    let Some(r) = load("plan7_face_seb_up") else { return };
    let row = played_row(&game, &r.beach, &r.v);
    let mut exits = 0;
    for tr in trials(&r) {
        let (eng, _) = free_run(&game, &r, tr, row);
        if let Some((i, _)) = face_of(&eng).exit {
            assert_eq!(eng[i].raw_player[p::B15D8], 0, "trial at {}: 0x15d8 after the exit", tr.0);
            assert_eq!(eng[i].raw_player[t::B1827], 0, "trial at {}: 0x1827 after the exit", tr.0);
            exits += 1;
        }
    }
    assert!(exits >= 5, "{exits} exits");
}

/// The board update's maneuver-7 rule (RIDER_STEP.md 3, item 9a,
/// `0x4b3bef`): every `0x14`/`0x35` pair of the three `up` files, stepped
/// as `stepcheck` steps it on the played row, lands on the recorded
/// position and speed (below 1e-5 and 1e-5 relative) with the recorded
/// next state.
#[test]
fn snap_pairs_exact() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut n, mut bad) = (0, Vec::new());
    for name in ["plan7_face_seb_up", "plan7_face_seb_up2", "plan7_face_tre_up"] {
        let Some(r) = load(name) else { return };
        let row = played_row(&game, &r.beach, &r.v);
        let setup = WaveSetup::load(&game, &r.beach, row).unwrap();
        for k in 0..r.v.len() - 1 {
            if !pair_ok(&r.v, k) {
                continue;
            }
            let (a, b) = (r.v[k].as_ref().unwrap(), r.v[k + 1].as_ref().unwrap());
            if !matches!(a.rider.state, 0x14 | 0x35) {
                continue;
            }
            let w = World {
                setup: Some(&setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let pr = step_with_timers(&a.rider, &b.inputs, b.h, &w).0;
            let sc = score_pair(a, b, &pr);
            if !(sc.next_state_ok && sc.pos_err < 1e-5 && sc.speed_err_rel < 1e-5) {
                bad.push(format!("{name} {k}: {:#x} {sc:?}", a.rider.state));
            }
            n += 1;
        }
    }
    assert!(bad.is_empty(), "{} of {n} pairs:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
    assert!(n >= 1000, "{n} pairs");
}

/// The owner's play-test report: after a face trick the surfer kept
/// playing the trick's clip. The face arms' exits chain into `0x4a`, whose
/// first pass (state != base, `0x4d014e`) starts the stand clip
/// (`FUN_004db360`, blend 0.3, looped; clip2 0). Every trial of the `up`
/// files free-run from its first live record with the recorded inputs:
/// on the record the recording leaves the face family for `0x4a`, the
/// engine's clip, clip2 and loop flag are the recorded ones.
#[test]
fn face_exit_plays_stand_clip() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    use crate::engine::limits::Track;
    let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let (mut n, mut bad) = (0, Vec::new());
    for name in ["plan7_face_seb_up", "plan7_face_seb_up2", "plan7_face_tre_up"] {
        let Some(r) = load(name) else { return };
        let row = played_row(&game, &r.beach, &r.v);
        for (a, e) in trials(&r) {
            let rec = |k: usize| r.v[k].as_ref().unwrap();
            let Some(x) = (a + 1..e).find(|&k| in_family(rec(k - 1).rider.state) && rec(k).rider.state == 0x4a) else {
                continue;
            };
            let mut f0 = rec(a).clone();
            let mut s = match crate::engine::Session::from_frame(&game, &r.beach, &f0, f0.timers.clone(), 1) {
                Ok(s) => s,
                Err(_) => (0..8u32)
                    .find_map(|w| {
                        f0.wave.raw[32..36].copy_from_slice(&w.to_le_bytes());
                        crate::engine::Session::from_frame(&game, &r.beach, &f0, f0.timers.clone(), 1).ok()
                    })
                    .unwrap(),
            }
            .with_table_row(row as usize);
            for k in a + 1..=x {
                s.tick(rec(k).inputs.clone());
            }
            let (ep, rp) = (&s.rider().raw_player, &rec(x).rider.raw_player);
            let looped = |t: Option<&[u8]>| t.and_then(Track::read).map(|t| t.flags & 4 != 0);
            let eng = (s.rider().state, u16_at(ep, 0x210), u16_at(ep, 0x216), looped(s.timers()));
            let want = (0x4a, u16_at(rp, 0x210), u16_at(rp, 0x216), looped(rec(x).timers.as_deref()));
            if eng != want {
                bad.push(format!("{name} trial {a} rec {x}: engine {eng:x?}, recorded {want:x?}"));
            }
            n += 1;
        }
    }
    assert!(bad.is_empty(), "{} of {n} face exits keep the wrong clip:
{}", bad.len(), bad.join("
"));
    assert!(n >= 20, "{n} face exits to 0x4a");
}
