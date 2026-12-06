use crate::engine::Session;
use crate::engine::ride::take_counts;
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::{World, step};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;

const J: u32 = 1 << 1;
const NONE: Inputs = Inputs {
    stick_x: 0.0,
    stick_y: 0.0,
    buttons: 0,
};
/// The flip arms' states (lane B, FLIP.md): until they land, the step ends
/// there as not ported.
const FLIP_ARMS: [u32; 5] = [0xb, 0xc, 0x58, 0x59, 1];

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn put_u(r: &mut RiderState, o: usize, v: u32) {
    r.raw_player[o..o + 4].copy_from_slice(&v.to_le_bytes());
    if o == 0x2c {
        r.state = v;
    }
}

fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = crate::engine::testdata::snap_dir().join(name);
    let Ok((header, records)) = crate::snapshot::open(&snap) else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let beach = header.beach.to_ascii_uppercase();
    let v = records
        .into_iter()
        .filter_map(|r| crate::engine::frame_from(&header, &r))
        .collect();
    Some((beach, v))
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn rows_err(a: &RiderState, b: &RiderState) -> f32 {
    (0..3)
        .flat_map(|i| (0..3).map(move |j| 0x2c + 16 * i + 4 * j))
        .map(|o| (f32_at(&a.raw_body, o) - f32_at(&b.raw_body, o)).abs())
        .fold(0.0, f32::max)
}

/// Every recorded pair from `0x25`, `0x12` and `0x11` (and every mode-5
/// pair that hands over into `0x25`/`0x12`): the next state, and the body's
/// position, momentum and rows to 1e-4, but where the frame goes on into a
/// flip arm (lane B's, not ported yet: the step stops there).
#[test]
fn recorded_pairs() {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut scored = BTreeMap::<u32, (usize, usize)>::new();
    for name in ["coverage_sebastian_1.snap", "coverage_sebastian_2.snap"] {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups = BTreeMap::new();
        for i in 0..v.len() - 1 {
            let (a, b) = (&v[i], &v[i + 1]);
            let entry = u32_at(&a.rider.raw_player, 0x34) == 5 && matches!(b.rider.state, 0x25 | 0x12);
            if !(matches!(a.rider.state, 0x25 | 0x12 | 0x11) || entry) || !consecutive(a, b) {
                continue;
            }
            let rw = u32_at(&b.wave.raw, 32);
            let setup = setups
                .entry(rw)
                .or_insert_with(|| WaveSetup::load(&dir, &beach, rw).unwrap());
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let _ = take_counts();
            let n = step(&a.rider, &b.inputs, b.h, &w);
            let counts = take_counts();
            assert_eq!(n.state, b.rider.state, "{name} frame {}", a.frame);
            let e = scored.entry(if entry { 5 } else { a.rider.state }).or_default();
            e.0 += 1;
            if FLIP_ARMS.iter().any(|s| counts.contains_key(&format!("unported:chain to {s:#x}"))) {
                continue;
            }
            e.1 += 1;
            let at = format!("{name} frame {} {:#x}", a.frame, a.rider.state);
            assert!(dist(n.body_pos, b.rider.body_pos) < 1e-4, "{at}: position");
            assert!(dist(n.momentum, b.rider.momentum) < 1e-4, "{at}: momentum");
            assert!(rows_err(&n, &b.rider) < 1e-4, "{at}: rows");
        }
    }
    for (st, min) in [(5, 50), (0x25, 700), (0x12, 20), (0x11, 300)] {
        let (n, full) = scored.get(&st).copied().unwrap_or_default();
        assert!(n >= min && full * 10 >= n * 8, "{st:#x}: {n} pairs, {full} motion-scored");
    }
}

/// A fresh session paddled and stood up, coasting in `0x4a`.
fn standing() -> Option<Session> {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let mut s = Session::with_seed(&game, "SEBASTIAN", 7).unwrap();
    let mut t = 0u32;
    while !matches!(s.rider().state, 0x4a | 0x1c | 0x3d) {
        t += 1;
        assert!(t <= 3000, "never stood up");
        s.tick(Inputs {
            stick_x: 0.0,
            stick_y: -1.0,
            buttons: if (t / 30) % 2 == 0 { 1 } else { 0 },
        });
    }
    for _ in 0..300 {
        if s.rider().state == 0x4a {
            break;
        }
        s.tick(NONE);
    }
    assert_eq!(s.rider().state, 0x4a);
    Some(s)
}

/// The notes a recording would have fed, or of a state that is not ported
/// (but the flip arms', lane B's).
fn stalls(s: &Session) -> Vec<String> {
    s.notes()
        .iter()
        .filter(|n| n.starts_with("oracle:") || n.starts_with("not ported") || n.starts_with("unported:"))
        .filter(|n| !FLIP_ARMS.iter().any(|f| **n == format!("unported:chain to {f:#x}")))
        .cloned()
        .collect()
}

