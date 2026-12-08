//! Tests of the flip arms (FLIP.md). They step through
//! `ride::ride_step_timers`, which runs the Sim whatever the family table
//! lists (the air family's `STATES` is lane A's file and gains these states
//! when the lanes land).

use crate::engine::ride::{ride_step_timers, take_counts};
use crate::engine::score::{consecutive, score_pair};
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::World;
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

const FAMILY: [u32; 5] = [0x58, 0x59, 0xb, 0xc, 1];

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn put_u(r: &mut RiderState, o: usize, v: u32) {
    r.raw_player[o..o + 4].copy_from_slice(&v.to_le_bytes());
    if o == 0x2c {
        r.state = v;
    }
}

type Rec = (String, Vec<Frame>);

fn load(name: &str) -> Option<Rec> {
    let snap = crate::engine::testdata::snap_dir().join(name);
    let (header, records) = crate::snapshot::open(&snap).ok()?;
    let beach = header.beach.to_ascii_uppercase();
    let v = records
        .into_iter()
        .filter_map(|r| crate::engine::frame_from(&header, &r))
        .collect();
    Some((beach, v))
}

/// `coverage_trestles_1_lib` (FLIP.md's worked examples 1-3, `0x58`,
/// `0x59` and `0xb`), loaded once.
fn coverage() -> Option<&'static Rec> {
    static DATA: OnceLock<Option<Rec>> = OnceLock::new();
    DATA.get_or_init(|| load("coverage_trestles_1_lib.snap")).as_ref()
}

/// `takeoff_sebastian_1` (worked example 4; recorded with `wave2`, so the
/// query runs without the recording), loaded once.
fn takeoff() -> Option<&'static Rec> {
    static DATA: OnceLock<Option<Rec>> = OnceLock::new();
    DATA.get_or_init(|| load("takeoff_sebastian_1.snap")).as_ref()
}

/// The recordings the landing and pull tests scan.
const RECS: [(fn() -> Option<&'static Rec>, &str); 3] = [
    (coverage, "coverage_trestles_1_lib.snap"),
    (takeoff, "takeoff_sebastian_1.snap"),
    (sebastian2, "coverage_sebastian_2_lib.snap"),
];

/// `coverage_sebastian_2_lib`, loaded once.
fn sebastian2() -> Option<&'static Rec> {
    static DATA: OnceLock<Option<Rec>> = OnceLock::new();
    DATA.get_or_init(|| load("coverage_sebastian_2_lib.snap")).as_ref()
}

struct Data {
    dir: PathBuf,
    beach: &'static str,
    frames: &'static [Frame],
    setups: BTreeMap<u32, WaveSetup>,
}

impl Data {
    fn load(rec: fn() -> Option<&'static Rec>, what: &str) -> Option<Data> {
        let Some(dir) = crate::engine::testdata::game() else {
            crate::engine::testdata::skip("no game install");
            return None;
        };
        let Some((beach, frames)) = rec() else {
            crate::engine::testdata::skip(&format!("no {what}"));
            return None;
        };
        Some(Data {
            dir,
            beach,
            frames,
            setups: BTreeMap::new(),
        })
    }

    fn pairs(&self, states: &[u32]) -> Vec<usize> {
        let v = self.frames;
        (0..v.len().saturating_sub(1))
            .filter(|&i| states.contains(&v[i].rider.state) && consecutive(&v[i], &v[i + 1]))
            .collect()
    }

    fn setup(&mut self, i: usize) -> &WaveSetup {
        let rw = u32_at(&self.frames[i + 1].wave.raw, 32);
        let (dir, beach) = (&self.dir, self.beach);
        self.setups
            .entry(rw)
            .or_insert_with(|| WaveSetup::load(dir, beach, rw).unwrap())
    }

