//! Can a recorded ride tell which way the wave was breaking?
//!
//! [`rideprobe`](../rideprobe/index.html) compares the recorded rider against
//! the **resting** surface, because which break mode was installed at a given
//! moment is rolled from a random seed at wave start and the demos do not
//! record it. That leaves its largest error source deliberately unmodelled.
//!
//! This asks the question the other way round. For each recorded sample, try
//! every mode and every stage of the break machine, and keep the one that puts
//! the rider closest to the water. If the reimplemented warp is right, the
//! winner should be **temporally coherent** — long runs of one mode, changing
//! at a few moments — because that is what the engine's own schedule looks
//! like. If the warp is wrong, or if the rider's height simply does not
//! constrain the mode, the winner will jitter frame to frame.
//!
//! That is a real test with a real way to fail, and it needs no new evidence
//! from the binary: a jittering winner would say the warp cannot be recovered
//! this way, which is worth knowing before building anything on it.
//!
//! # What it found
//!
//! **The warp is what was missing, and adding it collapses the error.**
//!
//! | demo | buried, resting | buried, best warp | p50, resting | p50, best |
//! | --- | --- | --- | --- | --- |
//! | Mundaka Cloudy | 11.4% | **0.3%** | 0.95 | 0.25 |
//! | Pipeline 2 | 4.5% | **1.7%** | 0.72 | 0.18 |
//! | Bells | 1.9% | **0.6%** | 0.21 | 0.08 |
//!
//! Mundaka is the case that matters. `rideprobe` recorded it as fitting three
//! times worse than the others and guessed the barrel: a rider inside one is
//! under an overhanging lip, which is geometry only the warp creates. With the
//! warp available its buried share falls from 11.4% to **0.3%** — the best of
//! the three. That was a prediction made before this was written, and it held.
//!
//! # Can the mode be recovered this way? Partly.
//!
//! The winner holds still far more than chance would: it changes on 25–33% of
//! steps where a random pick from seven would change on about 86%, and the
//! longest unbroken runs are around 50 samples, which is more than three
//! seconds of one mode. That is real signal, and it is the control — no second
//! model is needed to compare against, because a warp carrying no information
//! could not beat a coin flip.
//!
//! But **about half of all runs are a single sample**, so the schedule cannot
//! be read off cleanly. The likely reason is that away from the breaking
//! section several modes produce nearly the same surface under the rider, so
//! the choice between them is arbitrary there. Recovering which mode was
//! installed would need something that discriminates where the rider is *not*.
//!
//! Tongue and BigTongue together take 63% to 70% of the wins, which is at
//! least consistent: those are the modes carrying the deliberate fold in their
//! second table — the barrel — and a surfer spends much of a ride in or beside
//! it. Consistent is not the same as confirmed.
//!
//! Usage: `cargo run --example warpprobe -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::breakfile::{Mode, MODE_NAMES};
use ksps_formats::wavemode::{ModeCurve, Oscillators, Ripple, Stage, Surface, WavePhase};
use ksps_formats::{replay, st2, wave, wavedata};

/// Every mode, plus "no break at all", which is the resting surface.
const MODES: [Option<Mode>; 7] = [
    None,
    Some(Mode::Rush),
    Some(Mode::BigRush),
    Some(Mode::Surge),
    Some(Mode::BigSurge),
    Some(Mode::Tongue),
    Some(Mode::BigTongue),
];

