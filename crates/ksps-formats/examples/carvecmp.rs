//! Turn vs carve: the engine from the same start as a live trial.
//!
//! `carvecmp <snap> --game <dir>`: seeds `Session::from_frame` from record 0
//! and ticks it with each later record's inputs; prints per tick the real
//! and the engine's state, maneuver, lean, turn rate, thrust and yaw.
use std::path::{Path, PathBuf};

use ksps_formats::engine::{Inputs, Session, frame_from};
use ksps_formats::snapshot;

fn f(p: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(p[o..o + 4].try_into().unwrap())
}
fn u(p: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(p[o..o + 4].try_into().unwrap())
}
fn yaw(rot: &[[f32; 3]; 3]) -> f32 {
    (-rot[0][2]).atan2(-rot[0][0])
}

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("carvecmp <snap> --game <dir>");
    let mut game: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        if a == "--game" {
            game = args.next().map(Into::into);
        }
    }
    let game = game.expect("--game");
    let (header, records) = snapshot::open(Path::new(&file)).expect("open");
    let beach = header.beach.to_ascii_uppercase();
    let frames: Vec<_> = records.filter_map(|r| frame_from(&header, &r)).collect();
    let seed = &frames[0];
    let mut s = Session::from_frame(&game, &beach, seed, seed.timers.clone(), 1).expect("session");
    println!("# {file} ({beach}), {} records", frames.len());
    println!("i real:st man lean turn thrust yaw | eng:st man lean turn thrust yaw");
    for (i, fr) in frames.iter().enumerate().skip(1) {
        s.tick(Inputs { ..fr.inputs });
        let (p, e) = (&fr.rider.raw_player, &s.rider().raw_player);
        println!(
            "{i} {:#x} {:#x} {:.4} {:.3} {:.3} {:.3} | {:#x} {:#x} {:.4} {:.3} {:.3} {:.3}",
            u(p, 0x2c), u(p, 0xdd4), f(p, 0xd20), f(p, 0xdd8), f(p, 0x384), yaw(&fr.rider.rot),
            u(e, 0x2c), u(e, 0xdd4), f(e, 0xd20), f(e, 0xdd8), f(e, 0x384), yaw(&s.rider().rot),
        );
    }
}
