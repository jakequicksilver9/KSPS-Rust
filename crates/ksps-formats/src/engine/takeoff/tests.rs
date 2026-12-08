use super::*;
use crate::engine::limits::Track;
use crate::engine::ride::{b, ru};
use crate::engine::score::consecutive;
use crate::engine::state::{Frame, RiderState};
use crate::engine::step::{World, step_with_timers};
use crate::engine::surface::WaveSetup;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn install() -> Option<PathBuf> {
    crate::engine::testdata::game()
}

/// The rider frames of a recording, in order, with the beach.
fn frames(name: &str) -> Option<(String, Vec<Frame>)> {
    let snap = crate::engine::testdata::snap_dir()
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
            if !consecutive(a, bf) || !STATES.contains(&a.rider.state) {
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
        crate::engine::testdata::skip("no game install");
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

/// CARRIED.md 6: the duck dive's settle (`0x4ce7cf`) is limits' settle
/// `Sim::flight_settle(true)`; with the game's slerp it gives record N+1's
/// body rows on every state-7 pair of plan5_duck_sebastian_1 (298/298
/// within 1e-6 in the account).
#[test]
fn duck_settle_matches_account() {
    let Some((mut setups, v)) = load_any("plan5_duck_sebastian_1.snap") else {
        return;
    };
    let (mut n, mut good, mut worst) = (0usize, 0usize, 0f32);
    for w in v.windows(2) {
        let (a, bf) = (&w[0], &w[1]);
        if !consecutive(a, bf) || a.rider.state != 7 || bf.rider.state != 7 {
            continue;
        }
        let setup = setups.get(bf).clone();
        let (next, _) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
        let e = (0..3)
            .map(|k| {
                let o = b::ORIENTATION + 16 * k;
                let (x, y) = (rv(&next.raw_body, o), rv(&bf.rider.raw_body, o));
                (0..3).map(|c| (x[c] - y[c]).abs()).fold(0f32, f32::max)
            })
            .fold(0f32, f32::max);
        n += 1;
        worst = worst.max(e);
        if e <= 1e-6 {
            good += 1;
        }
    }
    assert!(n > 250, "{n} duck pairs");
    assert_eq!(good, n, "{good} of {n} within 1e-6, worst {worst}");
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

// ---------------------------------------------------------------------------
// The duck dive 0x07 and the late take-off 0x56 (EXTRA.md sections 1, 2)
// ---------------------------------------------------------------------------

/// `load`, looking in `captures/compare/snap` and then `captures/compare`
/// (the plan-5 extra recordings are not in the scoreboard's set).
fn load_any(name: &str) -> Option<(Setups, Vec<Frame>)> {
    if crate::engine::testdata::snap_dir().join(name).exists() {
        return load(name);
    }
    load(&format!("../{name}"))
}

fn clip_of(r: &RiderState) -> u16 {
    u16_at(&r.raw_player, 0x210)
}

/// The state-7 board update on plan5_duck_sebastian_1 (EXTRA.md 1.5, 1.6):
/// the momentum is the account's formula exactly, x/z the RK4's, y never
/// above the RK4's, no crash and no lip; each step against the record.
/// The wave call's frame respawns the rider (state 5, clip `0xff`, x/z at
/// the respawn point of record N+1's wave).
#[test]
fn duck_dive_board_update_skips() {
    let Some((mut setups, v)) = load_any("plan5_duck_sebastian_1.snap") else {
        return;
    };
    hold_restart_gate(true);
    let (mut pairs, mut calls, mut rows_off) = (0, 0, 0);
    let mut worst = 0.0f32;
    for w in v.windows(2) {
        let (a, bf) = (&w[0], &w[1]);
        if a.rider.state != 7 || bf.frame != a.frame + 1 || a.timers.is_none() {
            continue;
        }
        let setup = setups.get(bf).clone();
        let _ = take_wave_call();
        let (n, _) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
        assert_eq!(n.state, bf.rider.state, "{}: state", bf.frame);
        assert_eq!(clip_of(&n), clip_of(&bf.rider), "{}: clip", bf.frame);
        if n.state == 5 {
            assert!(take_wave_call(), "{}: the wave call", bf.frame);
            calls += 1;
            let (p, q) = (n.body_pos, bf.rider.body_pos);
            assert!(
                (p[0] - q[0]).abs() < 1e-4 && (p[2] - q[2]).abs() < 1e-4,
                "{}: respawn {p:?} {q:?}",
                bf.frame
            );
            continue;
        }
        assert!(!take_wave_call());
        pairs += 1;
        let h = if bf.h > 0.0 { bf.h } else { a.h };
        // The momentum: `mom += 4 h f`, capped at 4 along `f`.
        let fl = rv(&a.rider.raw_player, p::FORWARD_LOCAL);
        let mut mo = add(a.rider.momentum, mul(fl, 4.0 * h));
        let d = dot(mo, fl);
        if d > 4.0 {
            mo = add(mo, mul(fl, 4.0 - d));
        }
        assert_eq!(n.momentum, mo, "{}: momentum", bf.frame);
        assert_eq!(n.momentum, bf.rider.momentum, "{}: momentum", bf.frame);
        // x/z: the RK4's; y at most the RK4's.
        let rk = add(a.rider.body_pos, mul(a.rider.momentum, h / rf(&a.rider.raw_body, b::MASS)));
        assert!((n.body_pos[0] - rk[0]).abs() < 1e-5, "{}: x", bf.frame);
        assert!((n.body_pos[2] - rk[2]).abs() < 1e-5, "{}: z", bf.frame);
        assert!(n.body_pos[1] <= rk[1] + 1e-6, "{}: y", bf.frame);
        worst = worst.max(dist(n.body_pos, bf.rider.body_pos));
        assert_eq!(rb(&n.raw_player, p::WIPED), 0, "{}: no crash test", bf.frame);
        // The rows: the settle with the game's slerp alone.
        let (r0, r1) = (rv(&n.raw_body, b::ORIENTATION), rv(&bf.rider.raw_body, b::ORIENTATION));
        let (s0, s1) = (rv(&n.raw_body, b::ORIENTATION + 32), rv(&bf.rider.raw_body, b::ORIENTATION + 32));
        if dist(r0, r1).max(dist(s0, s1)) > 1e-5 {
            rows_off += 1;
        }
    }
    assert!(pairs > 250 && calls >= 1, "{pairs} pairs, {calls} calls");
    assert!(worst < 0.02, "position {worst}");
    // EXTRA.md 1.6: one frame of 298 is a dead-zone decision at x87
    // precision.
    assert!(rows_off <= 2, "{rows_off} frames with rows off by > 1e-5");
}

/// The wave call asks for the restart; with the session's gate shut
/// (`remaining < 0`, finite time) the rider stays in 7, `0xf9` plays on,
/// and its end leaves by the clip-end exit into state 5 in the same frame
/// (EXTRA.md 1.4).
#[test]
fn duck_dive_restart_respects_clock_gate() {
    let Some((mut setups, v)) = load_any("plan5_duck_sebastian_1.snap") else {
        return;
    };
    let i = v
        .windows(2)
        .position(|w| w[0].rider.state == 7 && w[1].rider.state == 5 && w[1].frame == w[0].frame + 1)
        .expect("a wave call");
    let (a, bf) = (&v[i], &v[i + 1]);
    let setup = setups.get(bf).clone();

    // The timeline's own gate: finite time run out refuses the restart.
    let mut tl = crate::engine::timeline::Timeline::from_wave(
        &[&setup],
        &bf.wave,
        crate::engine::timeline::Rolls::Lcg(1),
    )
    .expect("timeline");
    tl.infinite = false;
    tl.remaining = -1.0;
    let before = tl.clock;
    tl.next_wave(None);
    assert_eq!(tl.clock, before, "the restart ran with the gate shut");

    hold_restart_gate(false);
    let _ = take_wave_call();
    let (n, t) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
    assert!(!take_wave_call());
    assert_eq!(n.state, 7);
    assert_eq!(clip_of(&n), 0xf9);
    // A later pass with the gate still shut: no call again, still 7.
    let (n2, _) = advance(&setup, &n, t.as_deref(), bf, bf);
    assert!(!take_wave_call());
    assert_eq!((n2.state, clip_of(&n2)), (7, 0xf9));
    // 0xf9 ends (record N's controller run to its end): the clip-end exit,
    // and state 5 runs in the same frame without its entry.
    let mut tm = a.timers.clone().expect("timers");
    let mut tr = Track::read(&tm).expect("controller");
    assert_eq!(clip_of(&a.rider), 0xf9);
    tr.time = tr.end;
    tr.elapsed = tr.end;
    tr.write(&mut tm);
    let (n, t) = advance(&setup, &a.rider, Some(&tm), a, bf);
    hold_restart_gate(true);
    assert!(!take_wave_call());
    // The rider is under the wave here (the state-7 y bound): state 5's
    // board update then runs the crash test, zone 0 -> code 0xc. The
    // crash writes neither the clip nor the base, so the exit shows.
    assert!(
        n.state == 5 || (n.state == 0x54 && ru(&n.raw_player, p::CRASH_CODE) == 0xc),
        "{:#x}",
        n.state
    );
    assert_eq!(ru(&n.raw_player, p::BASE_STATE), 5);
    assert_eq!(clip_of(&n), 0xff);
    assert_eq!(u16_at(&n.raw_player, t::CLIP2), 0x59);
    let tr = track(&t);
    assert_eq!(tr.flags & 4, 0, "0xff once, not looped");
    assert_eq!(tr.blend, 0.3);

    // The gate open: the respawn.
    let (n, _) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
    assert!(take_wave_call());
    assert_eq!((n.state, clip_of(&n)), (5, 0xff));
}

/// The stand-up's late branch clears done: `0x56`'s entry runs in the same
/// frame (EXTRA.md 2.1), and clip `0x151`'s end crashes with code `0xc`
/// into the wipe-out in the same frame (2.2). EXTRA.md says no recording
/// reaches `0x56`; plan5_extra_* do (recorded after the account), so this
/// checks the constructed rule and then the recorded pairs.
#[test]
fn late_takeoff_runs_same_frame() {
    let mut found = 0;
    for name in ["plan5_extra_1.snap", "plan5_extra_2.snap", "plan5_extra_3.snap"] {
        let Some((mut setups, v)) = load_any(name) else {
            return;
        };
        for w in v.windows(2) {
            let (a, bf) = (&w[0], &w[1]);
            if bf.frame != a.frame + 1 || a.timers.is_none() {
                continue;
            }
            let setup = setups.get(bf).clone();
            if a.rider.state == 2 && bf.rider.state == 0x56 {
                // The recorder wrote this state (LIVE log "WRITE P+0x2c :=
                // 0x56"): the stand-up clip had not ended. Construct the
                // rule's case instead: the same record with its clip run
                // to the end (the take-off class is 6 here, late set).
                found += 1;
                assert!(rb(&a.rider.raw_player, t::LATE) != 0);
                let mut tm = a.timers.clone().expect("timers");
                let mut tr = Track::read(&tm).expect("controller");
                tr.time = tr.end;
                tr.elapsed = tr.end;
                tr.write(&mut tm);
                let (n, t) = advance(&setup, &a.rider, Some(&tm), a, bf);
                assert_eq!(n.state, 0x56, "{name} {}", bf.frame);
                // The entry ran in this frame: base 0x56, clip 0x151.
                assert_eq!(ru(&n.raw_player, p::BASE_STATE), 0x56);
                assert_eq!(clip_of(&n), 0x151);
                assert_eq!(u16_at(&n.raw_player, t::CLIP2), 0x84);
                let tr = track(&t);
                assert_eq!((tr.blend, tr.flags & 4), (0.3, 0));
                // And clip 0x151's end crashes with 0xc in the same frame.
                let mut tm = t.expect("timers");
                let mut tr = Track::read(&tm).expect("controller");
                tr.time = tr.end;
                tr.elapsed = tr.end;
                tr.write(&mut tm);
                let (m, _) = advance(&setup, &n, Some(&tm), bf, bf);
                assert_eq!(m.state, 0x54);
                assert_ne!(rb(&m.raw_player, p::WIPED), 0);
                assert_eq!(ru(&m.raw_player, p::CRASH_CODE), 0xc);
                // Row 0xc launches: steer_mode 8, and the board update
                // returns before the node mirror (node_kept): the rider
                // node keeps its pose on this frame.
                assert_eq!(ru(&m.raw_player, p::STEER_MODE), 8);
                assert_eq!((m.pos, m.rot), (n.pos, n.rot), "node mirrored");
            }
            if a.rider.state == 0x56 && bf.rider.state != 0x56 {
                let (n, _) = advance(&setup, &a.rider, a.timers.as_deref(), a, bf);
                assert_eq!(n.state, bf.rider.state, "{name} {}", bf.frame);
                if bf.rider.state == 0x54 {
                    assert_ne!(rb(&n.raw_player, p::WIPED), 0);
                    assert_eq!(ru(&n.raw_player, p::CRASH_CODE), 0xc);
                }
            }
        }
    }
    assert!(found >= 1, "no 0x2 -> 0x56 pair");
}

/// A session seeded in the duck dive (no recording behind it) leaves
/// state 7 by its own clock: 0xf7, 0xf8, 0xf9 and the wave call, with no
/// ORACLE-FED read.
#[test]
fn extra_runs_without_oracle() {
    let Some(dir) = install() else {
        crate::engine::testdata::skip("no game install");
        return;
    };
    let Some((beach, v)) = frames_any("plan5_duck_sebastian_1.snap") else {
        crate::engine::testdata::skip("no plan5_duck_sebastian_1.snap");
        return;
    };
    let f = v
        .iter()
        .find(|f| f.rider.state == 7 && f.timers.is_some())
        .expect("a state-7 frame");
    hold_restart_gate(true);
    let mut s = crate::engine::session::Session::from_frame(&dir, &beach, f, f.timers.clone(), 7)
        .expect("session");
    let none = crate::engine::state::Inputs {
        stick_x: 0.0,
        stick_y: 0.0,
        buttons: 0,
    };
    let mut ticks = 0;
    while s.rider().state == 7 && ticks < 600 {
        s.tick(none.clone());
        ticks += 1;
        for n in s.notes() {
            assert!(!n.starts_with("oracle:"), "tick {ticks}: {n}");
            assert!(!n.starts_with("not ported"), "tick {ticks}: {n}");
        }
    }
    let _ = take_wave_call();
    assert_eq!(s.rider().state, 5, "after {ticks} ticks");
    // 0xf7 (1.17 s) + 0xf8 (1 s) + 0.6 of 0xf9 at most, at 60 Hz.
    assert!(ticks <= 71 + 62 + 32 + 2, "{ticks} ticks");
    assert!(s.rider().body_pos.iter().all(|c| c.is_finite()));
}

fn frames_any(name: &str) -> Option<(String, Vec<Frame>)> {
    if crate::engine::testdata::snap_dir().join(name).exists() {
        return frames(name);
    }
    frames(&format!("../{name}"))
}
