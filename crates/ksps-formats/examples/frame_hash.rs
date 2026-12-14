//! Native vs wasm check of the engine's float maths (plan 11, Task 21).
//!
//!   frame_hash pack <game_dir> <out.pack>      (native; writes install data, keep it untracked)
//!   frame_hash run <in.pack> <BEACH> [ticks]   (any target; prints one hash per tick, then a chain)
//!
//! The pack is a plain concatenation: u32 file count, then per file
//! (u32 path length, path, u64 length, bytes), then u64 table length and
//! the `ExeTables::to_bytes` form. `run` builds a `MemInstall` from it and
//! runs seed 7 for a fixed stick stream, so a wasm run needs no access to
//! the install, only to the one packed file.

use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::engine::session::Session;
use ksps_formats::engine::state::Inputs;
use ksps_formats::install::{DirInstall, Install, MemInstall, RecordingInstall};

const BEACHES: [&str; 4] = ["SEBASTIAN", "TRESTLES", "INDOOR", "PIPELINE"];

fn stream(n: u32) -> Vec<Inputs> {
    (0..n)
        .map(|t| {
            let turn = (t / 90) % 2;
            let phase = (t % 90) as f32 / 90.0;
            Inputs {
                stick_x: if turn == 0 { 0.2 + 0.7 * phase } else { -0.2 - 0.7 * phase },
                stick_y: if t < 120 { 1.0 } else { 0.9 * (phase * 6.28).sin() },
                buttons: [0, 1, 2, 4, 8, 3, 5, 9][((t / 20) % 8) as usize],
            }
        })
        .collect()
}

fn fnv(h: &mut u64, s: &str) {
    for b in s.bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100_0000_01b3);
    }
}

fn hash_of(s: &Session) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    fnv(&mut h, &format!("{:?}", s.rider()));
    fnv(&mut h, &format!("{:?}", s.wave()));
    fnv(&mut h, &format!("{:?}", s.pelvis_bone()));
    fnv(&mut h, &format!("{:?}", s.notes()));
    fnv(&mut h, &format!("{:?}", s.seeds()));
    fnv(&mut h, &format!("{:?}", s.timers()));
    h
}

fn pack(game: &str, out: &str) {
    let dir = DirInstall::new(std::path::Path::new(game));
    // Only what the engine opens for the four beaches: the whole install is
    // too big for a 32-bit wasm heap.
    let rec = RecordingInstall::new(DirInstall::new(std::path::Path::new(game)));
    for beach in BEACHES {
        Session::from_install(&rec, beach, 7).expect("session");
    }
    let files = rec.opened();
    let mut v: Vec<u8> = Vec::new();
    v.extend((files.len() as u32).to_le_bytes());
    for f in &files {
        let b = dir.read(f).expect("file readable");
        v.extend((f.len() as u32).to_le_bytes());
        v.extend(f.as_bytes());
        v.extend((b.len() as u64).to_le_bytes());
        v.extend(b.iter());
    }
    let t = dir.exe_tables().expect("executable tables").to_bytes();
    v.extend((t.len() as u64).to_le_bytes());
    v.extend(t);
    std::fs::write(out, v).expect("write pack");
}

fn unpack(path: &str) -> MemInstall {
    use std::io::Read;
    let mut r = std::io::BufReader::new(std::fs::File::open(path).expect("open pack"));
    let mut take = |n: usize| {
        let mut v = vec![0u8; n];
        r.read_exact(&mut v).expect("read pack");
        v
    };
    let n = u32::from_le_bytes(take(4).try_into().unwrap());
    let mut m = MemInstall::new();
    for _ in 0..n {
        let pl = u32::from_le_bytes(take(4).try_into().unwrap()) as usize;
        let p = String::from_utf8(take(pl)).unwrap();
        let l = u64::from_le_bytes(take(8).try_into().unwrap()) as usize;
        m.insert(&p, take(l).into());
    }
    let tl = u64::from_le_bytes(take(8).try_into().unwrap()) as usize;
    m.set_tables(ExeTables::from_bytes(&take(tl)).expect("tables"));
    m
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("pack") => pack(&a[2], &a[3]),
        Some("run") => {
            let mem = unpack(&a[2]);
            let ticks: u32 = a.get(4).map_or(3600, |s| s.parse().unwrap());
            let mut s = Session::from_install(&mem, &a[3], 7).expect("session");
            let mut chain = 0u64;
            for (t, i) in stream(ticks).into_iter().enumerate() {
                s.tick(i);
                let h = hash_of(&s);
                chain = chain.rotate_left(5) ^ h;
                println!("{t} {h:016x}");
                if std::env::var("FH_DUMP").ok().and_then(|v| v.parse::<usize>().ok()) == Some(t) {
                    eprintln!("RIDER {:?}\nWAVE {:?}\nBONE {:?}\nNOTES {:?}\nSEEDS {:?}\nTIMERS {:?}", s.rider(), s.wave(), s.pelvis_bone(), s.notes(), s.seeds(), s.timers());
                }
            }
            println!("chain {} {chain:016x}", a[3]);
        }
        _ => eprintln!("usage: frame_hash pack <game_dir> <out> | run <pack> <BEACH> [ticks]"),
    }
}
