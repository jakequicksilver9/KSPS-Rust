use super::*;
use crate::engine::limits::Track;
use crate::engine::ride::{b, ru};
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, RiderState};
use crate::engine::step::{World, step_with_timers};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn install() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Kelly Slater's Pro Surfer");
    p.exists().then_some(p)
}

/// The rider frames of a recording, in order, with the beach.
fn frames(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../captures/compare/snap")
        .join(name);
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
        eprintln!("SKIP: no game install");
        return None;
    };
    let Some((beach, v)) = frames(name) else {
        eprintln!("SKIP: no {name}");
        return None;
    };
    let s = Setups {
        dir,
        beach,
        map: BTreeMap::new(),
    };
    Some((s, v))
}

/// One step from `a` (its rider, the given `timers`) to `b`'s inputs, step
/// length and wave; no oracle.
fn advance(
    setup: &WaveSetup,
    cur: &RiderState,
    timers: Option<&[u8]>,
    a: &Frame,
    bf: &Frame,
) -> (RiderState, Option<Vec<u8>>) {
    let w = World {
        setup: Some(setup),
        wave: &bf.wave,
        oracle: None,
        prev_buttons: a.inputs.buttons,
        prev_wave: Some(&a.wave),
        timers,
    };
    // The respawn record reads h = 0 (the body's step length is zeroed);
    // the frame ran with the fixed step of the frames around it.
    let h = if bf.h > 0.0 { bf.h } else { a.h };
    step_with_timers(cur, &bf.inputs, h, &w)
}

fn dist(a: V, c: V) -> f32 {
    let d = sub(a, c);
    dot(d, d).sqrt()
}

fn track(t: &Option<Vec<u8>>) -> Track {
    Track::read(t.as_deref().expect("timers")).expect("controller")
}

fn u16_at(pl: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([pl[o], pl[o + 1]])
}

fn close(x: V, y: V, tol: f32) -> bool {
    (0..3).all(|i| (x[i] - y[i]).abs() <= tol * y[i].abs().max(1.0))
}

