//! Score the rider core's step against real recorded frames.
//!
//! `stepcheck <snap>... [--out captures/compare/scoreboard.md]`
//!
//! For every consecutive pair of rider frames, predicts the next frame from
//! the first (with the second's inputs and step length, which are the ones the
//! step uses) and scores it per real state. Demo frames are excluded.

use std::path::Path;

use ksp_formats::engine::score::{Table, consecutive, score_step};
use ksp_formats::engine::{frame_from, step};
use ksp_formats::snapshot;

fn main() {
    let mut files = Vec::new();
    let mut out = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--out" {
            out = args.next();
        } else {
            files.push(a);
        }
    }
    if files.is_empty() {
        eprintln!("usage: stepcheck <snap>... [--out scoreboard.md]");
        std::process::exit(2);
    }

    let mut table = Table::default();
    for f in &files {
        let (header, records) = match snapshot::open(Path::new(f)) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        };
        let mut prev = None;
        let (mut scored, mut skipped) = (0usize, 0usize);
        for r in records {
            let cur = frame_from(&header, &r);
            if prev.is_some() || cur.is_some() {
                match (&prev, &cur) {
                    (Some(a), Some(b)) if consecutive(a, b) => {
                        table.add(score_step(a, b, step));
                        scored += 1;
                    }
                    // Not consecutive, or a no-rider frame on either side.
                    _ => {
                        table.skipped();
                        skipped += 1;
                    }
                }
            }
            prev = cur;
        }
        eprintln!("{f}: {scored} pairs scored, {skipped} skipped");
        if scored == 0 {
            eprintln!("{f}: nothing scored (demo-only or no consecutive rider frames)");
        }
    }

    let md = table.render();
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
