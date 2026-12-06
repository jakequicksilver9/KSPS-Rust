use crate::engine::Session;
use crate::engine::ride::take_counts;
use crate::engine::score::{consecutive, score_pair};
use crate::engine::state::{Frame, Inputs, RiderState};
use crate::engine::step::{World, step};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

const J: u32 = 1 << 1;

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
fn put_f(r: &mut RiderState, o: usize, v: f32) {
    r.raw_player[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// `coverage_sebastian_1` (every family state is in it), loaded once.
fn recording() -> Option<&'static (String, Vec<Frame>)> {
    static DATA: OnceLock<Option<(String, Vec<Frame>)>> = OnceLock::new();
    DATA.get_or_init(|| {
        let snap = crate::engine::testdata::snap_dir().join("coverage_sebastian_1.snap");
        let (header, records) = crate::snapshot::open(&snap).ok()?;
        let beach = header.beach.to_ascii_uppercase();
        let v = records
            .into_iter()
            .filter_map(|r| crate::engine::frame_from(&header, &r))
            .collect();
        Some((beach, v))
    })
    .as_ref()
}

struct Data {
    dir: PathBuf,
    beach: String,
    frames: &'static [Frame],
    setups: BTreeMap<u32, WaveSetup>,
}

impl Data {
    fn load() -> Option<Data> {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return None;
        };
        let Some((beach, frames)) = recording() else {
            crate::engine::testdata::skip("no coverage_sebastian_1.snap");
            return None;
        };
        Some(Data {
            dir,
            beach: beach.clone(),
            frames,
            setups: BTreeMap::new(),
        })
    }

    /// The consecutive pairs whose record N is in one of `states`.
    fn pairs(&self, states: &[u32]) -> Vec<usize> {
        let v = self.frames;
        (0..v.len().saturating_sub(1))
            .filter(|&i| states.contains(&v[i].rider.state) && consecutive(&v[i], &v[i + 1]))
            .collect()
    }

    /// One step from `now` (record `i`'s rider or a variant of it) with
    /// `inputs`, in record `i + 1`'s world (its query outputs fed: the
    /// coverage recordings have no `wave2` region).
    fn step(&mut self, i: usize, now: &RiderState, inputs: &Inputs) -> RiderState {
        let (a, b) = (&self.frames[i], &self.frames[i + 1]);
        let rw = u32_at(&b.wave.raw, 32);
        let (dir, beach) = (&self.dir, &self.beach);
        let setup = self
            .setups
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
        step(now, inputs, b.h, &w)
    }
}

/// Next state on every recorded pair of the family, the mode-5 prologue
/// leaves `sm_pass_timer` alone (JTURN.md 2), and the motion is exact
/// (finish line 1's 0.02) on every pair that does not hand over to mode 6
/// (whose handler and board path are not ported) but at most 1 %.
#[test]
fn recorded_next_states() {
    let Some(mut d) = Data::load() else {
        return;
    };
    let mut miss: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
    let mut moved = (0usize, 0usize);
    for i in d.pairs(&super::STATES) {
        let (a, b) = (&d.frames[i], &d.frames[i + 1]);
        let next = d.step(i, &a.rider.clone(), &b.inputs.clone());
        if !matches!(b.rider.state, 0x25 | 0x12) {
            let sc = score_pair(a, b, &next);
            moved.0 += 1;
            if sc.pos_err >= 0.02 || sc.speed_err_rel >= 0.02 {
                moved.1 += 1;
            }
        }
        let e = miss.entry(a.rider.state).or_default();
        e.0 += 1;
        if next.state != b.rider.state || u32_at(&next.raw_player, 0x34) != u32_at(&b.rider.raw_player, 0x34) {
            e.1 += 1;
        }
        if next.state != 0x57 {
            assert_eq!(
                f32_at(&next.raw_player, 0x1848).to_bits(),
                f32_at(&a.rider.raw_player, 0x1848).to_bits(),
                "frame {}: sm_pass_timer moved",
                a.frame
            );
        }
    }
    for s in super::STATES {
        let (n, m) = miss.get(&s).copied().unwrap_or_default();
        assert!(n >= 100, "{s:#x}: {n} pairs");
        assert!(m * 100 <= n, "{s:#x}: {m} of {n} next states missed");
    }
    let (n, m) = moved;
    assert!(m * 100 <= n, "motion off on {m} of {n} pairs");
}