/// TAKEOFF.md section 8's worked examples (`takeoff_sebastian_1`): each
/// output against the values the section lists, which are the recorded
/// ones.
#[test]
fn worked_examples_takeoff() {
    let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
        return;
    };
    let at = |frame: u32| v.iter().position(|f| f.frame == frame).unwrap();
    let one = |setups: &mut Setups, frame: u32| {
        let i = at(frame);
        let (a, bf) = (&v[i], &v[i + 1]);
        let setup = setups.get(bf).clone();
        let (n, t) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
        (n, t, bf.clone())
    };

    // Example 1: the hidden timer ends, 0x4 -> 0x6 (4, 5 and 6's entry).
    let (n, t, _) = one(&mut setups, 900510);
    assert_eq!(n.state, 6);
    assert_eq!(ru(&n.raw_player, p::BASE_STATE), 5);
    assert!(
        close(n.momentum, [3.1943133, -7.65e-9, 3.5997403], 1e-6),
        "{:?}",
        n.momentum
    );
    assert!((rf(&n.raw_player, p::LEAN) - 0.026179943).abs() < 1e-7);
    assert_eq!(u16_at(&n.raw_player, 0x210), 0x103);
    let tr = track(&t);
    assert_eq!(
        (tr.time, tr.end, tr.blend, tr.flags),
        (0.016666668, 1.0, 0.3, 0x1a15)
    );

    // Example 2: paddling, 0x6 -> 0x6.
    let (n, t, _) = one(&mut setups, 900520);
    assert_eq!(n.state, 6);
    assert!(
        close(n.momentum, [2.6820261, -7.683412e-9, 3.590517], 1e-6),
        "{:?}",
        n.momentum
    );
    assert!(
        close(n.body_pos, [11.597877, -6.92e-9, -4.4466295], 1e-6),
        "{:?}",
        n.body_pos
    );
    assert!((rf(&n.raw_player, p::LEAN) - 0.20099612).abs() < 1e-7);
    assert_eq!(track(&t).time, 0.16666667);

    // Example 3: the take-off, 0x5 -> 0x2; the board update in mode 2.
    let (n, t, _) = one(&mut setups, 897050);
    assert_eq!(n.state, 2);
    assert_eq!(ru(&n.raw_player, p::MODE), 2);
    assert_eq!(ru(&n.raw_player, t::CLASS), 6);
    assert_eq!(n.raw_player[t::LATE], 1);
    assert_eq!(ru(&n.raw_player, p::BASE_STATE), 5);
    assert!(
        close(n.momentum, [3.0965192, 4.66e-10, 3.7176356], 1e-6),
        "{:?}",
        n.momentum
    );
    assert_eq!(u16_at(&n.raw_player, 0x210), 0x103);
    assert_eq!(track(&t).time, 0.06666667);

    // Example 4: the stand-up ends, 0x2 -> 0x4a, with the stand clip.
    let (n, t, _) = one(&mut setups, 900619);
    assert_eq!(n.state, 0x4a);
    assert_eq!(u16_at(&n.raw_player, 0x210), 0x16b);
    assert_eq!(ru(&n.raw_player, t::STAND_INDEX), 1);
    let tr = track(&t);
    assert_eq!((tr.time, tr.end, tr.flags), (0.016666668, 1.0, 0x1a15));
    assert!(
        close(n.body_pos, [13.93449, -0.10942386, 5.2088], 1e-6),
        "{:?}",
        n.body_pos
    );
    assert!(
        close(n.momentum, [1.8098433, 1.006239, 5.733081], 1e-6),
        "{:?}",
        n.momentum
    );

    // The jump's board update FUN_004b50e0 (TAKEOFF.md 5.4): the speed
    // along the axis, the pull towards the surface point across the
    // normal, the body placed on the query point.
    let (n, _, _) = one(&mut setups, 905477);
    assert_eq!(n.state, 0xe);
    assert_eq!(rf(&n.raw_player, t::JUMP_SPEED), 6.995);
    assert!(
        close(n.momentum, [6.995, 2.993153, 1.5480585], 1e-6),
        "{:?}",
        n.momentum
    );
    assert!(
        close(n.body_pos, [21.518631, 1.3268973, 6.654096], 1e-6),
        "{:?}",
        n.body_pos
    );
    // The jump's handler: the stick held past 0.15 s leaves for 0x32.
    let (n, _, _) = one(&mut setups, 905486);
    assert_eq!(n.state, 0x32);

    // Example 5: the whole cycle 900370 -> 900620, carried, nothing
    // reloaded: every state on its real frame.
    let i0 = at(900370);
    let mut cur = v[i0].rider.clone();
    let mut timers = v[i0].timers.clone();
    let (mut pos_max, mut mom_max) = (0f32, 0f32);
    for k in i0..i0 + 250 {
        let (a, bf) = (&v[k], &v[k + 1]);
        assert!(consecutive(a, bf));
        let setup = setups.get(bf).clone();
        let (n, t) = advance(&setup, &cur, timers.as_deref(), a, bf);
        assert_eq!(n.state, bf.rider.state, "{}: state", bf.frame);
        assert_eq!(
            track(&t).time,
            track(&bf.timers).time,
            "{}: clock",
            bf.frame
        );
        pos_max = pos_max.max(dist(n.body_pos, bf.rider.body_pos));
        mom_max = mom_max.max(dist(n.momentum, bf.rider.momentum));
        cur = n;
        timers = t;
    }
    assert_eq!(cur.state, 0x4a);
    assert_eq!(v[i0 + 250].frame, 900620);
    assert!(
        pos_max < 1e-5 && mom_max < 1e-5,
        "pos {pos_max} momentum {mom_max}"
    );
}

