use super::*;
use crate::engine::ride::{BTN_F, p, rf, ru, wb, wf, wu};
use crate::engine::session::Session;
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::{World, step_with_timers};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

/// The rider frames of a recording, in order, with the beach.
fn frames(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = crate::engine::testdata::snap_dir().join(name);
    let (header, records) = crate::snapshot::open(&snap).ok()?;
    let beach = header.beach.to_ascii_uppercase();
    let v = records
        .into_iter()
        .filter_map(|r| crate::engine::frame_from(&header, &r))
        .collect();
    Some((beach, v))
}

struct Setups {
    dir: PathBuf,
    beach: String,
    map: BTreeMap<u32, WaveSetup>,
}

impl Setups {
    fn get(&mut self, f: &Frame) -> &WaveSetup {
        let rw = u32::from_le_bytes(f.wave.raw[32..36].try_into().unwrap());
        self.map
            .entry(rw)
            .or_insert_with(|| WaveSetup::load(&self.dir, &self.beach, rw).unwrap())
    }
}

fn load(name: &str) -> Option<(Setups, Vec<Frame>)> {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return None;
    };
    let Some((beach, v)) = frames(name) else {
        crate::engine::testdata::skip(&format!("no {name}"));
        return None;
    };
    let s = Setups {
        dir,
        beach,
        map: BTreeMap::new(),
    };
    Some((s, v))
}

/// One step from `cur` with `bf`'s wave and step length, the given inputs
/// and previous buttons; no oracle (the recording has `wave2`).
fn advance(
    setup: &WaveSetup,
    cur: &RiderState,
    a: &Frame,
    bf: &Frame,
    inputs: &Inputs,
    prev_buttons: u32,
) -> RiderState {
    let w = World {
        setup: Some(setup),
        wave: &bf.wave,
        oracle: None,
        prev_buttons,
        prev_wave: Some(&a.wave),
        timers: a.timers.as_deref(),
    };
    step_with_timers(cur, inputs, bf.h, &w).0
}

/// Set the state in both copies (the struct's and the raw region's).
fn set_state(r: &mut RiderState, state: u32) {
    r.state = state;
    wu(&mut r.raw_player, p::STATE, state);
}

/// Consecutive pairs of `takeoff_sebastian_1` (it has `wave2` and
/// `timers`) inside an F-turn that has run at least one frame.
fn mid_turn_pairs(v: &[Frame], state: u32) -> Vec<usize> {
    (0..v.len() - 1)
        .filter(|&i| {
            let (a, b) = (&v[i], &v[i + 1]);
            b.frame == a.frame + 1
                && a.flags == 0
                && b.flags == 0
                && a.wave.extra.is_some()
                && b.wave.extra.is_some()
                && a.rider.state == state
                && ru(&a.rider.raw_player, p::BASE_STATE) == state
                && ru(&a.rider.raw_player, p::MODE) == 2
        })
        .collect()
}

