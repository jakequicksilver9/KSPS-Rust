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
    let snap = if name.starts_with("plan6_") {
        crate::engine::testdata::captures().join("compare").join(name)
    } else {
        crate::engine::testdata::snap_dir().join(name)
    };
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
/// tick) through the flip arms, and within 600 steps lands clean (mode 2,
/// no crash), with no stall note on any tick (final review item 4). The
/// one note allowed is the airborne crash test's collision with the level's
/// objects, `FUN_004ab790` (`ride.rs` `crash_test`): not ported, no hit;
/// the flight does not stop on it.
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
        let any: Vec<_> = s
            .notes()
            .iter()
            .filter(|n| n.starts_with("oracle:") || n.starts_with("not ported") || n.starts_with("unported:"))
            .filter(|n| *n != "unported:FUN_004ab790")
            .collect();
        assert!(any.is_empty(), "tick {i} {st:#x}: {any:?}");
        assert!(r.body_pos.iter().chain(r.momentum.iter()).all(|v| v.is_finite()));
        top = top.max(r.body_pos[1]);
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
    assert_eq!(outcome, "landed", "crash code {:#x}", u32_at(&s.rider().raw_player, 0xda0));
}

/// Review Focus 3: mode 6 entered in play with no recording. No ORACLE-FED
/// read and no unported path in any flight arm.
/// 1. The hop up from a session's J release: `0x25` until clip `0x113`
///    ends (its length from the install, `load_clip_lengths`), counted in
///    ticks of h = 1/60, then `0xc`.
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
    // `n` counts the ticks to the exit: the clip's ticks in 0x25, then 0xc.
    let game = install().unwrap();
    let end = crate::engine::takeoff::load_clip_lengths(&game).expect("clip lengths")[&0x113];
    let (mut t, mut k) = (0.0f32, 0);
    while t < end {
        t += 1.0 / 60.0;
        k += 1;
    }
    assert_eq!(n - 1, k, "0x25 run length (clip 0x113 ends at {end} s)");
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

/// The spin controller `P+0x184c` (AIR.md 6.2): count, button clock, type,
/// active byte.
const ROT_COUNT: usize = 0x184c;
const ROT_BUTTON_CLOCK: usize = 0x1854;
const ROT_TYPE: usize = 0x1858;
const ROT_ACTIVE: usize = 0x1878;

/// Ticks with Spin Left / Right (N / M) pressed and released in turn, so
/// every other tick is a press edge of one of them.
fn spin_keys(i: usize) -> Inputs {
    let b = [super::BTN_SPIN_LEFT, 0, super::BTN_SPIN_RIGHT, 0][i % 4];
    Inputs { buttons: b, ..NONE }
}

/// A session in `0x12`'s launch pass with the type-4 auto-yaw running
/// (`FUN_004c8070(o, 4, T)`), from a recorded riding frame turned into the
/// launch (as `air_flight_runs_without_oracle` 2.). Returns the seed too.
fn launch_with_auto_yaw() -> Option<(Session, Frame, String)> {
    let game = install()?;
    let (beach, v) = load("query_sebastian_long_1.snap")?;
    for f in v.iter().filter(|f| f.rider.state == 0x4a && f.wave.extra.is_some()) {
        let mut seed = f.clone();
        put_u(&mut seed.rider, 0x2c, 0x12);
        put_u(&mut seed.rider, 0x34, 6);
        let mut s = Session::from_frame(&game, &beach, &seed, seed.timers.clone(), 1).unwrap();
        s.tick(NONE);
        let pl = &s.rider().raw_player;
        if s.rider().state == 0x12 && pl[ROT_ACTIVE] != 0 && u32_at(pl, ROT_TYPE) == 4 {
            return Some((s, seed, beach));
        }
    }
    panic!("no riding frame whose 0x12 launch starts the auto-yaw");
}

