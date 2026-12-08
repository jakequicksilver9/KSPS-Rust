//! AIRFIX.md checks, built against the crate by `build.sh` (nothing under
//! crates/ changes). Every run here is a free run: a `Session` seeded from a
//! trial's first record, then driven by the recorded inputs only. Nothing is
//! read from record N+1 except to score the engine's output.
//!
//!   airfix spin  GAME SNAP LOG     (a): N/M presses, spin started or not
//!   airfix slide GAME SNAP LOG     slide launches: each trial's touchdowns
//!   airfix contact GAME SNAP FRAME (e): one step from record FRAME, the
//!                                  engine's query against record FRAME+1's
//!
//! Trials are the `trial ...: record R` lines of the driver's log; a trial
//! runs to the next trial's first record. Detail lines go to stdout; the
//! wrapper (`check_airfix.py`) keeps the summary lines (`SUMMARY`).
use std::collections::BTreeMap;
use std::path::Path;

use ksps_formats::engine::{Frame, RiderState, Session, World, frame_from, step_with_timers, WaveSetup};
use ksps_formats::snapshot;

const ROT_COUNT: usize = 0x184c;
const ROT_TYPE: usize = 0x1858;
const ROT_ACTIVE: usize = 0x1878;
const SPIN_BITS: u32 = 0x30;
const MODE: usize = 0x34;
const GRADE: usize = 0xd9c;
const CODE: usize = 0xda0;
const QUERY_POINT: usize = 0xcfc;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn v_at(b: &[u8], o: usize) -> [f32; 3] {
    [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)]
}

fn load(snap: &str) -> (String, Vec<Option<Frame>>) {
    let (h, recs) = snapshot::open(Path::new(snap)).expect("snapshot");
    let beach = h.beach.to_ascii_uppercase();
    let v = recs.map(|r| frame_from(&h, &r)).collect();
    (beach, v)
}

fn trials(log: &str, n: usize) -> Vec<(String, usize, usize)> {
    let text = std::fs::read_to_string(log).expect("log");
    let mut starts = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("trial ") else { continue };
        let Some((name, tail)) = rest.split_once(": record ") else { continue };
        let r: usize = tail.split_whitespace().next().unwrap().parse().unwrap();
        starts.push((name.to_string(), r));
    }
    let mut out = Vec::new();
    for (i, (name, s)) in starts.iter().enumerate() {
        let e = starts.get(i + 1).map(|x| x.1).unwrap_or(n);
        out.push((name.clone(), *s, e));
    }
    out
}

/// Free run of one trial: the engine's rider per record `s..e` (index 0 is
/// the seed), or None when the seed record cannot start a session.
/// The driver's S (`S from <snap> frame F` in the log's first line), when
/// the log names one: the frame it writes back at each trial start.
fn s_frame(log: &str) -> Option<Frame> {
    let text = std::fs::read_to_string(log).ok()?;
    let l = text.lines().next()?;
    let rest = l.split(" S from ").nth(1)?;
    let mut it = rest.split_whitespace();
    let path = it.next()?.replacen("/mnt/c/", "C:/", 1);
    let frame: u32 = it.nth(1)?.parse().ok()?;
    let (_, v) = load(&path);
    v.into_iter().flatten().find(|f| f.frame == frame)
}

/// Free run of one trial: the seed index and the engine's rider per record
/// `seed..e` (index 0 is the seed), or None when no record can start a
/// session. The trial's first record is the driver's restore of S; when it
/// holds S's rider bytes, S's own record seeds the session (its wave words
/// and `wave2` rebuild the timeline; the restore record's do not), as
/// `land_trials` does for plan 6's S trials. Otherwise the next records
/// are tried.
fn run(game: &Path, beach: &str, v: &[Option<Frame>], s: usize, e: usize, sf: Option<&Frame>) -> Option<(usize, Vec<RiderState>)> {
    for s0 in s..(s + 8).min(e) {
        let Some(f0) = v[s0].as_ref() else { continue };
        let mut seed = f0.clone();
        if let Some(sf) = sf.filter(|sf| s0 == s && sf.rider.raw_player[..0x1a54] == f0.rider.raw_player[..0x1a54]) {
            seed.wave = sf.wave.clone();
            seed.timers = sf.timers.clone();
        }
        let mut ses = match Session::from_frame(game, beach, &seed, seed.timers.clone(), 1) {
            Ok(x) => x,
            Err(_) => continue,
        };
        let mut out = vec![ses.rider().clone()];
        for f in v.iter().take(e).skip(s0 + 1) {
            let f = f.as_ref()?;
            ses.tick(f.inputs.clone());
            out.push(ses.rider().clone());
        }
        return Some((s0, out));
    }
    None
}

