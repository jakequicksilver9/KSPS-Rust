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

/// AIRFIX.md (a): the `0xb`/`0xc` arm (`air/flip.rs` `air_controls`,
/// `0x4d64e6`/`0x4d6539`) starts a spin on a fresh Spin Left / Right press,
/// in a `Session` as in the step, and nothing tests `0x1878` or the type
/// first: a press with the type-4 auto-yaw still running replaces it
/// (type 4 -> 0, count 0 -> 1, active).
#[test]
fn spin_keys_start_a_spin_in_0xb_under_auto_yaw() {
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
    let pl = &s.rider().raw_player;
    assert!(pl[ROT_ACTIVE] != 0 && u32_at(pl, ROT_TYPE) == 4, "no auto-yaw into 0xb");
    let c0 = u32_at(pl, ROT_COUNT);
    s.tick(spin_keys(0));
    assert_eq!(s.rider().state, 0xb);
    let pl = &s.rider().raw_player;
    assert_eq!(u32_at(pl, ROT_COUNT), c0.wrapping_add(1), "count");
    assert_eq!(u32_at(pl, ROT_TYPE), 0, "type");
    assert_ne!(pl[ROT_ACTIVE], 0, "active");
}

/// A `plan7_spinkeys_*` / `plan7_land_*` recording (`captures/compare/`,
/// the live lane's): its records in place (the driver's log counts them),
/// its trials `(first record, end)` from the log's `trial ...: record R`
/// lines, and the driver's S (`S from <snap> frame F`, the log's first
/// line), which it writes back at each trial's first record.
type SpinRecording = (String, Vec<Option<Frame>>, Vec<(usize, usize)>, Option<Frame>);
fn spin_recording(name: &str) -> Option<SpinRecording> {
    let dir = crate::engine::testdata::captures().join("compare");
    let open = |n: &str| -> Option<(String, Vec<Option<Frame>>)> {
        let path = dir.join(n);
        let (header, records) = crate::snapshot::open(&path).ok()?;
        let beach = header.beach.to_ascii_uppercase();
        Some((beach, records.into_iter().map(|r| crate::engine::frame_from(&header, &r)).collect()))
    };
    let (Some((beach, v)), Ok(log)) = (open(&format!("{name}.snap")), std::fs::read_to_string(dir.join(format!("{name}.log"))))
    else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let mut starts = Vec::new();
    for l in log.lines() {
        let Some((_, tail)) = l.strip_prefix("trial ").and_then(|r| r.split_once(": record ")) else {
            continue;
        };
        starts.push(tail.split_whitespace().next().unwrap().parse::<usize>().unwrap());
    }
    let trials = (0..starts.len()).map(|i| (starts[i], starts.get(i + 1).copied().unwrap_or(v.len()))).collect();
    let sf = log.lines().next().and_then(|l| l.split(" S from ").nth(1)).and_then(|rest| {
        let mut it = rest.split_whitespace();
        let file = it.next()?.rsplit('/').next()?.to_string();
        let frame: u32 = it.nth(1)?.parse().ok()?;
        open(&file)?.1.into_iter().flatten().find(|f| f.frame == frame)
    });
    Some((beach, v, trials, sf))
}

/// A spin started between two riders: the count `0x184c` moved (or the
/// controller came on) to an active type 0..3.
fn spin_started(a: &[u8], b: &[u8]) -> bool {
    (u32_at(b, ROT_COUNT) != u32_at(a, ROT_COUNT) || (a[ROT_ACTIVE] == 0 && b[ROT_ACTIVE] != 0))
        && b[ROT_ACTIVE] != 0
        && u32_at(b, ROT_TYPE) < 4
}

