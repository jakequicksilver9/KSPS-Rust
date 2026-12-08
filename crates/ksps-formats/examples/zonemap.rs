//! Print the authored zone grid of a .WAVE, which is how the engine knows
//! where on a wave a rider is.
use ksps_formats::{st2, wave};
fn main() {
    let root = std::env::args().nth(1).expect("root");
    let want = std::env::args().nth(2).unwrap_or_else(|| "BELLS.WAVE".into());
    let grid = find(&root, &want).expect("wave");
    println!("{want}: {} columns x {} rows", grid.x_samples, grid.z_samples);
    print!("      ");
    for j in 0..grid.x_samples {
        print!("{:>4}", j);
    }
    println!("\n   x: ");
    for zi in (0..grid.z_samples).rev() {
        print!("row{zi:>2} ");
        for xi in 0..grid.x_samples {
            print!("{:>4}", grid.point(xi, zi).unwrap().region);
        }
        let p = grid.point(grid.x_samples / 2, zi).unwrap();
        println!("   | y {:>6.2} z {:>7.1}", p.pos[1], p.pos[2]);
    }
    print!("  x at:");
    for xi in 0..grid.x_samples {
        print!("{:>4.0}", grid.point(xi, 0).unwrap().pos[0]);
    }
    println!();
}
fn find(root: &str, wanted: &str) -> Option<wave::Wave> {
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                continue;
            }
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
