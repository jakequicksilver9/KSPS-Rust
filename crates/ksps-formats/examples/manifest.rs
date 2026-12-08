//! Dump a `.RPL`'s two trailing manifests.
//!
//! The second one is a list of asset names the recording touched, and it is
//! the only place in the shipped data found so far that names animation
//! clips -- which is how tricks are identified.

use ksps_formats::replay;

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data/DEMOS/REPLAY8.RPL".into());
    let bytes = std::fs::read(&path).expect("read replay");
    let r = replay::parse(&bytes).expect("parse");
    for (i, m) in r.manifests.iter().enumerate() {
        let named: Vec<&String> = m.iter().filter(|s| !s.is_empty()).collect();
        println!("manifest {i}: {} lines, {} non-empty", m.len(), named.len());
        let mut seen = Vec::new();
        for s in named {
            if !seen.contains(&s) {
                seen.push(s);
            }
        }
        println!("  {} distinct", seen.len());
        for s in &seen {
            println!("    {s}");
        }
    }
}