    /// One step from `now` in record `i + 1`'s world; `oracle` feeds
    /// record N+1's rider (the coverage recordings have no `wave2`).
    fn step(&mut self, i: usize, now: &RiderState, inputs: &Inputs, oracle: bool) -> Option<RiderState> {
        let frames = self.frames;
        let (a, b) = (&frames[i], &frames[i + 1]);
        let setup = self.setup(i);
        let w = World {
            setup: Some(setup),
            wave: &b.wave,
            oracle: oracle.then_some(&b.rider),
            prev_buttons: a.inputs.buttons,
            prev_wave: Some(&a.wave),
            timers: a.timers.as_deref(),
        };
        ride_step_timers(now, inputs, b.h, &w).map(|(r, _)| r)
    }
}

/// `0xb` and `0xc` are one function with no side (FLIP.md 3.3, 10): every
/// recorded `0xb` step, rerun from the same record with state and base
/// `0xc`, leaves every byte of the player and body the same except the
/// state words, which stay `0xc` where `0xb` stayed `0xb`. 1 / 2 and
/// `0x58` / `0x59` are not mirror pairs (FLIP.md 10).
#[test]
fn mirror_pair_is_one_handler() {
    let Some(mut d) = Data::load(coverage, "coverage_trestles_1_lib.snap") else {
        return;
    };
    let pairs = d.pairs(&[0xb]);
    assert!(pairs.len() >= 150, "{} 0xb pairs", pairs.len());
    let mut n = 0;
    for &i in pairs.iter().step_by(3) {
        let a = d.frames[i].rider.clone();
        let inputs = d.frames[i + 1].inputs.clone();
        let mut c = a.clone();
        put_u(&mut c, 0x2c, 0xc);
        if u32_at(&a.raw_player, 0x30) == 0xb {
            put_u(&mut c, 0x30, 0xc);
        }
        let nb = d.step(i, &a, &inputs, true).expect("a step");
        let nc = d.step(i, &c, &inputs, true).expect("a step");
        let map = |v: u32| if v == 0xb { 0xc } else { v };
        assert_eq!(map(nb.state), nc.state, "frame {}", d.frames[i].frame);
        assert_eq!(nb.raw_body, nc.raw_body, "frame {}: body", d.frames[i].frame);
        for o in (0..nb.raw_player.len()).step_by(4) {
            let (x, y) = (u32_at(&nb.raw_player, o), u32_at(&nc.raw_player, o));
            let x = if matches!(o, 0x2c | 0x30) { map(x) } else { x };
            assert_eq!(x, y, "frame {}: player {o:#x}", d.frames[i].frame);
        }
        n += 1;
    }
    assert!(n >= 50, "{n} compared");
}

/// The family's recorded steps on one coverage file: next state on at
/// least 99 % of the pairs per state, and the position and speed within
/// finish line 1 (0.02, 2 %) on at least 95 %.
#[test]
fn recorded_next_states() {
    let Some(mut d) = Data::load(coverage, "coverage_trestles_1_lib.snap") else {
        return;
    };
    let mut by: BTreeMap<u32, [usize; 3]> = BTreeMap::new();
    for i in d.pairs(&FAMILY) {
        let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
        let next = d.step(i, &a.rider, &b.inputs, true).expect("a step");
        let sc = score_pair(&a, &b, &next);
        let e = by.entry(a.rider.state).or_default();
        e[0] += 1;
        e[1] += usize::from(!sc.next_state_ok);
        e[2] += usize::from(sc.pos_err >= 0.02 || sc.speed_err_rel >= 0.02);
    }
    for s in [0x59, 0xb] {
        let [n, miss, off] = by.get(&s).copied().unwrap_or_default();
        assert!(n >= 150, "{s:#x}: {n} pairs");
        assert!(miss * 100 <= n, "{s:#x}: {miss} of {n} next states missed");
        assert!(off * 20 <= n, "{s:#x}: motion off on {off} of {n}");
    }
}

