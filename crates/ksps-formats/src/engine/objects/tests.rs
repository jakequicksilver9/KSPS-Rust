//! Tests of the objects family (OBJECTS.md): the fed hit on the recorded
//! object crashes, the synthetic hit of section 7.2, the list's lifecycle,
//! and the session's list from the game's scripts.

use super::*;
use crate::engine::Session;
use crate::engine::ride::take_counts;
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::{World, step};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn load(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = if name.starts_with("plan7_") {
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

/// One step from record `i` to `i + 1` as `stepcheck` scores it.
fn predict(setups: &mut BTreeMap<u32, WaveSetup>, dir: &Path, beach: &str, v: &[Frame], i: usize) -> RiderState {
    let (a, b) = (&v[i], &v[i + 1]);
    let rw = u32_at(&b.wave.raw, 32);
    let setup = setups
        .entry(rw)
        .or_insert_with(|| WaveSetup::load(dir, beach, rw).unwrap());
    let w = World {
        setup: Some(setup),
        wave: &b.wave,
        oracle: Some(&b.rider),
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    step(&a.rider, &b.inputs, b.h, &w)
}

const PLAN7: &str = "plan7_slide_seb_0xf.snap";
const LONG: &str = "query_sebastian_long_1.snap";

/// Every entry into the wipe-out with code `0xc` in the plan-7 slide file
/// and the long free surf: the step lands in mode 3 with code `0xc` on the
/// game's frame. The three the census leaves to the object test (records
/// 6798 and 7056, and 6424 of the long file, OBJECTS.md 5) come through the
/// fed hit (`object_hit`, ORACLE-FED, 7.2 rule 2), and no other pair does.
#[test]
fn plan7_slide_seb_0xf_collides() {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let mut fed_at = Vec::new();
    let mut entries = 0;
    for name in [PLAN7, LONG] {
        let Some((beach, v)) = load(name) else {
            return;
        };
        let mut setups = BTreeMap::new();
        for i in 0..v.len() - 1 {
            let (a, b) = (&v[i], &v[i + 1]);
            if !consecutive(a, b) {
                continue;
            }
            let (ma, mb) = (u32_at(&a.rider.raw_player, 0x34), u32_at(&b.rider.raw_player, 0x34));
            let code = u32_at(&b.rider.raw_player, 0xda0);
            let _ = take_counts();
            let n = predict(&mut setups, &dir, &beach, &v, i);
            let fed = take_counts().contains_key("objects:hit (fed)");
            if fed {
                fed_at.push((name, b.frame));
            }
            if ma == 3 || mb != 3 || code != HIT_CODE {
                assert!(!fed, "{name} {}: fed hit without a 0xc entry", b.frame);
                continue;
            }
            entries += 1;
            let at = format!("{name} {} -> {}", a.frame, b.frame);
            assert_eq!(u32_at(&n.raw_player, 0x34), 3, "{at}: mode");
            assert_eq!(u32_at(&n.raw_player, 0xda0), HIT_CODE, "{at}: code");
            assert_eq!(n.state, b.rider.state, "{at}: state");
        }
    }
    let frames: Vec<u32> = fed_at.iter().map(|(_, f)| *f).collect();
    assert_eq!(frames, vec![6798, 7056, 6424], "fed hits {fed_at:?} of {entries} entries");
}

/// A box-shaped static entity ahead of the board along the drift.
fn synthetic_level(board: &RiderState, ahead: f32) -> Level {
    let t = board.pos;
    let lo = [t[0] - 0.5 + ahead, t[1] - 3.0, t[2] - 3.0];
    let hi = [t[0] + 0.5 + ahead, t[1] + 3.0, t[2] + 3.0];
    let shape = Shape::boxed([0.0; 3], [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]);
    let mut lv = Level {
        entries: vec![Entry::new(lo, 1.0, Some(shape))],
        // FITTED in play: the shared board's collide mesh; here a 1-unit
        // sphere's box.
        board: Some(Shape::boxed([-0.5; 3], [0.5; 3])),
        current_break: 0,
    };
    lv.reset();
    lv
}

struct Synthetic {
    hit_tick: Option<usize>,
    hit: Option<Hit>,
    rider: RiderState,
    level: Level,
}

/// A session on the recorded beach with a one-entry list; ticks with no
/// input until a hit or `ticks`.
fn run_synthetic(game: &Path, beach: &str, clock: f32, edit: impl Fn(&mut Entry), ticks: usize) -> Synthetic {
    let mut s = Session::with_seed(game, beach, 7).unwrap();
    // Stand the rider up first (the prone rider is not crash-tested).
    let none = Inputs {
        stick_x: 0.0,
        stick_y: 0.0,
        buttons: 0,
    };
    let rate = s.timeline().rate;
    let c = s.timeline().c;
    let board = s.rider().clone();
    // The drift is (-rate, 0, -c): place the box ahead by about one second.
    let ahead = rate * 1.0;
    let mut lv = synthetic_level(&board, ahead);
    if c.abs() > 0.0 {
        lv.entries[0].position[2] += c * 1.0;
    }
    edit(&mut lv.entries[0]);
    let remaining = s.timeline().remaining;
    let play = s.objects_mut();
    *play = Play::with_level(Some(lv), remaining);
    play.set_clock(clock, remaining);
    let _ = take_hit();
    let mut out = Synthetic {
        hit_tick: None,
        hit: None,
        rider: s.rider().clone(),
        level: Level::default(),
    };
    for k in 0..ticks {
        s.tick(none.clone());
        if let Some(h) = take_hit() {
            out.hit_tick = Some(k);
            out.hit = Some(h);
            break;
        }
    }
    out.rider = s.rider().clone();
    out.level = s.objects_mut().level().cloned().unwrap_or_default();
    out
}

/// OBJECTS.md 7.2: the play-time behaviour of the fed `object_hit`. A
/// box-shaped static entity placed ahead of the board along the drift,
/// spawned by the session clock, reaches the board within 2 s: the wipe-out
/// with code `0xc`, the direction code by section 4's rule, the momentum
/// negated. With `smashable`: no crash, `+0x19` set. With the clock below
/// the spawn time: no hit. With `dont_move`: the box stays put.
#[test]
fn objects_pier_hit_synthetic() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, _)) = load(PLAN7) else {
        return;
    };
    let r = run_synthetic(&game, &beach, 5.0, |_| {}, 120);
    let k = r.hit_tick.expect("a hit within 2 s");
    assert!(k < 120, "hit at tick {k}");
    let h = r.hit.unwrap();
    assert!(!h.trigger);
    assert_eq!(u32_at(&r.rider.raw_player, 0x34), 3, "mode");
    assert_eq!(r.rider.state, 0x54, "state");
    assert_eq!(u32_at(&r.rider.raw_player, 0xda0), HIT_CODE, "code");
    let s = -(h.d[0] * h.r0[0] + h.d[1] * h.r0[1] + h.d[2] * h.r0[2]);
    let side = h.d[0] * h.r2[0] + h.d[1] * h.r2[1] + h.d[2] * h.r2[2];
    let want = if s > 0.7071 {
        0
    } else if s < -0.7071 {
        1
    } else if side > 0.0 {
        2
    } else {
        3
    };
    assert_eq!(h.code, want, "direction code");
    assert_eq!(h.after, [-h.before[0], -h.before[1], -h.before[2]], "momentum flip");
    // The prone rider with no input lies still: the momentum it flips is
    // the board update's, which is 0 here (sign only).
    assert!(h.before.iter().zip(&h.after).all(|(x, y)| x.to_bits() ^ y.to_bits() == 0x8000_0000));

    // A trigger: recorded, no crash.
    let r = run_synthetic(&game, &beach, 5.0, |e| e.smashable = true, 120);
    let h = r.hit.expect("the trigger is met");
    assert!(h.trigger);
    assert!(r.level.entries[0].was_hit, "+0x19");
    assert_ne!(u32_at(&r.rider.raw_player, 0x34), 3, "no crash");

    // The clock below the spawn time: nothing spawns, nothing is hit.
    let r = run_synthetic(&game, &beach, -10.0, |e| e.time = 30.0, 120);
    assert!(r.hit.is_none());
    assert!(!r.level.entries[0].spawned);

    // `dont_move`: the box stays where it spawned.
    let r = run_synthetic(&game, &beach, 5.0, |e| e.dont_move = true, 60);
    let e = &r.level.entries[0];
    assert!(e.spawned);
    assert_eq!(e.at, e.position);
}

