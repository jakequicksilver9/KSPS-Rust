//! What mode and stage does the timeline produce second by second?
use ksps_formats::breakfile::{BreakScript, Lcg};
use ksps_formats::wavemode::ModeCurve;
use ksps_formats::st2;

fn main() {
    let root = std::env::args().nth(1).expect("root");
    let script = find(&root, "JAWS_B.BREAK").expect("break script");
    let mut rng = Lcg::new(0x2545_f491);
    let rolls = script.roll(&mut rng);
    println!("keyframes: {:?}", script.keyframes.iter().map(|k| k.time).collect::<Vec<_>>());
    println!("rolls:     {:?}", rolls.iter().map(|r| r.map(|m| m.name())).collect::<Vec<_>>());
    let span = script.keyframes.last().map_or(1.0, |k| k.time);
    println!("span {span}\n");
    println!("   t  mode      stage   k     (viewer's current logic)");
    let mut t = 0.0f32;
    while t <= 46.0 {
        let mode = script
            .mode_at(t, &rolls)
            .or_else(|| rolls.iter().flatten().next().copied());
        let first = script
            .keyframes
            .iter()
            .zip(&rolls)
            .find(|(_, r)| r.is_some())
            .map_or(0.0, |(f, _)| f.time);
        match mode {
            Some(m) => {
                let at = ModeCurve::stage_at(m, first, t);
                let what = match at.stage {
                    0 => "waiting (ripple only)",
                    1 => "building",
                    2..=4 => "breaking",
                    _ => "easing off",
                };
                println!("{t:5.1}  {:<9} {}      {:.2}  {what}", m.name(), at.stage, at.k);
            }
            None => println!("{t:5.1}  (none)"),
        }
        t += 2.0;
    }
}

fn find(root: &str, wanted: &str) -> Option<BreakScript> {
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
                    return BreakScript::parse(stash.payload(entry).ok()?).ok();
                }
            }
        }
    }
    None
}