/// Live (LIVE_NOTES.md, N/M): Spin Left / Right pressed in `0x25` and
/// `0x12` while the auto-yaw is active start no spin: the count `0x184c`
/// stays 0 and the type `0x1858` stays 4; the keys only run the button
/// clock `0x1854`, and only while the controller is active.
/// 1. `0x12`, the auto-yaw started by the launch.
/// 2. `0x25` with the same controller carried in (the session's rider
///    re-seeded as `0x25`, base `0x25`, so the hop's first pass does not
///    run): FORCED, the real game does not enter `0x25` with an auto-yaw.
/// 3. `0x25` from a session's J release (no controller active): no spin,
///    and the button clock does not move.
#[test]
fn spin_keys_start_no_spin_under_auto_yaw() {
    let Some((mut s, seed, beach)) = launch_with_auto_yaw() else {
        return;
    };
    // 1.
    let mut i = 0;
    let mut ran = 0;
    while s.rider().state == 0x12 {
        let before = f32_at(&s.rider().raw_player, ROT_BUTTON_CLOCK);
        let inp = spin_keys(i);
        s.tick(inp.clone());
        i += 1;
        let pl = &s.rider().raw_player;
        if s.rider().state != 0x12 {
            break;
        }
        ran += 1;
        assert_eq!(u32_at(pl, ROT_COUNT), 0, "0x12 tick {i}: a spin started");
        assert_eq!(u32_at(pl, ROT_TYPE), 4, "0x12 tick {i}: type changed");
        assert_ne!(pl[ROT_ACTIVE], 0, "0x12 tick {i}: auto-yaw stopped");
        let bc = f32_at(pl, ROT_BUTTON_CLOCK);
        if inp.buttons != 0 {
            assert!(bc > before, "0x12 tick {i}: button clock {before} -> {bc}");
        } else {
            assert_eq!(bc, 0.0, "0x12 tick {i}: button clock not reset");
        }
        assert!(i < 20, "0x12 never ended");
    }
    assert!(ran >= 3, "only {ran} 0x12 ticks scored");

    // 2.
    let game = install().unwrap();
    let Some((s0, _, _)) = launch_with_auto_yaw() else {
        return;
    };
    let mut f = seed.clone();
    f.rider = s0.rider().clone();
    put_u(&mut f.rider, 0x2c, 0x25);
    put_u(&mut f.rider, 0x30, 0x25);
    let mut s = Session::from_frame(&game, &beach, &f, None, 1).unwrap();
    let mut ran = 0;
    for i in 0..12 {
        s.tick(spin_keys(i));
        let pl = &s.rider().raw_player;
        if s.rider().state != 0x25 || pl[ROT_ACTIVE] == 0 {
            break;
        }
        ran += 1;
        assert_eq!(u32_at(pl, ROT_COUNT), 0, "0x25 tick {i}: a spin started");
        assert_eq!(u32_at(pl, ROT_TYPE), 4, "0x25 tick {i}: type changed");
    }
    assert!(ran >= 3, "only {ran} 0x25 ticks with the auto-yaw scored");

    // 3.
    let Some(mut s) = standing() else {
        return;
    };
    for _ in 0..5 {
        s.tick(Inputs { buttons: J, ..NONE });
    }
    s.tick(NONE);
    assert_eq!(s.rider().state, 0x25);
    let (c0, t0) = (u32_at(&s.rider().raw_player, ROT_COUNT), u32_at(&s.rider().raw_player, ROT_TYPE));
    let mut i = 0;
    while s.rider().state == 0x25 {
        s.tick(spin_keys(i));
        i += 1;
        let pl = &s.rider().raw_player;
        assert_eq!(pl[ROT_ACTIVE], 0, "0x25 tick {i}: controller started");
        assert_eq!((u32_at(pl, ROT_COUNT), u32_at(pl, ROT_TYPE)), (c0, t0), "0x25 tick {i}");
        assert_eq!(f32_at(pl, ROT_BUTTON_CLOCK), 0.0, "0x25 tick {i}: clock ran while inactive");
        assert!(i <= 40);
    }
}

/// Live (LIVE_NOTES.md, N/M) says the keys start no spin in `0xb`/`0xc`
/// either. The `0xb`/`0xc` arm (`air/flip.rs` `air_controls`, FLIP.md 3.3
/// step 5, `0x4d64e6`/`0x4d6539`) starts one on a recorded press edge; a
/// `Session` closes the starts (`air::hold_spin_starts`, *inference* from
/// the live evidence).
#[test]
fn spin_keys_start_no_spin_in_0xb_under_auto_yaw() {
    let Some((mut s, _, _)) = launch_with_auto_yaw() else {
        return;
    };
    let mut n = 0;
    while s.rider().state == 0x12 {
        s.tick(NONE);
        n += 1;
        assert!(n < 20);
    }
    assert_eq!(s.rider().state, 0xb);
    for i in 0..8 {
        s.tick(spin_keys(i));
        let pl = &s.rider().raw_player;
        if s.rider().state != 0xb {
            break;
        }
        assert_eq!(u32_at(pl, ROT_COUNT), 0, "0xb tick {i}: a spin started");
    }
}

