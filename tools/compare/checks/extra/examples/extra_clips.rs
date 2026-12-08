//! EXTRA.md: name and length of the clips the states 0x07, 0x56 and 0x2c set
//! (and the 0x2b/0x31 mirror clips), from the install: manifest 0 of
//! `REPLAY8.RPL` names the id, the `.ANMX` header word at `+0x10` is the
//! length the controller takes (TAKEOFF.md 3.2). Prints one line per id.
//!
//!   extra_clips GAME_DIR
use std::path::Path;

use ksps_formats::engine::takeoff::load_clip_lengths;
use ksps_formats::replay;

const IDS: &[(u16, &str)] = &[
    (0xf7, "0x07 entry (blend 0.3, once)"),
    (0xf8, "0x07 after 0xf7 ends (looped)"),
    (0xf9, "0x07 after the 1 s timer (once)"),
    (0xff, "0x07 exit back to 5 (blend 0.3, once)"),
    (0x151, "0x56 entry (blend 0.3, once)"),
    (0x0c, "0x31 -> 0x2c, 0x190c = 0 (looped)"),
    (0x0d, "0x31 -> 0x2c, 0x190c = 1; 0x2b with 0x190c = 0"),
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
    let game = std::env::args().nth(1).expect("usage: extra_clips GAME_DIR");
    let game = Path::new(&game);
    let lens = load_clip_lengths(game).expect("no REPLAY8.RPL / clip data under GAME_DIR");
    let rpl = find(game, "REPLAY8.RPL").expect("REPLAY8.RPL");
    let r = replay::parse(&std::fs::read(rpl).unwrap()).expect("parse REPLAY8.RPL");
    for (id, use_) in IDS {
        let name = r.clip_name(*id).unwrap_or("?");
        match lens.get(id) {
            Some(l) => println!("{id:#x}\t{name}\t{l} ({:#010x})\t{use_}", l.to_bits()),
            None => println!("{id:#x}\t{name}\t-\t{use_}"),
        }
    }
}
