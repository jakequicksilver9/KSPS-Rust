use super::*;
use crate::engine::score::{consecutive, respawn_pair};
use crate::engine::state::frame_from;
use crate::engine::step_with_timers;
use crate::engine::takeoff::respawn_timers;
use std::path::{Path, PathBuf};

fn install() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Kelly Slater's Pro Surfer");
    p.exists().then_some(p)
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

const NONE: Inputs = Inputs {
    stick_x: 0.0,
    stick_y: 0.0,
    buttons: 0,
};

/// SESSION_START.md section 3 (`account.py`), the fresh column: every
/// player word with an exact value, as (offset, width, value bits).
const EXACT: &[(usize, u8, u32)] = &[
    (0x2c, 4, 5),
    (0x30, 4, 5),
    (0x34, 4, 4),
    (0x38, 4, 4),
    (0x54, 4, 0x16a),
    (0x58, 4, 0x16b),
    (0x5c, 4, 0x16c),
    (0x60, 4, 0x16d),
    (0x64, 4, 0x16e),
    (0x68, 4, 0x16f),
    (0x1dc, 1, 0),
    (0x458, 4, 0xffff_ffff),
    (0x454, 1, 0),
    (0x455, 1, 0),
    (0x470, 1, 0),
    (0x474, 1, 0),
    (0xd74, 1, 0),
    (0x1a04, 1, 0),
    (0x1910, 1, 1),
    (0x1824, 1, 0),
    (0x190c, 4, 0),
    (0x18e0, 4, 0),
    (0x19cc, 4, 0),
    (0x210, 2, 0xff),
    (0x15b0, 1, 0),
    (0x18e4, 1, 1),
    (0xcf8, 1, 1),
    (0xcf9, 1, 1),
    (0xdb4, 4, 0xe),
    (0x16c, 1, 0),
    (0x180, 1, 0),
    (0x181, 1, 1),
    (0x218, 1, 0),
    (0x45c, 1, 0),
    (0x460, 1, 0),
    (0x1001, 1, 0),
    (0x15b8, 4, 1),
    (0x15d4, 4, 9),
    (0x15d8, 1, 0),
    (0x1810, 1, 1),
];

/// The fresh column's f32 words: (offset, value, tolerance).
const FLOATS: &[(usize, f32, f32)] = &[
    (0x19f8, 0.93, 0.0),
    (0x370, 17.0, 0.0),
    (0x3a0, 45.0, 0.0),
    (0x3a4, 4.0, 0.0),
    (0x3a8, 52.0, 0.0),
    (0x3ac, 6.0, 0.0),
    (0x3c0, 3.0, 0.0),
    (0x3c4, 12.0, 0.0),
    (0x440, 20.0, 0.0),
    (0x444, 5.0, 0.0),
    (0x464, 0.0, 0.0),
    (0x468, 0.0, 0.0),
    (0x46c, 1.0, 0.0),
    (0xd18, 0.0, 0.0),
    (0xd20, 0.0, 0.0),
    (0xda4, 0.0, 0.0),
    (0xda8, 0.0, 0.0),
    (0xdb0, 0.0, 0.0),
    (0xddc, 1.0, 0.0),
    (0x182c, 0.0, 0.0),
    (0x1830, 1.0, 1e-5),
    (0x1834, 0.0, 1e-5),
    (0xdd8, 0.0, 0.0),
    // The h = 0 query's t values at Sebastian (measured 0.834, 0.877).
    (0x48c, 0.834, 2e-3),
    (0x6a8, 0.877, 2e-3),
];