/// The first touchdown from mode 6 in a run of rider states: its record
/// index, outcome, grade `0xd9c`, crash code `0xda0`, `landing_ref_dir`
/// `0xdc8` and heading `0x378` after the test.
type Touchdown = (usize, &'static str, u32, u32, [f32; 3], [f32; 3]);
fn first_touchdown(rs: &[RiderState]) -> Option<Touchdown> {
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    for k in 0..rs.len().saturating_sub(1) {
        let (a, b) = (&rs[k], &rs[k + 1]);
        let (pa, pb) = (&a.raw_player, &b.raw_player);
        if u32_at(pa, 0x34) != 6 || pa[0x454] == 0 || !matches!(a.state, 0xb | 0xc | 0x59 | 1) {
            continue;
        }
        let crash = b.state == 0x54 && u32_at(pb, 0x34) == 3;
        if pb[0x454] != 0 && !crash {
            continue;
        }
        let out = if crash { "crash" } else { "clean" };
        return Some((k, out, u32_at(pb, 0xd9c), u32_at(pb, 0xda0), v3(pb, 0xdc8), v3(pb, 0x378)));
    }
    None
}

/// The owner's play-test (plan 6): every air from the face crashed on
/// landing. The launch's `0x12` branch copies the heading into
/// `landing_ref_dir` (`0xdc8`), which `FUN_004b19e0` mirrors and grades the
/// landing heading against; the port never wrote it, so in play the test
/// graded against zero (dot 0: the crash band). Each trial of the real
/// game's `plan6_land_seb_jumps12` / `plan6_land_seb_jumps` (Sebastian,
/// `land.py`) is free-run in a `Session` from its start record with the
/// recorded inputs only: the touchdown's record, outcome and grade match
/// the recording, and `landing_ref_dir` to 1e-5.
#[test]
fn air_landing_clean_in_play() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    for name in ["plan6_land_seb_jumps12.snap", "plan6_land_seb_jumps.snap"] {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut starts = vec![0];
        starts.extend((0..v.len() - 1).filter(|&i| !consecutive(&v[i], &v[i + 1])).map(|i| i + 1));
        starts.push(v.len());
        let mut n = 0;
        for w in starts.windows(2).filter(|w| w[1] - w[0] >= 10) {
            let (s0, e) = (w[0], w[1]);
            let rec: Vec<RiderState> = v[s0..e].iter().map(|f| f.rider.clone()).collect();
            let mut s = Session::from_frame(&game, &beach, &v[s0], v[s0].timers.clone(), 1).unwrap();
            let mut eng = vec![s.rider().clone()];
            for f in &v[s0 + 1..e] {
                s.tick(f.inputs.clone());
                eng.push(s.rider().clone());
            }
            let at = format!("{name} trial at record {s0}");
            let tr = first_touchdown(&rec).unwrap_or_else(|| panic!("{at}: no recorded touchdown"));
            let te = first_touchdown(&eng).unwrap_or_else(|| panic!("{at}: the engine never touched down"));
            assert_eq!((te.0, te.1), (tr.0, tr.1), "{at}: touchdown {te:?} vs recorded {tr:?}");
            if tr.1 == "clean" {
                assert_eq!(te.2, tr.2, "{at}: grade");
            } else {
                assert_eq!(te.3, tr.3, "{at}: crash code");
            }
            assert!(dist(te.4, tr.4) < 1e-5, "{at}: landing_ref_dir {:?} vs {:?}", te.4, tr.4);
            n += 1;
        }
        assert!(n >= 20, "{name}: {n} trials");
    }
}

/// The recorded spin starts (AIR.md 6.2, final review item 3): on every
/// Spin Left / Right press edge of `coverage_sebastian_2` in mode 6 (the
/// only recording with them), the step (record N+1 as the oracle, the
/// starts open as outside a `Session`) starts a type 0..3 spin exactly
/// where the recording does: 100 edges, 60 starts, all in `0xb`.
#[test]
fn spin_starts_match_recordings() {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load("coverage_sebastian_2.snap") else {
        return;
    };
    let mut setups = BTreeMap::new();
    let (mut edges, mut starts) = (0, 0);
    for i in 0..v.len() - 1 {
        let (a, b) = (&v[i], &v[i + 1]);
        let (pa, pb) = (&a.rider.raw_player, &b.rider.raw_player);
        let edge = (b.inputs.buttons ^ a.inputs.buttons) & b.inputs.buttons & 0x30 != 0;
        if !consecutive(a, b) || !edge || u32_at(pa, 0x34) != 6 {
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
        let n = step(&a.rider, &b.inputs, b.h, &w);
        let started = |r: &[u8]| u32_at(r, ROT_COUNT) != u32_at(pa, ROT_COUNT) && u32_at(r, ROT_TYPE) < 4;
        assert_eq!(started(&n.raw_player), started(pb), "frame {} {:#x}", a.frame, a.rider.state);
        edges += 1;
        starts += usize::from(started(pb));
    }
    assert!(edges >= 100 && starts >= 60, "{edges} edges, {starts} starts");
}