/// `0x1d` and `0x3e` are one arm with a side: a recorded `0x1d` stay and
/// its mirror (state `0x3e`, lean, cached stick, lean step and stick
/// negated) give mirrored outcomes, except the class change (`0x1d` ->
/// `0x2f`, `0x3e` -> `0x32` in mode 2; JTURN.md 6).
#[test]
fn mirror_pair_is_one_handler() {
    let Some(mut d) = Data::load() else {
        return;
    };
    let i = d
        .pairs(&[0x1d])
        .into_iter()
        .find(|&i| {
            let (a, b) = (&d.frames[i], &d.frames[i + 1]);
            b.rider.state == 0x1d
                && b.inputs.buttons & J != 0
                && b.inputs.stick_x != 0.0
                && f32_at(&a.rider.raw_player, 0xd20) != 0.0
        })
        .expect("a recorded 0x1d stay");
    let left = d.frames[i].rider.clone();
    let inl = d.frames[i + 1].inputs.clone();
    let mut right = left.clone();
    put_u(&mut right, 0x2c, 0x3e);
    for o in [0xd20, 0x15c8] {
        let v = f32_at(&left.raw_player, o);
        put_f(&mut right, o, -v);
    }
    let ls = u32_at(&left.raw_player, 0x15c4) as i32;
    put_u(&mut right, 0x15c4, (-ls) as u32);
    let inr = Inputs {
        stick_x: -inl.stick_x,
        ..inl.clone()
    };
    // (state, mode) after the step, and the handler's side-free words.
    let mut run = |now: &RiderState, inputs: &Inputs| {
        let n = d.step(i, now, inputs);
        let pl = &n.raw_player;
        (
            (n.state, u32_at(pl, 0x34)),
            (
                f32_at(pl, 0x384).to_bits(),
                f32_at(pl, 0x15cc).to_bits(),
                f32_at(pl, 0x15c8),
                u32_at(pl, 0x30),
                u32_at(pl, 0xd14),
            ),
        )
    };
    let check = |l: ((u32, u32), (u32, u32, f32, u32, u32)),
                 r: ((u32, u32), (u32, u32, f32, u32, u32)),
                 what: &str| {
        let (lw, rw) = (l.1, r.1);
        assert_eq!(lw.0, rw.0, "{what}: thrust");
        assert_eq!(lw.1, rw.1, "{what}: steer_abs");
        assert_eq!(lw.2, -rw.2, "{what}: steer_cached");
        assert_eq!((lw.3, rw.3), (0x1d, 0x3e), "{what}: base_state");
        if lw.1 != 0 {
            assert_eq!((lw.4, rw.4), (5, 4), "{what}: turn side");
        }
    };
    // The recorded stay, and its mirror.
    let (l, r) = (run(&left, &inl), run(&right, &inr));
    assert_eq!((l.0, r.0), ((0x1d, 5), (0x3e, 5)), "stay");
    check(l, r, "stay");
    // The cached stick on the wrong side: the re-pick, both.
    let (mut l2, mut r2) = (left.clone(), right.clone());
    put_f(&mut l2, 0x15c8, 0.5);
    put_f(&mut r2, 0x15c8, -0.5);
    let (l, r) = (run(&l2, &inl), run(&r2, &inr));
    assert_eq!((l.0, r.0), ((0x2f, 5), (0x2f, 5)), "wrong side");
    check(l, r, "wrong side");
    // A class change: the one asymmetry.
    let (mut l3, mut r3) = (left.clone(), right.clone());
    put_u(&mut l3, 0x15b8, 4);
    put_u(&mut r3, 0x15b8, 4);
    let (l, r) = (run(&l3, &inl), run(&r3, &inr));
    assert_eq!((l.0, r.0), ((0x2f, 5), (0x32, 2)), "class change");
    check(l, r, "class change");
    // The J release: the same exit both ways.
    let rel = |x: &Inputs, sy: f32| Inputs {
        buttons: x.buttons & !J,
        stick_y: sy,
        ..x.clone()
    };
    for sy in [0.0, -1.0] {
        let (l, r) = (run(&left, &rel(&inl, sy)), run(&right, &rel(&inr, sy)));
        assert_eq!(l.0, r.0, "release, stick_y {sy}");
        assert!(matches!(l.0, (0x25 | 0x12, 6) | (0x32, 2)), "{:?}", l.0);
    }
}

