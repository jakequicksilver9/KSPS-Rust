//! How long the rebuilt rider stays with the real one, free running.
//!
//! `freerun <snap>... --game <dir> [--out captures/compare/freerun.md]`
//!
//! Each run starts at a record in state `0x4a` and goes on through consecutive
//! records that stay in the four ported states. The rebuild is seeded from the
//! first record and then carries its own prediction forward, driven by each
//! next record's inputs, `h` and wave globals. Reports the time until the body
//! position parts from the real one by 0.01, 0.1, 1 and 5 units, or the run
//! ends. Files without a `wave2` region cannot run the ported query and are
//! skipped.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use ksp_formats::engine::freerun::{Run, THRESHOLDS, free_runs, percentile};
use ksp_formats::engine::{WaveSetup, World, frame_from, step};
use ksp_formats::snapshot;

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
        eprintln!("usage: freerun <snap>... --game <dir> [--out freerun.md]");
        std::process::exit(2);
    };
    if !game.exists() {
        eprintln!("no game install at {}", game.display());
        std::process::exit(1);
    }

    let mut setups: HashMap<(String, u32), Option<WaveSetup>> = HashMap::new();
    let mut rows: Vec<(String, String, Vec<Run>)> = Vec::new();
    let mut skipped: Vec<(String, String)> = Vec::new();
    for f in &files {
        let (header, records) = match snapshot::open(Path::new(f)) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        };
        let beach = header.beach.to_ascii_uppercase();
        if !header.regions.iter().any(|r| r.name == "wave2") {
            eprintln!("{f}: no wave2 region, skipped");
            skipped.push((f.clone(), "no `wave2` region".into()));
            continue;
        }
        let frames = records.map(|r| frame_from(&header, &r));
        let runs = free_runs(frames, |pred, prev, next| {
            let rw = u32::from_le_bytes(next.wave.raw[32..36].try_into().unwrap());
            let setup = setups
                .entry((beach.clone(), rw))
                .or_insert_with(|| match WaveSetup::load(&game, &beach, rw) {
                    Ok(s) => Some(s),
                    Err(e) => {
                        eprintln!("cannot load {beach} wave {rw}: {e}");
                        None
                    }
                })
                .as_ref()?;
            next.wave.extra.as_ref()?;
            let world = World {
                setup: Some(setup),
                wave: &next.wave,
                oracle: None,
                prev_buttons: prev.inputs.buttons,
                prev_wave: Some(&prev.wave),
                timers: None,
            };
            Some(step(pred, &next.inputs, next.h, &world))
        });
        eprintln!("{f}: {beach}: {} runs", runs.len());
        rows.push((f.clone(), beach, runs));
    }

    let mut md = String::from("# Free run\n\n");
    md.push_str(
        "Time (s) until the rebuild's body position parts from the real one by each distance. \
         Runs that never part count at their length (a lower bound), so a median marked with `>` \
         is censored; `n` is how many runs reached the distance.\n\n",
    );
    md.push_str("| file | beach | runs | length p50 (s) |");
    for t in THRESHOLDS {
        let _ = write!(md, " parts by {t}: n, p50 [p10, p90] |");
    }
    md.push_str("\n|---|---|---|---|---|---|---|---|\n");
    let mut ends: BTreeMap<String, usize> = BTreeMap::new();
    let mut all: Vec<Run> = Vec::new();
    for (f, beach, runs) in &rows {
        let _ = writeln!(md, "{}", row(f, beach, runs));
        for r in runs {
            *ends.entry(format!("{:?}", r.end)).or_default() += 1;
        }
        all.extend(runs.iter().cloned());
    }
    if rows.len() > 1 {
        let _ = writeln!(md, "{}", row("all files", "", &all));
    }
    md.push_str(
        "| yardstick: the real game against itself, coast (PROBES.md) | Sebastian | 2 | 20 | 1: 11.27 | 1: 11.27 | 1: 11.27 | 1: 11.27 |\n\
         | yardstick: steered | Sebastian | 2 | 20 | 1: 17.82 | 1: 17.82 | 1: 17.82 | 1: 17.82 |\n",
    );
    md.push_str("\n## What ends runs\n\n");
    for (k, n) in &ends {
        let _ = writeln!(
            md,
            "- {k}: {n} ({})",
            match k.as_str() {
                "Recording" => "recording ended",
                "Gap" => "skipped pair: frame gap, paused, demo, written or teleport",
                "RealLeft" => "the real rider left 0x4a/0x1c/0x3d/0x32",
                "RebuildLeft" => "the rebuilt rider left the ported states",
                _ => "the step could not run",
            }
        );
    }
    if !skipped.is_empty() {
        md.push_str("\n## Skipped files\n\n");
        for (f, why) in &skipped {
            let _ = writeln!(md, "- `{f}`: {why} (free run needs the ported query)");
        }
    }
    match out {
        Some(p) => {
            if let Err(e) = std::fs::write(&p, &md) {
                eprintln!("{p}: {e}");
                std::process::exit(1);
            }
            eprintln!("wrote {p}");
        }
        None => print!("{md}"),
    }
}

fn sorted(v: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut v: Vec<f32> = v.collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v
}

fn row(file: &str, beach: &str, runs: &[Run]) -> String {
    let len = sorted(runs.iter().map(|r| r.length));
    let mut s = format!(
        "| `{file}` | {beach} | {} | {} |",
        runs.len(),
        percentile(&len, 0.5).map_or("-".into(), |v| format!("{v:.2}"))
    );
    for i in 0..THRESHOLDS.len() {
        let n = runs.iter().filter(|r| r.parted[i].is_some()).count();
        let v = sorted(runs.iter().map(|r| r.parted[i].unwrap_or(r.length)));
        let f = |q| percentile(&v, q).map_or("-".into(), |x| format!("{x:.2}"));
        let cens = if n * 2 < runs.len() { ">" } else { "" };
        let _ = write!(s, " {n}: {cens}{} [{}, {}] |", f(0.5), f(0.1), f(0.9));
    }
    s
}
