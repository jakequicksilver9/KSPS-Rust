//! TAKEOFF.md section 8: trace a step or a chain from FRAME, carrying everything
//! forward (only N+1's inputs, h and wave globals are read).
//!   takeoff_trace FILE FRAME [STEPS]   (V=1 prints every step, SUM=1 only the summary)
use std::path::Path;
use ksp_formats::engine::ride::{self, DBG, TIMERS, TRACK_OUT, Track};
use ksp_formats::engine::step::World;
use ksp_formats::engine::{Frame, WaveSetup, frame_from};
use ksp_formats::snapshot;

fn rf(b: &[u8], o: usize) -> f32 { f32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn ru(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn rv(b: &[u8], o: usize) -> [f32; 3] { [rf(b, o), rf(b, o + 4), rf(b, o + 8)] }

fn show(tag: &str, f: &Frame, t: &Option<Vec<u8>>) {
    let p = &f.rider.raw_player;
    let b = &f.rider.raw_body;
    println!("[{tag}] frame {} state {:#x} 0x30 {:#x} mode {} h {:.9} stick ({}, {}) buttons {:#x}", f.frame, f.rider.state, ru(p, 0x30), ru(p, 0x34), f.h, f.inputs.stick_x, f.inputs.stick_y, f.inputs.buttons);
    println!("  pos {:?} mom {:?} mass {}", f.rider.body_pos, f.rider.momentum, rf(b, 0));
    println!("  R0 {:?} R1 {:?} R2 {:?}", rv(b, 0x2c), rv(b, 0x3c), rv(b, 0x4c));
    println!("  lean {:.9} zone {} thrust(P+0x384) {:.7} 0x15c8 {:.7} 0x168 {} 0x16c {} clip {:#x} 0x18d4 {:#x} 0x190c {} 0x19cc {}",
        rf(p, 0xd20), ru(p, 0xdb4), rf(p, 0x384), rf(p, 0x15c8), ru(p, 0x168), p[0x16c], u16::from_le_bytes(p[0x210..0x212].try_into().unwrap()), ru(p, 0x18d4), ru(p, 0x190c), ru(p, 0x19cc));
    println!("  surface_point {:?} M+4 {}", rv(p, 0xdf4), rf(p, 0x370));
    if let Some(t) = t { println!("  track {:?}", Track::from(t, 8)); }
}

fn main() {
    let _n_clips = ksp_formats::engine::ride::load_clip_durs(std::path::Path::new("C:/Projs/KSP/Kelly Slater's Pro Surfer/Game/Data"));
    let a: Vec<String> = std::env::args().skip(1).collect();
    let want: u32 = a[1].trim().parse().unwrap();
    let n: usize = a.get(2).map(|s| s.parse().unwrap()).unwrap_or(1);
    let game = Path::new("C:/Projs/KSP/Kelly Slater's Pro Surfer");
    let (header, records) = snapshot::open(Path::new(&a[0])).unwrap();
    let beach = header.beach.to_ascii_uppercase();
    let frames: Vec<(Frame, Option<Vec<u8>>)> = records.filter_map(|r| frame_from(&header, &r).map(|f| { let t = f.timers.clone(); (f, t) })).collect();
    let i0 = frames.iter().position(|(f, _)| f.frame == want).expect("frame");
    if i0 + 1 >= frames.len() {
        println!("SUMMARY start {want} steps 0 end_state - (the file ends)");
        return;
    }
    let n = n.min(frames.len() - 1 - i0);
    let setup = WaveSetup::load(game, &beach, ru(&frames[i0 + 1].0.wave.raw, 32)).ok();
    let (mut cur, mut track) = (frames[i0].0.rider.clone(), frames[i0].1.clone());
    if std::env::var("SUM").is_err() { show("N", &frames[i0].0, &frames[i0].1); }
    let mut mx = (0usize, 0f32, 0f32, 0f32, 0f32, 0u32);
    let (mut prone_m, mut stand_m, mut prone_p, mut stand_p) = (0f32, 0f32, 0f32, 0f32);
    let quiet = std::env::var("SUM").is_ok();
    for k in 0..n {
        let (a, _) = &frames[i0 + k];
        let (b, tb) = &frames[i0 + k + 1];
        let world = World { setup: setup.as_ref(), wave: &b.wave, oracle: None, prev_buttons: a.inputs.buttons, prev_wave: Some(&a.wave) };
        TIMERS.with(|t| *t.borrow_mut() = (track.clone(), None));
        DBG.with(|d| d.borrow_mut().clear());
        let p = ride::ride_step(&cur, &b.inputs, b.h, &world).expect("step");
        let counts = ride::take_counts();
        if let (Some(tr), Some(mut buf)) = (TRACK_OUT.with(|o| *o.borrow()), track.clone()) {
            buf[8 + 0x48..8 + 0x4c].copy_from_slice(&tr.t.to_le_bytes());
            buf[8 + 0x4c..8 + 0x50].copy_from_slice(&tr.dt.to_le_bytes());
            buf[8 + 0x50..8 + 0x54].copy_from_slice(&tr.dur.to_le_bytes());
            buf[8 + 0x58..8 + 0x5c].copy_from_slice(&tr.blend.to_le_bytes());
            buf[8 + 0x5c..8 + 0x60].copy_from_slice(&tr.elapsed.to_le_bytes());
            buf[8 + 0x60..8 + 0x64].copy_from_slice(&tr.flags.to_le_bytes());
            buf[8 + 0x64..8 + 0x66].copy_from_slice(&tr.lc.to_le_bytes());
            track = Some(buf);
        }
        let d = |x: [f32; 3], y: [f32; 3]| ((x[0]-y[0]).powi(2)+(x[1]-y[1]).powi(2)+(x[2]-y[2]).powi(2)).sqrt();
        if n == 1 || std::env::var("V").is_ok() {
            println!("step -> {} inputs stick ({}, {}) buttons {:#x} prev {:#x} h {:.9}", b.frame, b.inputs.stick_x, b.inputs.stick_y, b.inputs.buttons, a.inputs.buttons, b.h);
            DBG.with(|dd| { for (k, v) in dd.borrow().iter() { println!("    {k} = {v:.7}"); } });
            println!("  counts {counts:?}");
            let fake = Frame { rider: p.clone(), timers: track.clone(), ..b.clone() };
            show("pred", &fake, &track);
            show("real", b, tb);
        }
        let tr_p = track.as_ref().map(|t| Track::from(t, 8));
        let tr_r = tb.as_ref().map(|t| Track::from(t, 8));
        mx.0 = k + 1; mx.1 = mx.1.max(d(p.body_pos, b.rider.body_pos)); mx.2 = mx.2.max(d(p.momentum, b.rider.momentum)); mx.3 = mx.3.max((rf(&p.raw_player, 0xd20) - rf(&b.rider.raw_player, 0xd20)).abs());
        if let (Some(x), Some(y)) = (tr_p, tr_r) { mx.4 = mx.4.max((x.t - y.t).abs()); }
        mx.5 = b.rider.state;
        if a.rider.state == 2 { stand_m = stand_m.max(d(p.momentum, b.rider.momentum)); stand_p = stand_p.max(d(p.body_pos, b.rider.body_pos)); } else if matches!(a.rider.state, 4 | 5 | 6) { prone_m = prone_m.max(d(p.momentum, b.rider.momentum)); prone_p = prone_p.max(d(p.body_pos, b.rider.body_pos)); }
        if !quiet { println!("  #{k} {} state pred {:#x} real {:#x} dpos {:.2e} dmom {:.2e} dlean {:.2e} track t {:?}/{:?}", b.frame, p.state, b.rider.state, d(p.body_pos, b.rider.body_pos), d(p.momentum, b.rider.momentum), (rf(&p.raw_player, 0xd20) - rf(&b.rider.raw_player, 0xd20)).abs(), tr_p.map(|t| t.t), tr_r.map(|t| t.t)); }
        cur = p;
        if cur.state != b.rider.state { println!("  state diverged"); break; }
        if !ride::RIDING.contains(&cur.state) || b.rider.state == 0x4a { break; }
    }
    println!("SUMMARY start {} steps {} end_state {:#x} max dpos {:.2e} dmom {:.2e} dlean {:.2e} dtrack {:.2e} prone pos {:.2e} mom {:.2e} stand pos {:.2e} mom {:.2e}", want, mx.0, mx.5, mx.1, mx.2, mx.3, mx.4, prone_p, prone_m, stand_p, stand_m);
}
