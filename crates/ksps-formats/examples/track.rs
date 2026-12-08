//! Track the wave's features over time: does anything travel along the crest?
use ksps_formats::breakfile::{BreakScript, Lcg};
use ksps_formats::st2;
use ksps_formats::wave;
use ksps_formats::wavemode::{ModeCurve, Oscillators, Ripple, Surface, WavePhase};

fn main() {
    let root = std::env::args().nth(1).expect("root");
    let grid = find_wave(&root, "JAWS.WAVE").expect("wave");
    let surface = Surface::build(&grid, 1.0).expect("surface");
    let ripple = Ripple::build(&surface.index_to_x);
    let script = find_break(&root, "JAWS_B.BREAK").expect("break");
    let mut rng = Lcg::new(0x2545_f491);
    let rolls = script.roll(&mut rng);
    let first = script
        .keyframes
        .iter()
        .zip(&rolls)
        .find(|(_, r)| r.is_some())
        .map_or(0.0, |(f, _)| f.time);
    let o = Oscillators { offset_amp: 0.3, offset_rate: 0.2, scale_amp: 0.04, scale_rate: 0.1 };

    let th = grid.zone_thresholds().expect("thresholds");
    println!("zone thresholds (crest x): {th:?}");
    println!("   t  mode   stg    peak x   foam from x   foam to x   foam cols/160");
    let mut t = 0.0f32;
    while t <= 48.0 {
        let mode = script
            .mode_at(t, &rolls)
            .or_else(|| rolls.iter().flatten().next().copied())
            .expect("mode");
        let curve = ModeCurve::build(&grid, mode).expect("curve");
        let at = ModeCurve::stage_at(mode, first, t);
        let wp = WavePhase::at(t.clamp(0.0, 1000.0), 1000.0);
        let (b4, b8) = curve.extent;

        let (mut peak_x, mut peak_y) = (0.0f32, f32::NEG_INFINITY);
        let (mut foam_lo, mut foam_hi) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut foam_n = 0usize;
        for i in 0..160 {
            let x = b4 + (b8 - b4) * (i as f32 / 159.0);
            let line = curve.breaking_line_rippled(x, at, false, wp, ripple.as_ref(), t);
            let (zone, w) = grid.zone_at(line, th);
            let foam = match zone {
                3 => w,
                1 => 0.5 * w,
                2 => 1.0,
                _ => 0.0,
            };
            if foam > 0.05 {
                foam_lo = foam_lo.min(x);
                foam_hi = foam_hi.max(x);
                foam_n += 1;
            }
            let p = surface.profile(line, o.scale(t), o.offset(t));
            for r in 1..=60 {
                let row = r as f32 * (grid.z_samples - 1) as f32 / 60.0;
                let cur = p.at(row);
                if cur.0 > peak_y {
                    peak_y = cur.0;
                    peak_x = x;
                }
            }
        }
        println!(
            "{t:5.1}  {:<6} {}   {peak_x:7.1}   {:9.1}   {:9.1}   {foam_n:4}",
            mode.name(),
            at.stage,
            if foam_n > 0 { foam_lo } else { 0.0 },
            if foam_n > 0 { foam_hi } else { 0.0 }
        );
        t += 3.0;
    }
}

fn find_wave(root: &str, w: &str) -> Option<wave::Wave> {
    each(root, w, |p| wave::Wave::parse(p).ok())
}
fn find_break(root: &str, w: &str) -> Option<BreakScript> {
    each(root, w, |p| BreakScript::parse(p).ok())
}
fn each<T>(root: &str, wanted: &str, f: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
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
                    return f(stash.payload(entry).ok()?);
                }
            }
        }
    }
    None
}