/// Review Focus 4 (plan 7), AIRFIX.md (a): Spin Left / Right follow the
/// action read, `FUN_004c8c80` and the edge read `FUN_004c8ca0` ->
/// `FUN_00597640` (`sign(q(cur) - q(prev))`, the previous state copied by
/// the once-a-frame device poll). Each trial of the live lane's recordings
/// is free-run in a `Session` from its first record that seeds one, with
/// the recorded inputs only (nothing from record N+1 but the score). On
/// every key-down frame the engine is in the recorded state and starts a
/// spin exactly where the game does:
/// - `plan7_spinkeys_seb_c`: 12 presses in `0xc`, 12 starts;
/// - `plan7_spinkeys_seb_b3`: 12 presses in `0xb` (auto-yaw cleared), 12;
/// - `plan7_spinkeys_seb_25`: 12 presses in `0x25`, none.
///
/// The presses with the auto-yaw still set (`plan7_spinkeys_seb_bany`)
/// cannot be free-run: see `airfix_a_matches_account`. The column of
/// presses under the auto-yaw stays, so a free run that gets there counts.
#[test]
fn spin_keys_follow_the_action_read() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    // `(recording, press state, presses, starts, presses with 0x1878 set)`.
    for (name, st, presses, starts, yawing) in [
        ("plan7_spinkeys_seb_c", 0xc, 12, 12, 0),
        ("plan7_spinkeys_seb_b3", 0xb, 12, 12, 0),
        ("plan7_spinkeys_seb_25", 0x25, 12, 0, 0),
    ] {
        let Some((beach, v, trials, sf)) = spin_recording(name) else {
            return;
        };
        let press = |i: usize| match (&v[i - 1], &v[i]) {
            (Some(a), Some(b)) => (b.inputs.buttons & !a.inputs.buttons) & 0x30 != 0,
            _ => false,
        };
        let (mut n, mut ns, mut ny) = (0, 0, 0);
        for (s, e) in trials {
            let first = (s + 1..e).find(|&i| press(i)).unwrap_or(e);
            let mut seeded = None;
            for s0 in s..first.saturating_sub(1) {
                let Some(f0) = &v[s0] else { continue };
                let mut seed = f0.clone();
                if let Some(sf) = sf.as_ref().filter(|sf| s0 == s && sf.rider.raw_player[..0x1a54] == f0.rider.raw_player[..0x1a54]) {
                    seed.wave = sf.wave.clone();
                    seed.timers = sf.timers.clone();
                }
                if let Ok(ses) = Session::from_frame(&game, &beach, &seed, seed.timers.clone(), 1) {
                    seeded = Some((s0, ses));
                    break;
                }
            }
            let (s0, mut ses) = seeded.unwrap_or_else(|| panic!("{name} trial at {s}: no record seeds a session"));
            for i in s0 + 1..e {
                let Some(b) = &v[i] else {
                    break;
                };
                let ea = ses.rider().clone();
                ses.tick(b.inputs.clone());
                if !press(i) {
                    continue;
                }
                let a = v[i - 1].as_ref().unwrap();
                let at = format!("{name} record {i} (seeded at {s0})");
                assert_eq!(ea.state, a.rider.state, "{at}: state at the press");
                assert_eq!(a.rider.state, st, "{at}: recorded press state");
                let rec = spin_started(&a.rider.raw_player, &b.rider.raw_player);
                let en = spin_started(&ea.raw_player, &ses.rider().raw_player);
                assert_eq!(en, rec, "{at}: engine start {en}, recorded {rec}");
                n += 1;
                ns += usize::from(en);
                if ea.raw_player[ROT_ACTIVE] != 0 && u32_at(&ea.raw_player, ROT_TYPE) == 4 {
                    assert_eq!(a.rider.raw_player[ROT_ACTIVE], 1, "{at}: the record's auto-yaw");
                    ny += 1;
                }
            }
        }
        eprintln!("{name}: {n} presses, {ns} starts, {ny} under the auto-yaw");
        assert_eq!((n, ns, ny), (presses, starts, yawing), "{name}");
    }
}

