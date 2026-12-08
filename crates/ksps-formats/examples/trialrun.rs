//! Free-run every recorded trial from its start, recorded inputs only.
//!
//! `trialrun <snap>... --game <dir> [--out FILE]`
//!
//! A trial is a run of consecutive records (`score::consecutive`) at least
//! 10 long; the live tools' write-back of a start makes the written record
//! the first of a run. Each trial is seeded in a `Session` from its first
//! record (`Session::from_frame` with the record's `timers`) on the played
//! row's tables (`common/played_row.rs`, AIRFIX.md (e);
//! `Session::with_table_row`), then ticked with each later record's inputs
//! only: no record after the first is read. Where the seed's row word gives
//! no timeline (`from_frame` fails), the timeline takes the first row word
//! that does (the tables stay the played row's), as `face::tests::free_run`.
//! `plan6_land_seb_sm2*` starts take S's `wave2` from
//! `plan6_land_seb_jumps` record 0 when the rider and wave words are S's
//! (as `air::tests::land_trials`: the write-back restores the words, not
//! `wave2`).
//!
//! Compared per trial, engine against recording:
//! - touchdowns (a record in mode 6, airborne `0x454`, state 0xb / 0xc /
//!   0x59 / 1, whose next record is on the ground or crashed `0x54` mode 3):
//!   the k-th of each, same record, same outcome, same grade `0xd9c`
//!   (clean) or crash code `0xda0`;
//! - entries and exits of the plan-7 groups (state 1; 0x57 / 0xf; the face
//!   states): a recorded state change into or out of a group agrees when
//!   the engine makes the same change on the same record;
//! - whether the whole trial's state sequence agrees.
//!
//! Prints a markdown report (stdout or `--out`).

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use ksps_formats::engine::score::consecutive;
use ksps_formats::engine::{Frame, RiderState, Session, frame_from};
use ksps_formats::snapshot;

#[path = "common/played_row.rs"]
mod played_row;

const GROUPS: [(&str, &[u32]); 3] = [
    ("state 1", &[1]),
    ("0x57/0xf", &[0x57, 0xf]),
    (
        "face",
        &[0x14, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x35, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x42, 0x43, 0x44, 0x46, 0x5f],
    ),
];

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Every touchdown from mode 6: `(record, crash, grade or code)`.
fn touchdowns(rs: &[RiderState]) -> Vec<(usize, bool, u32)> {
    let mut out = Vec::new();
    for k in 0..rs.len().saturating_sub(1) {
        let (pa, pb) = (&rs[k].raw_player, &rs[k + 1].raw_player);
        if u32_at(pa, 0x34) != 6 || pa[0x454] == 0 || !matches!(rs[k].state, 0xb | 0xc | 0x59 | 1) {
            continue;
        }
        let crash = rs[k + 1].state == 0x54 && u32_at(pb, 0x34) == 3;
        if pb[0x454] != 0 && !crash {
            continue;
        }
        out.push((k, crash, if crash { u32_at(pb, 0xda0) } else { u32_at(pb, 0xd9c) }));
    }
    out
}

/// Every state change into or out of `g`: `(record of N+1, N, N+1)`.
fn events(states: &[u32], g: &[u32]) -> Vec<(usize, u32, u32)> {
    (1..states.len())
        .filter(|&k| states[k] != states[k - 1] && (g.contains(&states[k]) || g.contains(&states[k - 1])))
        .map(|k| (k, states[k - 1], states[k]))
        .collect()
}

#[derive(Default)]
struct Tally {
    trials: usize,
    same_seq: usize,
    td_rec: usize,
    td_eng: usize,
    td_same: usize,
    td_outcome: usize,
    td_full: usize,
    ev: [[usize; 3]; 3], // per group: recorded, matched, engine-only
    seed_repair: usize,
    no_seed: usize,
}