/// `0x23`'s push `M+0x18 = 17 (0.5 row2.z + 0.05)` (zone `0xa`: `0.5 17`)
/// on every recorded step from `0x23`, exact: kept on the exit to `0x4a`,
/// 0 on the exits to mode 6, `8.5` when the frame chains into a J-turn.
/// The scoreboard cannot see a missing push (SETTLE.md 7, `push0`).
#[test]
fn settle_push_is_exact() {
    let Some(mut d) = Data::load() else {
        return;
    };
    let pairs = d.pairs(&[0x23]);
    assert!(pairs.len() >= 300, "{} pairs", pairs.len());
    let mut bad = Vec::new();
    for &i in &pairs {
        let (a, b) = (&d.frames[i], &d.frames[i + 1]);
        let next = d.step(i, &a.rider.clone(), &b.inputs.clone());
        let (got, want) = (
            f32_at(&next.raw_player, 0x384),
            f32_at(&b.rider.raw_player, 0x384),
        );
        if got.to_bits() != want.to_bits() {
            bad.push((a.frame, got, want));
        }
    }
    assert!(bad.is_empty(), "{} of {}: {:?}", bad.len(), pairs.len(), &bad[..bad.len().min(8)]);
}

/// The recorded exits into mode 6 (`0x25`, `0x12`) end the step there, as
/// unported, in the right state and mode.
#[test]
fn exit_to_mode6_is_not_ported() {
    let Some(mut d) = Data::load() else {
        return;
    };
    let mut n = 0;
    for i in d.pairs(&super::STATES) {
        let (a, b) = (&d.frames[i], &d.frames[i + 1]);
        if !matches!(b.rider.state, 0x25 | 0x12) {
            continue;
        }
        let _ = take_counts();
        let next = d.step(i, &a.rider.clone(), &b.inputs.clone());
        let counts = take_counts();
        assert_eq!(next.state, b.rider.state, "frame {}", a.frame);
        assert_eq!(u32_at(&next.raw_player, 0x34), 6, "frame {}", a.frame);
        let key = format!("unported:chain to {:#x}", b.rider.state);
        assert!(counts.contains_key(&key), "frame {}: {counts:?}", a.frame);
        n += 1;
    }
    assert!(n >= 20, "{n} hand-overs");

    // In play: the release ends the step in mode 6 and the session holds
    // the rider in the "not ported" path from the next tick.
    let Some(mut s) = crouching() else {
        return;
    };
    s.tick(NONE);
    let st = s.rider().state;
    assert!(matches!(st, 0x25 | 0x12), "{st:#x}");
    assert_eq!(u32_at(&s.rider().raw_player, 0x34), 6);
    let key = format!("unported:chain to {st:#x}");
    assert!(s.notes().iter().any(|n| *n == key), "{:?}", s.notes());
    let held = s.rider().clone();
    s.tick(NONE);
    assert_eq!(s.rider(), &held);
    let key = format!("not ported: state {st:#x}");
    assert!(s.notes().iter().any(|n| *n == key), "{:?}", s.notes());
}

const NONE: Inputs = Inputs {
    stick_x: 0.0,
    stick_y: 0.0,
    buttons: 0,
};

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