/// 0x29 and 0x2a (and 0x2b and 0x2c) run one function with a side: the
/// arms' parameters are mirror images, and a pair stepped from a record
/// and from its mirror (state, cached stick, stick, steer_mode, turn rate
/// and angle negated) give the mirror outcome.
#[test]
fn mirror_pair_is_one_handler() {
    for (l, r) in [(0x29, 0x2a), (0x2b, 0x2c)] {
        let (tl, tr) = (Turn::of(l).unwrap(), Turn::of(r).unwrap());
        assert_eq!((tl.side, tr.side), (-1, 1));
        assert_eq!(tl.grab, tr.grab);
        assert_eq!(tl.event, tr.event);
        assert_eq!((tl.dir, tr.dir), (5, 4));
        assert_eq!((tl.j_target, tr.j_target), (0x1d, 0x3e));
        for st in [false, true] {
            assert_eq!(tl.crash_code(st), 0x27 - tr.crash_code(st));
        }
        // One chain handler for every arm.
        assert!(chain(l).is_some() && chain(r).is_some());
    }
    // F vs G+F: only the grab's three differences.
    for (f, g) in [(0x29, 0x2b), (0x2a, 0x2c)] {
        let (tf, tg) = (Turn::of(f).unwrap(), Turn::of(g).unwrap());
        assert_eq!((tf.side, tf.dir, tf.j_target), (tg.side, tg.dir, tg.j_target));
        assert_eq!((tf.event, tg.event), (0x53, 0x5b));
        assert!(tf.clips(0).is_some() && tg.clips(0).is_none());
        assert_eq!(tf.crash_code(false), tg.crash_code(false));
    }
    assert_eq!(Turn::of(0x2a).unwrap().clips(0), Some((0x10b, 0x10d)));
    assert_eq!(Turn::of(0x29).unwrap().clips(0), Some((0x10a, 0x10c)));
    assert!(Turn::of(0x30).is_none() && chain(0x30).is_none());

    let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
        return;
    };
    let mut checked = 0;
    for i in mid_turn_pairs(&v, 0x2a) {
        let (a, bf) = (&v[i], &v[i + 1]);
        // No F edge: the prologue's jump test reads the board, not the turn.
        if (a.inputs.buttons ^ bf.inputs.buttons) & BTN_F != 0 {
            continue;
        }
        let setup = setups.get(bf).clone();
        let right = advance(&setup, &a.rider, a, bf, &bf.inputs, a.inputs.buttons);
        let mut m = a.rider.clone();
        set_state(&mut m, 0x29);
        wu(&mut m.raw_player, p::BASE_STATE, 0x29);
        let neg = |m: &mut RiderState, o: usize| {
            let x = rf(&m.raw_player, o);
            wf(&mut m.raw_player, o, -x);
        };
        neg(&mut m, p::STEER_CACHED);
        neg(&mut m, p::TURN_RATE);
        neg(&mut m, p::TURNED);
        let sm = ru(&m.raw_player, p::STEER_MODE);
        wu(&mut m.raw_player, p::STEER_MODE, if sm == 4 { 5 } else { sm });
        let mut inp = bf.inputs.clone();
        inp.stick_x = -inp.stick_x;
        let left = advance(&setup, &m, a, bf, &inp, a.inputs.buttons);
        let mirror = |s: u32| match s {
            0x2a => 0x29,
            s => s,
        };
        assert_eq!(left.state, mirror(right.state), "frame {}", a.frame);
        for o in [p::TURN_RATE, p::TURNED, p::STEER_CACHED] {
            assert_eq!(
                rf(&left.raw_player, o),
                -rf(&right.raw_player, o),
                "frame {}: {o:#x}",
                a.frame
            );
        }
        for o in [p::TURNED_ABS, p::STEER_ABS, p::LEAN_MAX, p::TURN_SCALE] {
            assert_eq!(
                rf(&left.raw_player, o),
                rf(&right.raw_player, o),
                "frame {}: {o:#x}",
                a.frame
            );
        }
        for o in [p::CLASS, p::MANEUVER, 0x1a05] {
            assert_eq!(
                ru(&left.raw_player, o) & 0xff,
                ru(&right.raw_player, o) & 0xff,
                "frame {}: {o:#x}",
                a.frame
            );
        }
        checked += 1;
    }
    assert!(checked > 50, "only {checked} mirrored pairs");
}

/// A session seeded into 0x29 (no recording behind it): F and the stick
/// held keep it there, with no ORACLE-FED read; releasing F leaves it
/// within two frames (the release frame still counts as F, FTURN.md 5).
#[test]
fn fturn_runs_without_oracle() {
    let Some(game) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = frames("takeoff_sebastian_1.snap") else {
        crate::engine::testdata::skip("no takeoff_sebastian_1");
        return;
    };
    let i = *mid_turn_pairs(&v, 0x29)
        .iter()
        .find(|&&i| v[i].inputs.buttons & BTN_F != 0)
        .expect("a 0x29 record with F held");
    let seed = &v[i];
    let mut s = Session::from_frame(&game, &beach, seed, seed.timers.clone(), 1).unwrap();
    let held = Inputs {
        stick_x: -1.0,
        stick_y: 0.0,
        buttons: BTN_F,
    };
    let clean = |s: &Session| {
        for n in s.notes() {
            assert!(!n.starts_with("oracle:"), "oracle read: {n}");
            assert!(!n.contains("chain to 0x29"), "{n}");
        }
    };
    for k in 0..15 {
        s.tick(held.clone());
        clean(&s);
        assert_eq!(s.rider().state, 0x29, "tick {k}");
        assert!(rf(&s.rider().raw_player, p::TURNED_ABS) > 0.0);
    }
    let released = Inputs {
        buttons: 0,
        ..held
    };
    s.tick(released.clone());
    clean(&s);
    let first = s.rider().state;
    if first == 0x29 {
        s.tick(released);
        clean(&s);
        assert_ne!(s.rider().state, 0x29, "still in 0x29 after the release");
    }
}

