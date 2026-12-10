//! How much curl does the engine's own section put on screen? (WAVEMESH.md 6)
//!
//! ```text
//! cargo run --release -- <BEACH> [seconds=60] [seed=1] [every=2]
//! ```
//!
//! Runs a `Session` with no input, and every `every` seconds evaluates the
//! section exactly as the render does (FUN_005c0030: `line` from
//! `surface::breaking_line`, `cross_section`, rows 0..n-1) at 51 columns
//! spaced evenly over the x knots. For each column it measures:
//!
//! - `throw`: the largest backward step in z along the rows, i.e. how far the
//!   surface folds back over itself (0 for a height field);
//! - `crest`: the highest y.
//!
//! and prints one line per sample: the wave state, how many columns throw more
//! than 1 and 3 units, the largest throw and crest, and the `line` range.
//! Also, once, the throw of the authored grid's own columns, for comparison.
//! Inputs: the game install only (no recording). Nothing is fitted.
use std::path::PathBuf;

use ksps_formats::engine::surface::{self, Globals};
use ksps_formats::engine::{Inputs, Session};

fn throw_and_crest(points: &[(f32, f32)]) -> (f32, f32) {
    let mut zmax = f32::MIN;
    let mut throw = 0.0f32;
    let mut crest = f32::MIN;
    for &(y, z) in points {
        zmax = zmax.max(z);
        throw = throw.max(zmax - z);
        crest = crest.max(y);
    }
    (throw, crest)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let beach = args.next().unwrap_or_else(|| "TEAHUPOO".into()).to_ascii_uppercase();
    let seconds: f32 = args.next().map_or(60.0, |v| v.parse().expect("seconds"));
    let seed: u32 = args.next().map_or(1, |v| v.parse().expect("seed"));
    let every: f32 = args.next().map_or(2.0, |v| v.parse().expect("every"));
    let game: PathBuf = match ksps_formats::engine::testdata::game() {
        Some(g) if g.exists() => g,
        _ => {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
    };
    let mut s = Session::with_seed(&game, &beach, seed).expect("session");
    {
        let setup = s.setup();
        let g = &setup.grid;
        let mut line = String::new();
        for c in 0..g.x_samples {
            let pts: Vec<(f32, f32)> = (0..g.z_samples)
                .filter_map(|r| g.scaled(c, r, setup.row.scale).map(|p| (p[1], p[2])))
                .collect();
            let (t, cr) = throw_and_crest(&pts);
            line += &format!(" {:.1}/{:.1}", t, cr);
        }
        println!(
            "{beach} ({}.WAVE scale {}): authored columns throw/crest:{line}",
            setup.row.wave, setup.row.scale
        );
        println!("   t  stage mode wphase  k     cols>1 cols>3  max_throw max_crest  line range");
    }
    let dt = 1.0 / 30.0;
    let mut next = 0.0f32;
    let mut t = 0.0f32;
    while t <= seconds {
        if t >= next {
            next += every;
            let setup = s.setup();
            let g = Globals::from_wave(setup, s.wave());
            let rows = setup.rows.max(2);
            let (x0, x1) = (setup.x_knots[0], setup.x_knots[setup.cols.max(2) - 1]);
            let (mut n1, mut n3, mut mt, mut mc) = (0, 0, 0.0f32, f32::MIN);
            let (mut lmin, mut lmax) = (f32::MAX, f32::MIN);
            for ix in 0..51 {
                let x = x0 + (x1 - x0) * ix as f32 / 50.0;
                let line = surface::breaking_line(setup, &g, x);
                lmin = lmin.min(line);
                lmax = lmax.max(line);
                let sec = surface::cross_section(setup, &g, x, line);
                let pts: Vec<(f32, f32)> = (0..=(rows - 1) * 8)
                    .map(|i| surface::section_point(setup, &sec, i as f32 / 8.0))
                    .collect();
                let (th, cr) = throw_and_crest(&pts);
                n1 += usize::from(th > 1.0);
                n3 += usize::from(th > 3.0);
                mt = mt.max(th);
                mc = mc.max(cr);
            }
            println!(
                "{t:5.1}  {:>3}  {:>3}  {:>3}  {:5.2}  {n1:>6} {n3:>6}  {mt:9.2} {mc:9.2}  {lmin:.1}..{lmax:.1}",
                g.stage, g.mode, g.wphase, g.wphase_k
            );
        }
        s.tick(Inputs { stick_x: 0.0, stick_y: 0.0, buttons: 0 });
        t += dt;
    }
}
