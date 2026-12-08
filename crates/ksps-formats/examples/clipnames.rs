//! Is a `.RPL`'s first manifest the clip table, in clip-id order?
//!
//! The per-frame record carries two animation clip ids, and the file's first
//! manifest is 902 lines of clip names. If the ids index the manifest, a
//! replay can be read as a list of named tricks -- so test it: look up every
//! id the recording uses and see whether the names make sense for a surfer.

use ksps_formats::replay;

fn main() {
    for name in ["REPLAY0", "REPLAY4", "REPLAY8"] {
        let path = format!("Kelly Slater's Pro Surfer/Game/Data/DEMOS/{name}.RPL");
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let r = replay::parse(&bytes).expect("parse");
        let names = &r.manifests[0];
        println!("=== {name}: {} clip names in manifest 0 ===", names.len());

        let mut ids: Vec<u16> = r.input.iter().map(|i| i.clip_a()).collect();
        ids.sort_unstable();
        ids.dedup();
        let in_range = ids.iter().filter(|i| (**i as usize) < names.len()).count();
        println!(
            "  {} distinct clip ids, {} in range, max {}",
            ids.len(),
            in_range,
            ids.last().copied().unwrap_or(0)
        );
        // How many resolve to something that is not the placeholder?
        let named: Vec<(u16, &String)> = ids
            .iter()
            .filter_map(|i| names.get(*i as usize).map(|n| (*i, n)))
            .filter(|(_, n)| *n != "PLACE HOLDER")
            .collect();
        println!("  {} resolve to a real name", named.len());
        for (i, n) in named.iter().take(18) {
            println!("    {i:4}  {n}");
        }
    }
}