/// FLIP.md 9, worked examples 2 and 3 and the `0x58` launch: the second
/// pass of `0x58` sets clip `0x105`, state `0x59`, clock 0 and time 1; the
/// first pass (base not `0x58`) launches at `(0.5 x, 3.5, -3.5)` and sets
/// `0xd70 = 2 * 3.5 / 14.4`; a `0x59` step's settle clock is record N+1's,
/// bit for bit.
#[test]
fn upside_down_passes() {
    let Some(mut d) = Data::load(coverage, "coverage_trestles_1_lib.snap") else {
        return;
    };
    let p58 = d.pairs(&[0x58]);
    assert!(!p58.is_empty(), "no 0x58 pair");
    for &i in &p58 {
        let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
        let n = d.step(i, &a.rider, &b.inputs, true).expect("a step");
        assert_eq!(n.state, 0x59, "frame {}", a.frame);
        let pl = &n.raw_player;
        assert_eq!(u32_at(pl, 0x30), 0x59);
        assert_eq!(f32_at(pl, 0x1960), 0.0);
        assert_eq!(f32_at(pl, 0x1964), 1.0);
        assert_eq!(&pl[0x210..0x212], &0x105u16.to_le_bytes());
        // The first pass, from the same record with another base.
        let mut first = a.rider.clone();
        put_u(&mut first, 0x30, 0x1c);
        let _ = take_counts();
        let n = d.step(i, &first, &b.inputs, true).expect("a step");
        assert_eq!((n.state, u32_at(&n.raw_player, 0x30)), (0x58, 0x58));
        let want = {
            let inv = 1.0f32 / f32_at(&a.rider.raw_body, 0);
            let g = (20.0 * inv) * -0.72f32;
            let t = (inv * 3.5) * (-1.0 / g);
            t + t
        };
        assert_eq!(f32_at(&n.raw_player, 0xd70).to_bits(), want.to_bits());
        assert!((want - 0.486_111_1).abs() < 1e-6, "{want}");
        assert_eq!(u32_at(&n.raw_player, 0xd14), 0);
    }
    let mut n59 = 0;
    for i in d.pairs(&[0x59]) {
        let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
        if b.rider.state != 0x59 {
            continue;
        }
        let n = d.step(i, &a.rider, &b.inputs, true).expect("a step");
        for o in [0x1960, 0x1964] {
            assert_eq!(
                f32_at(&n.raw_player, o).to_bits(),
                f32_at(&b.rider.raw_player, o).to_bits(),
                "frame {}: {o:#x}",
                a.frame
            );
        }
        n59 += 1;
    }
    assert!(n59 >= 300, "{n59} 0x59 stays");
}

/// FLIP.md 9 worked example 4: the air turn on takeoff_sebastian_1 frame
/// 909075 -> 909076 (`0xb`, stick_x 1): `0xdd8`, steer_mode and `0xdbc` are
/// record N+1's bit for bit.
#[test]
fn air_turn_is_exact() {
    let Some(mut d) = Data::load(takeoff, "takeoff_sebastian_1.snap") else {
        return;
    };
    let i = d
        .frames
        .iter()
        .position(|f| f.frame == 909075)
        .expect("frame 909075");
    let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
    assert_eq!(a.rider.state, 0xb);
    let n = d.step(i, &a.rider, &b.inputs, true).expect("a step");
    for o in [0xdd8, 0xd14, 0xdbc, 0xd18, 0xd1c, 0x15c8, 0x15cc] {
        assert_eq!(
            u32_at(&n.raw_player, o),
            u32_at(&b.rider.raw_player, o),
            "{o:#x}"
        );
    }
    let r2 = |r: &RiderState| [0x4c, 0x50, 0x54].map(|o| f32_at(&r.raw_body, o));
    let (got, want) = (r2(&n), r2(&b.rider));
    for k in 0..3 {
        assert!((got[k] - want[k]).abs() < 1e-6, "row 2: {got:?} vs {want:?}");
    }
}