fn main() {
    let mut files = Vec::new();
    let mut out = None;
    let mut game: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = args.next(),
            "--game" => game = Some(args.next().expect("--game <dir>").into()),
            _ => files.push(a),
        }
    }
    let Some(game) = game.filter(|_| !files.is_empty()) else {
        eprintln!("usage: trialrun <snap>... --game <dir> [--out FILE]");
        std::process::exit(2);
    };
    let mut s_frame: Option<Option<Frame>> = None;
    let mut per_file: BTreeMap<String, Tally> = BTreeMap::new();
    let mut detail = String::new();
    for f in &files {
        let (header, records) = match snapshot::open(Path::new(f)) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        };
        let beach = header.beach.to_ascii_uppercase();
        let name = Path::new(f).file_stem().unwrap().to_string_lossy().to_string();
        let rows = played_row::played_rows(&game, &beach, Path::new(f));
        let v: Vec<Option<Frame>> = records.map(|r| frame_from(&header, &r)).collect();
        let sm2 = name.starts_with("plan6_land_seb_sm2");
        if sm2 && s_frame.is_none() {
            let p = Path::new(f).with_file_name("plan6_land_seb_jumps.snap");
            s_frame = Some(snapshot::open(&p).ok().and_then(|(h, mut r)| frame_from(&h, &r.next()?)));
        }
        // Trials: maximal consecutive runs, at least 10 records.
        let mut trials = Vec::new();
        let mut a = 0;
        while a < v.len() {
            let mut e = a + 1;
            while e < v.len()
                && matches!((&v[e - 1], &v[e]), (Some(x), Some(y)) if consecutive(x, y))
            {
                e += 1;
            }
            if v[a].is_some() && e - a >= 10 {
                trials.push((a, e));
            }
            a = e;
        }
        let t = per_file.entry(name.clone()).or_default();
        for (a, e) in trials {
            let mut f0 = v[a].clone().unwrap();
            if let Some(Some(sf)) = s_frame.as_ref().filter(|_| sm2) {
                if f0.wave.raw == sf.wave.raw && f0.rider.raw_player.get(..0x1a54) == sf.rider.raw_player.get(..0x1a54) {
                    f0.wave.extra = sf.wave.extra.clone();
                }
            }
            let row = rows.row(played_row::row_word(&f0.wave.raw)) as usize;
            let mut s = match Session::from_frame(&game, &beach, &f0, f0.timers.clone(), 1) {
                Ok(s) => s,
                Err(_) => {
                    let mut g = f0.clone();
                    match (0..8u32).find_map(|w| {
                        g.wave.raw[32..36].copy_from_slice(&w.to_le_bytes());
                        Session::from_frame(&game, &beach, &g, g.timers.clone(), 1).ok()
                    }) {
                        Some(s) => {
                            t.seed_repair += 1;
                            s
                        }
                        None => {
                            t.no_seed += 1;
                            continue;
                        }
                    }
                }
            }
            .with_table_row(row);
            let mut eng = vec![s.rider().clone()];
            for fr in &v[a + 1..e] {
                s.tick(fr.as_ref().unwrap().inputs.clone());
                eng.push(s.rider().clone());
            }
            let rec: Vec<RiderState> = v[a..e].iter().map(|x| x.as_ref().unwrap().rider.clone()).collect();
            t.trials += 1;
            let rs: Vec<u32> = rec.iter().map(|r| r.state).collect();
            let es: Vec<u32> = eng.iter().map(|r| r.state).collect();
            let same = rs == es;
            t.same_seq += same as usize;
            let (tr, te) = (touchdowns(&rec), touchdowns(&eng));
            t.td_rec += tr.len();
            t.td_eng += te.len();
            let mut notes = Vec::new();
            for (k, r) in tr.iter().enumerate() {
                let Some(x) = te.get(k) else {
                    notes.push(format!("touchdown {k} at +{} missing", r.0));
                    continue;
                };
                t.td_same += (x.0 == r.0) as usize;
                t.td_outcome += (x.0 == r.0 && x.1 == r.1) as usize;
                t.td_full += (x == r) as usize;
                if x != r {
                    notes.push(format!("touchdown {k}: engine {x:?} vs recorded {r:?}"));
                }
            }
            for (gi, (_, g)) in GROUPS.iter().enumerate() {
                let (er, ee) = (events(&rs, g), events(&es, g));
                t.ev[gi][0] += er.len();
                let m = er.iter().filter(|x| ee.contains(x)).count();
                t.ev[gi][1] += m;
                t.ev[gi][2] += ee.iter().filter(|x| !er.contains(x)).count();
                for x in er.iter().filter(|x| !ee.contains(x)) {
                    notes.push(format!("{} event +{} {:#x}->{:#x} not made", GROUPS[gi].0, x.0, x.1, x.2));
                }
            }
            if !same {
                let k = (0..rs.len()).find(|&k| rs[k] != es[k]).unwrap();
                notes.push(format!(
                    "state first differs at +{k}: engine {:#x} vs recorded {:#x} (from {:#x})",
                    es[k],
                    rs[k],
                    rs[k - 1]
                ));
            }
            if !notes.is_empty() {
                let _ = writeln!(
                    detail,
                    "- {name} trial at record {a} (frame {}, row {row}, {} records): {}",
                    v[a].as_ref().unwrap().frame,
                    e - a,
                    notes.join("; ")
                );
            }
        }
        eprintln!("{name}: {} trials; played row: {}", t.trials, rows.describe());
    }

    let mut md = String::from("# Free runs from each trial's start (recorded inputs only)\n\n");
    md.push_str(
        "| recording | trials | state sequence agrees | touchdowns rec / eng | same record | + outcome | + grade/code | \
         state 1 ev (rec/match/extra) | 0x57/0xf ev | face ev | seed repairs |\n|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    let mut tot = Tally::default();
    for (n, t) in &per_file {
        let ev = |g: usize| format!("{}/{}/{}", t.ev[g][0], t.ev[g][1], t.ev[g][2]);
        let _ = writeln!(
            md,
            "| {n} | {} | {} | {} / {} | {} | {} | {} | {} | {} | {} | {}{} |",
            t.trials,
            t.same_seq,
            t.td_rec,
            t.td_eng,
            t.td_same,
            t.td_outcome,
            t.td_full,
            ev(0),
            ev(1),
            ev(2),
            t.seed_repair,
            if t.no_seed > 0 { format!(" ({} unseedable)", t.no_seed) } else { String::new() }
        );
        tot.trials += t.trials;
        tot.same_seq += t.same_seq;
        tot.td_rec += t.td_rec;
        tot.td_eng += t.td_eng;
        tot.td_same += t.td_same;
        tot.td_outcome += t.td_outcome;
        tot.td_full += t.td_full;
        tot.seed_repair += t.seed_repair;
        tot.no_seed += t.no_seed;
        for g in 0..3 {
            for i in 0..3 {
                tot.ev[g][i] += t.ev[g][i];
            }
        }
    }
    let ev = |g: usize| format!("{}/{}/{}", tot.ev[g][0], tot.ev[g][1], tot.ev[g][2]);
    let _ = writeln!(
        md,
        "| **all** | {} | {} | {} / {} | {} | {} | {} | {} | {} | {} | {} |",
        tot.trials,
        tot.same_seq,
        tot.td_rec,
        tot.td_eng,
        tot.td_same,
        tot.td_outcome,
        tot.td_full,
        ev(0),
        ev(1),
        ev(2),
        tot.seed_repair
    );
    let _ = write!(md, "\n## Trials with a difference\n\n{detail}");
    match out {
        Some(p) => std::fs::write(&p, &md).expect("write --out"),
        None => print!("{md}"),
    }
}