#[test]
fn session_first_frame_matches_account() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let s = Session::with_seed(&game, "SEBASTIAN", 7).unwrap();
    let r = s.rider();
    let (pl, bd) = (&r.raw_player, &r.raw_body);
    for &(o, w, v) in EXACT {
        let got = match w {
            1 => u32::from(pl[o]),
            2 => u32::from(u16::from_le_bytes([pl[o], pl[o + 1]])),
            _ => u32_at(pl, o),
        };
        assert_eq!(got, v, "player {o:#x}");
    }
    for &(o, v, tol) in FLOATS {
        let got = f32_at(pl, o);
        assert!((got - v).abs() <= tol, "player {o:#x}: {got} vs {v}");
    }
    // Body: mass, no momentum, Ry(pi) rows 1 and 2, the surface height.
    assert_eq!(f32_at(bd, 0), 1.0);
    for o in [0x6c, 0x70, 0x74] {
        assert_eq!(f32_at(bd, o), 0.0, "momentum {o:#x}");
    }
    for (o, v) in [
        (0x3c, 0.0),
        (0x40, 1.0),
        (0x44, 0.0),
        (0x4c, 0.0),
        (0x50, 0.0),
        (0x54, -1.0),
    ] {
        assert!((f32_at(bd, o) - v).abs() <= 1e-5, "row word {o:#x}");
    }
    assert!(f32_at(bd, 0x24).abs() <= 1e-4, "y {}", f32_at(bd, 0x24));
    // POS: the respawn point from the shipped files (nullrider's start
    // reads (7.09795, -0, -8.54996)).
    assert!((f32_at(bd, 0x20) - 7.097_95).abs() < 1e-4);
    assert!((f32_at(bd, 0x28) + 8.549_96).abs() < 1e-4);
    // AXIS: FUN_004ae080 from markers 0x17 and 0x1d, slot 0, as
    // `session_wave` computes them.
    let setup = WaveSetup::load(&game, "SEBASTIAN", 0).unwrap();
    let flag = setup.beach_row.as_ref().unwrap().breaks_right();
    let m17 = setup.marker_point(11.0, 9.0, flag);
    let m1d = setup.marker_point(13.0, 9.0, flag);
    let d = [m1d[0] - m17[0], m1d[2] - m17[2]];
    let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
    assert_eq!(f32_at(pl, 0xe00), d[0] / n);
    assert_eq!(f32_at(pl, 0xe14), if flag { -d[0] / n } else { d[0] / n });
    // The wave: slot 0 at clock 0, the break flag from the beach row.
    let w = s.wave();
    assert_eq!(u32_at(&w.raw, 32), 0);
    assert_eq!(w.clock, 0.0);
    assert_eq!(w.break_right, flag);
}

#[test]
fn ten_minute_session_stays_finite() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 0x5eed).unwrap();
    let mut lcg = crate::breakfile::Lcg::new(99);
    let mut stick = (0.0f32, 0.0f32);
    let mut states = std::collections::BTreeSet::new();
    let mut notes = std::collections::BTreeMap::<String, usize>::new();
    for i in 0..36_000u32 {
        if i % 30 == 0 {
            stick = (lcg.next_unit() * 2.0 - 1.0, lcg.next_unit() * 2.0 - 1.0);
        }
        // Lie still for a second, then hold F (stand up) now and then.
        let buttons = if i > 60 && (i / 90) % 3 == 0 { 1 } else { 0 };
        s.tick(Inputs {
            stick_x: stick.0,
            stick_y: stick.1,
            buttons,
        });
        for n in s.notes() {
            *notes.entry(n.clone()).or_default() += 1;
        }
        let r = s.rider();
        states.insert(r.state);
        let all = r
            .pos
            .iter()
            .chain(&r.body_pos)
            .chain(&r.momentum)
            .chain(r.rot.iter().flatten());
        for v in all {
            assert!(v.is_finite(), "tick {i}: {r:?}");
        }
        let w = s.wave();
        for k in [0usize, 2, 3, 4, 5, 6, 10] {
            assert!(f32_at(&w.raw, 4 * k).is_finite(), "tick {i}: wave word {k}");
        }
    }
    eprintln!(
        "states {states:x?}; seeds {:x?}; notes {notes:?}",
        s.seeds()
    );
    assert!(
        states.len() > 2,
        "the rider never left the start: {states:?}"
    );
}

#[test]
fn unported_state_respawns_after_two_seconds() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 3).unwrap();
    s.tick(NONE);
    // An unported state: the rider holds, the wave goes on.
    s.rider.state = 0x01;
    s.rider.raw_player[0x2c..0x30].copy_from_slice(&1u32.to_le_bytes());
    let held = s.rider.clone();
    for i in 0..119 {
        s.tick(NONE);
        assert_eq!(s.rider(), &held, "tick {i}");
        assert!(
            s.notes().iter().any(|n| n == "not ported: state 0x1"),
            "{:?}",
            s.notes()
        );
    }
    assert_eq!(u32_at(&s.wave().raw, 32), 0);
    s.tick(NONE);
    // The 120th tick respawns: state 5, the respawn point, the next wave.
    assert_eq!(s.rider().state, 5);
    assert_eq!(u32_at(&s.wave().raw, 32), 1);
    assert_eq!(s.wave().clock, 0.0);
    let p = s.rider().body_pos;
    assert!(
        (p[0] - 7.097_95).abs() < 1e-3 && (p[2] + 8.549_96).abs() < 1e-3,
        "{p:?}"
    );
    s.tick(NONE);
    assert!(!s.notes().iter().any(|n| n.starts_with("not ported")));
}