/// Mode 6 entered with no recording (Review Focus 3): from every recorded
/// `0x59` and `0xb` stretch of takeoff_sebastian_1 (a `wave2` recording, so
/// the query is the ported solve), up to 240 steps chained on the engine's
/// own output with `World::oracle` `None` read nothing from a next record,
/// stay finite, and leave the family only by the landing exit to `0x11`
/// or the landing test's crash.
#[test]
fn air_flip_runs_without_oracle() {
    let Some(mut d) = Data::load(takeoff, "takeoff_sebastian_1.snap") else {
        return;
    };
    let starts: Vec<usize> = d
        .pairs(&[0x59, 0xb])
        .into_iter()
        .filter(|&i| {
            let f = &d.frames;
            (i == 0 || !matches!(f[i - 1].rider.state, 0x59 | 0xb)) && f[i + 1].wave.extra.is_some()
        })
        .collect();
    assert!(starts.len() >= 2, "{} stretches", starts.len());
    let (mut landed, mut crashed) = (0, 0);
    for &start in &starts {
        let mut now = d.frames[start].rider.clone();
        let mut timers = d.frames[start].timers.clone();
        let mut prev_buttons = d.frames[start].inputs.buttons;
        let mut k = start;
        while k + 1 < d.frames.len() && k < start + 240 {
            let (a, b) = (&d.frames[k], &d.frames[k + 1]);
            if b.wave.extra.is_none() || !matches!(now.state, 0x59 | 0xb | 0xc | 1) {
                break;
            }
            let frames = d.frames;
            let setup = d.setup(k);
            let w = World {
                setup: Some(setup),
                wave: &frames[k + 1].wave,
                oracle: None,
                prev_buttons,
                prev_wave: Some(&frames[k].wave),
                timers: timers.as_deref(),
            };
            let _ = take_counts();
            let (n, t) = ride_step_timers(&now, &b.inputs, b.h, &w).expect("a step without oracle");
            let notes = take_counts();
            assert!(
                !notes.keys().any(|k| k.starts_with("oracle:")),
                "frame {}: {notes:?}",
                a.frame
            );
            assert!(
                n.body_pos.iter().chain(n.pos.iter()).all(|v| v.is_finite()),
                "frame {}: not finite",
                a.frame
            );
            if n.state == 0x54 && u32_at(&n.raw_player, 0x34) == 3 {
                // The landing test's crash (LANDING.md 10: frame 909121,
                // code 6), as recorded; the wipe-out is limits.rs's.
                crashed += 1;
                break;
            }
            assert_eq!(u32_at(&n.raw_player, 0x34), 6, "frame {}", a.frame);
            assert!(
                matches!(n.state, 0x59 | 0xb | 0xc | 1 | 0x11),
                "frame {}: {:#x}",
                a.frame,
                n.state
            );
            if n.state == 0x11 {
                landed += 1;
            }
            prev_buttons = b.inputs.buttons;
            timers = t;
            now = n;
            k += 1;
        }
    }
    assert!(landed >= 1, "no landing in {} stretches", starts.len());
    assert!(crashed >= 1, "no landing crash in {} stretches", starts.len());
}

/// The family's scoreboard rows, as `stepcheck` scores them (`score_step`,
/// record N+1's rider as the oracle), over every recording the gate reads,
/// all files and per beach. The step runs through `ride_step_timers`, so
/// the rows exist before the air family's `STATES` lists these states.
/// Run by hand: `cargo test -p ksps-formats --release family_scoreboard --
/// --ignored --nocapture`.
#[test]
#[ignore]
fn family_scoreboard() {
    use crate::engine::score::{Table, score_step};
    let Some(dir) = crate::engine::testdata::game() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let compare = crate::engine::testdata::captures().join("compare");
    let mut files: Vec<PathBuf> = Vec::new();
    for e in std::fs::read_dir(compare.join("snap")).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "snap") {
            files.push(p);
        }
    }
    for e in std::fs::read_dir(&compare).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("repeat_")) {
            for f in std::fs::read_dir(&p).unwrap().flatten() {
                let q = f.path();
                let n = q.file_name().unwrap().to_string_lossy().to_string();
                if (n.starts_with("run") || n == "condition.snap") && n.ends_with(".snap") {
                    files.push(q);
                }
            }
        }
    }
    files.sort();
    let mut all = Table::default();
    let mut per: BTreeMap<String, Table> = BTreeMap::new();
    let mut setups: BTreeMap<(String, u32), Option<WaveSetup>> = BTreeMap::new();
    let stepper = |now: &RiderState, inputs: &Inputs, h: f32, w: &World| {
        ride_step_timers(now, inputs, h, w).map_or_else(|| now.clone(), |(r, _)| r)
    };
    for f in &files {
        let Ok((header, records)) = crate::snapshot::open(f) else {
            continue;
        };
        let beach = header.beach.to_ascii_uppercase();
        let frames: Vec<Frame> = records
            .filter_map(|r| crate::engine::frame_from(&header, &r))
            .collect();
        for i in 0..frames.len().saturating_sub(1) {
            let (a, b) = (&frames[i], &frames[i + 1]);
            if !FAMILY.contains(&a.rider.state) || !consecutive(a, b) {
                continue;
            }
            let rw = u32_at(&b.wave.raw, 32);
            let setup = setups
                .entry((beach.clone(), rw))
                .or_insert_with(|| WaveSetup::load(&dir, &beach, rw).ok())
                .as_ref();
            let s = score_step(a, b, setup, stepper);
            per.entry(beach.clone()).or_default().add(s.clone());
            all.add(s);
        }
    }
    println!("## All files\n\n{}", all.render());
    for (b, t) in &per {
        println!("## {b}\n\n{}", t.render());
    }
}

