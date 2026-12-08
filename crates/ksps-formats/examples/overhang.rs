//! Does the warped surface actually overhang? Measure it, don't eyeball it.
//!
//! A barrelling wave has a lip that pitches out past the water in front of it.
//! On a cross-section that shows up as **z going backwards** as the row index
//! advances: the surface folds over itself. A height field cannot do this, so
//! if the fold is there, the parametric reading is doing real work.

use ksps_formats::breakfile::Mode;
use ksps_formats::wavemode::{ModeCurve, Ripple, Stage, Surface, WavePhase};
use ksps_formats::{st2, wave};

fn main() {
    let root = std::env::args().nth(1).expect("usage: overhang <data root>");
    let mut stack = vec![std::path::PathBuf::from(root)];
    let mut done = false;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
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
            let Ok(bytes) = std::fs::read(&p) else {
                continue;
            };
            let Ok(stash) = st2::Stash::parse(&bytes) else {
                continue;
            };
            for entry in &stash.entries {
                let Ok(name) = entry.name() else { continue };
                if !name.ends_with("JAWS.WAVE") || name.contains("BIG") {
                    continue;
                }
                let grid = wave::Wave::parse(stash.payload(entry).expect("payload"))
                    .expect("parse wave");
                report(&grid);
                done = true;
            }
        }
    }
    assert!(done, "JAWS.WAVE not found");
}

fn report(grid: &wave::Wave) {
    let surface = Surface::build(grid, 1.0).expect("surface");
    let ripple = Ripple::build(&surface.index_to_x);
    let (b4, b8) = (
        grid.point(0, 0).expect("in range").pos[0],
        grid.point(grid.x_samples - 1, 0).expect("in range").pos[0],
    );
    println!("JAWS  crest x {b4:.1} .. {b8:.1}   rows {}", grid.z_samples);

    for mode in [Mode::Rush, Mode::Surge, Mode::Tongue] {
        let curve = ModeCurve::build(grid, mode).expect("curve");
        println!("\n=== {mode:?} ===");
        for (label, at) in [
            ("stage 0 (ripple only)", Stage { stage: 0, k: 0.0 }),
            ("stage 1 k=0.5", Stage { stage: 1, k: 0.5 }),
            ("stage 2 k=0.5", Stage { stage: 2, k: 0.5 }),
            ("stage 3 k=0.5", Stage { stage: 3, k: 0.5 }),
            ("stage 4 k=0.5", Stage { stage: 4, k: 0.5 }),
            ("stage 5 k=0.5", Stage { stage: 5, k: 0.5 }),
        ] {
            // Worst backward step in z along a column, and the span of the
            // breaking line, over 72 columns.
            let mut worst_fold = 0.0f32;
            let mut fold_at = 0.0f32;
            let mut line_lo = f32::INFINITY;
            let mut line_hi = f32::NEG_INFINITY;
            let mut y_lo = f32::INFINITY;
            let mut y_hi = f32::NEG_INFINITY;
            for i in 0..72 {
                let x = b4 + (b8 - b4) * (i as f32 / 71.0);
                let line = curve.breaking_line_rippled(
                    x,
                    at,
                    false,
                    WavePhase::STANDING,
                    ripple.as_ref(),
                    3.0,
                );
                line_lo = line_lo.min(line);
                line_hi = line_hi.max(line);
                let profile = surface.profile(line, 1.0, 0.0);
                let mut prev = profile.at(0.0).1;
                for r in 1..=56 {
                    let row = r as f32 * (grid.z_samples - 1) as f32 / 56.0;
                    let (y, z) = profile.at(row);
                    y_lo = y_lo.min(y);
                    y_hi = y_hi.max(y);
                    // z going backwards as the row advances is the fold.
                    let back = prev - z;
                    if back > worst_fold {
                        worst_fold = back;
                        fold_at = x;
                    }
                    prev = z;
                }
            }
            println!(
                "  {label:<22} line {line_lo:7.1}..{line_hi:7.1}  y {y_lo:6.2}..{y_hi:5.2}  \
                 worst z fold {worst_fold:6.2} at x {fold_at:7.1}"
            );
        }
    }
}