/// No note a recording would have fed, and none of an unported state.
fn fed_or_unported(s: &Session) -> Vec<String> {
    s.notes()
        .iter()
        .filter(|n| n.starts_with("oracle:") || n.starts_with("not ported") || n.starts_with("unported:"))
        .cloned()
        .collect()
}

/// [`standing`], then J held with the stick centred: `0x4a` -> `0x23`.
fn crouching() -> Option<Session> {
    let mut s = standing()?;
    let crouch = Inputs {
        buttons: J,
        ..NONE
    };
    for _ in 0..5 {
        s.tick(crouch.clone());
        assert_eq!(s.rider().state, 0x23);
        assert!(fed_or_unported(&s).is_empty(), "{:?}", s.notes());
    }
    Some(s)
}

/// A session in the crouch, with no recording: it stays while J is held
/// with the stick centred, pushes, chains `0x23 -> 0x2f -> 0x1d` in one
/// frame when the stick moves, and goes back to `0x4a` on a release with Up.
#[test]
fn settle_runs_without_oracle() {
    let Some(mut s) = crouching() else {
        return;
    };
    let crouch = Inputs {
        buttons: J,
        ..NONE
    };
    for _ in 0..30 {
        s.tick(crouch.clone());
        let pl = &s.rider().raw_player;
        assert_eq!(s.rider().state, 0x23);
        assert_eq!(u32_at(pl, 0x34), 5);
        assert!(f32_at(pl, 0x384) != 0.0, "no push");
        assert!(fed_or_unported(&s).is_empty(), "{:?}", s.notes());
    }
    // Release with Up: back to standing, the push kept.
    let Some(mut up) = crouching() else {
        return;
    };
    let push = f32_at(&up.rider().raw_player, 0x384);
    up.tick(Inputs {
        stick_y: -1.0,
        ..NONE
    });
    assert_eq!(up.rider().state, 0x4a);
    assert_eq!(u32_at(&up.rider().raw_player, 0x34), 2);
    let kept = f32_at(&up.rider().raw_player, 0x384);
    assert!(kept != 0.0 && (kept - push).abs() < 0.1, "{push} -> {kept}");
    // The stick with J: through 0x2f into the left J-turn in one frame.
    s.tick(Inputs {
        stick_x: -1.0,
        buttons: J,
        ..NONE
    });
    let pl = &s.rider().raw_player;
    assert!(matches!(s.rider().state, 0x1d | 0x2f), "{:#x}", s.rider().state);
    assert_eq!(u32_at(pl, 0x30), 0x1d, "base_state: the 0x1d arm ran");
    assert_eq!(f32_at(pl, 0x384), 8.5);
    assert!(fed_or_unported(&s).is_empty(), "{:?}", s.notes());
}

/// A held J-turn in a session with no recording: it alternates through the
/// re-pick and turns, never reads an oracle, never stalls in an unported
/// state.
#[test]
fn jturn_runs_without_oracle() {
    let Some(mut s) = crouching() else {
        return;
    };
    let start = s.rider().body_pos;
    let yaw0 = s.rider().raw_body[0x2c + 32..0x2c + 44].to_vec();
    let mut seen = BTreeMap::<u32, usize>::new();
    for side in [-1.0f32, 1.0] {
        for _ in 0..45 {
            s.tick(Inputs {
                stick_x: side,
                buttons: J,
                ..NONE
            });
            let st = s.rider().state;
            *seen.entry(st).or_default() += 1;
            assert!(matches!(st, 0x1d | 0x3e | 0x2f | 0x32), "{st:#x}");
            assert!(fed_or_unported(&s).is_empty(), "{st:#x}: {:?}", s.notes());
        }
    }
    assert!(seen.contains_key(&0x1d) && seen.contains_key(&0x3e), "{seen:x?}");
    let end = s.rider().body_pos;
    assert!(start != end, "the rider did not move");
    assert!(yaw0 != s.rider().raw_body[0x2c + 32..0x2c + 44].to_vec(), "no turn");
}