/// Review Focus 1, the owner's case: J pressed on the face, then released.
/// The rider leaves mode 5 for `0x25`/`0x12` in the release frame (the
/// first pass runs there), flies (up, then down, the body moving every
/// tick), and within 600 steps lands or wipes out, with no "not ported"
/// freeze. Until lane B's arms land, reaching a flip arm (`0xb`, `0xc`,
/// `0x58`, `0x59`, `1`) counts as the pass ("flip arm reached").
#[test]
fn jump_release_flies_and_lands() {
    let Some(mut s) = standing() else {
        return;
    };
    for _ in 0..5 {
        s.tick(Inputs {
            buttons: J,
            ..NONE
        });
        assert_eq!(s.rider().state, 0x23);
    }
    s.tick(NONE);
    let st = s.rider().state;
    assert!(matches!(st, 0x25 | 0x12), "release: {st:#x}");
    let pl = &s.rider().raw_player;
    assert_eq!(u32_at(pl, 0x34), 6);
    assert_eq!(u32_at(pl, 0x30), st, "the first pass ran in the release frame");
    assert!(stalls(&s).is_empty(), "{:?}", s.notes());
    let y0 = s.rider().body_pos[1];
    let mut top = y0;
    let mut outcome = None;
    for i in 0..600 {
        let before = s.rider().body_pos;
        s.tick(NONE);
        let r = s.rider();
        let st = r.state;
        // The frame that reaches a flip arm runs lane B's board path too.
        if !FLIP_ARMS.contains(&st) {
            assert!(stalls(&s).is_empty(), "tick {i} {st:#x}: {:?}", s.notes());
        }
        assert!(r.body_pos.iter().chain(r.momentum.iter()).all(|v| v.is_finite()));
        top = top.max(r.body_pos[1]);
        if FLIP_ARMS.contains(&st) {
            outcome = Some("flip arm reached (lane B pending)");
            break;
        }
        let mode = u32_at(&r.raw_player, 0x34);
        if mode == 2 || mode == 3 {
            outcome = Some(if mode == 2 { "landed" } else { "wiped out" });
            break;
        }
        assert_eq!(mode, 6, "tick {i}: {st:#x}");
        assert!(before != r.body_pos, "tick {i}: frozen in {st:#x}");
    }
    let outcome = outcome.expect("still in the air after 600 steps");
    assert!(top > y0 + 0.1, "{outcome}: never rose ({y0} -> {top})");
}

/// Review Focus 3: mode 6 entered in play with no recording. No ORACLE-FED
/// read and no unported path in any flight arm.
/// 1. The hop up from a session's J release: `0x25` for 24 ticks at h =
///    1/60 (clip `0x113`'s end from the install, measured live in
///    (0.3833, 0.3836] s), then `0xc`.
/// 2. `0x12` from a seeded riding frame: the launch, the 0.1 s blend, `0xb`.
/// 3. `0x11` from a seeded frame whose first pass runs: clip `0x13`/`0x14`
///    from the install, then mode 2.
#[test]
fn air_flight_runs_without_oracle() {
    // 1.
    let Some(mut s) = standing() else {
        return;
    };
    for _ in 0..5 {
        s.tick(Inputs {
            buttons: J,
            ..NONE
        });
    }
    // A release with the stick centred and the nose level: the hop up.
    s.tick(NONE);
    assert_eq!(s.rider().state, 0x25);
    let mut n = 1;
    while s.rider().state == 0x25 {
        s.tick(NONE);
        if s.rider().state == 0x25 {
            assert!(stalls(&s).is_empty(), "{:?}", s.notes());
        }
        n += 1;
        assert!(n <= 40, "0x25 never ended");
    }
    // `n` counts the ticks to the exit: 24 records in 0x25, then 0xc.
    assert_eq!(n - 1, 24, "0x25 run length");
    assert_eq!(s.rider().state, 0xc);

    let Some(game) = install() else {
        return;
    };
    let Some((beach, v)) = load("query_sebastian_long_1.snap") else {
        return;
    };
    // 2. A riding frame turned into a launch's first pass.
    let i = v
        .iter()
        .position(|f| f.rider.state == 0x4a && f.wave.extra.is_some())
        .expect("a riding frame");
    let mut seed = v[i].clone();
    put_u(&mut seed.rider, 0x2c, 0x12);
    put_u(&mut seed.rider, 0x34, 6);
    let mut s = Session::from_frame(&game, &beach, &seed, seed.timers.clone(), 1).unwrap();
    let y0 = s.rider().body_pos[1];
    let mut n = 0;
    while s.rider().state == 0x12 {
        s.tick(NONE);
        if s.rider().state == 0x12 {
            assert!(stalls(&s).is_empty(), "0x12: {:?}", s.notes());
        }
        n += 1;
        assert!(n <= 10, "0x12 never ended");
    }
    assert!((5..=8).contains(&n), "0x12 lasted {n} ticks");
    assert_eq!(s.rider().state, 0xb);
    assert!(s.rider().body_pos[1] > y0, "the launch did not lift");

    // 3. A recorded 0x11 frame, entered afresh (base 0xb).
    let Some(i) = v
        .iter()
        .position(|f| f.rider.state == 0x11 && f.wave.extra.is_some())
    else {
        panic!("no 0x11 frame with wave2");
    };
    let mut seed = v[i].clone();
    put_u(&mut seed.rider, 0x30, 0xb);
    let mut s = Session::from_frame(&game, &beach, &seed, None, 1).unwrap();
    let mut n = 0;
    while s.rider().state == 0x11 {
        s.tick(NONE);
        let st = s.rider().state;
        let left = s
            .notes()
            .iter()
            .filter(|n| **n != "unported:chain to 0x57" || st != 0x57)
            .filter(|n| n.starts_with("oracle:") || n.starts_with("unported:"))
            .cloned()
            .collect::<Vec<_>>();
        assert!(left.is_empty(), "0x11: {left:?}");
        n += 1;
        assert!(n <= 60, "0x11 never ended");
    }
    let pl = &s.rider().raw_player;
    assert_eq!(u32_at(pl, 0x34), 2, "0x11 -> {:#x}", s.rider().state);
}
