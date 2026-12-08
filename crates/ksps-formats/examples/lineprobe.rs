//! Print the breaking line against its input, to see whether the warp bites.
use ksps_formats::breakfile::Mode;
use ksps_formats::wavemode::{ModeCurve, Ripple, Stage, Surface, WavePhase};
use ksps_formats::{st2, wave};

fn main() {
    let root = std::env::args().nth(1).expect("root");
    let grid = find(&root, "JAWS.WAVE").expect("wave");
    let surface = Surface::build(&grid, 1.0).expect("surface");
    let ripple = Ripple::build(&surface.index_to_x);
    for mode in [Mode::Rush, Mode::Surge] {
        let c = ModeCurve::build(&grid, mode).expect("curve");
        println!(
            "\n{mode:?}: delta {:.2} origin {:.2} span {:.2} extent {:?}",
            c.delta, c.origin, c.span, c.extent
        );
        println!("     x:  {}", row(&[-46.2, -20.0, 4.0, 20.0, 37.0, 67.0, 99.0, 142.0, 164.6]));
        for (s, k) in [(0u32, 0.0f32), (1, 0.0), (1, 1.0), (2, 0.5), (5, 0.5), (5, 1.0)] {
            let at = Stage { stage: s, k };
            let vals: Vec<f32> = [-46.2, -20.0, 4.0, 20.0, 37.0, 67.0, 99.0, 142.0, 164.6]
                .iter()
                .map(|&x| {
                    c.breaking_line_rippled(x, at, false, WavePhase::STANDING, ripple.as_ref(), 3.0)
                })
                .collect();
            println!("s{s} k{k:.1}:  {}", row(&vals));
        }
    }
}

fn row(v: &[f32]) -> String {
    v.iter().map(|x| format!("{x:7.1}")).collect::<Vec<_>>().join("")
}

fn find(root: &str, wanted: &str) -> Option<wave::Wave> {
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
                    return wave::Wave::parse(stash.payload(entry).ok()?).ok();
                }
            }
        }
    }
    None
}