fn started(a: &[u8], b: &[u8]) -> bool {
    (u32_at(b, ROT_COUNT) != u32_at(a, ROT_COUNT) || (a[ROT_ACTIVE] == 0 && b[ROT_ACTIVE] != 0))
        && b[ROT_ACTIVE] != 0
        && u32_at(b, ROT_TYPE) < 4
}

fn spin(game: &Path, snap: &str, log: &str) {
    let (beach, v) = load(snap);
    let sf = s_frame(log);
    let mut tally: BTreeMap<(u32, bool, bool), usize> = BTreeMap::new();
    let mut one: BTreeMap<(u32, bool, bool), usize> = BTreeMap::new();
    let mut diverged = 0;
    let mut setups: BTreeMap<u32, WaveSetup> = BTreeMap::new();
    for (name, s, e) in trials(log, v.len()) {
        // One step from record N (seeded, not free): every press edge.
        for i in s + 1..e {
            let (Some(a), Some(b)) = (&v[i - 1], &v[i]) else { continue };
            if (b.inputs.buttons & !a.inputs.buttons) & SPIN_BITS == 0 || a.flags & 8 != 0 || b.flags & 8 != 0 {
                continue;
            }
            let rw = u32_at(&b.wave.raw, 32);
            let setup = setups.entry(rw).or_insert_with(|| WaveSetup::load(game, &beach, rw).unwrap());
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let (n, _) = step_with_timers(&a.rider, &b.inputs, b.h, &w);
            let rec = started(&a.rider.raw_player, &b.rider.raw_player);
            let en = started(&a.rider.raw_player, &n.raw_player);
            *one.entry((a.rider.state, rec, en)).or_default() += 1;
        }
        let Some((s, eng)) = run(game, &beach, &v, s, e, sf.as_ref()) else {
            println!("{name}: no session");
            continue;
        };
        println!("{name}: seeded at record {s}");
        for i in s + 1..e {
            let (Some(a), Some(b)) = (&v[i - 1], &v[i]) else { continue };
            if (b.inputs.buttons & !a.inputs.buttons) & SPIN_BITS == 0 {
                continue;
            }
            let (ea, eb) = (&eng[i - 1 - s], &eng[i - s]);
            let rec = started(&a.rider.raw_player, &b.rider.raw_player);
            let en = started(&ea.raw_player, &eb.raw_player);
            if ea.state != a.rider.state {
                diverged += 1;
            }
            println!(
                "{name} rec {i}: press in {:#x} (engine {:#x}), recorded start {rec}, engine start {en}",
                a.rider.state, ea.state
            );
            *tally.entry((a.rider.state, rec, en)).or_default() += 1;
        }
    }
    for ((st, rec, en), n) in &one {
        println!("SUMMARY spin1 {} press in {st:#x}: recorded start {rec}, one-step start {en}: {n}", short(snap));
    }
    for ((st, rec, en), n) in &tally {
        println!("SUMMARY spin {snap_name} press in {st:#x}: recorded start {rec}, engine start {en}: {n}", snap_name = short(snap));
    }
    println!("SUMMARY spin {} presses where the engine's state differed from the record: {diverged}", short(snap));
}

fn short(p: &str) -> String {
    Path::new(p).file_name().unwrap().to_string_lossy().to_string()
}

fn crashed(r: &RiderState) -> bool {
    u32_at(&r.raw_player, MODE) == 3
}

/// The touchdowns of a run: (record index, crashed, grade, code).
fn touchdowns(rs: &[&RiderState]) -> Vec<(usize, bool, u32, u32)> {
    let mut out = Vec::new();
    for i in 1..rs.len() {
        let (a, b) = (rs[i - 1], rs[i]);
        if u32_at(&a.raw_player, MODE) == 6 && a.airborne && (!b.airborne || crashed(b)) {
            out.push((i, crashed(b), u32_at(&b.raw_player, GRADE), u32_at(&b.raw_player, CODE)));
        }
    }
    out
}