fn label(m: Option<Mode>) -> &'static str {
    match m {
        None => "resting",
        Some(mode) => MODE_NAMES[mode as usize],
    }
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let root = Path::new(&root);
    let career = career_names(root);
    let table = find_wavedata(root).expect("WAVEDATA.DAT");

    let dir = root.join("DEMOS");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("DEMOS")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
        .collect();
    paths.sort();

    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = fs::read(&path).expect("read replay");
        let demo = replay::parse(&bytes).expect(&name);
        let Some(id) = career
            .iter()
            .find(|(display, _)| display.eq_ignore_ascii_case(&demo.level))
            .map(|(_, id)| id.to_ascii_uppercase().replace(' ', ""))
        else {
            continue;
        };
        let Some((grid, row)) = find_wave(root, &id) else {
            continue;
        };
        let surface = Surface::build(&grid, row.scale).expect("surface");
        let osc = wavedata::find(&table, &row.wavedata).and_then(Oscillators::from_record);
        let ripple = Ripple::build(&surface.index_to_x);
        let rows = (surface.z_samples - 1) as f32;
        let curves: Vec<Option<ModeCurve>> = MODES
            .iter()
            .map(|m| m.and_then(|mode| ModeCurve::build(&grid, mode)))
            .collect();
        // Bells reads as mirrored and Pipeline as not; see rideprobe. Try the
        // better one for each rather than guessing a single convention.
        let mirrored = id == "BELLS";
        let extent = (
            surface.index_to_x.eval(0.0),
            surface.index_to_x.eval((surface.x_samples - 1) as f32),
        );

        println!("{}", "=".repeat(74));
        println!(
            "{name}  {} -> {id}  ({} samples, mirrored {mirrored})",
            demo.level,
            demo.samples.len()
        );

        let mut winners: Vec<(usize, u32)> = Vec::new();
        let mut best_errs: Vec<f32> = Vec::new();
        let mut resting_errs: Vec<f32> = Vec::new();
        for (i, s) in demo.samples.iter().enumerate() {
            let frame = i * replay::SAMPLE_EVERY as usize;
            let Some(key) = demo.track.get(frame) else {
                continue;
            };
            let phase = key.value;
            let (scale, offset) = osc.map_or((1.0, 0.0), |o| (o.scale(phase), o.offset(phase)));
            let [mut x, y, z] = s.position_b;
            if mirrored {
                x = (extent.0 + extent.1) - x;
            }

            let mut best: Option<(f32, usize, u32)> = None;
            let mut resting = None;
            for (mi, curve) in curves.iter().enumerate() {
                // Stage 0 is "between breaks"; the rest are the machine's.
                let stages: &[u32] = if curve.is_none() { &[0] } else { &[1, 2, 3, 4, 5] };
                for &stage in stages {
                    let line = match curve {
                        Some(c) => c.breaking_line_rippled(
                            x,
                            Stage {
                                stage,
                                k: 0.5,
                            },
                            mirrored,
                            WavePhase::STANDING,
                            ripple.as_ref(),
                            phase,
                        ),
                        None => x,
                    };
                    let profile = surface.profile(line, scale, offset);
                    let (z0, z1) = (profile.at(0.0).1, profile.at(rows).1);
                    let (lo, hi) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
                    if z < lo || z > hi {
                        continue;
                    }
                    let rising = z1 > z0;
                    let (mut a, mut b) = (0.0f32, rows);
                    for _ in 0..20 {
                        let mid = 0.5 * (a + b);
                        if (profile.at(mid).1 < z) == rising {
                            a = mid;
                        } else {
                            b = mid;
                        }
                    }
                    let err = y - profile.at(0.5 * (a + b)).0;
                    if curve.is_none() {
                        resting = Some(err);
                    }
                    if best.is_none_or(|(b, _, _)| err.abs() < b.abs()) {
                        best = Some((err, mi, stage));
                    }
                }
            }
            if let Some((err, mi, stage)) = best {
                winners.push((mi, stage));
                best_errs.push(err);
            }
            if let Some(e) = resting {
                resting_errs.push(e);
            }
        }

        if winners.is_empty() {
            println!("  no samples usable");
            continue;
        }
        let n = winners.len();
        report("best of every mode and stage", &best_errs);
        report("resting surface only", &resting_errs);

        // The real question: does the winner hold still?
        let switches = winners.windows(2).filter(|w| w[0].0 != w[1].0).count();
        println!(
            "  winning mode changes {switches} times in {n} samples ({:.0}% of steps)",
            100.0 * switches as f32 / (n - 1) as f32
        );
        let mut counts = [0usize; MODES.len()];
        for (mi, _) in &winners {
            counts[*mi] += 1;
        }
        let mut shares: Vec<(usize, usize)> = counts.iter().copied().enumerate().collect();
        shares.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
        let top: Vec<String> = shares
            .iter()
            .filter(|(_, c)| *c > 0)
            .map(|(mi, c)| format!("{} {:.0}%", label(MODES[*mi]), 100.0 * *c as f32 / n as f32))
            .collect();
        println!("  winners: {}", top.join(", "));
        // A coin-flip winner would change on about 6 of every 7 steps, so the
        // switching rate is the control: it needs no second model to compare
        // against, and a warp carrying no signal cannot beat it.
        println!("  (a winner chosen at random from 7 would change on ~86% of steps)");
        // Run lengths say the same thing less abstractly: a schedule looks
        // like long holds, noise looks like singletons.
        let mut runs: Vec<usize> = Vec::new();
        let mut len = 1usize;
        for w in winners.windows(2) {
            if w[0].0 == w[1].0 {
                len += 1;
            } else {
                runs.push(len);
                len = 1;
            }
        }
        runs.push(len);
        runs.sort_unstable();
        let singles = runs.iter().filter(|r| **r == 1).count();
        println!(
            "  runs of one mode: longest {}, median {}, {:.0}% are single samples",
            runs[runs.len() - 1],
            runs[runs.len() / 2],
            100.0 * singles as f32 / runs.len() as f32
        );
    }
}