/// AIRFIX.md (a), the one-step half: `plan7_spinkeys_seb_{bj3,bl3,bany}`
/// cannot be free-run (their S, `plan7_land_seb_12b` frame 47911, and no
/// later record before a press seeds a `Session`: `Timeline::from_wave`
/// finds no keyframe), so each press is one step from record N. World
/// `oracle` = record N+1: ORACLE-FED only for the step's clip-end reads;
/// the start itself reads record N, the recorded buttons and
/// `prev_buttons`. All 12 presses are in `0xb` and start a spin, as
/// recorded; on `bany`'s 4 record N has the auto-yaw running (`0x1878` = 1,
/// type 4), which the start replaces (type 0).
#[test]
fn airfix_a_matches_account() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut setups = BTreeMap::new();
    for (name, yawing) in [("plan7_spinkeys_seb_bj3", 0), ("plan7_spinkeys_seb_bl3", 0), ("plan7_spinkeys_seb_bany", 4)] {
        let Some((beach, v, trials, _)) = spin_recording(name) else {
            return;
        };
        let (mut n, mut ns, mut ny) = (0, 0, 0);
        for (s, e) in trials {
            for i in s + 1..e {
                let (Some(a), Some(b)) = (&v[i - 1], &v[i]) else { continue };
                if (b.inputs.buttons & !a.inputs.buttons) & 0x30 == 0 || a.flags & 8 != 0 || b.flags & 8 != 0 {
                    continue;
                }
                let rw = u32_at(&b.wave.raw, 32);
                let setup = setups.entry(rw).or_insert_with(|| WaveSetup::load(&game, &beach, rw).unwrap());
                let w = World {
                    setup: Some(setup),
                    wave: &b.wave,
                    oracle: Some(&b.rider),
                    prev_buttons: a.inputs.buttons,
                    prev_wave: Some(&a.wave),
                    timers: a.timers.as_deref(),
                };
                let nx = step(&a.rider, &b.inputs, b.h, &w);
                let at = format!("{name} record {i}");
                assert_eq!(a.rider.state, 0xb, "{at}");
                let rec = spin_started(&a.rider.raw_player, &b.rider.raw_player);
                let en = spin_started(&a.rider.raw_player, &nx.raw_player);
                assert_eq!(en, rec, "{at}");
                n += 1;
                ns += usize::from(en);
                let pa = &a.rider.raw_player;
                if pa[ROT_ACTIVE] != 0 && u32_at(pa, ROT_TYPE) == 4 {
                    assert_eq!(u32_at(&nx.raw_player, ROT_TYPE), 0, "{at}: auto-yaw not replaced");
                    ny += 1;
                }
            }
        }
        eprintln!("{name}: {n} presses, {ns} starts, {ny} under the auto-yaw");
        assert_eq!((n, ns, ny), (4, 4, yawing), "{name}");
    }
}

/// AIRFIX.md (b): `FUN_004c8070`'s prologue (`0x4c8073..0x4c8097`) zeroes
/// the axis `P+0x1880` on every call, the type-4 `v.z < 0` return and the
/// `a == 0` return included. One step from record N into each first `0x12`
/// pass (World `oracle` = record N+1: ORACLE-FED only for the step's
/// clip-end reads): with a rotation running in record N+1 (the type-4
/// auto-yaw, or the `0x57` arm's type-5 level-out carried in from
/// `0x57`) the engine's axis is the record's; with none the record's axis
/// is zero and so is the engine's.
#[test]
fn airfix_b_matches_account() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    // Over every coverage, query, takeoff and plan7 recording (AIRFIX.md's
    // 111 + 5, 115 + 5 at this head) the passes without an auto-yaw are all
    // in `coverage_wavehouse_1`; that file is read here.
    let files = [crate::engine::testdata::snap_dir().join("coverage_wavehouse_1.snap")];
    let (mut yaw, mut zero) = (0, 0);
    for f in &files {
        let Ok((header, records)) = crate::snapshot::open(f) else {
            crate::engine::testdata::skip(&format!("no {}", f.display()));
            return;
        };
        let beach = header.beach.to_ascii_uppercase();
        let v: Vec<Option<Frame>> = records.into_iter().map(|r| crate::engine::frame_from(&header, &r)).collect();
        let mut setups: BTreeMap<u32, Option<WaveSetup>> = BTreeMap::new();
        for i in 1..v.len() {
            let (Some(a), Some(b)) = (&v[i - 1], &v[i]) else { continue };
            if b.rider.state != 0x12 || a.rider.state == 0x12 || b.frame != a.frame + 1 || b.flags & 8 != 0 {
                continue;
            }
            let rw = u32_at(&b.wave.raw, 32);
            let Some(setup) = setups.entry(rw).or_insert_with(|| WaveSetup::load(&game, &beach, rw).ok()).as_ref() else {
                continue;
            };
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let n = step(&a.rider, &b.inputs, b.h, &w);
            if n.state != 0x12 {
                continue;
            }
            let (ae, ar) = (v3(&n.raw_player, 0x1880), v3(&b.rider.raw_player, 0x1880));
            let at = format!("{} record {i}", f.display());
            let pb = &b.rider.raw_player;
            if pb[ROT_ACTIVE] != 0 {
                assert!(dist(ae, ar) < 1e-5, "{at}: axis {ae:?} vs {ar:?}");
                yaw += 1;
            } else {
                assert_eq!(ar, [0.0; 3], "{at}: the record's axis");
                assert_eq!(ae, [0.0; 3], "{at}: engine axis");
                zero += 1;
            }
        }
    }
    eprintln!("first 0x12 passes: {yaw} with a rotation, {zero} zeroed");
    assert!(yaw >= 1 && zero == 5, "{yaw} with a rotation, {zero} zeroed");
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