/// The list's frame: spawn after the clock passes the time, once per reset;
/// drift `(-rate, 0, -c) * dt`; fade past `zhi` (out 48.75 past it); the
/// break gate.
#[test]
fn list_lifecycle() {
    let mut lv = Level {
        entries: vec![Entry::new([0.0, 0.0, 0.0], 2.0, None)],
        board: None,
        current_break: 0,
    };
    lv.reset();
    lv.update(2.0, 0.0, 0.1, -5.0, -4.0, 10.0);
    assert!(!lv.entries[0].spawned, "time < clock is strict");
    lv.update(2.01, 0.0, 0.1, -5.0, -4.0, 10.0);
    assert!(lv.entries[0].spawned);
    assert_eq!(lv.entries[0].at, [0.0; 3], "no drift on the spawn frame");
    lv.update(2.02, 0.0, 0.1, -5.0, -4.0, 10.0);
    assert_eq!(lv.entries[0].at, [0.5, 0.0, 0.4]);
    // Fade: z past zhi + 48.75 despawns.
    lv.entries[0].at[2] = 10.0 + 48.7;
    lv.update(3.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(lv.entries[0].spawned);
    lv.entries[0].at[2] = 10.0 + 48.8;
    lv.update(3.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(!lv.entries[0].spawned && !lv.entries[0].live);
    // Once per reset.
    lv.entries[0].live = true;
    lv.update(4.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(!lv.entries[0].spawned, "count stays 1 until a reset");
    lv.reset();
    lv.update(4.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(lv.entries[0].spawned);
    // A break entry lives in its break only.
    lv.entries[0].break_index = 1;
    lv.change_break(2);
    assert!(!lv.entries[0].live && !lv.entries[0].spawned);
    lv.change_break(1);
    assert!(lv.entries[0].live);
}

/// A pier test list: a piece named like a pier piece spanning x -1..1,
/// y -2..4, z -5..5 at `at`, a pier entity without the trailing `_`, and
/// another object, all spawned and active; the board a 1-unit sphere.
fn pier_level(at: V) -> Level {
    let verts = vec![[-1.0, -2.0, -5.0], [1.0, 4.0, 5.0], [1.0, -2.0, -5.0], [-1.0, 4.0, 5.0]];
    let shape = |verts: Vec<V>| Shape { tris: Vec::new(), verts, centre: [0.0, 1.0, 0.0], radius: 6.0 };
    let mut entries = Vec::new();
    for name in ["sebastian_pier_middle", "sebastian_pier", "rock"] {
        let mut e = Entry::new(at, 0.0, Some(shape(verts.clone())));
        e.name = name.to_string();
        e.spawned = true;
        e.active = true;
        e.live = true;
        entries.push(e);
    }
    Level {
        entries,
        board: Some(Shape { tris: Vec::new(), verts: Vec::new(), centre: [0.0; 3], radius: 1.0 }),
        current_break: 0,
    }
}

/// LEVEL_BRANCHES.md 6: the box quirk, the two box tests' bounds, the
/// names each answers, and the manager check's gates on level, airborne
/// and wiped.
#[test]
fn pier_frame_gates() {
    use crate::engine::limits::q;
    // The maxima start at FLT_MIN: a piece wholly at negative x reads as
    // reaching 0 in x.
    let lv = pier_level([-10.0, 0.0, 20.0]);
    let (lo, hi) = pier_box(lv.entries[0].shape.as_ref().unwrap(), lv.entries[0].at);
    assert_eq!((lo[0], hi[0]), (-11.0, f32::MIN_POSITIVE));
    assert_eq!((lo[2], hi[2]), (15.0, 25.0));

    let mut lv = pier_level([0.0; 3]);
    // Over: inclusive at the top and the sides; the piece answers first.
    assert_eq!(lv.over([1.0, 4.0, 5.0], OVER_RADIUS), Some(0));
    assert_eq!(lv.over([0.0, 3.9, 0.0], OVER_RADIUS), Some(2), "below the top: the other object");
    lv.entries[2].live = false;
    assert_eq!(lv.over([0.0, 3.9, 0.0], OVER_RADIUS), None, "the bare pier name never answers");
    lv.entries[2].live = true;
    // Under: strict at the sides, below the top, no bottom.
    assert_eq!(lv.under([0.0, -3.0, 0.0], 1.0), vec![0]);
    assert!(lv.under([1.0, 0.0, 0.0], 1.0).is_empty());
    assert!(lv.under([0.0, 4.0, 0.0], 1.0).is_empty());

    let id = |pl: &[u8], at: usize| u32::from_le_bytes(pl[at..at + 4].try_into().unwrap());
    let set = |pl: &mut [u8], at: usize, v: u32| pl[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let mut play = Play::with_level(Some(pier_level([0.0; 3])), 0.0);
    let mut pl = vec![0u8; 0x2000];
    let inside = [0.0, 0.0, 0.0];
    let outside = [0.0, 0.0, 30.0];
    // Another level: nothing.
    set(&mut pl, q::LIST_A, 1);
    set(&mut pl, q::LIST_A + q::LIST_COUNT, 1);
    assert!(play.pier_frame(Some(0), &mut pl, inside).is_empty());
    assert_eq!(id(&pl, q::LIST_B + q::LIST_COUNT), 0);
    // Airborne: list A is kept and scores nothing; the board under the
    // piece enters list B.
    pl[0x454] = 1;
    assert!(play.pier_frame(Some(PIER_LEVEL), &mut pl, inside).is_empty());
    assert_eq!((id(&pl, q::LIST_B), id(&pl, q::LIST_B + q::LIST_COUNT)), (1, 1));
    // Grounded: each named id of list A scores, every frame (the caller's
    // tail-chain test stops the repeats); list A is not cleared here.
    pl[0x454] = 0;
    assert_eq!(play.pier_frame(Some(PIER_LEVEL), &mut pl, inside), vec![EVENT_OVER]);
    assert_eq!(id(&pl, q::LIST_A + q::LIST_COUNT), 1);
    set(&mut pl, q::LIST_A, 3);
    assert!(play.pier_frame(Some(PIER_LEVEL), &mut pl, inside).is_empty(), "an unnamed id");
    set(&mut pl, q::LIST_A + q::LIST_COUNT, 0);
    // Leaving the pieces: list B empties and scores once.
    assert_eq!(play.pier_frame(Some(PIER_LEVEL), &mut pl, outside), vec![EVENT_UNDER]);
    assert_eq!(id(&pl, q::LIST_B + q::LIST_COUNT), 0);
    assert!(play.pier_frame(Some(PIER_LEVEL), &mut pl, outside).is_empty());
    // Wiped: list B is emptied without a score.
    assert!(play.pier_frame(Some(PIER_LEVEL), &mut pl, inside).is_empty());
    pl[0xd74] = 1;
    assert!(play.pier_frame(Some(PIER_LEVEL), &mut pl, inside).is_empty());
    assert_eq!(id(&pl, q::LIST_B + q::LIST_COUNT), 0);
    pl[0xd74] = 0;
    assert!(play.pier_frame(Some(PIER_LEVEL), &mut pl, outside).is_empty());
}

/// LEVEL_BRANCHES.md 6.0: the active bit. The parser leaves an entry
/// inactive; the spawn activates it (`0x425360(1)`) unless bit 18 keeps it
/// off; the despawn (fade), the reset and the break change clear it. The
/// three tests (over, under, the crash test) skip an inactive entry even
/// when it is spawned.
#[test]
fn active_gate() {
    let mut lv = Level {
        entries: vec![Entry::new([0.0; 3], 1.0, None)],
        board: None,
        current_break: 0,
    };
    assert!(!lv.entries[0].active, "the parser's vtbl+0xac(0)");
    lv.reset();
    lv.update(2.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(lv.entries[0].spawned && lv.entries[0].active, "the spawn activates");
    lv.reset();
    assert!(!lv.entries[0].spawned && !lv.entries[0].active, "the reset despawns");
    lv.entries[0].kept_off = true;
    lv.update(2.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(lv.entries[0].spawned && !lv.entries[0].active, "bit 18 refuses the activation");
    lv.entries[0].kept_off = false;
    lv.entries[0].set_active(true);
    assert!(lv.entries[0].active);
    lv.entries[0].kept_off = true;
    lv.entries[0].set_active(false);
    assert!(!lv.entries[0].active, "clearing ignores bit 18");
    lv.entries[0].set_active(true);
    lv.entries[0].at[2] = 10.0 + 48.8;
    lv.update(3.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    assert!(!lv.entries[0].spawned && !lv.entries[0].active, "the fade's despawn");
    lv.reset();
    lv.entries[0].kept_off = false;
    lv.update(2.0, 0.0, 0.0, 0.0, 0.0, 10.0);
    lv.entries[0].break_index = 1;
    lv.change_break(2);
    assert!(!lv.entries[0].active, "the break change's despawn");

    // The tests: spawned but inactive answers nothing.
    let mut lv = pier_level([0.0; 3]);
    for e in &mut lv.entries {
        e.active = false;
    }
    assert_eq!(lv.over([1.0, 4.0, 5.0], OVER_RADIUS), None);
    assert!(lv.under([0.0, -3.0, 0.0], 1.0).is_empty());
    lv.entries[0].shape = Some(Shape::boxed([-1.0, -2.0, -5.0], [1.0, 4.0, 5.0]));
    assert!(lv.test([0.0, 0.0, 0.0], &[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).is_none());
    lv.entries[0].active = true;
    assert!(lv.test([0.0, 0.0, 0.0], &[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).is_some());
}

/// The beach's own list from its scripts: the eleven pier pieces of the
/// recorded beach, each with a collide mesh, pushed front; none spawned
/// before the clock passes 25 s, all after (and active: bit 18 is clear,
/// LEVEL_BRANCHES.md 6.5), then drifting with the wave.
#[test]
fn session_spawns_the_scripted_pier() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, _)) = load(PLAN7) else {
        return;
    };
    let mut s = Session::with_seed(&game, &beach, 7).unwrap();
    let lv = s.objects_mut().level().expect("the beach's list").clone();
    assert_eq!(lv.entries.len(), 11);
    assert!(lv.board.is_some(), "the board's collide mesh");
    assert!(lv.entries.iter().all(|e| e.shape.is_some() && e.time == 25.0));
    assert_eq!(lv.entries[0].position, [-50.0, 0.0, -250.0], "push front");
    assert!(lv.entries.iter().all(|e| !e.kept_off && !e.active), "the parser leaves them inactive");
    let none = Inputs {
        stick_x: 0.0,
        stick_y: 0.0,
        buttons: 0,
    };
    let remaining = s.timeline().remaining;
    s.objects_mut().set_clock(24.9, remaining);
    s.tick(none.clone());
    assert_eq!(s.objects_mut().level().unwrap().spawned(), 0);
    for _ in 0..12 {
        s.tick(none.clone());
    }
    let clock = s.objects_mut().clock();
    assert!(clock > 25.0, "clock {clock}");
    let a = s.objects_mut().level().unwrap().clone();
    assert_eq!(a.spawned(), 11);
    assert_eq!(a.active(), 11, "the spawn activates");
    s.tick(none.clone());
    let (rate, c) = (s.timeline().rate, s.timeline().c);
    let b = s.objects_mut().level().unwrap().clone();
    for (x, y) in a.entries.iter().zip(&b.entries) {
        assert_eq!(y.at[0], x.at[0] + -rate * crate::engine::timeline::DT);
        assert_eq!(y.at[2], x.at[2] + -c * crate::engine::timeline::DT);
        assert_eq!(y.at[1], x.at[1]);
    }
}

/// Free runs from the plan-7 file's trial starts (each consecutive run's
/// first record): the session's list is loaded, no step reads the oracle,
/// nothing goes NaN, and the clock starts at 0, so nothing spawns in the
/// first 25 s of a run.
#[test]
fn free_runs_from_trial_starts() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = load(PLAN7) else {
        return;
    };
    let mut starts = vec![0];
    for i in 1..v.len() {
        if !consecutive(&v[i - 1], &v[i]) {
            starts.push(i);
        }
    }
    let mut runs = 0;
    for &s0 in &starts {
        let f0 = &v[s0];
        let mut s = Session::from_frame(&game, &beach, f0, f0.timers.clone(), 1).unwrap();
        assert!(s.objects_mut().level().is_some());
        let mut i = s0 + 1;
        while i < v.len() && i < s0 + 600 && consecutive(&v[i - 1], &v[i]) {
            s.tick(v[i].inputs.clone());
            for n in s.notes() {
                assert!(!n.starts_with("oracle:"), "record {i}: {n}");
            }
            assert!(s.rider().body_pos.iter().all(|x| x.is_finite()), "record {i}");
            i += 1;
        }
        assert_eq!(s.objects_mut().level().unwrap().spawned(), 0);
        runs += 1;
    }
    assert!(runs > 0);
}
