//! The take-off port (`engine::takeoff`) against TAKEOFF.md section 8's
//! targets, on recordings with the `timers` region.
//!
//! `takeoffcheck <snap>... [--game <dir>]`
//!
//! - **one step**: every consecutive pair from states 2, 4, 5, 6 and `0xe`,
//!   record N reloaded (its `timers` for the controller), no oracle: next
//!   state, position, momentum, lean and controller time maxima per state;
//! - **chains**: from every record in 2, 4, 5, 6, disjoint, up to 60 steps,
//!   carrying the rider and the controller (`step_with_timers`), ending
//!   when the real rider leaves those states: state misses and maxima;
//! - **cycles**: from each respawn step (`0x54 -> 4`, the last wipe-out
//!   record) to the first `0x4a`, carried: every state on its real frame,
//!   the respawn controller against the record, maxima;
//! - **clips**: every clip set in the recording (label change or a restart
//!   of the controller) against the length from the data.
//!
//! `MISS=1` prints every one-step state miss.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use ksps_formats::engine::limits::Track;
use ksps_formats::engine::score::consecutive;
use ksps_formats::engine::takeoff::load_clip_lengths;
use ksps_formats::engine::{Frame, RiderState, WaveSetup, World, frame_from, step_with_timers};
use ksps_formats::snapshot;

const STATES: [u32; 5] = [2, 4, 5, 6, 0xe];
const CHAIN: [u32; 4] = [2, 4, 5, 6];

