//! Does the wave carry the rider? Measured against the shipped demos.
//!
//! The engine does not integrate the rider's position. `FUN_004b50e0` solves
//! for the closest point on the wave and **assigns** the body that point, so
//! the rider is placed on a surface that is itself travelling at the beach's
//! `SpeedZ` and `SpeedX`. If that is the dominant term, a rider's speed should
//! be close to the wave's speed most of the time, and the three demos should
//! each sit near their own beach's number rather than near each other's.
//!
//! That is a test the wave table had no hand in producing: `SpeedZ` comes from
//! `WAVEDATA.DAT` and the speeds come from the recordings.
//!
//! Usage: `cargo run --example wavecarry -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::{replay, st2, wavedata, wavemode};

/// Seconds between rider samples, at the engine's 60 Hz tick.
const SAMPLE_SECONDS: f32 = replay::SAMPLE_EVERY as f32 / 60.0;

/// The jump that makes the engine snap rather than interpolate, on any axis.
/// The same test `FUN_004eb420` makes.
const TELEPORT: f32 = 10.0;

/// The demos, and the beach each was recorded on.
const DEMOS: [(&str, &str); 3] = [
    ("REPLAY0.RPL", "MUNDAKA2"),
    ("REPLAY4.RPL", "PIPELINE"),
    ("REPLAY8.RPL", "BELLS"),
];

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[i]
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let root = Path::new(&root);

    // Every wave record in the shipped stashes, by name.
    let mut waves: Vec<(String, wavedata::Record)> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if !p
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("st2"))
            {
                continue;
            }
            let Ok(bytes) = fs::read(&p) else { continue };
            let Ok(stash) = st2::Stash::parse(&bytes) else {
                continue;
            };
            for entry in &stash.entries {
                let Ok(name) = entry.name() else { continue };
                if !name.to_ascii_uppercase().ends_with("WAVEDATA.DAT") {
                    continue;
                }
                let Ok(payload) = stash.payload(entry) else {
                    continue;
                };
                let Ok(table) = wavedata::parse(payload) else {
                    continue;
                };
                for r in table {
                    waves.push((r.name.to_ascii_uppercase(), r));
                }
            }
        }
    }
    if waves.is_empty() {
        eprintln!("no WAVEDATA.DAT found under {}", root.display());
        return;
    }

    println!(
        "{:<14} {:>8} {:>8} {:>8}   {:>8} {:>8} {:>8} {:>8}",
        "demo", "SpeedZ", "SpeedX", "|wave|", "p10", "p50", "p90", "max"
    );

    let mut rows = Vec::new();
    for (file, beach) in DEMOS {
        let path = root.join("DEMOS").join(file);
        let Ok(bytes) = fs::read(&path) else {
            eprintln!("missing {}", path.display());
            continue;
        };
        let Ok(demo) = replay::parse(&bytes) else {
            eprintln!("could not parse {file}");
            continue;
        };

        let Some((_, record)) = waves.iter().find(|(n, _)| n == beach) else {
            eprintln!("no wave record for {beach}");
            continue;
        };
        let Some(v) = wavemode::WaveVelocity::from_record(record) else {
            eprintln!("no velocity for {beach}");
            continue;
        };
        // The wave's own speed, at the fully built phase the rider rides.
        let (vx, vz) = (v.speed_x, v.speed_z);
        let wave = (vx * vx + vz * vz).sqrt();

        // The rider's speed, from the recorded momentum at unit mass.
        let mut speeds: Vec<f32> = demo
            .samples
            .iter()
            .map(|s| {
                let m = s.momentum;
                (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt()
            })
            .collect();
        speeds.sort_by(|a, b| a.partial_cmp(b).unwrap());

        println!(
            "{:<14} {:>8.1} {:>8.1} {:>8.1}   {:>8.1} {:>8.1} {:>8.1} {:>8.1}",
            beach,
            vx,
            vz,
            wave,
            percentile(&speeds, 0.10),
            percentile(&speeds, 0.50),
            percentile(&speeds, 0.90),
            speeds[speeds.len() - 1],
        );
        // The shape of the ride: how far the rider ranges, against how far
        // they actually travel. A traverse would make these similar; an
        // oscillation makes the path far longer than the box.
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for s in &demo.samples {
            for k in 0..3 {
                lo[k] = lo[k].min(s.position[k]);
                hi[k] = hi[k].max(s.position[k]);
            }
        }
        let first = demo.samples[0].position;
        let last = demo.samples[demo.samples.len() - 1].position;
        let net = ((last[0] - first[0]).powi(2) + (last[2] - first[2]).powi(2)).sqrt();
        let path: f32 = demo
            .samples
            .windows(2)
            .map(|w| {
                ((w[1].position[0] - w[0].position[0]).powi(2)
                    + (w[1].position[2] - w[0].position[2]).powi(2))
                .sqrt()
            })
            .sum();
        println!(
            "    box x {:.0}..{:.0}  y {:.0}..{:.0}  z {:.0}..{:.0}   net {:.0}  path {:.0}  path/net {:.0}x",
            lo[0], hi[0], lo[1], hi[1], lo[2], hi[2], net, path, path / net.max(0.01)
        );

        rows.push((beach, wave, vx, percentile(&speeds, 0.50)));

        // The sharp test is direction, not magnitude. If the wave carries the
        // rider, the mean momentum should lie along the wave's own velocity.
        //
        // Averaged over the whole file this cancels to nothing, because a
        // seventy-second demo is many waves and the engine snaps the rider
        // back between them -- the same >10-unit teleport the interpolator
        // tests for. So the average is taken within continuous segments and
        // then over segments, weighted by length.
        let mut segments: Vec<Vec<[f32; 3]>> = vec![Vec::new()];
        for w in demo.samples.windows(2) {
            let jump = (0..3)
                .map(|k| (w[1].position[k] - w[0].position[k]).abs())
                .fold(0.0f32, f32::max);
            if jump > TELEPORT {
                segments.push(Vec::new());
            }
            segments.last_mut().unwrap().push(w[1].momentum);
        }
        let long: Vec<&Vec<[f32; 3]>> = segments.iter().filter(|s| s.len() >= 20).collect();
        let total: f32 = long.iter().map(|s| s.len() as f32).sum();
        let mut mean = [0.0f32; 3];
        for s in &long {
            for m in s.iter() {
                for k in 0..3 {
                    mean[k] += m[k] / total;
                }
            }
        }
        println!(
            "    {} segments, {} of them 20+ samples, {:.0} samples used",
            segments.len(),
            long.len(),
            total
        );
        let mean_len = (mean[0] * mean[0] + mean[1] * mean[1] + mean[2] * mean[2]).sqrt();
        // The wave travels in x and z; y is the face.
        let w = [vz, 0.0, vx];
        let w_len = (w[0] * w[0] + w[2] * w[2]).sqrt();
        let dot = (mean[0] * w[0] + mean[2] * w[2]) / (mean_len * w_len).max(1e-6);
        println!(
            "    mean momentum ({:+.1}, {:+.1}, {:+.1}) |{:.1}|   wave ({:+.1}, _, {:+.1}) |{:.1}|   cos {:+.2}",
            mean[0], mean[1], mean[2], mean_len, w[0], w[2], w_len, dot
        );
    }

    println!();
    println!("ratio of the rider's median speed to the wave's:");
    for (beach, wave, vx, p50) in &rows {
        println!(
            "  {:<14} to |wave| {:.2}   to SpeedZ alone {:.2}",
            beach,
            p50 / wave,
            p50 / vx.abs()
        );
    }
    println!();
    println!("If the wave carrying the rider were the dominant term, these");
    println!("ratios would cluster near 1 and track each beach separately.");
    type Row<'a> = (&'a str, f32, f32, f32);
    let spread = |f: &dyn Fn(&Row) -> f32| {
        let v: Vec<f32> = rows.iter().map(f).collect();
        let m = v.iter().sum::<f32>() / v.len() as f32;
        (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt())
    };
    let (m, sd) = spread(&|r| r.3 / r.1);
    println!("  mean {m:.2} +- {sd:.2} against |wave|");
    let (m, sd) = spread(&|r| r.3 / r.2.abs());
    println!("  mean {m:.2} +- {sd:.2} against SpeedZ");
    let _ = SAMPLE_SECONDS;
}
