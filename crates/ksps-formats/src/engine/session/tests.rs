use super::*;
use crate::engine::score::{consecutive, respawn_pair};
use crate::engine::state::frame_from;
use crate::engine::step_with_timers;
use crate::engine::takeoff::respawn_timers;
use std::path::{Path, PathBuf};

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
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

/// The preset table `P+0x3a0..=0x450` (`M+0x34..=0xe4`) as SESSION_START.md
/// section 3 lists it from `FUN_004adb50`'s immediates (0 where the
/// function writes 0, and at `M+0xa4`/`0xa8`, which it does not write).
const PRESET_TABLE: [f32; 45] = [
    45.0, 4.0, 52.0, 6.0, 50.0, 9.5, 60.0, 6.5, 3.0, 12.0, 3.0, 12.0, 3.0, 8.0, 0.0, 9.5, 65.0,
    12.0, 0.0, 13.0, 0.0, 9.5, 0.0, 11.0, 0.0, 11.0, 0.0, 9.5, 0.0, 0.0, 59.0, 7.5, 8.0, 2.5, 8.0,
    3.0, 16.5, 15.0, 33.0, 16.0, 20.0, 5.0, 45.0, 11.0, 20.0,
];

#[test]
fn session_first_frame_matches_account() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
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
    for (i, v) in PRESET_TABLE.iter().enumerate() {
        let o = 0x3a0 + 4 * i;
        // `M+0xdc`/`0xe0` are the live lean_max/turn_scale: the h = 0
        // update's prone lean set copies `M+0xd4`/`0xd8` there.
        let v = match o {
            0x448 => 20.0,
            0x44c => 5.0,
            _ => *v,
        };
        assert_eq!(f32_at(pl, o), v, "preset {o:#x}");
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
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 0x5eed).unwrap();
    let mut lcg = crate::breakfile::Lcg::new(99);
    let mut stick = (0.0f32, 0.0f32);
    let mut states = std::collections::BTreeSet::new();
    let mut notes = std::collections::BTreeMap::<String, usize>::new();
    // Each wave start (a respawn's `next_wave`, or the life end) keeps
    // rw_phase going: the wave start does not reset it (WAVE_TIMELINE.md),
    // so a tick moves it by `dt * rate` whether or not a wave starts.
    let mut starts = 0;
    // The stage / keyframe cursor: the longest stretch of ticks one wave
    // spent without either moving.
    let mut held = (0u32, 0u32);
    let mut sk_max = 0.0f32;
    let mut stages_seen = std::collections::BTreeSet::new();
    let mut cursors = std::collections::BTreeSet::new();
    for i in 0..36_000u32 {
        if i % 30 == 0 {
            stick = (lcg.next_unit() * 2.0 - 1.0, lcg.next_unit() * 2.0 - 1.0);
        }
        // Lie still for a second, then hold F (stand up) now and then.
        let buttons = if i > 60 && (i / 90) % 3 == 0 { 1 } else { 0 };
        let (phase, rate, wave, seeds) = {
            let t = s.timeline();
            (t.phase, t.rate, t.wave, s.seeds().len())
        };
        let (stage, cursor) = (s.timeline().stage, s.timeline().cursor);
        s.tick(Inputs {
            stick_x: stick.0,
            stick_y: stick.1,
            buttons,
        });
        let t = s.timeline();
        let started = t.wave != wave || s.seeds().len() != seeds;
        if started {
            starts += 1;
        }
        let d = t.phase - phase;
        let step = (rate * DT).abs().max((t.rate * DT).abs());
        assert!(
            d.abs() <= step * 1.001 + 1e-4 + phase.abs() * 1e-6,
            "tick {i}: rw_phase {phase} -> {} (rate {rate}, wave start {started})",
            t.phase
        );
        sk_max = sk_max.max(t.sk);
        stages_seen.insert(t.stage);
        cursors.insert(t.cursor);
        if started || t.stage != stage || t.cursor != cursor {
            held.0 = 0;
        } else {
            held.0 += 1;
            held.1 = held.1.max(held.0);
        }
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
        "states {states:x?}; seeds {:x?}; notes {notes:?}; {starts} wave starts; stage/cursor held at most {} ticks",
        s.seeds(),
        held.1
    );
    assert!(starts > 2, "only {starts} wave starts");
    // The duck dive's ratio is computed from the break-segment table.
    if let Some(r) = s.duck_ratio {
        assert!((0.0..=0.8).contains(&r), "duck ratio {r}");
    }
    // No stuck stage: the stage machine advances as soon as a stage's
    // progress reaches 1, so it never stays at or past 1 after a tick. (The
    // respawns here restart the wave every few seconds, before its first
    // break; `uninterrupted_wave_runs_every_stage` runs whole lives.)
    assert!(sk_max < 1.0 + 1e-5, "stage progress reached {sk_max}");
    eprintln!("sk max {sk_max}, stages {stages_seen:?}, cursors {cursors:?}");
    assert!(
        states.len() > 2,
        "the rider never left the start: {states:?}"
    );
}

