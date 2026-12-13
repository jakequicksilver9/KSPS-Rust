//! Plan 10 T3: free runs from the L1 live trials (TRICK.md 12, LIVE_NOTES
//! "Plan 10 L1", review-L1.md "Which recordings can be test inputs"). Each
//! trial of `plan10_seb_{a,c,d,e,f}` starts at a WRITTEN record (a start
//! placed from `plan10_seb_x1_starts`, same game session) and is free-run
//! in a `Session` (no oracle) from that record with the recorded stick and
//! buttons only: no record after the first is read. The trial boundaries
//! are the `RESULT ... recs A-B` lines of the L1 logs
//! (`captures/compare/live/plan10-L1/logs/seb_*.log`).
//!
//! Measured on every valid trial (82 of seb_a/c/e/f, `l1_free_run_diagnostic`):
//! the engine's state, mode and trick words (`WORDS`: `0x1814..0x1828`,
//! `0x15d8`, `0x19b4`, `0x1e8`) equal the recording's on every record.
//! seb_d (32 trials) equals it up to the touchdown, which comes up to 4
//! records apart in 24 of them: see [`SEB_D_TOUCHDOWN`].

use super::*;
use crate::engine::state::{Frame, RiderState};

/// `plan10_seb_a`: only the special trials are valid (review-L1.md; the
/// hop trials between them left the rider in the void `0x25` fall).
const SEB_A_VALID: [(usize, usize); 3] = [(0, 527), (2533, 3060), (5066, 5593)];

/// seb_d's touchdown slack, in records. Not a trick rule: seb_d's placed
/// starts equal seb_c's (player, wave words, timers, query: byte-equal at
/// record 0, `l1_c_vs_d_start`) but their `wave2` differs (3383 bytes),
/// and the game's own first step from them already differs (record 1:
/// body y -0.1538 in seb_d, -0.1687 in seb_c; the engine gives seb_c's
/// from both). The flight then lands up to 4 records apart (24 of 32
/// trials; 1 record late in 20, 4 early in rep 3's four `0x27` trials).
/// The engine's run from seb_d's start is seb_c's game, not seb_d's.
const SEB_D_TOUCHDOWN: usize = 4;

/// One trial: its log spec (`KIND/tok.tok...`), rep, and records `a..=b`.
#[derive(Clone, Debug)]
pub(super) struct Trial {
    pub spec: String,
    pub rep: u32,
    pub a: usize,
    pub b: usize,
}

fn logs() -> PathBuf {
    crate::engine::testdata::captures().join("compare").join("live").join("plan10-L1").join("logs")
}

/// The `RESULT` lines of `seb_<x>.log`: `  RESULT <spec> rep <n> recs <a>-<b>: ...`.
pub(super) fn trials_of(x: &str) -> Option<Vec<Trial>> {
    let path = logs().join(format!("seb_{x}.log"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        crate::engine::testdata::skip(&format!("no {}", path.display()));
        return None;
    };
    let mut out = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.trim_start().strip_prefix("RESULT ") else { continue };
        let mut it = rest.split_whitespace();
        let Some(spec) = it.next() else { continue };
        let (Some("rep"), Some(rep), Some("recs"), Some(r)) = (it.next(), it.next(), it.next(), it.next()) else {
            continue;
        };
        let Some((a, b)) = r.trim_end_matches(':').split_once('-') else { continue };
        let (Ok(rep), Ok(a), Ok(b)) = (rep.parse(), a.parse(), b.parse()) else { continue };
        out.push(Trial { spec: spec.to_string(), rep, a, b });
    }
    if x == "a" {
        out.retain(|t| SEB_A_VALID.iter().any(|&(lo, hi)| t.a >= lo && t.b <= hi));
    }
    Some(out)
}

/// A recording's frames by record index, only those of the trials asked
/// for (`None` elsewhere: seb_a's void records are never read).
pub(super) struct Rec {
    pub beach: String,
    pub v: Vec<Option<Frame>>,
}