/// AIRFIX.md (e): the wave row whose tables the game ran, by the record's
/// own query outputs. Every 25th record with a solved query (`0xcf9`) is
/// queried cold at its query point (`0xcfc`) on each row's tables; the row
/// that reproduces the most `surface_point`s (`0xdf4`, x and y to 1e-4)
/// wins. Eight `plan6_land_*` recordings carry a row word (the 9th wave
/// global, `wave.raw[32]`) that `land.py`'s write-back of S left at S's,
/// while the game ran on row 1 or 2's tables (`plan6_land_seb_steer`:
/// row 1 on 25 of 26 records).
pub(in crate::engine) fn played_row(game: &std::path::Path, beach: &str, v: &[Frame]) -> u32 {
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    let setups: Vec<(u32, WaveSetup)> = (0..8u32).filter_map(|r| Some((r, WaveSetup::load(game, beach, r).ok()?))).collect();
    let mut hits = vec![0usize; 8];
    for f in v.iter().step_by(25) {
        let pr = &f.rider.raw_player;
        if f.wave.extra.is_none() || pr[0xcf9] == 0 {
            continue;
        }
        let sp = v3(pr, 0xdf4);
        for (r, setup) in &setups {
            let hit = crate::engine::query(setup, &f.wave, v3(pr, 0xcfc));
            if (hit.surface_point[1] - sp[1]).abs() < 1e-4 && (hit.surface_point[0] - sp[0]).abs() < 1e-4 {
                hits[*r as usize] += 1;
            }
        }
    }
    (0..8u32).max_by_key(|&r| (hits[r as usize], std::cmp::Reverse(r))).unwrap()
}