#[test]
fn unported_state_respawns_after_two_seconds() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 3).unwrap();
    s.tick(NONE);
    // An unported state: the rider holds, the wave goes on.
    s.rider.state = 0x5e;
    s.rider.raw_player[0x2c..0x30].copy_from_slice(&0x5eu32.to_le_bytes());
    let held = s.rider.clone();
    for i in 0..119 {
        s.tick(NONE);
        assert_eq!(s.rider(), &held, "tick {i}");
        assert!(
            s.notes().iter().any(|n| n == "not ported: state 0x5e"),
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
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut tried = 0;
    for name in ["query_sebastian_1", "query_trestles_1", "query_wavehouse_1"] {
        let snap = crate::engine::testdata::snap_dir().join(format!("{name}.snap"));
        let Ok((header, records)) = crate::snapshot::open(&snap) else {
            crate::engine::testdata::skip(&format!("no {name}"));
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
            let (mut n, t) = step_with_timers(&pred, &b.inputs, b.h, &world);
            // The session's end-of-frame score updates (`points.rs`).
            crate::engine::points::frame_end(&pred, &mut n, b.h, &setup);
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
        crate::engine::testdata::skip("no recording with a respawn and 300 records after it");
    }
}

/// Long random play on each recorded beach and one the timeline port was not
/// checked on (Pipeline): no panic, every number finite, and the session
/// never sits in an unported state past its respawn limit.
#[test]
fn random_play_stays_finite_and_respawns() {
    let Some(root) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let data = root.join("Game/Data");
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR", "PIPELINE"] {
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

/// Paddle and stand up from a fresh session, then hold the stick right and
/// `button` for 90 ticks: the largest lean, the lean_max values seen, and
/// whether the ride got there.
fn carve_from_fresh(game: &Path, button: u32) -> Option<(f32, Vec<f32>)> {
    let mut s = Session::with_seed(game, "SEBASTIAN", 7).unwrap();
    let mut t = 0u32;
    while !matches!(s.rider().state, 0x4a | 0x1c | 0x3d) {
        t += 1;
        if t > 3000 {
            return None;
        }
        s.tick(Inputs {
            stick_x: 0.0,
            stick_y: -1.0,
            buttons: if (t / 30) % 2 == 0 { 1 } else { 0 },
        });
    }
    // Let go of the stand-up button first.
    for _ in 0..10 {
        s.tick(NONE);
    }
    let (mut lean, mut maxes) = (0.0f32, Vec::new());
    for _ in 0..90 {
        s.tick(Inputs {
            stick_x: 1.0,
            stick_y: 0.0,
            buttons: button,
        });
        let pl = &s.rider().raw_player;
        lean = lean.max(f32_at(pl, 0xd20).abs());
        let m = f32_at(pl, 0x448);
        if !maxes.contains(&m) {
            maxes.push(m);
        }
    }
    Some((lean, maxes))
}

/// The preset table is whole, so Square (Carve/Snaps, `0x27`, 59/7.5)
/// and Circle (Grab Turns, `0x26`, 50/9.5) turns lean (with the table
/// mostly zero, lean_max was 0 and the lean stayed under 0.2).
#[test]
fn square_and_circle_turns_lean() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    for (button, want) in [(8u32, 59.0f32), (4, 50.0)] {
        let Some((lean, maxes)) = carve_from_fresh(&game, button) else {
            panic!("button {button}: never stood up");
        };
        eprintln!("button {button}: lean {lean}, lean_max {maxes:?}");
        assert!(maxes.contains(&want), "button {button}: {maxes:?}");
        assert!(!maxes.contains(&0.0), "button {button}: {maxes:?}");
        assert!(lean > 0.5, "button {button}: lean {lean}");
    }
}

/// The player words every recording holds at one constant value that
/// `fresh_rider` leaves at 0 (SESSION_START.md section 3, "Constant in the
/// recordings, not read"): the tables `0x104..=0x160`, `0x21c..=0x278`,
/// `0x28c..=0x358`, `0x1860..=0x186c`, the singles `0xd30`, `0xd40`,
/// `0x15a0`, `0x1920`, `0x19f0`, the stats words
/// `0x19f4`, `0x19fc`, `0x1a00` and the presets with no writer `0x410`,
/// `0x414`; and body `0x68`.
fn unread_words() -> (Vec<usize>, Vec<usize>) {
    let mut pl: Vec<usize> = (0x104..=0x160)
        .chain(0x21c..=0x278)
        .chain(0x28c..=0x358)
        .step_by(4)
        .collect();
    pl.extend([
        0xd30, 0xd40, 0x15a0, 0x1920, 0x19f0, 0x410, 0x414,
    ]);
    (pl, vec![0x68])
}

/// Guards the LEFTOVER list: a session started with every unread word set
/// to junk plays exactly as one started from `fresh_rider`. If a port starts
/// reading one of them, this fails: source it from the binary then.
#[test]
fn unread_words_do_not_change_play() {
    let Some(root) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (pw, bw) = unread_words();
    let junk = 1.37f32.to_le_bytes();
    let mut odd = fresh_rider();
    for &o in &pw {
        odd.raw_player[o..o + 4].copy_from_slice(&junk);
    }
    for &o in &bw {
        odd.raw_body[o..o + 4].copy_from_slice(&junk);
    }
    let mask = |r: &RiderState| {
        let mut r = r.clone();
        for &o in &pw {
            r.raw_player[o..o + 4].fill(0);
        }
        for &o in &bw {
            r.raw_body[o..o + 4].fill(0);
        }
        r
    };
    for beach in ["SEBASTIAN", "TRESTLES"] {
        let mut a = Session::with_seed(&root, beach, 11).unwrap();
        let mut b = Session::start_from(&root, beach, 11, Reseed::Fixed(11), odd.clone()).unwrap();
        let mut x = 777u32;
        let mut cur = NONE;
        let mut states = std::collections::BTreeSet::new();
        for t in 0..6000u32 {
            if t % 30 == 0 {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let pick = |v: u32| [-1.0, 0.0, 1.0][(v % 3) as usize];
                let st = a.rider().state;
                cur = Inputs {
                    stick_x: pick(x >> 8),
                    stick_y: if matches!(st, 5 | 6) {
                        -1.0
                    } else {
                        pick(x >> 12)
                    },
                    buttons: (x >> 16) & 0x3f,
                };
            }
            a.tick(cur.clone());
            b.tick(cur.clone());
            states.insert(a.rider().state);
            assert_eq!(mask(a.rider()), mask(b.rider()), "{beach} tick {t}");
        }
        eprintln!("{beach}: states {states:x?}");
    }
}

/// The wave timeline left alone (the rider never respawns it): over a whole
/// life the stage machine runs every stage, the keyframe cursor moves, no
/// stage outlives its duration, and the life end's wave start keeps
/// rw_phase going.
#[test]
fn uninterrupted_wave_runs_every_stage() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR"] {
        let mut s = Session::with_seed(&game, beach, 0x5eed).unwrap();
        let mut t = std::mem::replace(&mut s.timeline, Timeline::bare());
        let life = t.life;
        let mut stages = std::collections::BTreeSet::new();
        let (mut starts, mut cursor_moves) = (0, 0);
        // One life and a minute of the next wave.
        let ticks = ((life + 60.0) / DT) as u32;
        for i in 0..ticks {
            let (phase, rate, wave, cursor) = (t.phase, t.rate, t.wave, t.cursor);
            t.tick(DT, None);
            if t.wave != wave {
                starts += 1;
            } else if t.cursor != cursor {
                cursor_moves += 1;
            }
            let step = (rate * DT).abs().max((t.rate * DT).abs());
            assert!(
                (t.phase - phase).abs() <= step * 1.001 + 1e-4 + phase.abs() * 1e-6,
                "{beach} tick {i}: rw_phase {phase} -> {}",
                t.phase
            );
            assert!(
                t.sk < 1.0 + 1e-5,
                "{beach} tick {i}: stage {} sk {}",
                t.stage,
                t.sk
            );
            stages.insert(t.stage);
        }
        eprintln!(
            "{beach}: life {life}, {starts} wave starts, {cursor_moves} cursor moves, stages {stages:?}"
        );
        assert!(starts >= 1, "{beach}: the life end started no wave");
        assert!(
            cursor_moves >= 1,
            "{beach}: the keyframe cursor never moved"
        );
        // The Wave House's rows have no keyframes: it never breaks.
        if beach != "INDOOR" {
            assert!(
                (0..=5).all(|k| stages.contains(&k)),
                "{beach}: stages reached {stages:?}"
            );
        }
    }
}