pub(super) fn load(x: &str, ts: &[Trial]) -> Option<Rec> {
    let path = crate::engine::testdata::captures().join("compare").join(format!("plan10_seb_{x}.snap"));
    let Ok((header, records)) = crate::snapshot::open(&path) else {
        crate::engine::testdata::skip(&format!("no {}", path.display()));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let want = |i: usize| ts.iter().any(|t| (t.a..=t.b).contains(&i));
    let v = records
        .enumerate()
        .map(|(i, r)| if want(i) { crate::engine::frame_from(&header, &r) } else { None })
        .collect();
    Some(Rec { beach, v })
}

impl Rec {
    pub fn f(&self, k: usize) -> &Frame {
        self.v[k].as_ref().unwrap_or_else(|| panic!("record {k} not loaded"))
    }

    /// The trial's recorded riders, `a..=b`.
    pub fn riders(&self, t: &Trial) -> Vec<RiderState> {
        (t.a..=t.b).map(|k| self.f(k).rider.clone()).collect()
    }
}

/// A session from the trial's first record (on the row word's tables).
pub(super) fn session(game: &std::path::Path, r: &Rec, t: &Trial, gate: bool) -> crate::engine::Session {
    let mut f0 = r.f(t.a).clone();
    let mut s = crate::engine::Session::from_frame(game, &r.beach, &f0, f0.timers.clone(), 1)
        .or_else(|e| {
            (0..8u32)
                .find_map(|w| {
                    f0.wave.raw[32..36].copy_from_slice(&w.to_le_bytes());
                    crate::engine::Session::from_frame(game, &r.beach, &f0, f0.timers.clone(), 1).ok()
                })
                .ok_or(e)
        })
        .unwrap_or_else(|e| panic!("trial at {}: no session: {e:?}", t.a));
    s.set_meter_gate(gate);
    s
}

/// The free run of trial `t`: the engine's rider at `a..=b` (index 0 is
/// the start) and the notes the ticks made.
pub(super) fn run(game: &std::path::Path, r: &Rec, t: &Trial, gate: bool) -> (Vec<RiderState>, Vec<String>) {
    let mut s = session(game, r, t, gate);
    let mut out = vec![s.rider().clone()];
    let mut notes = Vec::new();
    for k in t.a + 1..=t.b {
        s.tick(r.f(k).inputs.clone());
        out.push(s.rider().clone());
        notes.extend(s.notes().iter().cloned());
    }
    (out, notes)
}

pub(super) fn mode(r: &RiderState) -> u32 {
    u32_at(&r.raw_player, 0x34)
}

/// Run-length summary `state/mode@index xN`.
pub(super) fn summary(rs: &[RiderState]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < rs.len() {
        let key = (rs[i].state, mode(&rs[i]));
        let mut j = i;
        while j < rs.len() && (rs[j].state, mode(&rs[j])) == key {
            j += 1;
        }
        out += &format!("{:#x}/{}@{} x{} ", key.0, key.1, i, j - i);
        i = j;
    }
    out
}

/// One trial free-run against its recording.
pub(super) struct Run {
    pub x: String,
    pub t: Trial,
    pub recd: Vec<RiderState>,
    pub eng: Vec<RiderState>,
    pub notes: Vec<String>,
}

impl Run {
    fn name(&self) -> String {
        format!("seb_{} {} rep {} (recs {}-{})", self.x, self.t.spec, self.t.rep, self.t.a, self.t.b)
    }

    /// The first index where state, mode or a trick word differ.
    pub fn first_diff(&self, upto: usize) -> Option<(usize, Vec<&'static str>)> {
        (0..upto.min(self.recd.len())).find_map(|i| {
            let (e, r) = (&self.eng[i], &self.recd[i]);
            let mut d = words_diff(e, r);
            d.retain(|w| *w != "matcher");
            if (e.state, mode(e)) != (r.state, mode(r)) {
                d.push("state/mode");
            }
            (!d.is_empty()).then_some((i, d))
        })
    }

    /// Every record equal (state, mode, trick words); the panic message
    /// shows both runs.
    pub fn assert_same(&self) {
        if let Some((i, d)) = self.first_diff(usize::MAX) {
            panic!(
                "{}: index {i} differs {d:?}\n  rec {}\n  eng {}",
                self.name(),
                summary(&self.recd),
                summary(&self.eng)
            );
        }
    }

    /// The first `0x54` (mode 3) index of a run.
    pub fn crash(rs: &[RiderState]) -> Option<usize> {
        rs.iter().position(|r| r.state == 0x54 && mode(r) == 3)
    }

    /// seb_d: equal up to the recorded touchdown, which the engine meets
    /// within [`SEB_D_TOUCHDOWN`] records; seb_a/c/e/f: equal everywhere.
    /// Returns the (recorded, engine) touchdown index (`0x54` mode 3, or
    /// leaving the air: `0x454` set to clear).
    pub fn assert_same_to_touchdown(&self) -> (Option<usize>, Option<usize>) {
        let td = |rs: &[RiderState]| (1..rs.len()).find(|&i| rs[i - 1].raw_player[0x454] != 0 && (rs[i].raw_player[0x454] == 0 || mode(&rs[i]) == 3));
        let (tr, te) = (td(&self.recd), td(&self.eng));
        if self.x != "d" {
            self.assert_same();
            return (tr, te);
        }
        let upto = tr.unwrap_or(self.recd.len()).min(te.unwrap_or(self.recd.len()));
        if let Some((i, d)) = self.first_diff(upto) {
            panic!("{}: index {i} differs {d:?} before the touchdown\n  rec {}\n  eng {}", self.name(), summary(&self.recd), summary(&self.eng));
        }
        let (Some(a), Some(b)) = (tr, te) else { panic!("{}: touchdown {tr:?} / {te:?}", self.name()) };
        assert!(a.abs_diff(b) <= SEB_D_TOUCHDOWN, "{}: touchdown {a} / {b}", self.name());
        (tr, te)
    }
}

/// The trials of `seb_<x>` whose spec `pick` accepts, free-run with the
/// meter gate `gate`. Fails (KSPS_REQUIRE_DATA) or skips without data.
pub(super) fn runs_of(x: &str, gate: bool, pick: impl Fn(&Trial) -> bool) -> Option<Vec<Run>> {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let ts: Vec<Trial> = trials_of(x)?.into_iter().filter(|t| pick(t)).collect();
    let r = load(x, &ts)?;
    Some(
        ts.into_iter()
            .map(|t| {
                let recd = r.riders(&t);
                let (eng, notes) = run(&game, &r, &t, gate);
                Run { x: x.to_string(), t, recd, eng, notes }
            })
            .collect(),
    )
}

const P1814: usize = 0x1814;
const P181C: usize = 0x181c;
const P1826: usize = 0x1826;
const P1827: usize = 0x1827;
const P462: usize = 0x462;
const P1574: usize = 0x1574;
const P15D8: usize = 0x15d8;

fn word(r: &RiderState, o: usize) -> u32 {
    u32_at(&r.raw_player, o)
}

/// The row id after `r` in a spec token (`r0x9` -> 9).
fn row_of(tok: &str) -> Option<u32> {
    let h = tok.strip_prefix('r').or_else(|| tok.strip_prefix('R'))?.strip_prefix("0x")?;
    u32::from_str_radix(h, 16).ok()
}

/// The rows a spec asks for, in order.
fn rows_of(spec: &str) -> Vec<u32> {
    spec.split(['/', '.']).filter_map(row_of).collect()
}

/// No `oracle:` note (play has no recording) and no trick-table note.
fn assert_no_oracle(run: &Run) {
    let bad: Vec<&String> = run
        .notes
        .iter()
        .filter(|n| n.starts_with("oracle:") || (n.starts_with("unported:") && (n.contains("trick") || n.contains("0x5f"))))
        .collect();
    assert!(bad.is_empty(), "{}: {bad:?}", run.name());
}

// ---------------------------------------------------------------------------
// Review Focus 1: the three-key specials (TRICK.md 12.3).
// ---------------------------------------------------------------------------

/// The full-meter specials: seb_a's rows 9, 0xa, 0xb (3 each, the valid
/// ranges only) and seb_e's row 9 trials from a full start (3). With the
/// gate on (the game's rule) every one enters `0x5f` with the row as the
/// request (`0x181c`) and the row's clip, on the recorded record, and the
/// whole run equals the recording. The non-full-meter row-9 trials of
/// seb_e (3; meter 0.491 / 0.860 / 0.779 at the request, full byte 0)
/// never enter `0x5f`, in the recording and in the engine.
#[test]
fn special_row_gate_on_needs_full_meter() {
    let Some(game) = install() else { return };
    let table = super::super::load_table(&game).expect("the trick table");
    let mut runs = runs_of("a", true, |_| true).unwrap_or_default();
    let Some(e) = runs_of("e", true, |t| t.spec.starts_with("full/r0x9") || t.spec.starts_with("ride/r0x9")) else { return };
    runs.extend(e);
    let (mut entered, mut refused) = (0, 0);
    for run in &runs {
        run.assert_same();
        assert_no_oracle(run);
        let row = rows_of(&run.t.spec)[0];
        let full = run.recd[0].raw_player[P1574] != 0;
        let at = run.recd.iter().position(|r| r.state == 0x5f);
        if run.t.spec.starts_with("full/") {
            assert!(full, "{}: full byte clear at the start", run.name());
            let i = at.unwrap_or_else(|| panic!("{}: no 0x5f", run.name()));
            let clip = i32::from(u16_at(&run.eng[i].raw_player, CLIP));
            assert_eq!((word(&run.eng[i], P181C), clip), (row, table.rows[row as usize].clip), "{}: 0x5f entry", run.name());
            entered += 1;
        } else {
            assert!(!full && at.is_none(), "{}: full {full}, 0x5f at {at:?}", run.name());
            assert!(run.eng.iter().all(|r| r.state != 0x5f), "{}: engine entered 0x5f", run.name());
            refused += 1;
        }
    }
    eprintln!("specials: {entered} entered 0x5f with the meter full, {refused} refused without");
    assert_eq!((entered, refused), (12, 3));
}

/// Play (owner's choice, gate off): the same trials. The full-meter runs
/// are unchanged (the test the gate skips passed anyway); the three
/// non-full-meter row-9 trials of seb_e now enter `0x5f` with request 9
/// (the unlock test still passes: the specials are unlocked by default)
/// and leave it to riding (mode 2) with no crash.
#[test]
fn special_row_gate_off_always() {
    let mut runs = runs_of("a", false, |_| true).unwrap_or_default();
    let Some(e) = runs_of("e", false, |t| t.spec.starts_with("full/r0x9") || t.spec.starts_with("ride/r0x9")) else { return };
    runs.extend(e);
    let mut played = 0;
    for run in &runs {
        assert_no_oracle(run);
        if run.t.spec.starts_with("full/") {
            run.assert_same();
            continue;
        }
        let i = run.eng.iter().position(|r| r.state == 0x5f).unwrap_or_else(|| panic!("{}: gate off, no 0x5f\n  eng {}", run.name(), summary(&run.eng)));
        assert_eq!(word(&run.eng[i], P181C), 9, "{}: request", run.name());
        // The same record as the full-meter trials: the press ends 8 records in.
        assert_eq!(run.first_diff(i), None, "{}: before 0x5f", run.name());
        let after: Vec<u32> = run.eng[i..].iter().map(|r| r.state).collect();
        assert!(after.iter().all(|&s| s != 0x54), "{}: crashed\n  eng {}", run.name(), summary(&run.eng));
        assert!(run.eng[i..].iter().skip_while(|r| r.state == 0x5f).all(|r| mode(r) == 2), "{}: after 0x5f\n  eng {}", run.name(), summary(&run.eng));
        played += 1;
    }
    assert_eq!(played, 3);
}

// ---------------------------------------------------------------------------
// Review Focus 2: type 6 after the air-assist switch `0x27` (TRICK.md 12.1).
// ---------------------------------------------------------------------------

/// The trials that ask `0x27` in `0x12` (seb_c 10, seb_d 16).
fn assist_trials(t: &Trial) -> bool {
    t.spec.contains("?12.r0x27.")
}

/// Every type-6 trick run (seb_c rows `0x28` held and released, x2 each;
/// seb_d rows `0x2c`, `0x2e`, `0x29` and the key-pair trial, 4 reps): from
/// its entry the rider stays in state 1 with the same trick (`0x1814`) and
/// the loop flag clear until the touchdown crash (`0x54`, mode 3), with no
/// other state between: releasing the keys (`r`) ends it no sooner than
/// holding them (`R`). The engine does the same on the same records
/// (seb_d: to its own touchdown, [`SEB_D_TOUCHDOWN`]).
#[test]
fn held_trick_follows_recording() {
    let Some(game) = install() else { return };
    let table = super::super::load_table(&game).expect("the trick table");
    let mut all = runs_of("c", true, assist_trials).unwrap_or_default();
    let Some(d) = runs_of("d", true, assist_trials) else { return };
    all.extend(d);
    let mut n = 0;
    for run in &all {
        assert_no_oracle(run);
        run.assert_same_to_touchdown();
        let Some(entry) = run.recd.iter().position(|r| r.state == 1) else { continue };
        let id = word(&run.recd[entry], P1814);
        if table.rows.get(id as usize).map(|r| r.ty) != Some(6) {
            continue;
        }
        for (who, rs) in [("recorded", &run.recd), ("engine", &run.eng)] {
            let c = Run::crash(rs).unwrap_or_else(|| panic!("{}: {who}: no crash", run.name()));
            for r in &rs[entry..c] {
                assert_eq!((r.state, word(r, P1814), r.raw_player[P1826]), (1, id, 0), "{}: {who}: before the touchdown", run.name());
            }
            assert_eq!(rs[c - 1].raw_player[0x454], 1, "{}: {who}: crash not at the touchdown", run.name());
        }
        n += 1;
    }
    eprintln!("type 6: {n} runs to the touchdown");
    assert_eq!(n, 20, "type-6 runs (seb_c 4, seb_d 16)");
}

/// The crash goes with `0x27`, not with type 6 (LIVE_NOTES): every trial
/// that asks `0x27` in `0x12` sets `0x462` (the request's record) and
/// crashes (`0x54`, mode 3) at the touchdown, `0x462` still set on the
/// crash record, type-6 state or not (26 of 26; seb_c's six `0x2c`/`0x2d`
/// trials never ran one). `0x27` asked in `0x25` (seb_e, 3) does nothing:
/// no `0x462`, the rider lands. The engine does the same on the same
/// records (seb_d: [`SEB_D_TOUCHDOWN`]).
#[test]
fn air_assist_crashes_at_touchdown() {
    let Some(game) = install() else { return };
    let table = super::super::load_table(&game).expect("the trick table");
    let ty6 = |r: &RiderState| r.state == 1 && table.rows.get(word(r, P1814) as usize).is_some_and(|row| row.ty == 6);
    let mut all = runs_of("c", true, assist_trials).unwrap_or_default();
    let Some(d) = runs_of("d", true, assist_trials) else { return };
    all.extend(d);
    let (mut crashed, mut no_ty6) = (0, 0);
    for run in &all {
        assert_no_oracle(run);
        run.assert_same_to_touchdown();
        for (who, rs) in [("recorded", &run.recd), ("engine", &run.eng)] {
            let set = rs.iter().position(|r| r.raw_player[P462] != 0).unwrap_or_else(|| panic!("{}: {who}: no 0x462", run.name()));
            assert_eq!(rs[set].state, 0x12, "{}: {who}: 0x462 set outside 0x12", run.name());
            let c = Run::crash(rs).unwrap_or_else(|| panic!("{}: {who}: no crash", run.name()));
            assert_eq!((rs[c - 1].raw_player[0x454], rs[c].raw_player[P462]), (1, 1), "{}: {who}: crash record", run.name());
        }
        no_ty6 += usize::from(!run.recd.iter().any(ty6));
        crashed += 1;
    }
    assert_eq!((crashed, no_ty6), (26, 6), "0x27 trials crashed, of them without a type-6 trick");
    let Some(e) = runs_of("e", true, |t| t.spec.contains("r0x27")) else { return };
    for run in &e {
        run.assert_same();
        assert!(run.recd.iter().chain(&run.eng).all(|r| r.raw_player[P462] == 0), "{}: 0x462 set", run.name());
        assert!(Run::crash(&run.recd).is_none() && run.recd.last().is_some_and(|r| mode(r) == 2), "{}: did not land", run.name());
    }
    assert_eq!(e.len(), 3);
}

// ---------------------------------------------------------------------------
// Review Focus 3: a second request in state 1 (TRICK.md 12.4).
// ---------------------------------------------------------------------------

/// seb_c's second-request trials, both reps (LIVE_NOTES, 12.7 item 3): the
/// loop trick `0x34` held 3, 15 or 40 frames then `0x3a`; `0x34` held 15
/// then `0x34` again; `0x3a` during the flag-0x80 `0x19`. Each run equals
/// the recording on every record, `0x1827` and `0x1e8` included, and the
/// recorded outcome is the account's:
/// - 3 frames: `0x34`'s request is replaced before state 1 runs; only
///   `0x3a` plays;
/// - 15 frames: `0x3a` waits (`0x1827` set, `0x1e8` in [0.07, 0.5]) while
///   `0x34` plays, then replaces it;
/// - 40 frames (`0x1e8` > 0.5): `0x3a` starts on the record it is asked;
/// - `0x34` again: dropped (`0x181c` never changes);
/// - behind `0x19` (`0x15d8`): `0x3a` stays queued until `0x19`'s clip end,
///   then starts after one `0xb` record.
#[test]
fn second_request_in_state_1() {
    let Some(runs) = runs_of("c", true, |t| t.spec.contains("kDown+c") || t.spec.contains("r0x19.w10")) else { return };
    let (a34, a3a, a19) = (0x34u32, 0x3au32, 0x19u32);
    let mut n = 0;
    for run in &runs {
        run.assert_same();
        assert_no_oracle(run);
        let rs = &run.recd;
        let in1: Vec<(usize, u32)> = (0..rs.len()).filter(|&i| rs[i].state == 1).map(|i| (i, word(&rs[i], P1814))).collect();
        let tricks: Vec<u32> = in1.iter().map(|x| x.1).fold(Vec::new(), |mut v, id| {
            if v.last() != Some(&id) {
                v.push(id);
            }
            v
        });
        let waits = (1..rs.len())
            .filter(|&i| rs[i].state == 1 && word(&rs[i], P1814) == a34 && word(&rs[i], P181C) == a3a && rs[i].raw_player[P1827] != 0)
            .count();
        let s = &run.t.spec;
        if s.contains("kDown+cx3.") {
            assert_eq!((tricks.as_slice(), waits), (&[a3a][..], 0), "{}", run.name());
        } else if s.contains("kDown+cx15.r0x3a") {
            assert_eq!(tricks, [a34, a3a], "{}", run.name());
            assert!(waits >= 10, "{}: {waits} waiting records", run.name());
            let i = (1..rs.len()).find(|&i| word(&rs[i], P1814) == a3a).unwrap();
            let e8 = f32_at(&rs[i - 1].raw_player, P1E8);
            assert!((0.07..=0.5).contains(&e8), "{}: 0x1e8 {e8} before the start", run.name());
        } else if s.contains("kDown+cx40.") {
            assert_eq!((tricks.as_slice(), waits), (&[a34, a3a][..], 0), "{}", run.name());
            let i = (1..rs.len()).find(|&i| word(&rs[i], P1814) == a3a).unwrap();
            assert!(f32_at(&rs[i - 1].raw_player, P1E8) > 0.5, "{}", run.name());
        } else if s.contains("w1.r0x34") {
            assert_eq!(tricks, [a34], "{}", run.name());
            assert!(rs.iter().all(|r| [u32::MAX, a34].contains(&word(r, P181C))), "{}: 0x181c changed", run.name());
        } else {
            // 0x3a behind 0x19.
            assert_eq!(tricks, [a19, a3a], "{}", run.name());
            let end = (1..rs.len()).find(|&i| rs[i - 1].state == 1 && rs[i].state == 0xb).unwrap();
            assert!(in1.iter().filter(|x| x.0 < end).all(|x| x.1 == a19 && rs[x.0].raw_player[P15D8] != 0), "{}", run.name());
            assert_eq!((rs[end + 1].state, word(&rs[end + 1], P1814)), (1, a3a), "{}: one 0xb record", run.name());
        }
        n += 1;
    }
    assert_eq!(n, 10);
}

// ---------------------------------------------------------------------------
// TRICK.md 12.5: the clip-end exit.
// ---------------------------------------------------------------------------

/// seb_c's `0x31` (flags `0x28`) and `0x19` (flag `0x80`, meter full) trials
/// played to their clip end in the air (2 reps each): state 1 with the loop
/// flag clear, then `0xb` on the clip's end with `0x1814`, `0x1818` := -1
/// and `0x15d8` := 0, while airborne; the engine on the same record (the
/// install's clip length) with the same clip and clip2 in state 1.
#[test]
fn state1_ends_on_clip_length() {
    let Some(runs) = runs_of("c", true, |t| t.spec.ends_with("?12.r0x31.end") || t.spec.ends_with("?12.r0x19.end")) else { return };
    for run in &runs {
        run.assert_same();
        assert_no_oracle(run);
        for (who, rs) in [("recorded", &run.recd), ("engine", &run.eng)] {
            let entry = rs.iter().position(|r| r.state == 1).unwrap_or_else(|| panic!("{}: {who}: no state 1", run.name()));
            let exit = (entry..rs.len()).find(|&i| rs[i].state != 1).unwrap();
            assert!(rs[entry..exit].iter().all(|r| r.raw_player[P1826] == 0), "{}: {who}: loop flag", run.name());
            let x = &rs[exit];
            assert_eq!(
                (x.state, x.raw_player[0x454], word(x, P1814), word(x, 0x1818), x.raw_player[P15D8]),
                (0xb, 1, u32::MAX, u32::MAX, 0),
                "{}: {who}: exit",
                run.name()
            );
        }
        for i in 0..run.recd.len() {
            if run.recd[i].state == 1 {
                let c = |r: &RiderState| (u16_at(&r.raw_player, CLIP), u16_at(&r.raw_player, 0x216));
                assert_eq!(c(&run.eng[i]), c(&run.recd[i]), "{}: index {i}: clip, clip2", run.name());
            }
        }
    }
    assert_eq!(runs.len(), 4);
}

// ---------------------------------------------------------------------------
// The face rows (FACETRICK.md) from full starts.
// ---------------------------------------------------------------------------

/// seb_f: the face rows 3, 4, 6, 7, 8 from five full-meter starts (25
/// trials, zones 3, 6, 0xe, 0xe, 3). Every run equals the recording on
/// every record; 23 enter a face state on the recorded record (rep 4's
/// rows 4 and 8 go to `0xe` instead).
#[test]
fn face_rows_follow_recording() {
    let Some(runs) = runs_of("f", true, |_| true) else { return };
    let face = |s: u32| matches!(s, 0x17..=0x1b | 0x38..=0x3c);
    let mut entered = 0;
    for run in &runs {
        run.assert_same();
        assert_no_oracle(run);
        entered += usize::from(run.recd.iter().any(|r| face(r.state)));
    }
    assert_eq!((runs.len(), entered), (25, 23));
}

/// Diagnostic: every valid L1 trial of seb_a/c/d/e/f free-run; the
/// recorded and the engine's state runs.
#[test]
#[ignore]
fn l1_free_run_diagnostic() {
    let Some(game) = install() else { return };
    let only = std::env::var("L1_FILES").unwrap_or_else(|_| "a,c,d,e,f".into());
    for x in only.split(',') {
        let Some(ts) = trials_of(x) else { return };
        let Some(r) = load(x, &ts) else { return };
        for t in &ts {
            let recd = r.riders(t);
            let (eng, notes) = run(&game, &r, t, true);
            let first = (0..recd.len()).find(|&i| (recd[i].state, mode(&recd[i])) != (eng[i].state, mode(&eng[i])));
            let written = r.f(t.a).flags & crate::snapshot::WRITTEN != 0;
            let wd = (0..recd.len()).find_map(|i| {
                let mut d = words_diff(&eng[i], &recd[i]);
                d.retain(|w| *w != "matcher");
                for (o, n) in [(0x210usize, "clip"), (0x216, "clip2")].into_iter().filter(|_| std::env::var("L1_CLIPS").is_ok()) {
                    if eng[i].raw_player[o..o + 2] != recd[i].raw_player[o..o + 2] {
                        d.push(n);
                    }
                }
                (!d.is_empty()).then(|| (i, d))
            });
            eprintln!("  words first diff {wd:?}");
            let mut nn: Vec<&String> = notes.iter().filter(|n| !n.starts_with("unported:clip end")).collect();
            nn.sort();
            nn.dedup();
            eprintln!(
                "seb_{x} {} rep {} recs {}-{} written {written} first diff {first:?}\n  rec {}\n  eng {}\n  notes {:?}",
                t.spec,
                t.rep,
                t.a,
                t.b,
                summary(&recd),
                summary(&eng),
                &nn[..nn.len().min(6)]
            );
        }
    }
}

/// Diagnostic: one trial (`L1_FILE`, `L1_A`): per record the recorded and
/// engine state, y, the recorded h, and where body_pos parts.
#[test]
#[ignore]
fn l1_trial_detail() {
    let Some(game) = install() else { return };
    let x = std::env::var("L1_FILE").unwrap_or_else(|_| "d".into());
    let a: usize = std::env::var("L1_A").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let ts = trials_of(&x).unwrap();
    let t = ts.iter().find(|t| t.a == a).unwrap().clone();
    let r = load(&x, std::slice::from_ref(&t)).unwrap();
    let (eng, _) = run(&game, &r, &t, true);
    let mut parted = false;
    for (i, e) in eng.iter().enumerate() {
        let f = r.f(t.a + i);
        let d = (0..3).map(|j| (e.body_pos[j] - f.rider.body_pos[j]).abs()).fold(0f32, f32::max);
        let diffbytes: Vec<usize> = (0..0x1a54).filter(|&o| e.raw_player[o] != f.rider.raw_player[o]).collect();
        if (d > 1e-4 && !parted) || i % 10 == 0 || e.state != f.rider.state {
            eprintln!(
                "{i} rec {:#x} eng {:#x} h {:.6} dt {:.6} y {:.4}/{:.4} d {d:.5} 462 {}/{} 45d {}/{} nbytes {} first {:x?}",
                f.rider.state, e.state, f.h, f.dt, f.rider.body_pos[1], e.body_pos[1],
                f.rider.raw_player[0x462], e.raw_player[0x462], f.rider.raw_player[0x45d], e.raw_player[0x45d],
                diffbytes.len(), &diffbytes[..diffbytes.len().min(12)]
            );
            parted |= d > 1e-4;
        }
    }
}

/// Diagnostic: the start record's and the next record's wave words, the
/// engine's after one tick (`L1_FILE`, `L1_A`).
#[test]
#[ignore]
fn l1_start_wave_detail() {
    let Some(game) = install() else { return };
    let x = std::env::var("L1_FILE").unwrap_or_else(|_| "d".into());
    let a: usize = std::env::var("L1_A").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let ts = trials_of(&x).unwrap();
    let t = ts.iter().find(|t| t.a == a).unwrap().clone();
    let r = load(&x, std::slice::from_ref(&t)).unwrap();
    let mut s = session(&game, &r, &t, true);
    s.tick(r.f(t.a + 1).inputs.clone());
    let (w0, w1, we) = (&r.f(t.a).wave, &r.f(t.a + 1).wave, s.wave());
    let d: Vec<usize> = (0..w1.raw.len().min(we.raw.len())).filter(|&o| w1.raw[o] != we.raw[o]).collect();
    eprintln!("wave raw differs at {:x?}", &d[..d.len().min(40)]);
    for o in d.iter().step_by(4).take(12) {
        let o = o & !3;
        eprintln!("  +{o:#x}: start {:08x} rec1 {:08x} eng {:08x}", u32_at(&w0.raw, o), u32_at(&w1.raw, o), u32_at(&we.raw, o));
    }
    let (e0, e1, ee) = (w0.extra.as_ref(), w1.extra.as_ref(), we.extra.as_ref());
    if let (Some(e0), Some(e1), Some(ee)) = (e0, e1, ee) {
        let d: Vec<usize> = (0..e1.len().min(ee.len())).filter(|&o| e1[o] != ee[o]).collect();
        eprintln!("wave2 differs at {} bytes, first {:x?}; start==rec1 at those: {}", d.len(), &d[..d.len().min(20)], d.iter().filter(|&&o| e0[o] == e1[o]).count());
    }
    let f1 = r.f(t.a + 1);
    eprintln!("inputs rec1 {:?} prev {:?} flags {} {}", f1.inputs, r.f(t.a).inputs, r.f(t.a).flags, f1.flags);
}

/// Diagnostic: seb_c record 0 against seb_d record 0 (same placed start)
/// and their record 1.
#[test]
#[ignore]
fn l1_c_vs_d_start() {
    let t0 = [Trial { spec: String::new(), rep: 0, a: 0, b: 1 }];
    let (c, d) = (load("c", &t0).unwrap(), load("d", &t0).unwrap());
    for k in [0usize, 1] {
        let (a, b) = (c.f(k), d.f(k));
        let pd: Vec<usize> = (0..0x1a54).filter(|&o| a.rider.raw_player[o] != b.rider.raw_player[o]).collect();
        let wd: Vec<usize> = (0..a.wave.raw.len()).filter(|&o| a.wave.raw[o] != b.wave.raw[o]).collect();
        let xd = match (&a.wave.extra, &b.wave.extra) {
            (Some(x), Some(y)) => (0..x.len()).filter(|&o| x[o] != y[o]).count(),
            _ => usize::MAX,
        };
        let td = match (&a.timers, &b.timers) {
            (Some(x), Some(y)) => (0..x.len()).filter(|&o| x[o] != y[o]).collect::<Vec<_>>(),
            _ => vec![usize::MAX],
        };
        let qd = format!("{:?}", a.query) != format!("{:?}", b.query);
        eprintln!("rec {k}: player {} bytes differ {:x?}; wave raw {:x?}; wave2 {xd} bytes; timers {:x?}; query differs {qd}; inputs {:?} / {:?}; h {} {}",
            pd.len(), &pd[..pd.len().min(30)], &wd[..wd.len().min(30)], &td[..td.len().min(20)], a.inputs, b.inputs, a.h, b.h);
    }
}
