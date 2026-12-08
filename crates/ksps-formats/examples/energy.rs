//! Where a rider's speed comes from, measured against the recordings.
//!
//! The thrust is gated to one state, there is no drag and no `|v|` clamp, and
//! the only speed limit found is on one axis — so a rider who is up and
//! surfing should, on the engine's own terms, hold whatever speed he stood up
//! with. The recordings say otherwise: speed runs from a tenth percentile of 2
//! to a maximum of 30, and changes by a median of 9 to 14 units a second.
//!
//! Something accelerates him. The obvious candidate is the wave itself: drop
//! down the face and you gain, climb it and you pay. That is a claim about
//! **energy**, and it is testable without reading another instruction —
//! `½v² + gh` should hold roughly constant along a ride if it is right, and
//! the `g` that makes it hold is then a number rather than a guess.
//!
//! Usage: `cargo run --example energy -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::replay;

/// Seconds between rider samples, at the engine's 60 Hz tick.
const DT: f32 = replay::SAMPLE_EVERY as f32 / 60.0;

fn speed(m: [f32; 3]) -> f32 {
    (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt()
}

/// Pearson correlation.
fn correlate(xs: &[f32], ys: &[f32]) -> f32 {
    let n = xs.len() as f32;
    let mx = xs.iter().sum::<f32>() / n;
    let my = ys.iter().sum::<f32>() / n;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for (x, y) in xs.iter().zip(ys) {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
    }
    if sxx <= 0.0 || syy <= 0.0 {
        return 0.0;
    }
    sxy / (sxx.sqrt() * syy.sqrt())
}

/// The least-squares slope of `ys` on `xs`.
fn slope(xs: &[f32], ys: &[f32]) -> f32 {
    let n = xs.len() as f32;
    let mx = xs.iter().sum::<f32>() / n;
    let my = ys.iter().sum::<f32>() / n;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    for (x, y) in xs.iter().zip(ys) {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
    }
    if sxx <= 0.0 { 0.0 } else { sxy / sxx }
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let dir = Path::new(&root).join("DEMOS");
    let mut paths: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(e) => e
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
            .collect(),
        Err(err) => return eprintln!("{}: {err}", dir.display()),
    };
    paths.sort();

    let mut all_dh: Vec<f32> = Vec::new();
    let mut all_dke: Vec<f32> = Vec::new();

    for path in &paths {
        let Ok(bytes) = fs::read(path) else { continue };
        let Ok(demo) = replay::parse(&bytes) else { continue };
        let s = &demo.samples;
        if s.len() < 8 {
            continue;
        }

        // Height, speed, and the two rates, over consecutive samples.
        let mut dh: Vec<f32> = Vec::new();
        let mut dke: Vec<f32> = Vec::new();
        let mut rising = (0usize, 0.0f32);
        let mut falling = (0usize, 0.0f32);
        for w in s.windows(2) {
            let (h0, h1) = (w[0].position[1], w[1].position[1]);
            let (v0, v1) = (speed(w[0].momentum), speed(w[1].momentum));
            // Change in height and in specific kinetic energy over the step.
            let height = h1 - h0;
            let ke = 0.5 * (v1 * v1 - v0 * v0);
            dh.push(height);
            dke.push(ke);
            if height > 0.01 {
                rising.0 += 1;
                rising.1 += v1 - v0;
            } else if height < -0.01 {
                falling.0 += 1;
                falling.1 += v1 - v0;
            }
        }

        let r = correlate(&dh, &dke);
        let g = -slope(&dh, &dke);
        println!("{}", path.file_name().unwrap_or_default().to_string_lossy());
        println!(
            "  {} samples; height {:.1}..{:.1}; speed {:.1}..{:.1}",
            s.len(),
            s.iter().map(|x| x.position[1]).fold(f32::MAX, f32::min),
            s.iter().map(|x| x.position[1]).fold(f32::MIN, f32::max),
            s.iter().map(|x| speed(x.momentum)).fold(f32::MAX, f32::min),
            s.iter().map(|x| speed(x.momentum)).fold(f32::MIN, f32::max),
        );
        println!(
            "  d(v^2/2) against dh: correlation {r:+.3}, slope {:+.2} (g = {g:.2})",
            -g
        );
        println!(
            "  mean speed change while climbing {:+.3}/step over {} steps; \\
             while dropping {:+.3} over {}",
            if rising.0 > 0 { rising.1 / rising.0 as f32 } else { 0.0 },
            rising.0,
            if falling.0 > 0 { falling.1 / falling.0 as f32 } else { 0.0 },
            falling.0,
        );
        all_dh.extend_from_slice(&dh);
        all_dke.extend_from_slice(&dke);
    }

    if all_dh.is_empty() {
        return;
    }
    let r = correlate(&all_dh, &all_dke);
    let g = -slope(&all_dh, &all_dke);
    println!("\nover all three demos, {} steps:", all_dh.len());
    println!("  correlation {r:+.3}");
    println!("  g = {g:.3} units per second squared");
    println!("  (a step is {DT:.3} s)");
    println!();
    if r < -0.2 {
        println!("Dropping the face gains speed and climbing it pays: the sign");
        println!("is what surfing requires, and the slope is the exchange rate.");
    } else {
        println!("No usable exchange: whatever accelerates the rider, it is not");
        println!("a simple trade of height for speed.");
    }
}