/// The session start's notes (its h = 0 update's) are kept through the
/// first tick and cleared on the second. (No beach notes anything at its
/// start today, so the start's notes are planted.)
#[test]
fn start_notes_last_into_the_first_tick() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 7).unwrap();
    assert!(s.carry_notes);
    s.notes.push("unported:planted at the start".into());
    s.tick(NONE);
    assert!(
        s.notes()
            .iter()
            .any(|n| n == "unported:planted at the start")
    );
    s.tick(NONE);
    assert!(
        !s.notes()
            .iter()
            .any(|n| n == "unported:planted at the start")
    );
}

/// The duck dive's wave call (EXTRA.md 1.4): seeded at the record whose
/// pass makes the call (clip 0xf9 past 60 %), a session with the restart
/// gate open starts the next wave in that tick and respawns the rider in
/// state 5; with the gate shut (finite time, `remaining < 0`) it stays on
/// the same wave, the rider stays in 7 and leaves by the clip-end exit.
#[test]
fn duck_dive_wave_call_starts_next_wave() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let snap = crate::engine::testdata::snap_dir().join("plan5_duck_sebastian_1.snap");
    let Ok((header, records)) = crate::snapshot::open(&snap) else {
        crate::engine::testdata::skip("no plan5_duck_sebastian_1");
        return;
    };
    let beach = header.beach.to_ascii_uppercase();
    let frames: Vec<_> = records.filter_map(|r| frame_from(&header, &r)).collect();
    let i = frames
        .windows(2)
        .position(|w| {
            w[0].rider.state == 7
                && w[1].rider.state == 5
                && w[1].frame == w[0].frame + 1
                && w[0].timers.is_some()
        })
        .expect("a wave call");
    let seed = &frames[i];
    let clip = |r: &RiderState| u16::from_le_bytes([r.raw_player[0x210], r.raw_player[0x211]]);
    assert_eq!(clip(&seed.rider), 0xf9);

    // Gate open: the next wave, the respawn.
    let mut s = Session::from_frame(&game, &beach, seed, seed.timers.clone(), 1).unwrap();
    assert!(s.timeline().restart_allowed());
    s.tick(NONE);
    assert_eq!(s.rider().state, 5);
    assert_eq!(clip(s.rider()), 0xff);
    assert_eq!(s.seeds().len(), 2, "the next wave's reseed");
    assert_eq!(s.timeline().clock, 0.0, "the new wave from clock 0");
    let (p, q) = (s.rider().body_pos, frames[i + 1].rider.body_pos);
    assert!(
        (p[0] - q[0]).abs() < 1e-3 && (p[2] - q[2]).abs() < 1e-3,
        "respawn {p:?} {q:?}"
    );

    // Gate shut: the same wave; 0xf9 plays out, then the clip-end exit.
    let mut s = Session::from_frame(&game, &beach, seed, seed.timers.clone(), 1).unwrap();
    s.timeline.infinite = false;
    s.timeline.remaining = -1.0;
    assert!(!s.timeline().restart_allowed());
    let mut ticks = 0;
    while s.rider().state == 7 && ticks < 120 {
        s.tick(NONE);
        ticks += 1;
        assert_eq!(s.seeds().len(), 1, "tick {ticks}: no restart");
        if s.rider().state == 7 {
            assert_eq!(clip(s.rider()), 0xf9);
        }
    }
    assert!(ticks > 1, "left 7 on the call's tick");
    let r = s.rider();
    assert_eq!(u32_at(&r.raw_player, 0x30), 5, "base 5: the clip-end exit");
    assert_eq!(clip(r), 0xff);
    // Under the wave the state-5 board update may crash with 0xc
    // (task-10 report, concerns).
    assert!(r.state == 5 || r.state == 0x54, "{:#x}", r.state);
}

