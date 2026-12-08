//! CARRIED.md: the engine (as committed, or with `carried.patch` applied by
//! `build.sh`) on the pairs the carried items touch, in replay: record N's
//! rider and controller, record N+1's inputs, `h`, wave and (for the reads
//! the engine still marks ORACLE-FED) rider. One line per row on stdout.
//!
//!   carried_probe --game GAME_DIR SNAP...
//!
//! Rows: `flight` (steer_mode 8 in N and N+1), `launch` (8 in N+1 only, not
//! wiped in N), `0xe`, `0x07` (7 in N and N+1), the duck's wave call (7 ->
//! 5), `pick` (entries into 0x29/0x2a/0x2b/0x2c), `0x1824` (every pair the
//! engine ports), `node` (the rider node rows while wiped, mode 3 in N): the
//! largest row error against record N+1, and the oracle notes counted.
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use ksps_formats::engine::ride;
use ksps_formats::engine::step::ported;
use ksps_formats::engine::{Frame, WaveSetup, World, frame_from, step_with_timers};
use ksps_formats::snapshot;

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rows(body: &[u8]) -> [[f32; 3]; 3] {
    let r = |i: usize| [f32_at(body, 0x2c + 16 * i), f32_at(body, 0x30 + 16 * i), f32_at(body, 0x34 + 16 * i)];
    [r(0), r(1), r(2)]
}
fn dmax(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> f32 {
    let mut m = 0.0f32;
    for i in 0..3 {
        for j in 0..3 {
            m = m.max((a[i][j] - b[i][j]).abs());
        }
    }
    m
}

#[derive(Default)]
struct Row {
    errs: Vec<f32>,
    notes: BTreeMap<String, usize>,
}
impl Row {
    fn add(&mut self, e: f32) {
        self.errs.push(e);
    }
    fn line(&mut self, name: &str) -> String {
        self.errs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = self.errs.len();
        let q = |p: f32| if n == 0 { 0.0 } else { self.errs[((n - 1) as f32 * p) as usize] };
        let within = self.errs.iter().filter(|&&e| e <= 1e-6).count();
        let notes: Vec<String> = self
            .notes
            .iter()
            .filter(|(k, _)| k.starts_with("oracle:") || k.starts_with("unported:"))
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        format!(
            "{name}: n {n} p50 {:.2e} p95 {:.2e} max {:.2e}; {within}/{n} within 1e-6; {}",
            q(0.5),
            q(0.95),
            q(1.0),
            notes.join(" ")
        )
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut game: Option<PathBuf> = None;
    let mut files = Vec::new();
    while let Some(a) = args.next() {
        if a == "--game" {
            game = args.next().map(PathBuf::from);
        } else {
            files.push(a);
        }
    }
    let game = game.expect("--game GAME_DIR");
    let mut setups: HashMap<(String, u32), Option<WaveSetup>> = HashMap::new();
    let mut rows_: BTreeMap<&str, Row> = BTreeMap::new();
    let mut lines = Vec::new();
    let (mut pick_n, mut pick_ok) = (0, 0);
    let (mut ev_n, mut ev_bad) = (0, 0);
    for f in &files {
        let (header, records) = snapshot::open(Path::new(f)).expect("snapshot");
        let beach = header.beach.to_ascii_uppercase();
        let mut prev: Option<Frame> = None;
        for r in records {
            let cur = frame_from(&header, &r);
            if let (Some(a), Some(b)) = (&prev, &cur) {
                let next = b.frame == a.frame + 1 && a.flags & 0xd == 0 && b.flags & 0xd == 0;
                let (pa, pb) = (&a.rider.raw_player, &b.rider.raw_player);
                let (sa, sb) = (a.rider.state, b.rider.state);
                let (sma, smb) = (u32_at(pa, 0xd14), u32_at(pb, 0xd14));
                let wiped_a = pa[0xd74] != 0;
                let mode_a = u32_at(pa, 0x34);
                let f_turn = |s: u32| matches!(s, 0x29 | 0x2a | 0x2b | 0x2c);
                let duck_call = sa == 7 && sb == 5;
                let row: Option<&str> = if !next || !ported(sa) {
                    None
                } else if sma == 8 && smb == 8 && wiped_a {
                    Some("flight")
                } else if sma != 8 && smb == 8 && !wiped_a {
                    Some("launch")
                } else if sa == 0xe && sb == 0xe {
                    Some("0xe")
                } else if sa == 7 && sb == 7 {
                    Some("0x07")
                } else if duck_call {
                    Some("duck call")
                } else if f_turn(sb) && !f_turn(sa) && u32_at(pb, 0x34) == 2 {
                    Some("pick")
                } else if mode_a == 3 && u32_at(pb, 0x34) == 3 && u32_at(pa, 0x38) == 3 {
                    Some("node")
                } else {
                    Some("other")
                };
                if let Some(name) = row {
                    let rw = u32::from_le_bytes(b.wave.raw[32..36].try_into().unwrap());
                    let setup = setups
                        .entry((beach.clone(), rw))
                        .or_insert_with(|| WaveSetup::load(&game, &beach, rw).ok())
                        .as_ref();
                    let world = World {
                        setup,
                        wave: &b.wave,
                        oracle: Some(&b.rider),
                        prev_buttons: a.inputs.buttons,
                        prev_wave: Some(&a.wave),
                        timers: a.timers.as_deref(),
                    };
                    let _ = ride::take_counts();
                    let (n, _) = step_with_timers(&a.rider, &b.inputs, b.h, &world);
                    let counts = ride::take_counts();
                    // 0x1824 on every ported pair.
                    ev_n += 1;
                    if n.raw_player[0x1824] != pb[0x1824] {
                        ev_bad += 1;
                    }
                    let e_body = dmax(rows(&n.raw_body), rows(&b.rider.raw_body));
                    let e = match name {
                        "node" => Some(dmax(n.rot, b.rider.rot)),
                        "other" => None,
                        "pick" => {
                            pick_n += 1;
                            let ok = u16_at(&n.raw_player, 0x210) == u16_at(pb, 0x210)
                                && u16_at(&n.raw_player, 0x216) == u16_at(pb, 0x216);
                            pick_ok += usize::from(ok);
                            None
                        }
                        "duck call" => {
                            let m = n.momentum;
                            let mb = b.rider.momentum;
                            lines.push(format!(
                                "duck call {} -> {}: state {:#x} (rec {:#x}) base {} clip {:#x} (rec {:#x}); \
                                 rows err {:.2e}; momentum ({:.5}, {:.5}, {:.5}) rec ({:.5}, {:.5}, {:.5}); \
                                 pos err x {:.1e} y {:.2e} z {:.1e}; pos.y - solved.y {:.2e} (rec {:.2e});                                  water ({:.4}, {:.4}, {:.4}) (rec ({:.4}, {:.4}, {:.4}))",
                                a.frame,
                                b.frame,
                                n.state,
                                sb,
                                u32_at(&n.raw_player, 0x30),
                                u16_at(&n.raw_player, 0x210),
                                u16_at(pb, 0x210),
                                e_body,
                                m[0],
                                m[1],
                                m[2],
                                mb[0],
                                mb[1],
                                mb[2],
                                (n.body_pos[0] - b.rider.body_pos[0]).abs(),
                                (n.body_pos[1] - b.rider.body_pos[1]).abs(),
                                (n.body_pos[2] - b.rider.body_pos[2]).abs(),
                                n.body_pos[1] - f32_at(&n.raw_player, 0xd00),
                                b.rider.body_pos[1] - f32_at(pb, 0xd00),
                                f32_at(&n.raw_player, 0xd54),
                                f32_at(&n.raw_player, 0xd58),
                                f32_at(&n.raw_player, 0xd5c),
                                f32_at(pb, 0xd54),
                                f32_at(pb, 0xd58),
                                f32_at(pb, 0xd5c)
                            ));
                            None
                        }
                        _ => Some(e_body),
                    };
                    if let Some(e) = e {
                        let r = rows_.entry(name).or_default();
                        r.add(e);
                        for (k, v) in counts {
                            *r.notes.entry(k).or_default() += v;
                        }
                    }
                }
            }
            prev = cur;
        }
    }
    for (name, r) in rows_.iter_mut() {
        println!("{}", r.line(name));
    }
    for l in lines {
        println!("{l}");
    }
    println!("pick clips: {pick_ok}/{pick_n} clip and clip2 as recorded");
    println!("0x1824: {ev_bad} of {ev_n} ported pairs differ from record N+1");
}
