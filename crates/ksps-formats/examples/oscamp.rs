//! The two oscillator amplitudes per beach.
//!
//! The z-offset one matters beyond looks: it slides the whole cross-section
//! along z, so a rider standing still has his row change under him. If the
//! amplitude is comparable to the width of the ridable face, the wave sweeps
//! him from trough to crest without his moving at all.

use std::fs;
use std::path::{Path, PathBuf};
use ksps_formats::wavemode::{Oscillators, Surface};
use ksps_formats::{replay, st2, wave, wavedata};

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let root = Path::new(&root);
    let table = find_wavedata(root).expect("WAVEDATA.DAT");
    println!("{:<16} {:>10} {:>10} {:>10} {:>10}", "beach", "offset_amp", "offset_rt", "scale_amp", "scale_rt");
    for rec in &table {
        let g = |s: usize| rec.float(s).unwrap_or(f32::NAN);
        println!(
            "{:<16} {:>10.3} {:>10.3} {:>10.3} {:>10.3}",
            rec.name,
            g(wavedata::OSC_SLOTS.offset_amp),
            g(wavedata::OSC_SLOTS.offset_rate),
            g(wavedata::OSC_SLOTS.scale_amp),
            g(wavedata::OSC_SLOTS.scale_rate),
        );
    }
}

fn find_wavedata(root: &Path) -> Option<Vec<wavedata::Record>> {
    for path in stashes(root) {
        let bytes = fs::read(&path).ok()?;
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            if e.name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("WAVEDATA.DAT"))
            {
                return wavedata::parse(stash.payload(e).ok()?).ok();
            }
        }
    }
    None
}

fn stashes(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}