/// The hidden timer of the stand-up: with record N's controller and no
/// record N+1 at all, every stand-up pair leaves for `0x4a` exactly when
/// the game does. Then the whole take-off from the respawn step itself
/// (the get-up clip's controller built by its clip set; no `timers` read
/// after the last wipe-out record): each state on its real frame up to
/// `0x4a`.
#[test]
fn standup_exit_frame_matches() {
    let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
        return;
    };
    let (mut pairs, mut exits) = (0, 0);
    for w in v.windows(2) {
        let (a, bf) = (&w[0], &w[1]);
        if a.rider.state != 2 || !consecutive(a, bf) || a.timers.is_none() {
            continue;
        }
        let setup = setups.get(bf).clone();
        let (n, _) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
        assert_eq!(
            n.state == 0x4a,
            bf.rider.state == 0x4a,
            "{}: predicted {:#x}, recorded {:#x}",
            bf.frame,
            n.state,
            bf.rider.state
        );
        pairs += 1;
        exits += usize::from(bf.rider.state == 0x4a);
    }
    assert!(exits > 10 && pairs > 1000, "{exits} exits in {pairs} pairs");

    // Respawn -> prone -> stand-up cycles.
    let (mut cycles, mut done) = (0, 0);
    for i in 1..v.len() - 1 {
        let (a, bf) = (&v[i], &v[i + 1]);
        if !(a.rider.state == 0x54 && bf.rider.state == 4 && bf.frame == a.frame + 1) {
            continue;
        }
        cycles += 1;
        let setup = setups.get(bf).clone();
        // The respawn step from the last wipe-out record (whose controller
        // decides the wipe-out's own clip chain, limits.rs): the get-up
        // clip's controller comes out of the clip set, every field the
        // check compares rebuilt by rule.
        let (mut cur, mut timers) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
        assert_eq!(cur.state, 4, "{}: respawn", bf.frame);
        let (tp, tr) = (track(&timers), track(&bf.timers));
        assert_eq!(
            (tp.time, tp.end, tp.elapsed, tp.blend, tp.flags, tp.laps),
            (tr.time, tr.end, tr.elapsed, tr.blend, tr.flags, tr.laps),
            "{}: respawn controller",
            bf.frame
        );
        assert_eq!(ru(&cur.raw_player, p::BASE_STATE), 4);
        let mut k = i + 1;
        while k + 1 < v.len() {
            let (a, bf) = (&v[k], &v[k + 1]);
            if !consecutive(a, bf) || !TAKEOFF.contains(&a.rider.state) {
                break;
            }
            let setup = setups.get(bf).clone();
            let (n, t) = advance(&setup, &cur, timers.as_deref(), a, bf);
            assert_eq!(n.state, bf.rider.state, "{}: state", bf.frame);
            assert_eq!(
                track(&t).time,
                track(&bf.timers).time,
                "{}: clock",
                bf.frame
            );
            cur = n;
            timers = t;
            k += 1;
            if cur.state == 0x4a {
                done += 1;
                break;
            }
        }
    }
    assert!(
        cycles >= 18 && done >= 17,
        "{done} of {cycles} cycles reach 0x4a"
    );
}

/// The take-off's markers rebuilt from the grid (for recordings without
/// `wave2`) match the recorded ones.
#[test]
fn takeoff_markers_match_the_recorded_ones() {
    for name in [
        "takeoff_sebastian_1.snap",
        "takeoff_wavehouse_1.snap",
        "takeoff_trestles_1.snap",
    ] {
        let Some((mut setups, v)) = load(name) else {
            continue;
        };
        for f in v.iter().step_by(997) {
            let Some(e) = f.wave.extra.as_deref() else {
                continue;
            };
            let flip = ru(&f.wave.raw, 4 * 12) & 0xff != 0;
            let setup = setups.get(f).clone();
            for (idx, col, row) in TAKEOFF_MARKERS {
                let o = crate::engine::surface::wave2::MARKERS + 32 * idx;
                assert_eq!((rf(e, o), rf(e, o + 4)), (col, row), "{name}: {idx:#x}");
                let got = setup.marker_point(col, row, flip);
                let want = rv(e, o + 8);
                assert!(
                    dist(got, want) < 1e-3,
                    "{name} {}: {idx:#x} {got:?} {want:?}",
                    f.frame
                );
            }
        }
    }
}

#[test]
fn clip_lengths_come_from_the_data() {
    let Some(dir) = install() else {
        eprintln!("SKIP: no game install");
        return;
    };
    let l = load_clip_lengths(&dir).expect("REPLAY8.RPL");
    assert!(l.len() > 800, "{} ids", l.len());
    assert_eq!(l[&0x144], f32::from_bits(0x40266667));
    assert_eq!(l[&0x147], f32::from_bits(0x40155556));
    assert_eq!(l[&0x106], f32::from_bits(0x3faaaaab));
    assert_eq!(l[&0x101], f32::from_bits(0x3f955556));
    assert_eq!(l[&0x103], 1.0);
}

#[test]
fn oracle_fed_reads_are_listed() {
    let src = include_str!("../takeoff.rs");
    let tag = concat!("ORACLE", "-FED: ");
    let mut seen = Vec::new();
    for line in src.lines() {
        if let Some(i) = line.find(tag) {
            let name: String = line[i + tag.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if name == "clip_finished" {
                continue; // limits.rs's read, listed there
            }
            assert!(ORACLE_READS.contains(&name.as_str()), "{name} not listed");
            seen.push(name);
        }
    }
    for name in ORACLE_READS {
        assert!(
            seen.iter().any(|s| s == name),
            "{name} listed but never read"
        );
    }
    let all = crate::engine::step::oracle_reads();
    assert!(ORACLE_READS.iter().all(|r| all.contains(r)));
    let _ = b::MASS;
}
