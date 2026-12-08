//! AIR.md: name and length of the clips the mode-6 arms 0x25, 0x12, 0x11
//! (and the 0x11 exit's FUN_004db360 table) set, from the install: manifest
//! 0 of `REPLAY8.RPL` names the id, the `.ANMX` header word at `+0x10` is the
//! length the controller takes (TAKEOFF.md 3.2). With `--json`, prints
//! `{"id": length, ...}` for every id given (the checker's input; written
//! under .superpowers/lane/, never tracked).
//!
//!   air_clips GAME_DIR [--json] [ID ...]
use std::path::Path;

use ksps_formats::engine::takeoff::load_clip_lengths;
use ksps_formats::replay;

const IDS: &[(u16, &str)] = &[
    (0x113, "0x25 first pass (blend 0.1, once)"),
    (0x10e, "0x12 first pass (blend 0.1, once)"),
    (0x13, "0x11 first pass, 0xd9c & 4 clear (0x4d544a)"),
    (0x14, "0x11 first pass, 0xd9c & 4 set"),
    (0x10f, "0x57 first pass (mode 2, blend 0.3)"),
];

fn find(dir: &Path, want: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find(&p, want) {
                return Some(f);
            }
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(want) {
            return Some(p);
        }
    }
    None
}

fn main() {
    let mut args = std::env::args().skip(1);
    let game = args.next().expect("usage: air_clips GAME_DIR [--json] [ID ...]");
    let rest: Vec<String> = args.collect();
    let json = rest.iter().any(|a| a == "--json");
    let extra: Vec<u16> = rest
        .iter()
        .filter(|a| *a != "--json")
        .map(|a| u16::from_str_radix(a.trim_start_matches("0x"), 16).expect("hex id"))
        .collect();
    let game = Path::new(&game);
    let lens = load_clip_lengths(game).expect("no REPLAY8.RPL / clip data under GAME_DIR");
    if json {
        let ids: Vec<u16> = if extra.is_empty() { lens.keys().copied().collect() } else { extra };
        let body: Vec<String> = ids
            .iter()
            .filter_map(|id| lens.get(id).map(|l| format!("\"{id}\": {:?}", l)))
            .collect();
        println!("{{{}}}", body.join(", "));
        return;
    }
    let rpl = find(game, "REPLAY8.RPL").expect("REPLAY8.RPL");
    let r = replay::parse(&std::fs::read(rpl).unwrap()).expect("parse REPLAY8.RPL");
    let mut ids: Vec<(u16, String)> = IDS.iter().map(|(i, u)| (*i, u.to_string())).collect();
    ids.extend(extra.iter().map(|i| (*i, String::from("(asked)"))));
    for (id, use_) in ids {
        let name = r.clip_name(id).unwrap_or("?");
        match lens.get(&id) {
            Some(l) => println!("{id:#x}\t{name}\t{l} ({:#010x})\t{use_}", l.to_bits()),
            None => println!("{id:#x}\t{name}\t-\t{use_}"),
        }
    }
}
