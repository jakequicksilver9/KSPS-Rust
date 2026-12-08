//! List every recorded state change with the engine's one-step prediction.
//!
//! `handover <snap>... --game <dir>`
//!
//! For every pair of records that `stepcheck` scores (consecutive, or a
//! respawn pair) whose real state changes from record N to N+1, prints one
//! tab-separated line:
//!
//! `file  frame  state_N  mode_N  state_N+1  mode_N+1  predicted  pos_err  speed_err_rel  oracle`
//!
//! (states in hex). The step is the same as `stepcheck`'s (`score_step` /
//! `score_respawn` with the recorded wave's setup), so its ORACLE-FED reads
//! are those listed in `stepcheck`'s footer; `oracle` names the ones this
//! pair's step took (comma separated, `-` for none), and the totals over the
//! run are printed on stderr at the end. Read by
//! `tools/compare/checks/chains_plan5.py`.
//!
//! The tables are the played row's, as `stepcheck`'s (AIRFIX.md (e),
//! `common/played_row.rs`); `--row-word` loads the recorded word's.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use ksps_formats::engine::score::{consecutive, respawn_pair, score_pair};
use ksps_formats::engine::state::field;
use ksps_formats::engine::{Frame, WaveSetup, World, frame_from, oracle_reads, ride, step};
use ksps_formats::snapshot;

#[path = "common/played_row.rs"]
mod played_row;

fn mode(f: &Frame) -> u32 {
    let o = field("mode").expect("field map has mode").offset;
    f.rider
        .raw_player
        .get(o..o + 4)
        .map_or(u32::MAX, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn main() {
    let mut files = Vec::new();
    let mut game: Option<PathBuf> = None;
    let mut by_word = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--game" => game = Some(args.next().expect("--game <dir>").into()),
            "--row-word" => by_word = true,
            _ => files.push(a),
        }
    }
    let Some(game) = game else {
        eprintln!("usage: handover <snap>... --game <dir>");
        std::process::exit(2);
    };
    let mut setups: HashMap<(String, u32), Option<WaveSetup>> = HashMap::new();
    let mut pairs = 0usize;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for f in &files {
        let (header, records) = match snapshot::open(Path::new(f)) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        };
        let beach = header.beach.to_ascii_uppercase();
        let rows = (!by_word).then(|| played_row::played_rows(&game, &beach, Path::new(f)));
        if let Some(d) = rows.as_ref().map(|m| m.describe()).filter(|d| !d.is_empty()) {
            eprintln!("{f}: played row: {d}");
        }
        let mut prev: Option<Frame> = None;
        for r in records {
            let cur = frame_from(&header, &r);
            if let (Some(a), Some(b)) = (&prev, &cur) {
                let resp = respawn_pair(a, b);
                if consecutive(a, b) || resp {
                    pairs += 1;
                    if a.rider.state != b.rider.state {
                        let word = played_row::row_word(&b.wave.raw);
                        let rw_wave = rows.as_ref().map_or(word, |m| m.row(word));
                        let setup = setups
                            .entry((beach.clone(), rw_wave))
                            .or_insert_with(|| WaveSetup::load(&game, &beach, rw_wave).ok())
                            .as_ref();
                        let world = World {
                            setup,
                            wave: &b.wave,
                            oracle: Some(&b.rider),
                            prev_buttons: a.inputs.buttons,
                            prev_wave: Some(&a.wave),
                            timers: a.timers.as_deref(),
                        };
                        // As score_respawn: the respawn zeroes record N+1's h.
                        let h = if resp && b.h <= 0.0 { a.h } else { b.h };
                        let p = step(&a.rider, &b.inputs, h, &world);
                        let s = score_pair(a, b, &p);
                        let mut reads = Vec::new();
                        for (k, n) in ride::take_counts() {
                            if let Some(name) = k.strip_prefix("oracle:") {
                                reads.push(name.to_string());
                            }
                            *counts.entry(k).or_default() += n;
                        }
                        let reads = if reads.is_empty() { "-".to_string() } else { reads.join(",") };
                        println!(
                            "{f}\t{}\t{:#x}\t{}\t{:#x}\t{}\t{:#x}\t{:.4e}\t{:.4e}\t{reads}",
                            b.frame,
                            a.rider.state,
                            mode(a),
                            b.rider.state,
                            mode(b),
                            p.state,
                            s.pos_err,
                            s.speed_err_rel
                        );
                    }
                }
            }
            prev = cur;
        }
    }
    eprintln!("pairs {pairs}");
    for name in oracle_reads() {
        let n = counts.get(&format!("oracle:{name}")).copied().unwrap_or(0);
        eprintln!("oracle {name} {n}");
    }
    for (k, n) in counts.iter().filter(|(k, _)| !k.starts_with("oracle:") && k.as_str() != "query:port") {
        eprintln!("other {k} {n}");
    }
}
