//! SCRATCH: the respawn record's momentum = one mode-4 board update from zero momentum.
use std::path::Path;
use ksps_formats::engine::ride::{self, DBG, TIMERS};
use ksps_formats::engine::step::World;
use ksps_formats::engine::{WaveSetup, frame_from};
use ksps_formats::snapshot;
fn ru(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn main() {
    let _n_clips = ksps_formats::engine::ride::load_clip_durs(std::path::Path::new("C:/Projs/KSPS/Kelly Slater's Pro Surfer/Game/Data"));
    let a: Vec<String> = std::env::args().skip(1).collect();
    let game = Path::new("C:/Projs/KSPS/Kelly Slater's Pro Surfer");
    for f in &a {
        let (header, records) = snapshot::open(Path::new(f)).unwrap();
        let beach = header.beach.to_ascii_uppercase();
        let fr: Vec<_> = records.filter_map(|r| frame_from(&header, &r)).collect();
        let (mut n, mut worst) = (0, 0f32);
        let mut scan: std::collections::BTreeMap<(usize, usize), (f32, usize)> = Default::default();
        for i in 1..fr.len() {
            let (p, r) = (&fr[i - 1], &fr[i]);
            if !(p.rider.state == 0x54 && r.rider.state == 4 && r.frame == p.frame + 1) { continue; }
            let setup = WaveSetup::load(game, &beach, ru(&r.wave.raw, 32)).ok();
            let mut cur = r.rider.clone();
            cur.momentum = [0.0; 3];
            cur.raw_body[0x6c..0x78].fill(0);
            if std::env::var("RY").is_ok() {
                let rows: [f32; 12] = [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0];
                for (k, v) in rows.iter().enumerate() { cur.raw_body[0x2c + 4 * k..0x30 + 4 * k].copy_from_slice(&v.to_le_bytes()); }
                cur.rot = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
            }
            let world = World { setup: setup.as_ref(), wave: &r.wave, oracle: None, prev_buttons: p.inputs.buttons, prev_wave: Some(&p.wave) };
            // PRE=k: k passes with h = 0 first (the player updates inside
            // FUN_004cbf80, section 3.5), then the frame with the record's dt.
            // The respawn record's `h` (body +0x80) is 0: its last write is
            // that h = 0 update.
            let pre: usize = std::env::var("PRE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
            let run = |c0: &ksps_formats::engine::RiderState| {
                TIMERS.with(|t| *t.borrow_mut() = (r.timers.clone(), None));
                DBG.with(|d| d.borrow_mut().clear());
                let mut c = c0.clone();
                for _ in 0..pre {
                    c = ride::ride_step(&c, &r.inputs, 0.0, &world).unwrap();
                    ride::take_counts();
                }
                let o = ride::ride_step(&c, &r.inputs, r.dt, &world).unwrap();
                ride::take_counts();
                o
            };
            let dist = |m: [f32; 3]| ((m[0]-r.rider.momentum[0]).powi(2)+(m[1]-r.rider.momentum[1]).powi(2)+(m[2]-r.rider.momentum[2]).powi(2)).sqrt();
            let out = run(&cur);
            // SCAN=1: which of record N's (the 0x54 record's) player and body
            // words, put in place of the respawn record's, move the
            // prediction towards the recorded momentum.
            if std::env::var("SCAN").is_ok() {
                let e0 = dist(out.momentum);
                for (reg, len) in [(0usize, cur.raw_player.len()), (1, cur.raw_body.len())] {
                    for o in (0..len).step_by(4) {
                        let (src, dst) = if reg == 0 { (&p.rider.raw_player, &cur.raw_player) } else { (&p.rider.raw_body, &cur.raw_body) };
                        if src[o..o + 4] == dst[o..o + 4] { continue; }
                        let mut c = cur.clone();
                        if reg == 0 { c.raw_player[o..o + 4].copy_from_slice(&p.rider.raw_player[o..o + 4]); } else { c.raw_body[o..o + 4].copy_from_slice(&p.rider.raw_body[o..o + 4]); }
                        let e = dist(run(&c).momentum);
                        *scan.entry((reg, o)).or_insert((0f32, 0usize)) = { let v = scan.get(&(reg, o)).copied().unwrap_or((0.0, 0)); (v.0 + (e0 - e), v.1 + 1) };
                    }
                }
            }
            let d = dist(out.momentum);
            n += 1; worst = worst.max(d);
            if n <= 2 { println!("{} frame {} pred {:?} rec {:?} dt {}", f, r.frame, out.momentum, r.rider.momentum, r.dt); }
        }
        println!("{f}: {n} respawns, momentum max err {worst:.2e}");
        if !scan.is_empty() {
            let mut v: Vec<_> = scan.into_iter().collect();
            v.sort_by(|x, y| y.1.0.partial_cmp(&x.1.0).unwrap());
            for ((reg, o), (gain, k)) in v.into_iter().take(12) {
                println!("  {} +{o:#x}: total error reduction {gain:.3e} over {k} respawns", if reg == 0 { "player" } else { "body" });
            }
        }
    }
}