/// FLIP.md 2: every recorded upside-down entry (mode 2 -> `0x58`) now
/// chains into mode 6 in the same frame: `0x58`'s first pass runs (base
/// `0x58`, the launch), so `0xd70`, `air_clock` and steer_mode are record
/// N+1's bit for bit and the body within 1e-5; `0x1814`/`0x1818` are -1.
/// From state `0x35` (the flag at `0x4cf7a0`) the entry does not fire.
#[test]
fn upside_down_entry_chains() {
    let Some(mut d) = Data::load(coverage, "coverage_trestles_1_lib.snap") else {
        return;
    };
    let v = d.frames;
    let entries: Vec<usize> = (0..v.len() - 1)
        .filter(|&i| {
            u32_at(&v[i].rider.raw_player, 0x34) == 2
                && v[i + 1].rider.state == 0x58
                && consecutive(&v[i], &v[i + 1])
        })
        .collect();
    assert!(entries.len() >= 5, "{} entries", entries.len());
    for &i in &entries {
        let (a, b) = (v[i].clone(), v[i + 1].clone());
        let _ = take_counts();
        let n = d.step(i, &a.rider, &b.inputs, true).expect("a step");
        let notes = take_counts();
        assert!(!notes.contains_key("unported:chain to 0x58"), "{notes:?}");
        let (pl, want) = (&n.raw_player, &b.rider.raw_player);
        assert_eq!((n.state, u32_at(pl, 0x34), u32_at(pl, 0x30)), (0x58, 6, 0x58), "frame {}", a.frame);
        for o in [0xd70, 0xd6c, 0xd14, 0x1814, 0x1818] {
            assert_eq!(u32_at(pl, o), u32_at(want, o), "frame {}: {o:#x}", a.frame);
        }
        assert_eq!(u32_at(pl, 0x1818), u32::MAX);
        for k in 0..3 {
            assert!((n.body_pos[k] - b.rider.body_pos[k]).abs() < 1e-5, "frame {}: body", a.frame);
        }
        let mut up = a.rider.clone();
        put_u(&mut up, 0x2c, 0x35);
        let n = d.step(i, &up, &b.inputs, true).expect("a step");
        assert_ne!(n.state, 0x58, "frame {}: 0x35 flag", a.frame);
    }
}

/// FLIP.md 4.4: a landing in `0xb` (record N airborne, record N+1 grounded
/// in the same state; the exit to `0x11` comes a frame later) sets turn_rate 0, clears `0x45c`/`0x45d`; the
/// landing test (`air/landing.rs`) leaves no note.
#[test]
fn landing_in_0xb_and_0x59_is_clean() {
    let mut seen = [0usize; 2];
    for (rec, what) in RECS {
    let Some(mut d) = Data::load(rec, what) else {
        return;
    };
    for i in d.pairs(&[0xb, 0x59]) {
        let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
        if !(a.rider.airborne && !b.rider.airborne && b.rider.state == a.rider.state) {
            continue;
        }
        let _ = take_counts();
        let n = d.step(i, &a.rider, &b.inputs, true).expect("a step");
        let notes = take_counts();
        let pl = &n.raw_player;
        assert!(!n.airborne, "frame {}", a.frame);
        assert_eq!(f32_at(pl, 0xdd8), 0.0, "frame {}", a.frame);
        assert_eq!((pl[0x45c], pl[0x45d]), (0, 0), "frame {}", a.frame);
        let stub = notes.keys().any(|k| k.contains("landing"));
        assert!(!stub, "frame {}: {notes:?}", a.frame);
        seen[usize::from(a.rider.state == 0xb)] += 1;
    }
    }
    assert!(seen[0] >= 1 && seen[1] >= 1, "{seen:?} landings (0x59, 0xb)");
}

