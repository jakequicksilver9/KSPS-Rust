//! SCRATCH: the respawn record's momentum = one mode-4 board update from zero momentum.
use std::path::Path;
use ksp_formats::engine::ride::{self, DBG, TIMERS};
use ksp_formats::engine::step::World;
use ksp_formats::engine::{WaveSetup, frame_from};
use ksp_formats::snapshot;
fn ru(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn main() {
    let _n_clips = ksp_formats::engine::ride::load_clip_durs(std::path::Path::new("C:/Projs/KSP/Kelly Slater's Pro Surfer/Game/Data"));
    let a: Vec<String> = std::env::args().skip(1).collect();
    let game = Path::new("C:/Projs/KSP/Kelly Slater's Pro Surfer");
    for f in &a {
        let (header, records) = snapshot::open(Path::new(f)).unwrap();
        let beach = header.beach.to_ascii_uppercase();
        let fr: Vec<_> = records.filter_map(|r| frame_from(&header, &r)).collect();
        let (mut n, mut worst) = (0, 0f32);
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
            TIMERS.with(|t| *t.borrow_mut() = (r.timers.clone(), None));
            DBG.with(|d| d.borrow_mut().clear());
            let out = ride::ride_step(&cur, &r.inputs, p.h, &world).unwrap();
            ride::take_counts();
            let d = ((out.momentum[0]-r.rider.momentum[0]).powi(2)+(out.momentum[1]-r.rider.momentum[1]).powi(2)+(out.momentum[2]-r.rider.momentum[2]).powi(2)).sqrt();
            n += 1; worst = worst.max(d);
            if n <= 2 { println!("{} frame {} pred {:?} rec {:?} h {}", f, r.frame, out.momentum, r.rider.momentum, p.h); }
        }
        println!("{f}: {n} respawns, momentum max err {worst:.2e}");
    }
}
