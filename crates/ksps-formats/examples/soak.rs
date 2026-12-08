//! Long random-input soak of the play session.
//!
//! `soak <data dir> <BEACH> [--ticks 36000] [--seed n] [--policy random|surfer]`
//!
//! Drives `Session` for `ticks` ticks with random held inputs (each held for 10..90
//! ticks). `surfer` biases towards paddle, stand-up and carving so the run reaches
//! riding states more often. Reports ticks and entries per state, unported entries,
//! note counts, respawns, NaNs, and the largest rider-to-body distance. A panic is
//! caught and reported (exit 1).

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use ksps_formats::engine::step::ported;
use ksps_formats::engine::{Inputs, Session};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

fn finite(r: &ksps_formats::engine::RiderState) -> bool {
    r.pos.iter().chain(&r.body_pos).chain(&r.velocity).chain(&r.momentum).all(|v| v.is_finite())
        && r.rot.iter().flatten().all(|v| v.is_finite())
}

fn main() {
    let mut a = std::env::args().skip(1);
    let dir: PathBuf = a.next().expect("data dir").into();
    let beach = a.next().expect("beach");
    let (mut ticks, mut seed, mut policy) = (36000usize, 1u32, "random".to_string());
    while let Some(k) = a.next() {
        match k.as_str() {
            "--ticks" => ticks = a.next().unwrap().parse().unwrap(),
            "--seed" => seed = a.next().unwrap().parse().unwrap(),
            "--policy" => policy = a.next().unwrap(),
            _ => panic!("bad arg {k}"),
        }
    }
    let r = catch_unwind(AssertUnwindSafe(|| run(&dir, &beach, ticks, seed, &policy)));
    if r.is_err() {
        eprintln!("PANIC in {beach} seed {seed} {policy}");
        std::process::exit(1);
    }
}

fn run(dir: &PathBuf, beach: &str, ticks: usize, seed: u32, policy: &str) {
    let mut s = Session::with_seed(dir, beach, seed).expect("session");
    let mut rng = Rng(seed as u64 * 7919 + 13);
    let mut cur = Inputs { stick_x: 0.0, stick_y: 0.0, buttons: 0 };
    let mut hold = 0;
    let mut ticks_in: BTreeMap<u32, usize> = BTreeMap::new();
    let mut entries: BTreeMap<u32, usize> = BTreeMap::new();
    let mut notes: BTreeMap<String, usize> = BTreeMap::new();
    let (mut nan, mut unported_runs, mut last) = (0usize, 0usize, u32::MAX);
    let mut maxd = 0f32;
    let mut maxd_state = 0;
    let (mut wipes, mut longest_unp, mut unp) = (0usize, 0usize, 0usize);
    for t in 0..ticks {
        if hold == 0 {
            hold = 10 + rng.below(80) as usize;
            let st = s.rider().state;
            let surfer = policy == "surfer";
            let ax = |r: u32| match r { 0 => -1.0, 1 => 1.0, _ => 0.0 };
            cur.stick_x = ax(rng.below(3));
            cur.stick_y = if surfer && matches!(st, 5 | 6) { -1.0 } else { ax(rng.below(3)) };
            cur.buttons = if surfer && matches!(st, 5 | 6) && rng.below(3) == 0 {
                1
            } else if rng.below(2) == 0 {
                0
            } else {
                rng.below(64)
            };
            if surfer && matches!(st, 0x4a | 0x3d | 0x32 | 0x1c) && rng.below(3) != 0 {
                cur.buttons &= 0x22; // jump / spin-ish only, keep carving
            }
        }
        hold -= 1;
        s.tick(cur.clone());
        let r = s.rider();
        if !finite(r) {
            nan += 1;
            if nan == 1 {
                eprintln!("NaN at tick {t} state {:#x}", r.state);
            }
        }
        *ticks_in.entry(r.state).or_default() += 1;
        if r.state != last {
            *entries.entry(r.state).or_default() += 1;
            if r.state == 0x54 {
                wipes += 1;
            }
            last = r.state;
        }
        if !ported(r.state) {
            unp += 1;
            if unp == 1 {
                unported_runs += 1;
            }
            longest_unp = longest_unp.max(unp);
        } else {
            unp = 0;
        }
        let d = (0..3).map(|i| (r.pos[i] - r.body_pos[i]).powi(2)).sum::<f32>().sqrt();
        if d > maxd {
            maxd = d;
            maxd_state = r.state;
        }
        for n in s.notes() {
            // fold the per-state suffix, keep the first words
            let key = if n.starts_with("not ported: state") { "not ported: state".to_string() } else { n.clone() };
            *notes.entry(key).or_default() += 1;
        }
    }
    println!("== {beach} seed {seed} policy {policy} ticks {ticks} ({:.0} s)", ticks as f32 / 60.0);
    println!("NaN ticks {nan}; respawns (reseeds) {}; wipe-outs {wipes}; unported episodes {unported_runs} (longest {longest_unp} ticks); max pos-body distance {maxd:.1} (state {:#x})", s.seeds().len() - 1, maxd_state);
    println!("state | ported | entries | ticks");
    for (st, n) in &ticks_in {
        println!("{:#04x} | {} | {} | {}", st, if ported(*st) { "yes" } else { "NO" }, entries.get(st).unwrap_or(&0), n);
    }
    println!("notes:");
    for (k, n) in &notes {
        println!("  {n:7}  {k}");
    }
}