fn rf(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn d3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn track(t: &Option<Vec<u8>>) -> Option<Track> {
    t.as_deref().and_then(Track::read)
}
fn lean(r: &RiderState) -> f32 {
    rf(&r.raw_player, 0xd20)
}
fn clip(r: &RiderState) -> u16 {
    u16::from_le_bytes([r.raw_player[0x210], r.raw_player[0x211]])
}

#[derive(Default)]
struct Max {
    n: usize,
    ok: usize,
    pos: f32,
    mom: f32,
    lean: f32,
    clock: f32,
}

impl Max {
    fn add(&mut self, p: &RiderState, pt: &Option<Vec<u8>>, b: &Frame) {
        self.n += 1;
        self.ok += usize::from(p.state == b.rider.state);
        self.pos = self.pos.max(d3(p.body_pos, b.rider.body_pos));
        self.mom = self.mom.max(d3(p.momentum, b.rider.momentum));
        self.lean = self.lean.max((lean(p) - lean(&b.rider)).abs());
        if let (Some(x), Some(y)) = (track(pt), track(&b.timers)) {
            self.clock = self.clock.max((x.time - y.time).abs());
        }
    }
    fn row(&self, name: &str) -> String {
        format!(
            "| {name} | {} | {} | {:.1e} | {:.1e} | {:.1e} | {:.1e} |",
            self.n, self.ok, self.pos, self.mom, self.lean, self.clock
        )
    }
}

struct Setups {
    game: PathBuf,
    map: HashMap<(String, u32), WaveSetup>,
}

impl Setups {
    fn get(&mut self, beach: &str, f: &Frame) -> &WaveSetup {
        let rw = u32::from_le_bytes(f.wave.raw[32..36].try_into().unwrap());
        self.map
            .entry((beach.to_string(), rw))
            .or_insert_with(|| WaveSetup::load(&self.game, beach, rw).expect("setup"))
    }
}

fn advance(
    s: &WaveSetup,
    cur: &RiderState,
    timers: Option<&[u8]>,
    a: &Frame,
    b: &Frame,
) -> (RiderState, Option<Vec<u8>>) {
    let w = World {
        setup: Some(s),
        wave: &b.wave,
        oracle: None,
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers,
    };
    let h = if b.h > 0.0 { b.h } else { a.h };
    step_with_timers(cur, &b.inputs, h, &w)
}

fn main() {
    let mut files = Vec::new();
    let mut game = ksps_formats::engine::testdata::game()
        .unwrap_or_else(|| PathBuf::from("Kelly Slater's Pro Surfer"));
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--game" => game = args.next().expect("--game <dir>").into(),
            _ => files.push(a),
        }
    }
    let miss = std::env::var("MISS").is_ok();
    let all_states = std::env::var("ALL").is_ok();
    let lengths = load_clip_lengths(&game).expect("REPLAY8.RPL in the install");
    let mut setups = Setups {
        game: game.clone(),
        map: HashMap::new(),
    };
    for f in &files {
        let (header, records) = snapshot::open(Path::new(f)).expect("snapshot");
        let beach = header.beach.to_ascii_uppercase();
        let v: Vec<Frame> = records
            .into_iter()
            .filter_map(|r| frame_from(&header, &r))
            .collect();
        println!("\n## {f} ({beach}, {} records)\n", v.len());

        // One step.
        let mut one: BTreeMap<u32, Max> = BTreeMap::new();
        let mut trans: BTreeMap<(u32, u32), (usize, usize)> = BTreeMap::new();
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if !(all_states || STATES.contains(&a.rider.state)) || !consecutive(a, b) {
                continue;
            }
            let s = setups.get(&beach, b).clone();
            let (p, pt) = advance(&s, &a.rider, a.timers.as_deref(), a, b);
            one.entry(a.rider.state).or_default().add(&p, &pt, b);
            let e = trans.entry((a.rider.state, b.rider.state)).or_default();
            e.0 += 1;
            e.1 += usize::from(p.state == b.rider.state);
            if std::env::var("JUMP").is_ok() && (a.rider.state == 0xe || b.rider.state == 0xe) {
                let (pp, bp, ap) = (&p.raw_player, &b.rider.raw_player, &a.rider.raw_player);
                println!(
                    "JUMP {} {:#x}->{:#x} (pred {:#x}) zone {} steer {} air {} | mom pred {:?} rec {:?} | pos pred {:?} rec {:?} | a84 N {} pred {} rec {} | axis {:?} | n {:?} | 0x1930 {} {} | sp N {:?} rec {:?} | clip {:#x} rec {:#x} | stick ({}, {}) btn {:#x}",
                    b.frame,
                    a.rider.state,
                    b.rider.state,
                    p.state,
                    u32::from_le_bytes(bp[0xdb4..0xdb8].try_into().unwrap()),
                    u32::from_le_bytes(ap[0xd14..0xd18].try_into().unwrap()),
                    ap[0x454],
                    p.momentum,
                    b.rider.momentum,
                    p.body_pos,
                    b.rider.body_pos,
                    rf(ap, 0xdf0),
                    rf(pp, 0xdf0),
                    rf(bp, 0xdf0),
                    [rf(bp, 0x1934), rf(bp, 0x1938), rf(bp, 0x193c)],
                    [rf(bp, 0xd60), rf(bp, 0xd64), rf(bp, 0xd68)],
                    rf(pp, 0x1930),
                    rf(bp, 0x1930),
                    [rf(ap, 0xdf4), rf(ap, 0xdf8), rf(ap, 0xdfc)],
                    [rf(bp, 0xdf4), rf(bp, 0xdf8), rf(bp, 0xdfc)],
                    clip(&p),
                    clip(&b.rider),
                    b.inputs.stick_x,
                    b.inputs.stick_y,
                    b.inputs.buttons
                );
            }
            if miss && p.state != b.rider.state {
                println!(
                    "MISS {} {:#x} -> predicted {:#x} recorded {:#x}",
                    b.frame, a.rider.state, p.state, b.rider.state
                );
            }
        }
        println!("One step (record N reloaded, no oracle):\n");
        println!(
            "| state | pairs | next state | position max | momentum max | lean max | clock max |"
        );
        println!("|---|---|---|---|---|---|---|");
        for (s, m) in &one {
            println!("{}", m.row(&format!("{s:#x}")));
        }
        let t: Vec<String> = trans
            .iter()
            .filter(|((a, b), _)| a != b)
            .map(|((a, b), (n, ok))| format!("{a:#x}->{b:#x} {ok}/{n}"))
            .collect();
        println!("\nTransitions: {}", t.join(", "));

        // Chains of 60.
        let (mut chains, mut steps, mut misses) = (0usize, 0usize, 0usize);
        let mut cm = Max::default();
        let mut i = 0;
        while i + 1 < v.len() {
            if !CHAIN.contains(&v[i].rider.state) {
                i += 1;
                continue;
            }
            chains += 1;
            let mut cur = v[i].rider.clone();
            let mut timers = v[i].timers.clone();
            let mut k = i;
            while k + 1 < v.len() && k < i + 60 {
                let (a, b) = (&v[k], &v[k + 1]);
                if !consecutive(a, b) || !CHAIN.contains(&a.rider.state) {
                    break;
                }
                let s = setups.get(&beach, b).clone();
                let (p, pt) = advance(&s, &cur, timers.as_deref(), a, b);
                cm.add(&p, &pt, b);
                steps += 1;
                k += 1;
                if p.state != b.rider.state {
                    misses += 1;
                    if miss {
                        println!("CHAIN MISS {} from {}", b.frame, v[i].frame);
                    }
                    break;
                }
                cur = p;
                timers = pt;
            }
            i = k.max(i + 1);
        }
        println!(
            "\nChains of 60: {chains} chains, {steps} steps, {misses} state misses; position max {:.1e}, momentum max {:.1e}, lean max {:.1e}, clock max {:.1e}",
            cm.pos, cm.mom, cm.lean, cm.clock
        );

        // Cycles from the respawn step.
        let (mut cycles, mut exact, mut on_frame) = (0usize, 0usize, 0usize);
        let mut ends: BTreeMap<String, usize> = BTreeMap::new();
        let mut cyc = Max::default();
        let mut resp_mom = 0f32;
        let mut per_cycle = Vec::new();
        for i in 0..v.len().saturating_sub(1) {
            let (a, b) = (&v[i], &v[i + 1]);
            if !(a.rider.state == 0x54 && b.rider.state == 4 && b.frame == a.frame + 1) {
                continue;
            }
            cycles += 1;
            let s = setups.get(&beach, b).clone();
            let (mut cur, mut timers) = advance(&s, &a.rider, a.timers.as_deref(), a, b);
            let (tp, tr) = (track(&timers), track(&b.timers));
            let same = match (tp, tr) {
                (Some(x), Some(y)) => {
                    (
                        x.time, x.step, x.end, x.speed, x.blend, x.elapsed, x.flags, x.laps,
                    ) == (
                        y.time, y.step, y.end, y.speed, y.blend, y.elapsed, y.flags, y.laps,
                    )
                }
                _ => false,
            };
            exact += usize::from(same && cur.state == 4);
            resp_mom = resp_mom.max(d3(cur.momentum, b.rider.momentum));
            let mut all = cur.state == 4;
            let mut k = i + 1;
            let mut m = Max::default();
            let end = loop {
                if k + 1 >= v.len() {
                    break "file end".to_string();
                }
                let (a, b) = (&v[k], &v[k + 1]);
                if !consecutive(a, b) {
                    break "gap".to_string();
                }
                if !CHAIN.contains(&a.rider.state) {
                    break format!("{:#x}", a.rider.state);
                }
                let s = setups.get(&beach, b).clone();
                let (p, pt) = advance(&s, &cur, timers.as_deref(), a, b);
                m.add(&p, &pt, b);
                if p.state != b.rider.state {
                    all = false;
                    break format!("miss at {}", b.frame);
                }
                cur = p;
                timers = pt;
                k += 1;
                if cur.state == 0x4a {
                    cyc.pos = cyc.pos.max(m.pos);
                    cyc.mom = cyc.mom.max(m.mom);
                    cyc.lean = cyc.lean.max(m.lean);
                    cyc.clock = cyc.clock.max(m.clock);
                    per_cycle.push(m.mom);
                    break "0x4a".to_string();
                }
            };
            on_frame += usize::from(all);
            *ends.entry(end).or_default() += 1;
        }
        per_cycle.sort_by(f32::total_cmp);
        let med = per_cycle.get(per_cycle.len() / 2).copied().unwrap_or(0.0);
        println!(
            "\nCycles from the respawn step: {cycles}; respawn controller exact {exact}/{cycles}; respawn momentum max {resp_mom:.2e}; every state on its frame {on_frame}/{cycles}; ends {ends:?}; to 0x4a: position max {:.1e}, momentum max {:.1e}, lean max {:.1e}, clock max {:.1e}, median per-cycle momentum max {med:.1e}",
            cyc.pos, cyc.mom, cyc.lean, cyc.clock
        );

        // Clip lengths.
        let mut pairs: BTreeMap<u16, (f32, bool)> = BTreeMap::new();
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let (Some(ta), Some(tb)) = (track(&a.timers), track(&b.timers)) else {
                continue;
            };
            let restarted = tb.time < ta.time && tb.flags & 0x400 == 0;
            // The respawn record's label is `0x144` whichever get-up clip
            // plays (TAKEOFF.md 3.5): not a clip set of that id.
            let respawn = a.rider.state == 0x54 && b.rider.state == 4;
            if !respawn && (clip(&b.rider) != clip(&a.rider) || restarted) {
                let want = lengths.get(&clip(&b.rider)).copied();
                let e = pairs.entry(clip(&b.rider)).or_insert((tb.end, true));
                e.1 &= want == Some(tb.end);
            }
        }
        let good = pairs.values().filter(|(_, ok)| *ok).count();
        let bad: Vec<String> = pairs
            .iter()
            .filter(|(_, (_, ok))| !ok)
            .map(|(c, (d, _))| format!("{c:#x} ({d})"))
            .collect();
        println!(
            "\nClip lengths from the data: {good}/{} clip ids set in the file agree (disagreeing: [{}])",
            pairs.len(),
            bad.join(", ")
        );
    }
}