fn slide(game: &Path, snap: &str, log: &str) {
    let (beach, v) = load(snap);
    let sf = s_frame(log);
    let (mut n, mut same_rec, mut same_outcome, mut same_grade, mut missing) = (0, 0, 0, 0, 0);
    for (name, s, e) in trials(log, v.len()) {
        let Some((s, eng)) = run(game, &beach, &v, s, e, sf.as_ref()) else {
            println!("{name}: no session");
            continue;
        };
        println!("{name}: seeded at record {s}");
        let rec: Vec<&RiderState> = v[s..e].iter().filter_map(|f| f.as_ref().map(|f| &f.rider)).collect();
        if rec.len() != e - s {
            continue;
        }
        let rt = touchdowns(&rec);
        let et = touchdowns(&eng.iter().collect::<Vec<_>>());
        for (k, r) in rt.iter().enumerate() {
            n += 1;
            let Some(x) = et.get(k) else {
                missing += 1;
                println!("{name} touchdown {k} rec {}: engine none (recorded crash {})", s + r.0, r.1);
                continue;
            };
            same_rec += usize::from(x.0 == r.0);
            same_outcome += usize::from(x.1 == r.1);
            same_grade += usize::from(x.1 == r.1 && (x.1 || x.2 == r.2));
            println!(
                "{name} touchdown {k}: rec {} vs engine {}, crash {} vs {}, grade {:#x} vs {:#x}, code {} vs {}",
                s + r.0,
                s + x.0,
                r.1,
                x.1,
                r.2,
                x.2,
                r.3,
                x.3
            );
        }
    }
    println!(
        "SUMMARY slide {}: recorded touchdowns {n}; engine same record {same_rec}, same outcome {same_outcome}, same outcome+grade {same_grade}, none {missing}",
        short(snap)
    );
}

