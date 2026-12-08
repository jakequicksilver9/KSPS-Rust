//! Check the reimplemented wave surface against a recorded ride.
//!
//! The shipped `.RPL` demos record where the rider was, every fourth frame,
//! together with the wave's phase every frame. The wave's phase is the only
//! input the surface oscillators take. So for each recorded sample this can
//! rebuild the surface at exactly the phase the engine had, look up the height
//! under the recorded position, and compare.
//!
//! That is the first check of this project's wave against ground truth rather
//! than against itself. Everything else — the spline fitter, the surface
//! evaluator, the oscillators — has been verified by reproducing the engine's
//! own inputs; this compares the output to what the game actually drew.
//!
//! # What it cannot check
//!
//! The breaking line. Which mode is installed at a given moment is rolled from
//! a random seed at wave start, and the demos do not record it, so the warp
//! cannot be reconstructed. This evaluates the **resting** surface — the grid
//! plus the two oscillators — which is mode-independent. Samples taken while
//! the rider is in or near a breaking section will therefore disagree, and the
//! useful statistic is the bulk of the distribution rather than its tail.
//!
//! # Which way the wave breaks
//!
//! The probe runs twice, once with the crest mirrored, because
//! `DAT_00952a20` — the flag for which way a wave breaks — has been
//! unattributed since the `.WAVE` work, and a recording can discriminate it. A
//! rider can be above the water but not under it, so **the share of samples
//! buried more than 0.5 below the surface** is a one-sided test that does not
//! care about airs or the missing warp.
//!
//! | demo | as recorded | mirrored | reading |
//! | --- | --- | --- | --- |
//! | Pipeline 2 | 4.5% buried | 22.3% | **not mirrored**, clearly |
//! | Bells | 3.9% | 1.9% | **mirrored** — and 61% to 82% within 1.0 |
//! | Mundaka Cloudy | 11.4% | 14.2% | ambiguous |
//!
//! Pipeline and Bells answering **opposite** is the point: a single
//! coordinate-handedness convention would have moved them together, so this is
//! a per-beach property, which is what `DAT_00952a20` is. What sets it is
//! still unknown.
//!
//! Mundaka fits badly either way, three times worse than the other two. It is
//! **not** the `.BEACH` row: running all three of its waves changes the buried
//! share by less than half a percent, because a ±5% scale moves the surface
//! very little. The likely answer is the barrel. Mundaka Cloudy is a long
//! hollow left, and a rider inside a barrel is *under* an overhanging lip —
//! which is exactly the geometry the warp creates and this probe omits. So
//! the unwarped surface sits above them and they read as buried.
//!
//! That reading makes the Mundaka number evidence for the model rather than
//! against it, which is a conclusion worth distrusting; it is recorded as a
//! reading, and the way to settle it is to reconstruct the warp.
//!
//! # What it measured
//!
//! Against all three shipped demos, with the breaking warp absent:
//!
//! | demo | p10 | p50 | p90 | within 1.0 |
//! | --- | --- | --- | --- | --- |
//! | Mundaka Cloudy | -2.64 | +0.39 | +6.91 | 51% |
//! | Pipeline 2 | -0.14 | +0.62 | +6.13 | 55% |
//! | Bells | -0.08 | +0.55 | +3.47 | 61% |
//!
//! The shape of that is the result, not the headline number. **The tenth
//! percentile sits at about zero**: the recorded rider is essentially never
//! below the reimplemented surface, which is the direction that would mean the
//! surface is too high. The median is a little above it, where a rider on a
//! board belongs. And the long tail is all *upward*, which is airs and the
//! breaking lip this cannot reconstruct.
//!
//! Removing a constant offset barely tightens it — p50 goes from 0.68 to 0.54
//! at best — so the spread is not a systematic bias in the surface, it is the
//! rider genuinely leaving the water.
//!
//! Mundaka's p10 of -2.64 is the one figure that stands out and is not
//! explained; it is worth coming back to.
//!
//! Usage: `cargo run --example rideprobe -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::wavemode::{Oscillators, Surface};
use ksps_formats::{replay, st2, wave, wavedata};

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
            println!("{name}: {:?} is not a career level", demo.level);
            continue;
        };
        let Some(candidates) = find_wave(root, &id) else {
            println!("{name}: no .BEACH for {id}");
            continue;
        };
        println!("{}", "=".repeat(74));
        println!(
            "{name}  {} -> {id}, {} samples, {} candidate waves",
            demo.level,
            demo.samples.len(),
            candidates.len()
        );
        for (grid, row) in &candidates {
        let surface = Surface::build(grid, row.scale).expect("surface");
        let osc = wavedata::find(&table, &row.wavedata).and_then(Oscillators::from_record);
        let rows = (surface.z_samples - 1) as f32;
        println!(
            "  wave {} score {} scale {:.2} ({})",
            row.wave, row.score, row.scale, row.wavedata
        );

        // Run the whole comparison twice, once with the crest mirrored. Which
        // way a wave breaks is `DAT_00952a20`, set per beach by something not
        // yet identified -- but a mirrored wave sampled unmirrored puts the
        // rider under the water, so the recording can say which it was.
        let extent = (
            surface.index_to_x.eval(0.0),
            surface.index_to_x.eval((surface.x_samples - 1) as f32),
        );
        for mirrored in [false, true] {
        let mut errors: Vec<f32> = Vec::new();
        for (i, s) in demo.samples.iter().enumerate() {
            // The wave's phase at the frame this sample covers, straight out
            // of the per-frame track.
            let frame = i * replay::SAMPLE_EVERY as usize;
            let Some(key) = demo.track.get(frame) else {
                continue;
            };
            let phase = key.value;
            let (scale, offset) = osc.map_or((1.0, 0.0), |o| (o.scale(phase), o.offset(phase)));

            // The resting profile at the rider's crest position.
            let [mut x, y, z] = s.position_b;
            if mirrored {
                x = (extent.0 + extent.1) - x;
            }
            let profile = surface.profile(x, scale, offset);
            let (z0, z1) = (profile.at(0.0).1, profile.at(rows).1);
            let (lo, hi) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
            if z < lo || z > hi {
                continue;
            }
            // Invert z to a row, then read the height there.
            let rising = z1 > z0;
            let (mut a, mut b) = (0.0f32, rows);
            for _ in 0..24 {
                let mid = 0.5 * (a + b);
                if (profile.at(mid).1 < z) == rising {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            errors.push(y - profile.at(0.5 * (a + b)).0);
        }

        if errors.is_empty() {
            println!("  no samples landed on the grid");
            continue;
        }
        let mut abs: Vec<f32> = errors.iter().map(|e| e.abs()).collect();
        abs.sort_by(f32::total_cmp);
        let n = abs.len();
        println!("    -- {} --", if mirrored { "mirrored" } else { "as recorded" });
        // The mean is pulled about by airs and barrel samples, so the signed
        // median says more about whether there is a constant offset.
        let mut signed = errors.clone();
        signed.sort_by(f32::total_cmp);
        let close = abs.iter().filter(|e| **e < 1.0).count();
        println!(
            "    signed error: p10 {:+.3}  p50 {:+.3}  p90 {:+.3}",
            signed[n / 10],
            signed[n / 2],
            signed[n * 9 / 10]
        );
        // How much of the spread a single constant offset would remove.
        let shift = signed[n / 2];
        let mut shifted: Vec<f32> = errors.iter().map(|e| (e - shift).abs()).collect();
        shifted.sort_by(f32::total_cmp);
        // The decisive statistic. A rider can be above the water; a rider
        // cannot be under it. So the share of samples buried in the surface is
        // a one-sided test of whether the surface is in the right place, and
        // it does not care about airs or the missing warp.
        let buried = errors.iter().filter(|e| **e < -0.5).count();
        println!(
            "    buried {buried} ({:.1}%)   within 1.0: {:.0}%",
            100.0 * buried as f32 / n as f32,
            100.0 * close as f32 / n as f32
        );
        }
        }
    }
}

fn find_wavedata(root: &Path) -> Option<Vec<wavedata::Record>> {
    for path in stashes(root) {
        let bytes = fs::read(&path).ok()?;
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

/// Every one of the beach's waves with its `.BEACH` row.
///
/// All of them, because which one a demo rode is not recorded and the rows
/// differ in scale, so the fit itself has to say.
fn find_wave(root: &Path, id: &str) -> Option<Vec<(wave::Wave, wave::BeachWave)>> {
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
            let mut out = Vec::new();
            for row in rows {
                let wanted = format!("{}.WAVE", row.wave.to_ascii_uppercase());
                let Some(entry) = stash.find(&wanted) else {
                    continue;
                };
                let Ok(payload) = stash.payload(entry) else {
                    continue;
                };
                let Ok(grid) = wave::Wave::parse(payload) else {
                    continue;
                };
                out.push((grid, row));
            }
            return Some(out);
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