/// CARRIED.md 4: with finite session time the clock advances 1/60 a frame
/// unless record N's rider is in mode 3 or state 7; the duck dive's entry
/// adds 5 s and a crash 10 s (`remaining` falls by as much). Seeded where
/// plan5_duck_sebastian_1 enters 7 and where takeoff_sebastian_1 crashes;
/// two ticks: one that advances, one frozen.
#[test]
fn session_clock_matches_account() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    // (recording, entry test, penalty)
    let cases: [(&str, fn(&RiderState, &RiderState) -> bool, f32); 2] = [
        ("plan5_duck_sebastian_1.snap", |a, b| a.state != 7 && b.state == 7, 5.0),
        ("takeoff_sebastian_1.snap", |a, b| a.state != 0x54 && b.state == 0x54, 10.0),
    ];
    for (name, entry, penalty) in cases {
        let snap = crate::engine::testdata::snap_dir().join(name);
        let Ok((header, records)) = crate::snapshot::open(&snap) else {
            crate::engine::testdata::skip(name);
            return;
        };
        let beach = header.beach.to_ascii_uppercase();
        let frames: Vec<_> = records.filter_map(|r| frame_from(&header, &r)).collect();
        let mut checked = 0;
        for w in frames.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if !entry(&a.rider, &b.rider) || !consecutive(a, b) {
                continue;
            }
            let mut s = Session::from_frame(&game, &beach, a, a.timers.clone(), 1).unwrap();
            s.timeline.infinite = false;
            s.timeline.remaining = 100.0;
            s.tick(b.inputs.clone());
            if !entry(&a.rider, s.rider()) {
                continue;
            }
            // The crash pays in its own frame; the duck's arm (and its
            // penalty) first runs in the next, which starts in 7. Either
            // way the frame after the entry starts frozen (7 or mode 3).
            let mode = u32_at(&s.rider().raw_player, 0x34);
            assert!(s.rider().state == 7 || mode == 3, "{name} {}", b.frame);
            s.tick(NONE);
            let want = 100.0 - DT - penalty;
            assert_eq!(s.timeline().remaining, want, "{name} {}", b.frame);
            checked += 1;
        }
        assert!(checked > 0, "{name}: no entry reproduced");
    }
    // A frame outside both advances by the step.
    let mut t = Timeline::bare();
    t.remaining = 1.0;
    t.session_clock(DT, false);
    assert_eq!(t.remaining, 1.0 - DT);
    t.session_clock(DT, true);
    assert_eq!(t.remaining, 1.0 - DT);
    t.penalise(5.0);
    assert_eq!(t.remaining, 1.0 - DT - 5.0);
}

