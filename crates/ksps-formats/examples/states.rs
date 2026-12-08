//! What each rider state *is*, read off the recordings.
//!
//! `FUN_004cf580` switches on `player + 0x2c` across 56 arms, and the replay's
//! per-frame record carries that same state id in its low seven bits — both
//! already decoded. What the arms *mean* is not in the disassembly in any
//! readable form, but it is in the demos: every frame names both the state and
//! the animation clip the rider was playing, and the clip names follow a
//! scheme (`BAS` basics, `TRN` turns, `AIR` airs, `LIE` paddling, `W_1`
//! stances, `TRK` tricks).
//!
//! So the states can be named from the clips they play, which is evidence
//! rather than inference. This prints, for every state seen in any demo, how
//! long it was held and what was played in it.
//!
//! Usage: `cargo run --example states -- <data root>`

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::replay;

/// Seconds per frame, at the engine's 60 Hz tick.
const FRAME: f32 = 1.0 / 60.0;

/// The family a clip name belongs to, from the scheme the game uses.
fn family(clip: &str) -> &'static str {
    let c = clip.to_ascii_uppercase();
    let rest = c.split_once('_').map_or(c.as_str(), |(_, r)| r).to_string();
    for (prefix, name) in [
        ("LIE_PADDEL", "paddling"),
        ("LIE", "lying"),
        ("BAS_STAND", "standing"),
        ("BAS_CROUCH", "crouching"),
        ("BAS_DUCKDIVE", "duck diving"),
        ("BAS_FREEFALL", "falling"),
        ("BAS_STALL", "stalling"),
        ("BAS_SLOW_STALL", "stalling"),
        ("BAS_SUPER_STALL", "stalling"),
        ("BAS_STUMBLE", "stumbling"),
        ("BAS_CEL", "celebrating"),
        ("BAS_DIS", "disappointed"),
        ("BAS", "basic"),
        ("TRN_CARVE", "carving"),
        ("TRN_BOTTOM", "bottom turn"),
        ("TRN_GRAB", "grab turn"),
        ("TRN_SNAP", "snap"),
        ("TRN_TAILSLIDE", "tail slide"),
        ("TRN", "turning"),
        ("TRK_AERIAL", "aerial"),
        ("TRK_FACE", "face trick"),
        ("TRK_TUBE", "tube trick"),
        ("TRK_FLOAT", "floater"),
        ("TRK", "trick"),
        ("AIR", "air"),
        ("W_1_AIR", "air"),
        ("W_1", "riding"),
        ("WIPE", "wiping out"),
    ] {
        if rest.starts_with(prefix) || c.starts_with(prefix) {
            return name;
        }
    }
    "other"
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let dir = Path::new(&root).join("DEMOS");
    let mut paths: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
            .collect(),
        Err(err) => return eprintln!("{}: {err}", dir.display()),
    };
    paths.sort();

    // state -> (frames, clip name -> frames)
    let mut seen: BTreeMap<u8, (usize, BTreeMap<String, usize>)> = BTreeMap::new();
    // How often one state follows another, to show the shape of the machine.
    let mut after: BTreeMap<u8, BTreeMap<u8, usize>> = BTreeMap::new();
    let mut total = 0usize;

    for path in &paths {
        let Ok(bytes) = fs::read(path) else { continue };
        let Ok(demo) = replay::parse(&bytes) else {
            eprintln!("could not parse {}", path.display());
            continue;
        };
        let mut previous: Option<u8> = None;
        for frame in 0..demo.input.len() {
            let state = demo.input[frame].state();
            let entry = seen.entry(state).or_default();
            entry.0 += 1;
            total += 1;
            if let Some(clip) = demo.clip_at(frame) {
                *entry.1.entry(clip.to_string()).or_default() += 1;
            }
            if previous.is_some_and(|p| p != state) {
                *after
                    .entry(previous.unwrap())
                    .or_default()
                    .entry(state)
                    .or_default() += 1;
            }
            previous = Some(state);
        }
    }
    if total == 0 {
        return eprintln!("no frames read from {}", dir.display());
    }

    println!(
        "{} states over {} frames ({:.0} s) in {} demos\n",
        seen.len(),
        total,
        total as f32 * FRAME,
        paths.len()
    );
    println!(
        "{:>5}  {:>8} {:>6}   {:<16} clips",
        "state", "frames", "share", "what it plays"
    );
    for (state, (frames, clips)) in &seen {
        let mut by_count: Vec<(&String, &usize)> = clips.iter().collect();
        by_count.sort_by_key(|(_, n)| std::cmp::Reverse(**n));

        // The family most of its time went to.
        let mut families: BTreeMap<&str, usize> = BTreeMap::new();
        for (clip, n) in clips {
            *families.entry(family(clip)).or_default() += n;
        }
        let best = families
            .iter()
            .max_by_key(|(_, n)| **n)
            .map_or("-", |(f, _)| *f);

        let shown: Vec<String> = by_count
            .iter()
            .take(3)
            .map(|(c, n)| format!("{c} x{n}"))
            .collect();
        println!(
            "{:>#5x}  {:>8} {:>5.1}%   {:<16} {}",
            state,
            frames,
            100.0 * *frames as f32 / total as f32,
            best,
            shown.join(", ")
        );
    }

    println!("\nwhat each state gives way to, where it is not noise:");
    for (state, nexts) in &after {
        let mut by_count: Vec<(&u8, &usize)> = nexts.iter().collect();
        by_count.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        let shown: Vec<String> = by_count
            .iter()
            .take(4)
            .filter(|(_, n)| **n > 1)
            .map(|(s, n)| format!("{:#x} x{n}", s))
            .collect();
        if !shown.is_empty() {
            println!("  {:#04x} -> {}", state, shown.join(", "));
        }
    }
}