/// AIRFIX.md (e): eight `plan6_land_*` recordings carry a wrong wave-row
/// word; [`played_row`] finds the row the game ran, as the account lists
/// it. With it, the touchdown at `plan6_land_seb_steer` frame 18484 (one
/// step from record N; World `oracle` = record N+1, ORACLE-FED only for
/// the step's clip-end reads) is made and crashes with code 3, as
/// recorded; with the recorded word (row 0) the engine finds no contact.
#[test]
fn airfix_e_matches_account() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    for (name, word, row) in [
        ("steer", 0, 1),
        ("sm2b", 0, 2),
        ("spin", 0, 1),
        ("trick_cup", 0, 1),
        ("trick_g", 0, 1),
        ("spin12", 0, 1),
        ("jumps12_long", 0, 1),
        ("trick12_gdown", 0, 2),
        ("jumps", 0, 0),
        ("jumps12", 0, 0),
    ] {
        let Some((beach, v)) = load(&format!("plan6_land_seb_{name}.snap")) else {
            return;
        };
        assert_eq!(u32_at(&v[0].wave.raw, 32), word, "{name}: row word");
        assert_eq!(played_row(&game, &beach, &v), row, "{name}: played row");
        if name != "steer" {
            continue;
        }
        let i = v.iter().position(|f| f.frame == 18484).expect("frame 18484");
        let (a, b) = (&v[i], &v[i + 1]);
        assert!(b.rider.state == 0x54 && u32_at(&b.rider.raw_player, 0x34) == 3, "the recorded crash");
        for (rw, crash) in [(word, false), (row, true)] {
            let setup = WaveSetup::load(&game, &beach, rw).unwrap();
            let w = World {
                setup: Some(&setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let n = step(&a.rider, &b.inputs, b.h, &w);
            let pl = &n.raw_player;
            assert_eq!(n.state == 0x54 && u32_at(pl, 0x34) == 3, crash, "row {rw}: {:#x}", n.state);
            if crash {
                assert_eq!(u32_at(pl, 0xda0), u32_at(&b.rider.raw_player, 0xda0), "row {rw}: crash code");
                assert_eq!(u32_at(pl, 0xda0), 3, "row {rw}: crash code");
            } else {
                assert!(n.airborne, "row {rw}: contact");
            }
        }
    }
}

/// LEFTOVER.md errata (lane B): the launch's flight time `FUN_004b5e80`
/// is `((1/m) mom_y) (-1/k)`, each product rounded to f32 (the game's
/// 24-bit precision: it stores 0.12499999 where the other order or an f64
/// chain gives 0.125). One step from record N into each first `0x12` pass
/// (World `oracle` = record N+1, ORACLE-FED only for the step's clip-end
/// reads): the engine's `air_time_est` `P+0xd70` (2 T) is the record's to
/// the bit. AIR.md 5 writes the other order (`-1/k * (1/m) * mom_y`);
/// the order here is lane B's (LEFTOVER.md errata), taken on its word.
#[test]
fn flight_time_order_matches_account() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let (mut n_all, mut same) = (0, 0);
    let mut bad = Vec::new();
    // Over every recording in `snap/` and every `plan6_*` (137 launches)
    // both orders are bit-equal to the record: no recorded launch tells
    // them apart. Two files are read here (19 launches).
    for name in ["coverage_wavehouse_1.snap", "plan6_land_seb_jumps.snap"] {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups: BTreeMap<u32, Option<WaveSetup>> = BTreeMap::new();
        for i in 1..v.len() {
            let (a, b) = (&v[i - 1], &v[i]);
            if b.rider.state != 0x12 || a.rider.state == 0x12 || !consecutive(a, b) {
                continue;
            }
            let rw = u32_at(&b.wave.raw, 32);
            let Some(setup) = setups.entry(rw).or_insert_with(|| WaveSetup::load(&game, &beach, rw).ok()).as_ref() else {
                continue;
            };
            let w = World {
                setup: Some(setup),
                wave: &b.wave,
                oracle: Some(&b.rider),
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: a.timers.as_deref(),
            };
            let n = step(&a.rider, &b.inputs, b.h, &w);
            if n.state != 0x12 {
                continue;
            }
            n_all += 1;
            let (e, r) = (u32_at(&n.raw_player, 0xd70), u32_at(&b.rider.raw_player, 0xd70));
            if e == r {
                same += 1;
            } else {
                bad.push(format!("{name} record {i}: {} vs {}", f32::from_bits(e), f32::from_bits(r)));
            }
        }
    }
    eprintln!("launches {n_all}, air_time_est bit-equal {same}; {:?}", &bad[..bad.len().min(10)]);
    assert!(n_all >= 19 && same == n_all, "{same} of {n_all}: {:?}", &bad[..bad.len().min(10)]);
}