/// Mode 6 in state 2 (FLIP.md 1: the arm returns with done clear, the game
/// hangs): not an air state, so the session holds it as not ported and
/// respawns after two seconds (final review, plan 6).
#[test]
fn mode6_state2_respawns_after_two_seconds() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 3).unwrap();
    s.tick(NONE);
    s.rider.state = 2;
    s.rider.raw_player[0x2c..0x30].copy_from_slice(&2u32.to_le_bytes());
    s.rider.raw_player[0x34..0x38].copy_from_slice(&6u32.to_le_bytes());
    let held = s.rider.clone();
    for i in 0..119 {
        s.tick(NONE);
        assert_eq!(s.rider(), &held, "tick {i}");
    }
    s.tick(NONE);
    assert_eq!(s.rider().state, 5);
}

/// `from_install_reseeded`: each respawn's wave start takes the next value
/// of the caller's source; the session's own seed is unchanged, and the
/// fixed chain of `from_install` is not used.
#[test]
fn reseed_source_seeds_each_respawn() {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0x1000);
    fn counter() -> u32 {
        NEXT.fetch_add(1, Ordering::Relaxed)
    }
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let inst = crate::install::DirInstall::new(&game);
    let mut s = Session::from_install_reseeded(&inst, "SEBASTIAN", 0x5eed, counter).unwrap();
    let mut f = Session::from_install(&inst, "SEBASTIAN", 0x5eed).unwrap();
    assert_eq!(s.seeds(), &[0x5eed]);
    for _ in 0..3 {
        let x = s.rider().body_pos[0];
        s.next_wave(x);
        let x = f.rider().body_pos[0];
        f.next_wave(x);
    }
    assert_eq!(s.seeds(), &[0x5eed, 0x1000, 0x1001, 0x1002]);
    // The fixed chain: each reseed the next LCG draw from the last.
    let mut want = vec![0x5eedu32];
    let mut g = crate::breakfile::Lcg::new(0x5eed);
    for _ in 0..3 {
        g.next_draw();
        want.push(g.state);
        g = crate::breakfile::Lcg::new(g.state);
    }
    assert_eq!(f.seeds(), &want[..]);
}

