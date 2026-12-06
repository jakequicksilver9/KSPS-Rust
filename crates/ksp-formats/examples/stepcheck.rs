//! Score the rider core's step against real recorded frames.
//!
//! `stepcheck <snap>... [--game <dir>] [--out captures/compare/scoreboard.md]`
//!
//! For every consecutive pair of rider frames, predicts the next frame from
//! the first (with the second's inputs, step length and wave globals, which
//! are the ones the step uses) and scores it per real state, for all files
//! together and per beach. Demo frames are excluded.
//!
//! With `--game`, the shipped tables of each recorded wave are loaded from the
//! install and the ported riding states run; records without a `wave2` region
//! read the query outputs from the next record (ORACLE-FED, counted in the
//! footer). Without it the riding states are scored as the identity.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use ksp_formats::engine::limits::LIMITS;
use ksp_formats::engine::ride::{self, PICK, RIDING};
use ksp_formats::engine::score::{Table, consecutive, respawn_pair, score_respawn, score_step};
use ksp_formats::engine::step::ported;
use ksp_formats::engine::takeoff::TAKEOFF;
use ksp_formats::engine::{WaveSetup, frame_from, oracle_reads, step};
use ksp_formats::snapshot;

fn main() {
    let mut files = Vec::new();
    let mut out = None;
    let mut game: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = args.next(),
            "--game" => game = Some(args.next().expect("--game <dir>").into()),
            _ => files.push(a),
        }
    }
    if files.is_empty() {
        eprintln!("usage: stepcheck <snap>... [--game <dir>] [--out scoreboard.md]");
        std::process::exit(2);
    }
    if let Some(g) = &game {
        if !g.exists() {
            eprintln!("no game install at {}", g.display());
            std::process::exit(1);
        }
    }

    let mut setups: HashMap<(String, u32), Option<WaveSetup>> = HashMap::new();
    let mut table = Table::default();
    let mut per_beach: BTreeMap<String, Table> = BTreeMap::new();
    let mut identity = 0usize;
    let mut no_setup = 0usize;
    let mut file_lines = String::new();
    let mut respawns = 0usize;
    for f in &files {
        let (header, records) = match snapshot::open(Path::new(f)) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        };
        let beach = header.beach.to_ascii_uppercase();
        let bt = per_beach.entry(beach.clone()).or_default();
        let mut prev = None;
        let (mut scored, mut skipped) = (0usize, 0usize);
        for r in records {
            let cur = frame_from(&header, &r);
            if prev.is_some() || cur.is_some() {
                match (&prev, &cur) {
                    (Some(a), Some(b)) if consecutive(a, b) || respawn_pair(a, b) => {
                        let setup = match &game {
                            Some(g) => {
                                let rw_wave =
                                    u32::from_le_bytes(b.wave.raw[32..36].try_into().unwrap());
                                setups
                                    .entry((beach.clone(), rw_wave))
                                    .or_insert_with(|| match WaveSetup::load(g, &beach, rw_wave) {
                                        Ok(s) => Some(s),
                                        Err(e) => {
                                            eprintln!("cannot load {beach} wave {rw_wave}: {e}");
                                            None
                                        }
                                    })
                                    .as_ref()
                            }
                            None => None,
                        };
                        if ported(a.rider.state) && setup.is_none() {
                            identity += 1;
                            if game.is_some() {
                                no_setup += 1;
                            }
                        }
                        let s = if consecutive(a, b) {
                            score_step(a, b, setup, step)
                        } else {
                            respawns += 1;
                            score_respawn(a, b, setup, step)
                        };
                        bt.add(s.clone());
                        table.add(s);
                        scored += 1;
                    }
                    // Not consecutive, or a no-rider frame on either side.
                    _ => {
                        table.skipped();
                        bt.skipped();
                        skipped += 1;
                    }
                }
            }
            prev = cur;
        }
        eprintln!("{f}: {beach}: {scored} pairs scored, {skipped} skipped");
        let _ = writeln!(
            file_lines,
            "- `{f}` ({beach}): {scored} pairs scored, {skipped} skipped"
        );
        if scored == 0 {
            eprintln!("{f}: nothing scored (demo-only or no consecutive rider frames)");
        }
    }

    let counts = ride::take_counts();
    let mut md = String::from("# Rider step scoreboard\n\n## All files\n\n");
    md.push_str(&table.render());
    for (beach, t) in &per_beach {
        let _ = write!(md, "\n## {beach}\n\n{}", t.render());
    }
    let _ = write!(md, "\n## Files\n\n{file_lines}");
    md.push_str("\n## Footer\n\n");
    let _ = writeln!(
        md,
        "- ported pairs ({}) scored as the identity: {identity}{}",
        RIDING
            .iter()
            .chain(&PICK)
            .chain(&LIMITS)
            .chain(&TAKEOFF)
            .map(|s| format!("{s:#x}"))
            .collect::<Vec<_>>()
            .join(", "),
        if game.is_none() {
            " (no --game)".to_string()
        } else {
            format!(" ({no_setup} with no loadable setup)")
        }
    );
    let _ = writeln!(
        md,
        "- pairs that ran the ported query: {}",
        counts.get("query:port").copied().unwrap_or(0)
    );
    let _ = writeln!(
        md,
        "- respawn pairs (`0x54 -> 4`, the body teleports) scored in the `respawn` row: {respawns}"
    );
    md.push_str(
        "- ORACLE-FED reads (from record N+1): the query outputs only where the record has no \
         `wave2` (the ok flags are read twice a frame, one per query); `flight_orientation` \
         (FUN_004d5bc0 unread), `duck_ratio` (table 0x90cd2c unrecorded), `clip_finished` (no \
         `timers` region), `pelvis_bone` (the pelvis bone, animation), `anim_offset` \
         (FUN_004d7430, channels 1..9 unrecorded), `jump_settle` (FUN_004d5bc0 in the jump's board \
         update) whenever the step needs them:\n",
    );
    for name in oracle_reads() {
        let n = counts.get(&format!("oracle:{name}")).copied().unwrap_or(0);
        let _ = writeln!(md, "  - `{name}`: {n} reads");
    }
    let other: Vec<_> = counts
        .iter()
        .filter(|(k, _)| !k.starts_with("oracle:") && k.as_str() != "query:port")
        .collect();
    if !other.is_empty() {
        md.push_str(
            "- unported paths and fallbacks taken (frames; the step stops or skips there):\n",
        );
        for (k, n) in other {
            let _ = writeln!(md, "  - `{k}`: {n}");
        }
    }

    match out {
        Some(p) => {
            if let Err(e) = std::fs::write(&p, &md) {
                eprintln!("{p}: {e}");
                std::process::exit(1);
            }
            eprintln!("wrote {p}");
        }
        None => print!("{md}"),
    }
}