/// The trials of a `land.py` recording (plan 6): `(start, end, start
/// frame)`. Each trial begins with the start S written back (a WRITTEN
/// record). `plan6_land_seb_sm2b` (the slide launches: `steer_mode := 2`
/// written in `0x23` one record before each J release, `land.py`'s log) is
/// split on the frame number, since that write makes the release pair a
/// WRITTEN record inside the trial; and its write-back restores S's rider
/// and wave words but not `wave2` (3415 bytes differ from S's, so
/// `Timeline::from_wave` finds no keyframe), so each start takes S's
/// `wave2` from `plan6_land_seb_jumps` record 0 (S itself, frame 9176) after
/// checking the rider and the wave words are S's.
///
/// Also returned: the row whose tables the game ran ([`played_row`],
/// AIRFIX.md (e): `plan6_land_seb_sm2b` ran row 2 with the row word at
/// S's 0). The row word stays as recorded: the timeline takes its row from
/// it (`Timeline::from_wave`, word 8), and S's starts (0, 40) match no
/// keyframe of row 2. The game ran row 0's timeline on row 2's tables, so
/// [`run_trial`] seeds the session that way (`Session::with_table_row`).
#[allow(clippy::type_complexity)]
fn land_trials(name: &str) -> Option<(String, Vec<Frame>, Vec<(usize, usize, Frame)>, usize)> {
    let (beach, v) = load(name)?;
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let row = played_row(&game, &beach, &v) as usize;
    let sm2 = name.starts_with("plan6_land_seb_sm2");
    let mut starts = vec![0];
    if sm2 {
        starts.extend((0..v.len() - 1).filter(|&i| v[i + 1].frame != v[i].frame + 1).map(|i| i + 1));
    } else {
        starts.extend((0..v.len() - 1).filter(|&i| !consecutive(&v[i], &v[i + 1])).map(|i| i + 1));
    }
    starts.push(v.len());
    let s_frame = if sm2 {
        let (_, j) = load("plan6_land_seb_jumps.snap")?;
        Some(j[0].clone())
    } else {
        None
    };
    let mut out = Vec::new();
    for w in starts.windows(2).filter(|w| w[1] - w[0] >= 10) {
        let mut f0 = v[w[0]].clone();
        if let Some(sf) = &s_frame {
            assert_eq!(f0.wave.raw, sf.wave.raw, "{name} record {}: not S's wave words", w[0]);
            assert_eq!(f0.rider.raw_player[..0x1a54], sf.rider.raw_player[..0x1a54], "{name} record {}: not S", w[0]);
            f0.wave.extra = sf.wave.extra.clone();
        }
        out.push((w[0], w[1], f0));
    }
    Some((beach, v, out, row))
}

/// Free-runs one `land.py` trial in a `Session` from its start frame with the
/// recorded inputs only, and returns the engine's rider per record. At a
/// WRITTEN pair inside the trial (`plan6_land_seb_sm2b`: `land.py` wrote
/// `steer_mode := 2` after record N was taken, its log) the same write is
/// made on the engine's own rider: the session is re-seeded from its own
/// rider, wave and controller with `steer_mode` 2.
#[allow(clippy::too_many_arguments)]
fn run_trial(game: &std::path::Path, beach: &str, v: &[Frame], s0: usize, e: usize, f0: &Frame, row: usize) -> Vec<RiderState> {
    let mut s = Session::from_frame(game, beach, f0, f0.timers.clone(), 1).unwrap().with_table_row(row);
    let mut eng = vec![s.rider().clone()];
    for i in s0 + 1..e {
        if v[i].flags & 8 != 0 {
            let mut f = v[i - 1].clone();
            f.rider = s.rider().clone();
            put_u(&mut f.rider, 0xd14, 2);
            f.wave = s.wave().clone();
            let t = s.timers().map(|t| t.to_vec());
            s = Session::from_frame(game, beach, &f, t, 1).unwrap().with_table_row(row);
        }
        s.tick(v[i].inputs.clone());
        eng.push(s.rider().clone());
    }
    eng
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
    // `(recording, trials at least, touchdown record tolerance)`.
    // `plan6_land_seb_sm2b`: the slide launches (Review Focus 1, plan 7).
    // Its starts run in S's `wave2` on the played row's tables (see
    // `land_trials`): every touchdown lands on the recorded record. On the
    // recorded row word (row 0's tables) it touched down one record early
    // (AIRFIX.md (e)).
    for (name, min, tol) in [
        ("plan6_land_seb_jumps12.snap", 20, 0),
        ("plan6_land_seb_jumps.snap", 20, 0),
        ("plan6_land_seb_sm2b.snap", 6, 0),
    ] {
        let Some((beach, v, trials, row)) = land_trials(name) else {
            return;
        };
        let mut n = 0;
        for (s0, e, f0) in trials {
            let rec: Vec<RiderState> = v[s0..e].iter().map(|f| f.rider.clone()).collect();
            let eng = run_trial(&game, &beach, &v, s0, e, &f0, row);
            let at = format!("{name} trial at record {s0}");
            let tr = first_touchdown(&rec).unwrap_or_else(|| panic!("{at}: no recorded touchdown"));
            let te = first_touchdown(&eng).unwrap_or_else(|| panic!("{at}: the engine never touched down"));
            assert!(te.0.abs_diff(tr.0) <= tol && te.1 == tr.1, "{at}: touchdown {te:?} vs recorded {tr:?}");
            if tr.1 == "clean" {
                assert_eq!(te.2, tr.2, "{at}: grade");
            } else {
                assert_eq!(te.3, tr.3, "{at}: crash code");
            }
            assert!(dist(te.4, tr.4) < 1e-5, "{at}: landing_ref_dir {:?} vs {:?}", te.4, tr.4);
            n += 1;
        }
        assert!(n >= min, "{name}: {n} trials");
    }
}

