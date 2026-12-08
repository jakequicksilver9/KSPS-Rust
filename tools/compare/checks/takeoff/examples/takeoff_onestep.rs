//! SCRATCH: check the take-off account (prone 4/5/6, stand-up 2) against
//! recordings with the timers region. One-step (record N reloaded) and chains
//! (carried forward).
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use ksps_formats::engine::ride::{self, DBG, TIMERS, TRACK_OUT, Track};
use ksps_formats::engine::score::consecutive;
use ksps_formats::engine::step::World;
use ksps_formats::engine::{Frame, WaveSetup, frame_from, step};
use ksps_formats::snapshot;

const SET0: [u32; 4] = [2, 4, 5, 6];
const SETX: [u32; 8] = [2, 4, 5, 6, 0x4a, 0x1c, 0x3d, 0x32];
const SETJ: [u32; 10] = [2, 4, 5, 6, 0x4a, 0x1c, 0x3d, 0x32, 0x29, 0x2a];

fn d3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn rv(b: &[u8], o: usize) -> [f32; 3] {
    let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    [f(o), f(o + 4), f(o + 8)]
}
fn rf(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn ru(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

#[derive(Default)]
struct Stat {
    n: usize,
    state_ok: usize,
    pos: Vec<f32>,
    mom: Vec<f32>,
    rot: Vec<f32>,
    lean: Vec<f32>,
    track_t: Vec<f32>,
}

fn q(v: &mut Vec<f32>) -> String {
    if v.is_empty() {
        return "-".into();
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |f: f64| v[((v.len() - 1) as f64 * f) as usize];
    format!("p50 {:.2e} p95 {:.2e} max {:.2e}", p(0.5), p(0.95), v[v.len() - 1])
}

fn main() {
    let _n_clips = ksps_formats::engine::ride::load_clip_durs(std::path::Path::new("C:/Projs/KSPS/Kelly Slater's Pro Surfer/Game/Data"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let game = Path::new("C:/Projs/KSPS/Kelly Slater's Pro Surfer");
    let verbose = std::env::var("V").is_ok();
    let set: &[u32] = if std::env::var("JUMP").is_ok() { &SETJ } else if std::env::var("RIDE").is_ok() { &SETX } else { &SET0 };
    let mut jump = [[0usize; 2]; 2];
    let chain_len: usize = std::env::var("CHAIN").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut setups: HashMap<(String, u32), Option<WaveSetup>> = HashMap::new();
    let mut stats: BTreeMap<u32, Stat> = BTreeMap::new();
    let mut trans: BTreeMap<(u32, u32, u32), usize> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut ratio_ok = (0usize, 0usize);
    let mut chain_stats = Stat::default();
    let mut chain_ends: Vec<(f32, f32, usize)> = Vec::new();
    let mut chain_counts: BTreeMap<String, usize> = BTreeMap::new();
    for f in &args {
        let (header, records) = snapshot::open(Path::new(f)).expect("open");
        let beach = header.beach.to_ascii_uppercase();
        let frames: Vec<Option<(Frame, Option<Vec<u8>>)>> = records
            .map(|r| frame_from(&header, &r).map(|fr| {
                let t = fr.timers.clone();
                (fr, t)
            }))
            .collect();
        for i in 0..frames.len().saturating_sub(1) {
            let (Some((a, ta)), Some((b, tb))) = (&frames[i], &frames[i + 1]) else { continue };
            if !consecutive(a, b) || !set.contains(&a.rider.state) {
                continue;
            }
            let rw = ru(&b.wave.raw, 32);
            let setup = setups
                .entry((beach.clone(), rw))
                .or_insert_with(|| WaveSetup::load(game, &beach, rw).ok())
                .as_ref();
            let world = World {
                setup,
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
            };
            TIMERS.with(|t| *t.borrow_mut() = (ta.clone(), tb.clone()));
            DBG.with(|d| d.borrow_mut().clear());
            let p = if std::env::var("JUMP").is_ok() { ride::ride_step(&a.rider, &b.inputs, b.h, &world).unwrap_or_else(|| a.rider.clone()) } else { step(&a.rider, &b.inputs, b.h, &world) };
            for (k, v) in ride::take_counts() {
                *counts.entry(k).or_default() += v;
            }
            if (b.inputs.buttons ^ a.inputs.buttons) & 1 != 0 && b.inputs.buttons & 1 == 0 && a.rider.state != 4 && a.rider.state != 5 && a.rider.state != 6 {
                let r = (b.rider.state == 0xe) as usize;
                let q = (p.state == 0xe) as usize;
                jump[r][q] += 1;
                if r != q || verbose { eprintln!("jump {} {:#x}->{:#x} pred {:#x} {:?}", b.frame, a.rider.state, b.rider.state, p.state, DBG.with(|d| d.borrow().clone())); }
            }
            let st = stats.entry(a.rider.state).or_default();
            st.n += 1;
            let ok = p.state == b.rider.state;
            st.state_ok += ok as usize;
            *trans.entry((a.rider.state, b.rider.state, p.state)).or_default() += 1;
            let dp = d3(p.body_pos, b.rider.body_pos);
            let dm = d3(p.momentum, b.rider.momentum);
            let mut dr = 0f32;
            for k in 0..3 {
                dr = dr.max(d3(rv(&p.raw_body, 0x2c + 16 * k), rv(&b.rider.raw_body, 0x2c + 16 * k)));
            }
            let dl = (rf(&p.raw_player, 0xd20) - rf(&b.rider.raw_player, 0xd20)).abs();
            let tr = TRACK_OUT.with(|o| *o.borrow());
            let rt = tb.as_ref().map(|b| Track::from(b, 8));
            let dt = match (tr, rt) {
                (Some(x), Some(y)) => (x.t - y.t).abs().max((x.elapsed - y.elapsed).abs()),
                _ => f32::NAN,
            };
            if b.rider.state != 0x54 && p.state != 0x54 {
                st.pos.push(dp);
                st.mom.push(dm);
                st.rot.push(dr);
                st.lean.push(dl);
            }
            if dt.is_finite() {
                st.track_t.push(dt);
                if dt > 1e-6 && std::env::var("VT").is_ok() {
                    eprintln!("track {} {:#x}->{:#x} clip {:x}/{:x} pred {:?} real {:?}", b.frame, a.rider.state, b.rider.state,
                        u16::from_le_bytes(p.raw_player[0x210..0x212].try_into().unwrap()),
                        u16::from_le_bytes(b.rider.raw_player[0x210..0x212].try_into().unwrap()), tr, rt);
                }
            }
            // 0x168 at the take-off
            if b.rider.state == 2 && a.rider.state != 2 {
                ratio_ok.1 += 1;
                let pr = ru(&p.raw_player, 0x168);
                let rr = ru(&b.rider.raw_player, 0x168);
                ratio_ok.0 += (pr == rr) as usize;
                if pr != rr || verbose {
                    let d = DBG.with(|d| d.borrow().clone());
                    eprintln!("0x168 frame {} pred {} real {} {:?}", b.frame, pr, rr, d);
                }
            }
            if verbose && (!ok || dp > 1e-3 || dm > 1e-3) {
                eprintln!(
                    "{} {:#x}->{:#x} pred {:#x} dp {:.2e} dm {:.2e} dr {:.2e} dl {:.2e} dt {:.2e} sx {} sy {} b {:x} pb {:x} clip {:x}/{:x} tr {:?} rt {:?}",
                    b.frame, a.rider.state, b.rider.state, p.state, dp, dm, dr, dl, dt,
                    b.inputs.stick_x, b.inputs.stick_y, b.inputs.buttons, a.inputs.buttons,
                    u16::from_le_bytes(p.raw_player[0x210..0x212].try_into().unwrap()),
                    u16::from_le_bytes(b.rider.raw_player[0x210..0x212].try_into().unwrap()),
                    tr.map(|t| (t.t, t.elapsed, t.dur)), rt.map(|t| (t.t, t.elapsed, t.dur))
                );
            }
        }
        // Chains: from each record in SET, carry forward `chain_len` steps
        // while the real record stays in SET (or the state it reaches).
        if chain_len > 0 {
            let mut i = 0;
            while i + chain_len < frames.len() {
                let Some((a0, t0)) = &frames[i] else { i += 1; continue };
                if !set.contains(&a0.rider.state) {
                    i += 1;
                    continue;
                }
                let mut cur = a0.rider.clone();
                let mut track = t0.clone();
                let mut steps = 0;
                let mut worst = (0f32, 0f32);
                for k in i..i + chain_len {
                    let (Some((a, _)), Some((b, tb))) = (&frames[k], &frames[k + 1]) else { break };
                    if !consecutive(a, b) || b.rider.state == 0x54 || !set.contains(&cur.state) {
                        break;
                    }
                    let rw = ru(&b.wave.raw, 32);
                    let setup = setups.get(&(beach.clone(), rw)).and_then(|s| s.as_ref());
                    let world = World {
                        setup,
                        wave: &b.wave,
                        oracle: None,
                        prev_buttons: a.inputs.buttons,
                        prev_wave: Some(&a.wave),
                    };
                    let _ = tb;
                    TIMERS.with(|t| *t.borrow_mut() = (track.clone(), None));
                    let p = step(&cur, &b.inputs, b.h, &world);
                    for (k, v) in ride::take_counts() {
                        *chain_counts.entry(k).or_default() += v;
                    }
                    // carry the predicted track forward (write t/elapsed/dur into a copy)
                    if let (Some(tr), Some(mut buf)) = (TRACK_OUT.with(|o| *o.borrow()), track.clone()) {
                        buf[8 + 0x48..8 + 0x4c].copy_from_slice(&tr.t.to_le_bytes());
                        buf[8 + 0x50..8 + 0x54].copy_from_slice(&tr.dur.to_le_bytes());
                        buf[8 + 0x58..8 + 0x5c].copy_from_slice(&tr.blend.to_le_bytes());
                        buf[8 + 0x5c..8 + 0x60].copy_from_slice(&tr.elapsed.to_le_bytes());
                        buf[8 + 0x60..8 + 0x64].copy_from_slice(&tr.flags.to_le_bytes());
                        buf[8 + 0x64..8 + 0x66].copy_from_slice(&tr.lc.to_le_bytes());
                        track = Some(buf);
                    }
                    chain_stats.n += 1;
                    if p.state == b.rider.state {
                        chain_stats.state_ok += 1;
                    } else if verbose {
                        eprintln!("chain from {} step {}: {:#x} pred {:#x}", a0.frame, k - i, b.rider.state, p.state);
                    }
                    let dp = d3(p.body_pos, b.rider.body_pos);
                    let dm = d3(p.momentum, b.rider.momentum);
                    chain_stats.pos.push(dp);
                    chain_stats.mom.push(dm);
                    worst = (worst.0.max(dp), worst.1.max(dm));
                    steps += 1;
                    cur = p;
                    if p_state_mismatch(&cur, b) {
                        break;
                    }
                }
                if steps > 0 {
                    chain_ends.push((worst.0, worst.1, steps));
                }
                i += chain_len.max(1);
            }
        }
    }
    println!("state | pairs | next-state ok | pos | mom | rot | lean | track t/elapsed");
    for (s, st) in stats.iter_mut() {
        println!(
            "{:#x} | {} | {} | {} | {} | {} | {} | {}",
            s, st.n, st.state_ok, q(&mut st.pos), q(&mut st.mom), q(&mut st.rot), q(&mut st.lean), q(&mut st.track_t)
        );
    }
    println!("transitions (real from, real to, predicted): count");
    for ((a, b, c), n) in &trans {
        if a != b || b != c {
            println!("  {a:#x} -> {b:#x} (pred {c:#x}): {n}");
        }
    }
    println!("0x168 at take-off: {}/{}", ratio_ok.0, ratio_ok.1);
    println!("F releases outside prone: [real no/yes][pred no/yes] {jump:?}");
    println!("counts: {counts:?}");
    if chain_len > 0 {
        println!(
            "chains of up to {chain_len}: {} chains, {} steps, state ok {}, pos {}, mom {}",
            chain_ends.len(),
            chain_stats.n,
            chain_stats.state_ok,
            q(&mut chain_stats.pos),
            q(&mut chain_stats.mom)
        );
        let full = chain_ends.iter().filter(|c| c.2 == chain_len).count();
        println!("  chains that ran the full length: {full}");
        println!("  chain counts: {chain_counts:?}");
    }
}

fn p_state_mismatch(p: &ksps_formats::engine::RiderState, b: &Frame) -> bool {
    p.state != b.rider.state
}
