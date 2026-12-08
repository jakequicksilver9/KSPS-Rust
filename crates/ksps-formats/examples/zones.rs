//! What do the marker spans bound, in crest coordinates?
use ksps_formats::{st2, wave};

fn main() {
    let root = std::env::args().nth(1).expect("root");
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) { continue; }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(stash) = st2::Stash::parse(&bytes) else { continue };
            for entry in &stash.entries {
                let Ok(name) = entry.name() else { continue };
                if !name.ends_with(".WAVE") { continue; }
                let Ok(payload) = stash.payload(entry) else { continue };
                let Ok(grid) = wave::Wave::parse(payload) else { continue };
                let xs: Vec<f32> = (0..grid.x_samples)
                    .map(|i| grid.point(i, 0).expect("in").pos[0])
                    .collect();
                let m2 = grid.marker_span(2);
                let m3 = grid.marker_span(3);
                let f = |s: Option<(usize, usize)>| match s {
                    Some((a, b)) => format!("cols {a}..{b}  x {:.0}..{:.0}", xs[a], xs[b]),
                    None => "none".into(),
                };
                println!(
                    "{:<20} crest x {:.0}..{:.0}   m2 {}   m3 {}",
                    name.rsplit('/').next().unwrap_or(&name),
                    xs[0],
                    xs[xs.len() - 1],
                    f(m2),
                    f(m3)
                );
            }
        }
    }
}