/// The recorded spin starts (AIR.md 6.2, final review item 3): on every
/// Spin Left / Right press edge of `coverage_sebastian_2` in mode 6 (the
/// only recording with them), the step (record N+1 as the oracle) starts a type 0..3 spin exactly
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

/// Review Focus 1 (plan 7): a launch while sliding. `FUN_004af8d0`'s slide
/// branch (`LAB_004afece`, decomp lines 186-199: steer_mode 1 or 2, or
/// `M+0xf4` = `P+0x460`) copies `P+0x1934..0x193c` (the jump axis
/// `FUN_004cd4a0` writes) into `landing_ref_dir` (`M+0xa5c`, `P+0xdc8`).
/// The recorded slide launches (`plan6_land_seb_sm2b`, prone releases from
/// `0x23`) all have a zero `0x1934` and a zero `0xdc8`, so the write is
/// invisible there; here the trial start is given a jump axis and a
/// different `landing_ref_dir`, and the free-run Session must store the
/// axis on the launch frame and keep it to the touchdown, which lands on
/// the recorded record.
#[test]
fn slide_launch_sets_landing_ref() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v, trials, row)) = land_trials("plan6_land_seb_sm2b.snap") else {
        return;
    };
    let put_v = |r: &mut RiderState, o: usize, x: [f32; 3]| {
        for (i, c) in x.iter().enumerate() {
            r.raw_player[o + 4 * i..o + 4 * i + 4].copy_from_slice(&c.to_le_bytes());
        }
    };
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    let mut n = 0;
    for (s0, e, mut f0) in trials {
        let at = format!("trial at record {s0}");
        let axis = [-1.0f32, 0.0, 0.0];
        put_v(&mut f0.rider, 0x1934, axis);
        put_v(&mut f0.rider, 0xdc8, [0.0, 0.0, 1.0]);
        let rec: Vec<RiderState> = v[s0..e].iter().map(|f| f.rider.clone()).collect();
        let eng = run_trial(&game, &beach, &v, s0, e, &f0, row);
        let k = (1..eng.len())
            .find(|&k| u32_at(&eng[k].raw_player, 0x30) == 0x25 && u32_at(&eng[k - 1].raw_player, 0x30) != 0x25)
            .unwrap_or_else(|| panic!("{at}: no launch"));
        let kr = (1..rec.len())
            .find(|&k| u32_at(&rec[k].raw_player, 0x30) == 0x25 && u32_at(&rec[k - 1].raw_player, 0x30) != 0x25);
        assert_eq!(Some(k), kr, "{at}: launch record");
        assert_ne!(eng[k].raw_player[0x460], 0, "{at}: not a slide launch");
        assert_eq!(v3(&eng[k].raw_player, 0xdc8), axis, "{at}: landing_ref_dir after the launch");
        let tr = first_touchdown(&rec).unwrap_or_else(|| panic!("{at}: no recorded touchdown"));
        let te = first_touchdown(&eng).unwrap_or_else(|| panic!("{at}: the engine never touched down"));
        // On the played row's tables (AIRFIX.md (e)): the recorded record.
        assert!(te.0.abs_diff(tr.0) <= 0, "{at}: touchdown {te:?} vs recorded {tr:?}");
        eprintln!("{at}: launch {k}, touchdown {te:?} (recorded {tr:?})");
        n += 1;
    }
    assert!(n >= 6, "{n} trials");
}

