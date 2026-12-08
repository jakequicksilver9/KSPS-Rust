//! Dump the warped wave's vertices so they can be rendered and inspected.
//!
//! Prints one line per vertex: `column row x y z`. A separate script turns
//! this into an image, which is the only way to judge whether the recovered
//! surface actually looks like a wave rather than reasoning about it.

use ksps_formats::breakfile::Mode;
use ksps_formats::wavemode::{ModeCurve, Ripple, Stage, Surface, WavePhase};
use ksps_formats::{st2, wave};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("usage: dump_wave <root> <wave> <mode> <stage> <k>");
    let wanted = args.next().unwrap_or_else(|| "JAWS.WAVE".into());
    let mode_name = args.next().unwrap_or_else(|| "Surge".into());
    let stage: u32 = args.next().unwrap_or_else(|| "2".into()).parse().expect("stage");
    let k: f32 = args.next().unwrap_or_else(|| "0.5".into()).parse().expect("k");
    // When a time is given, run the real stage machine instead of a fixed
    // stage: that exercises the cycling, which a fixed stage cannot.
    let at_time: Option<f32> = args.next().and_then(|v| v.parse().ok());

    let grid = find(&root, &wanted).expect("wave not found");
    let surface = Surface::build(&grid, 1.0).expect("surface");
    let ripple = Ripple::build(&surface.index_to_x);
    let mode = match mode_name.as_str() {
        "Rush" => Mode::Rush,
        "Tongue" => Mode::Tongue,
        _ => Mode::Surge,
    };
    // `auto` drives mode and stage from the .BREAK timeline exactly as the
    // viewer does, so a frame here is a frame there.
    let (mode, at) = match (mode_name.as_str(), at_time) {
        ("auto", Some(t)) => {
            let script = find_break(&root, "JAWS_B.BREAK").expect("break script");
            let mut rng = ksps_formats::breakfile::Lcg::new(0x2545_f491);
            let rolls = script.roll(&mut rng);
            let m = script
                .mode_at(t, &rolls)
                .or_else(|| rolls.iter().flatten().next().copied())
                .expect("a mode");
            let first = script
                .keyframes
                .iter()
                .zip(&rolls)
                .find(|(_, r)| r.is_some())
                .map_or(0.0, |(f, _)| f.time);
            (m, ModeCurve::stage_at(m, first, t))
        }
        (_, Some(t)) => (mode, ModeCurve::stage_at(mode, 1.0, t)),
        _ => (mode, Stage { stage, k }),
    };
    if at_time.is_some() {
        eprintln!("t={:?} -> stage {} k {:.2}", at_time, at.stage, at.k);
    }
    let curve = ModeCurve::build(&grid, mode).expect("curve");
    let (b4, b8) = curve.extent;
    // Jaws' oscillator slots, as the viewer reads them from WAVEDATA.DAT.
    let o = ksps_formats::wavemode::Oscillators {
        offset_amp: 0.3,
        offset_rate: 0.2,
        scale_amp: 0.04,
        scale_rate: 0.1,
    };
    let ph = at_time.unwrap_or(0.0);
    let osc = (o.scale(ph), o.offset(ph));

    const COLS: usize = 96;
    const ROWS: usize = 48;
    for ci in 0..COLS {
        let x = b4 + (b8 - b4) * (ci as f32 / (COLS - 1) as f32);
        // Everything the viewer applies, so an offline frame is the frame on
        // screen: the wave phase, the ripple's running phase accumulator, and
        // the two surface oscillators.
        let (wphase, rphase, oscs) = if mode_name == "auto" {
            (
                WavePhase::at(at_time.unwrap_or(0.0).rem_euclid(60.0), 60.0),
                at_time.unwrap_or(0.0),
                osc,
            )
        } else {
            (WavePhase::STANDING, 3.0, (1.0, 0.0))
        };
        let line = curve.breaking_line_rippled(x, at, false, wphase, ripple.as_ref(), rphase);
        let profile = surface.profile(line, oscs.0, oscs.1);
        for ri in 0..ROWS {
            let row = ri as f32 * (grid.z_samples - 1) as f32 / (ROWS - 1) as f32;
            let (y, z) = profile.at(row);
            println!("{ci} {ri} {x:.4} {y:.4} {z:.4}");
        }
    }
}

fn find(root: &str, wanted: &str) -> Option<wave::Wave> {
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(stash) = st2::Stash::parse(&bytes) else {
                continue;
            };
            for entry in &stash.entries {
                let Ok(name) = entry.name() else { continue };
                if name.ends_with(wanted) {
                    return wave::Wave::parse(stash.payload(entry).ok()?).ok();
                }
            }
        }
    }
    None
}

fn find_break(root: &str, wanted: &str) -> Option<ksps_formats::breakfile::BreakScript> {
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) { continue; }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(stash) = st2::Stash::parse(&bytes) else { continue };
            for entry in &stash.entries {
                let Ok(name) = entry.name() else { continue };
                if name.ends_with(wanted) {
                    return ksps_formats::breakfile::BreakScript::parse(stash.payload(entry).ok()?).ok();
                }
            }
        }
    }
    None
}