fn contact(game: &Path, snap: &str, frame: u32, row: Option<u32>) {
    let (beach, v) = load(snap);
    let i = v
        .iter()
        .position(|f| f.as_ref().is_some_and(|f| f.frame == frame))
        .expect("frame");
    let (a, b) = (v[i].as_ref().unwrap(), v[i + 1].as_ref().unwrap());
    // `row` overrides the record's wave-row word (AIRFIX.md (e): the
    // restore left the word at 0 with row 1's tables loaded).
    let rw = row.unwrap_or(u32_at(&b.wave.raw, 32));
    let setup = WaveSetup::load(game, &beach, rw).expect("setup");
    let w = World {
        setup: Some(&setup),
        wave: &b.wave,
        oracle: Some(&b.rider),
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    let (n, _) = step_with_timers(&a.rider, &b.inputs, b.h, &w);
    let (pe, pg) = (&n.raw_player, &b.rider.raw_player);
    let r2 = |r: &RiderState| v_at(&r.raw_body, 0x4c);
    let he = n.body_pos[1] + 0.2 * r2(&n)[1] - f32_at(pe, QUERY_POINT + 4);
    println!("frame {frame} state {:#x} -> engine {:#x} airborne {}, record {:#x} airborne {}", a.rider.state, n.state, n.airborne, b.rider.state, b.rider.airborne);
    println!("engine solved {:?} body {:?} height {he:.6}", v_at(pe, QUERY_POINT), n.body_pos);
    println!("record solved {:?} body {:?}", v_at(pg, QUERY_POINT), b.rider.body_pos);
    println!("record N body {:?} mom {:?}", a.rider.body_pos, a.rider.momentum);
    for (who, r) in [("engine", pe), ("record", pg), ("record N", &a.rider.raw_player)] {
        println!(
            "{who}: zone {:#x} normal {:?} surface_point {:?} ok {} {} crash code {}",
            u32_at(r, 0xdb4),
            v_at(r, 0xd60),
            v_at(r, 0xdf4),
            r[0xcf8],
            r[0xcf9],
            u32_at(r, CODE)
        );
    }
    let free = ksps_formats::engine::query(&setup, &b.wave, v_at(pe, QUERY_POINT));
    println!("cold query at the engine's solved point: {:?}", free);
    println!(
        "SUMMARY contact {} frame {frame} row {rw}: engine height {he:.6} (contact < 0.05), engine solved.y {:.6}, record solved.y {:.6}",
        short(snap),
        f32_at(pe, QUERY_POINT + 4),
        f32_at(pg, QUERY_POINT + 4)
    );
}

/// (e): the engine's cold query at each record's own solved point against
/// the record's `surface_point` (same x, z; the game's query outputs of
/// that frame, with that frame's wave). Errors in y, by x band.
fn surface(game: &Path, snap: &str) {
    let (beach, v) = load(snap);
    let mut setups: BTreeMap<u32, WaveSetup> = BTreeMap::new();
    let mut bands: BTreeMap<i32, (usize, usize, f32)> = BTreeMap::new();
    for f in v.iter().flatten() {
        if f.wave.extra.is_none() || f.rider.raw_player[0xcf9] == 0 {
            continue;
        }
        let rw = u32_at(&f.wave.raw, 32);
        let setup = setups.entry(rw).or_insert_with(|| WaveSetup::load(game, &beach, rw).unwrap());
        let pr = &f.rider.raw_player;
        let sp = v_at(pr, 0xdf4);
        let hit = ksps_formats::engine::query(setup, &f.wave, v_at(pr, QUERY_POINT));
        if (hit.surface_point[0] - sp[0]).abs() > 1e-4 || (hit.surface_point[2] - sp[2]).abs() > 1e-4 {
            continue;
        }
        let d = (hit.surface_point[1] - sp[1]).abs();
        let e = bands.entry((sp[0] / 2.0).floor() as i32 * 2).or_default();
        e.0 += 1;
        e.1 += usize::from(d > 0.01);
        e.2 = e.2.max(d);
        if d > 0.01 {
            println!("frame {} state {:#x} x {:.3} z {:.3}: engine y {:.4} record y {:.4}", f.frame, f.rider.state, sp[0], sp[2], hit.surface_point[1], sp[1]);
        }
    }
    for (x, (n, bad, mx)) in &bands {
        println!("SUMMARY surface {} x in [{x}, {}): {n} records, {bad} off by > 0.01, max {mx:.4}", short(snap), x + 2);
    }
}

/// (b): one step from record N into a first `0x12` record (N not `0x12`):
/// the engine's rotation axis `P+0x1880` against record N+1's, split by
/// whether record N+1's axis is zero. Seeded from N (not a free run).
fn axis(game: &Path, snaps: &[String]) {
    let mut t: BTreeMap<(bool, bool, bool), usize> = BTreeMap::new();
    for snap in snaps {
        let (beach, v) = load(snap);
        let mut setups: BTreeMap<u32, Option<WaveSetup>> = BTreeMap::new();
        for i in 1..v.len() {
            let (Some(a), Some(b)) = (&v[i - 1], &v[i]) else { continue };
            if b.rider.state != 0x12 || a.rider.state == 0x12 || b.frame != a.frame + 1 || b.flags & 8 != 0 {
                continue;
            }
            let rw = u32_at(&b.wave.raw, 32);
            let Some(setup) = setups.entry(rw).or_insert_with(|| WaveSetup::load(game, &beach, rw).ok()).as_ref() else { continue };
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let (n, _) = step_with_timers(&a.rider, &b.inputs, b.h, &w);
            if n.state != 0x12 {
                continue;
            }
            let (ae, ar) = (v_at(&n.raw_player, 0x1880), v_at(&b.rider.raw_player, 0x1880));
            let zero = ar == [0.0; 3];
            let same = ae.iter().zip(ar.iter()).all(|(x, y)| (x - y).abs() < 1e-5);
            let yaw = b.rider.raw_player[ROT_ACTIVE] != 0 && u32_at(&b.rider.raw_player, ROT_TYPE) == 4;
            *t.entry((yaw, zero, same)).or_default() += 1;
        }
    }
    for ((yaw, zero, same), n) in t {
        println!("SUMMARY axis first 0x12 pass: auto-yaw {yaw}, record axis zero {zero}, engine axis equal {same}: {n}");
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let game = Path::new(&a[1]);
    match a[0].as_str() {
        "spin" => spin(game, &a[2], &a[3]),
        "slide" => slide(game, &a[2], &a[3]),
        "seedable" => {
            let (beach, v) = load(&a[2]);
            let lim: usize = a.get(3).map(|x| x.parse().unwrap()).unwrap_or(v.len());
            for (i, f) in v.iter().enumerate().take(lim) {
                if let Some(f) = f {
                    let r = Session::from_frame(game, &beach, f, f.timers.clone(), 1);
                    println!("record {i} frame {} flags {} state {:#x}: {}", f.frame, f.flags, f.rider.state, match r { Ok(_) => "ok".to_string(), Err(e) => format!("{e:?}") });
                }
            }
        }
        "surface" => surface(game, &a[2]),
        "axis" => axis(game, &a[2..]),
        "rows" => {
            // Which wave row's tables reproduce the record's surface point.
            let (beach, v) = load(&a[2]);
            let mut hits: BTreeMap<(u32, u32), usize> = BTreeMap::new();
            for f in v.iter().flatten().step_by(25) {
                let pr = &f.rider.raw_player;
                if f.wave.extra.is_none() || pr[0xcf9] == 0 {
                    continue;
                }
                let sp = v_at(pr, 0xdf4);
                let rw = u32_at(&f.wave.raw, 32);
                for row in 0..8u32 {
                    let Ok(setup) = WaveSetup::load(game, &beach, row) else { continue };
                    let hit = ksps_formats::engine::query(&setup, &f.wave, v_at(pr, QUERY_POINT));
                    if (hit.surface_point[1] - sp[1]).abs() < 1e-4 && (hit.surface_point[0] - sp[0]).abs() < 1e-4 {
                        *hits.entry((rw, row)).or_default() += 1;
                    }
                }
            }
            for ((rw, row), n) in hits {
                println!("SUMMARY rows {}: recorded row word {rw}, tables of row {row} reproduce {n}", short(&a[2]));
            }
        }
        "contact" => contact(game, &a[2], a[3].parse().unwrap(), a.get(4).map(|x| x.parse().unwrap())),
        _ => panic!("usage: airfix spin|slide|contact GAME ..."),
    }
}