fn report(what: &str, errs: &[f32]) {
    if errs.is_empty() {
        return;
    }
    let mut abs: Vec<f32> = errs.iter().map(|e| e.abs()).collect();
    abs.sort_by(f32::total_cmp);
    let n = abs.len();
    let buried = errs.iter().filter(|e| **e < -0.5).count();
    println!(
        "  {what:<28} p50 {:.3}  p90 {:.3}  buried {:.1}%",
        abs[n / 2],
        abs[n * 9 / 10],
        100.0 * buried as f32 / n as f32
    );
}

fn find_wavedata(root: &Path) -> Option<Vec<wavedata::Record>> {
    for path in stashes(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            if e.name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("WAVEDATA.DAT"))
            {
                return wavedata::parse(stash.payload(e).ok()?).ok();
            }
        }
    }
    None
}

fn find_wave(root: &Path, id: &str) -> Option<(wave::Wave, wave::BeachWave)> {
    for path in stashes(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            let Ok(n) = e.name() else { continue };
            let upper = n.to_ascii_uppercase();
            if !upper.ends_with(".BEACH") {
                continue;
            }
            let stem = upper
                .rsplit(['\\', '/'])
                .next()
                .unwrap()
                .trim_end_matches(".BEACH")
                .replace(' ', "");
            if stem != id {
                continue;
            }
            let rows = wave::parse_beach(stash.payload(e).ok()?).ok()?;
            let row = rows
                .iter()
                .min_by(|a, b| (a.scale - 1.0).abs().total_cmp(&(b.scale - 1.0).abs()))?
                .clone();
            let wanted = format!("{}.WAVE", row.wave.to_ascii_uppercase());
            let entry = stash.find(&wanted)?;
            let grid = wave::Wave::parse(stash.payload(entry).ok()?).ok()?;
            return Some((grid, row));
        }
    }
    None
}

fn career_names(root: &Path) -> Vec<(String, String)> {
    for path in stashes(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            if !e
                .name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("CAREERDATA.DAT"))
            {
                continue;
            }
            let Ok(text) = stash.payload(e) else { continue };
            let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            let mut out = Vec::new();
            for line in String::from_utf8_lossy(&text[..end]).lines() {
                let cells: Vec<&str> = line.split(',').map(str::trim).collect();
                if cells.len() > 2 && !cells[0].is_empty() {
                    out.push((cells[1].to_string(), cells[0].to_string()));
                }
            }
            return out;
        }
    }
    Vec::new()
}

fn stashes(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}