/// The class-change exit (F released the frame before): classify has reset
/// maneuver 0, lean_max `M+0x34` and turn_scale `M+0x38` before the turn,
/// so the turn's k comes from the speed and the 8.2 cap applies again
/// (FTURN.md 2.3 step 5, 2.4).
#[test]
fn exit_frame_uses_riding_turn_parameters() {
    let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
        return;
    };
    let i = mid_turn_pairs(&v, 0x2a)[0];
    let (a, bf) = (&v[i], &v[i + 1]);
    let setup = setups.get(bf).clone();
    let seed = |turned: f32| {
        let mut r = a.rider.clone();
        wu(&mut r.raw_player, p::CLASS, 4);
        wu(&mut r.raw_player, p::STEER_MODE, 4);
        wf(&mut r.raw_player, p::TURN_RATE, -60.0);
        wf(&mut r.raw_player, p::TURNED, turned);
        wf(&mut r.raw_player, p::STEER_CACHED, 1.0);
        r
    };
    let stay_in = Inputs {
        stick_x: 1.0,
        stick_y: 0.0,
        buttons: BTN_F,
    };
    let exit_in = Inputs {
        buttons: 0,
        ..stay_in.clone()
    };
    let pl = &a.rider.raw_player;
    let (m34, m38, f_scale) = (rf(pl, p::M34), rf(pl, p::M38), rf(pl, 0x3c4));

    let stay = advance(&setup, &seed(0.0), a, bf, &stay_in, BTN_F);
    assert_eq!(stay.state, 0x2a);
    assert_eq!(ru(&stay.raw_player, p::MANEUVER), 4);
    assert_eq!(rf(&stay.raw_player, p::TURN_SCALE), f_scale);

    let exit = advance(&setup, &seed(0.0), a, bf, &exit_in, 0);
    assert_eq!(exit.state, 0x32);
    assert_eq!(ru(&exit.raw_player, p::CLASS), 1);
    assert_eq!(ru(&exit.raw_player, p::MANEUVER), 0);
    assert_eq!(rf(&exit.raw_player, p::LEAN_MAX), m34);
    assert_eq!(rf(&exit.raw_player, p::TURN_SCALE), m38);
    // The snap: rate is proportional to k * turn_scale.
    let ratio = rf(&exit.raw_player, p::TURN_RATE) / rf(&stay.raw_player, p::TURN_RATE);
    let ks = [1.0f32, 1.5].map(|k| k * m38 / (1.35 * f_scale));
    assert!(
        ks.iter().any(|k| (ratio - k).abs() < 1e-5),
        "ratio {ratio}, expected one of {ks:?}"
    );

    // Past 8.2 turned: maneuver 4 keeps its snap, maneuver 0 is capped.
    let stay = advance(&setup, &seed(9.0), a, bf, &stay_in, BTN_F);
    assert!(rf(&stay.raw_player, p::TURN_RATE).abs() > 100.0);
    let exit = advance(&setup, &seed(9.0), a, bf, &exit_in, 0);
    assert_eq!(rf(&exit.raw_player, p::TURN_RATE), -100.0);
}