/// A session seeded from a recorded respawn and fed the recorded inputs
/// steps exactly as `freerun`'s rebuild does (which reads each next record's
/// wave): the session's own wave tick gives the rider the same wave.
#[test]
fn session_equals_engine_free_run() {
    let Some(game) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let mut tried = 0;
    for name in ["query_sebastian_1", "query_trestles_1", "query_wavehouse_1"] {
        let snap = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../captures/compare/snap/{name}.snap"));
        let Ok((header, records)) = crate::snapshot::open(&snap) else {
            eprintln!("SKIP: no {name}");
            continue;
        };
        let beach = header.beach.to_ascii_uppercase();
        let frames: Vec<_> = records.map(|r| frame_from(&header, &r)).collect();
        // The first respawn followed by 300 consecutive records.
        let Some(at) = (1..frames.len().saturating_sub(301)).find(|&i| {
            let (Some(p), Some(c)) = (&frames[i - 1], &frames[i]) else {
                return false;
            };
            respawn_pair(p, c)
                && (i..i + 300).all(|k| match (&frames[k], &frames[k + 1]) {
                    (Some(a), Some(b)) => consecutive(a, b),
                    _ => false,
                })
        }) else {
            continue;
        };
        tried += 1;
        let (prev, seed) = (
            frames[at - 1].as_ref().unwrap(),
            frames[at].as_ref().unwrap(),
        );
        let rw = u32_at(&seed.wave.raw, 32);
        let setup = WaveSetup::load(&game, &beach, rw).unwrap();
        let timers = seed
            .timers
            .clone()
            .or_else(|| respawn_timers(&setup, &prev.rider, prev.h));
        let mut s = Session::from_frame(&game, &beach, seed, timers.clone(), 1).unwrap();
        // freerun's rebuild.
        let (mut pred, mut pt) = (seed.rider.clone(), timers);
        for k in at..at + 300 {
            let (a, b) = (frames[k].as_ref().unwrap(), frames[k + 1].as_ref().unwrap());
            let world = World {
                setup: Some(&setup),
                wave: &b.wave,
                oracle: None,
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: pt.as_deref(),
            };
            let (n, t) = step_with_timers(&pred, &b.inputs, b.h, &world);
            pred = n;
            pt = t;
            s.tick(b.inputs.clone());
            assert_eq!(
                s.wave().raw,
                b.wave.raw,
                "{name}: wave words, frame {}",
                b.frame
            );
            assert_eq!(s.rider(), &pred, "{name}: rider, frame {}", b.frame);
        }
    }
    eprintln!("{tried} recordings checked");
    if tried == 0 {
        eprintln!("SKIP: no recording with a respawn and 300 records after it");
    }
}

/// Long random play on each open beach: no panic, every number finite, and
/// the session never sits in an unported state past its respawn limit.
#[test]
fn random_play_stays_finite_and_respawns() {
    let Some(root) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let data = root.join("Game/Data");
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR"] {
        let mut s = Session::with_seed(&data, beach, 7).unwrap();
        let mut x = 12345u32;
        let mut cur = NONE;
        let mut in_unported = 0u32;
        for t in 0..6000u32 {
            if t % 40 == 0 {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let pick = |v: u32| [-1.0, 0.0, 1.0][(v % 3) as usize];
                cur = Inputs {
                    stick_x: pick(x >> 8),
                    stick_y: pick(x >> 12),
                    buttons: (x >> 16) & 0x3f,
                };
            }
            s.tick(cur.clone());
            let r = s.rider();
            assert!(
                r.pos
                    .iter()
                    .chain(&r.body_pos)
                    .chain(&r.velocity)
                    .all(|v| v.is_finite()),
                "{beach} tick {t}: non-finite rider"
            );
            assert!(r.rot.iter().flatten().all(|v| v.is_finite()));
            in_unported = if ported(r.state) { 0 } else { in_unported + 1 };
            assert!(
                in_unported <= UNPORTED_RESPAWN_TICKS,
                "{beach} tick {t}: stuck in state {:#x}",
                r.state
            );
        }
    }
}