/// The parts are plain data a worker can build and send to the main thread.
#[test]
fn session_parts_are_send() {
    fn send<T: Send + 'static>() {}
    send::<SessionParts>();
}

/// A session from parts read a row at a time is the install start's, tick
/// for tick, on every reseed kind; unfinished parts are refused.
#[test]
fn from_parts_matches_from_install() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    fn source() -> u32 {
        0x77
    }
    let inst = crate::install::DirInstall::new(&game);
    for beach in ["SEBASTIAN", "INDOOR"] {
        let stepped = || {
            let mut p = SessionParts::begin(&inst, beach).unwrap();
            assert!(!p.complete());
            while p.rows_left() > 0 {
                p.load_row(&inst).unwrap();
            }
            p.load_level(&inst);
            assert!(p.complete());
            p
        };
        let unfinished = SessionParts::begin(&inst, beach).unwrap();
        assert!(Session::from_parts(unfinished, 5).is_err());
        let pairs = [
            (Session::from_install(&inst, beach, 5).unwrap(), Session::from_parts(stepped(), 5).unwrap()),
            (
                Session::from_install_reseeded(&inst, beach, 5, source).unwrap(),
                Session::from_parts_reseeded(stepped(), 5, source).unwrap(),
            ),
        ];
        for (mut a, mut b) in pairs {
            assert_eq!(a.objects.level(), b.objects.level());
            for i in 0..900u32 {
                let inputs = Inputs {
                    stick_x: ((i / 40) % 3) as f32 - 1.0,
                    stick_y: if i % 200 < 60 { 1.0 } else { 0.0 },
                    buttons: if i % 97 < 5 { 1 } else { 0 },
                };
                a.tick(inputs.clone());
                b.tick(inputs);
                assert_eq!(a.rider(), b.rider(), "{beach} tick {i}");
                assert_eq!(a.wave().raw, b.wave().raw, "{beach} tick {i}");
            }
            assert_eq!(a.seeds(), b.seeds());
        }
    }
}