/// FLIP.md 4.3 and 4.6: on airborne `0xb` pairs that stay airborne, the
/// pull `FUN_004b5d40` (record N+1's surface point, ORACLE-FED here as the
/// coverage files have no `wave2`) puts the body within 1e-5 of record
/// N+1's, and `air_clock += h` is record N+1's bit for bit.
#[test]
fn pull_and_air_clock() {
    let (mut pulled, mut n_air) = (0, 0);
    for (rec, what) in RECS {
    let Some(mut d) = Data::load(rec, what) else {
        return;
    };
    for i in d.pairs(&[0xb]) {
        let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
        if !(a.rider.airborne && b.rider.airborne && b.rider.state == 0xb) {
            continue;
        }
        let n = d.step(i, &a.rider, &b.inputs, true).expect("a step");
        let ap = &a.rider.raw_player;
        assert_eq!(
            u32_at(&n.raw_player, 0xd6c),
            u32_at(&b.rider.raw_player, 0xd6c),
            "frame {}: air_clock",
            a.frame
        );
        for k in 0..3 {
            assert!(
                (n.body_pos[k] - b.rider.body_pos[k]).abs() < 1e-5,
                "frame {}: body {:?} vs {:?}",
                a.frame,
                n.body_pos,
                b.rider.body_pos
            );
        }
        n_air += 1;
        if ap[0x45c] != 0 && ap[0x45e] != 0 && ap[0x462] == 0 {
            pulled += 1;
        }
    }
    }
    assert!(n_air >= 100 && pulled >= 1, "{n_air} airborne pairs, {pulled} pulled");
}

/// FLIP.md 4.1: with `0x462` set and airborne, the force is
/// `(0, 0.8 (-14.4 m), 15 k)`, `k = 0xd6c / 0xd70^2` (0 above 1, 1 when
/// `0xd70 <= 0`): the momentum step on a recorded airborne `0xb` pair
/// rerun with `0x462` set.
#[test]
fn assist_force() {
    let Some(mut d) = Data::load(coverage, "coverage_trestles_1_lib.snap") else {
        return;
    };
    let i = d
        .pairs(&[0xb])
        .into_iter()
        .find(|&i| {
            let (a, b) = (&d.frames[i], &d.frames[i + 1]);
            a.rider.airborne && b.rider.airborne && b.rider.state == 0xb
        })
        .expect("an airborne 0xb pair");
    let (a, b) = (d.frames[i].clone(), d.frames[i + 1].clone());
    for (d6c, d70, k) in [(0.1f32, 1.0f32, 0.1f32), (2.0, 1.0, 0.0), (0.3, 0.0, 1.0)] {
        let mut r = a.rider.clone();
        r.raw_player[0x462] = 1;
        r.raw_player[0x45e] = 1;
        r.raw_player[0xd6c..0xd70].copy_from_slice(&d6c.to_le_bytes());
        r.raw_player[0xd70..0xd74].copy_from_slice(&d70.to_le_bytes());
        let n = d.step(i, &r, &b.inputs, true).expect("a step");
        let (m, h) = (f32_at(&r.raw_body, 0), b.h);
        let want = [0.0, -(14.4 * m) * 0.8 * h, k * 15.0 * h];
        for j in 0..3 {
            let dm = f32_at(&n.raw_body, 0x6c + 4 * j) - f32_at(&r.raw_body, 0x6c + 4 * j);
            assert!((dm - want[j]).abs() < 1e-4, "k {k}: momentum {j}: {dm} vs {}", want[j]);
        }
    }
}