/// The spin crash fires past `pi * 4.6` (strict, x87 product), with codes
/// 0x13 + stance (right) and 0x14 - stance (left), and the crash state
/// runs in the same frame.
#[test]
fn spin_crash_threshold() {
    let thr = f64::from(std::f32::consts::PI) * f64::from(4.6f32);
    let below = thr as f32;
    let below = if f64::from(below) > thr {
        f32::from_bits(below.to_bits() - 1)
    } else {
        below
    };
    assert!(!spin_crash(below));
    assert!(spin_crash(f32::from_bits(below.to_bits() + 1)));
    assert!(!spin_crash(14.4513) && spin_crash(14.45133));
    for s in [0x2a, 0x2c] {
        let t = Turn::of(s).unwrap();
        assert_eq!((t.crash_code(false), t.crash_code(true)), (0x13, 0x14));
    }
    for s in [0x29, 0x2b] {
        let t = Turn::of(s).unwrap();
        assert_eq!((t.crash_code(false), t.crash_code(true)), (0x14, 0x13));
    }

    let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
        return;
    };
    let i = mid_turn_pairs(&v, 0x2a)[0];
    let (a, bf) = (&v[i], &v[i + 1]);
    let setup = setups.get(bf).clone();
    let held = Inputs {
        stick_x: 1.0,
        stick_y: 0.0,
        buttons: BTN_F,
    };
    for stance in [0u8, 1] {
        for (s, code) in [(0x2a, 0x13 + u32::from(stance)), (0x29, 0x14 - u32::from(stance))] {
            let mut r = a.rider.clone();
            set_state(&mut r, s);
            wu(&mut r.raw_player, p::BASE_STATE, s);
            wu(&mut r.raw_player, p::CLASS, 4);
            wb(&mut r.raw_player, 0x1dc, stance);
            let side = if s == 0x2a { 1.0 } else { -1.0 };
            wf(&mut r.raw_player, p::STEER_CACHED, side);
            let inp = Inputs {
                stick_x: side,
                ..held.clone()
            };
            wf(&mut r.raw_player, p::TURNED_ABS, 14.45);
            let n = advance(&setup, &r, a, bf, &inp, BTN_F);
            assert_eq!(n.state, s, "{s:#x}: below the threshold");
            wf(&mut r.raw_player, p::TURNED_ABS, 14.46);
            let n = advance(&setup, &r, a, bf, &inp, BTN_F);
            assert_eq!(n.state, 0x54, "{s:#x}: past the threshold");
            assert_eq!(ru(&n.raw_player, p::MODE), 3);
            assert_eq!(ru(&n.raw_player, p::CRASH_CODE), code, "{s:#x} stance {stance}");
        }
    }
}

/// The J frame still runs step 6, the clip swap (0x4d1312 `JMP 0x4d1368`
/// for 0x2a, 0x4d1497 `JMP 0x4d1518` for 0x29; FTURN.md 2.3 step 3 "Go to
/// 6"): every recorded swap frame, stepped again with J held, leaves for
/// the J target with the looped clip set.
#[test]
fn j_frame_runs_the_clip_swap() {
    use crate::engine::ride::BTN_J;
    let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
        return;
    };
    let clip = |r: &RiderState| {
        i32::from(i16::from_le_bytes([r.raw_player[0x210], r.raw_player[0x211]]))
    };
    for s in [0x2a, 0x29] {
        let mut checked = 0;
        let t = Turn::of(s).unwrap();
        for i in mid_turn_pairs(&v, s) {
            let (a, bf) = (&v[i], &v[i + 1]);
            let alt = ru(&a.rider.raw_player, 0x190c) as i32;
            let (start, looped) = t.clips(alt).unwrap();
            if clip(&a.rider) != start || clip(&bf.rider) != looped {
                continue;
            }
            let setup = setups.get(bf).clone();
            let plain = advance(&setup, &a.rider, a, bf, &bf.inputs, a.inputs.buttons);
            assert_eq!(clip(&plain), looped, "frame {}: no swap without J", a.frame);
            let mut inp = bf.inputs.clone();
            inp.buttons |= BTN_J;
            let j = advance(&setup, &a.rider, a, bf, &inp, a.inputs.buttons | BTN_J);
            assert_eq!(j.state, t.j_target, "frame {}", a.frame);
            assert_eq!(ru(&j.raw_player, p::MODE), 5, "frame {}", a.frame);
            assert_eq!(clip(&j), looped, "frame {}: J skipped the swap", a.frame);
            checked += 1;
        }
        assert!(checked > 0, "no recorded swap frame in {s:#x}");
    }
}
