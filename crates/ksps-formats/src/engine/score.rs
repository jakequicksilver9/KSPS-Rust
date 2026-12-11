//! The scoreboard: scores the rider step against each real next frame, per
//! real state.

use std::collections::BTreeMap;
use std::fmt::Write;

use super::state::{Frame, Inputs, RiderState};
use super::step::World;
use super::surface::WaveSetup;
use crate::snapshot::{DEMO, PAUSED, WRITTEN};

/// Frames a state needs before it gets a verdict.
const MIN_FRAMES: usize = 30;
/// Required share of correctly predicted next states, in percent.
const NEXT_STATE_PASS_PCT: f32 = 99.0;
/// Required p95 of position error, in world units.
const POS_P95_LIMIT: f32 = 0.02;
/// Required p95 of relative speed error.
const SPEED_P95_LIMIT: f32 = 0.02;
/// Faster than this (units/s) is a respawn teleport, not a step.
const TELEPORT_SPEED: f32 = 60.0;
/// The scoreboard row of the respawn pairs (`0x54 -> 4`), which teleport the
/// body: not a state id (those are below `0x5a`).
pub const RESPAWN_ROW: u32 = 0x1_0000;

#[derive(Debug, Clone, PartialEq)]
pub struct PairScore {
    /// The real state of the frame being stepped from.
    pub state: u32,
    pub next_state_ok: bool,
    pub pos_err: f32,
    pub speed_err_rel: f32,
    pub yaw_err: f32,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Score a prediction of `next` made from `now`.
pub fn score_pair(now: &Frame, next: &Frame, predicted: &RiderState) -> PairScore {
    let real_speed = next.rider.speed();
    let mut yaw = (predicted.yaw() - next.rider.yaw()).abs();
    if yaw > std::f32::consts::PI {
        yaw = 2.0 * std::f32::consts::PI - yaw;
    }
    PairScore {
        state: now.rider.state,
        next_state_ok: predicted.state == next.rider.state,
        pos_err: dist(predicted.pos, next.rider.pos),
        speed_err_rel: (predicted.speed() - real_speed).abs() / real_speed.max(1.0),
        yaw_err: yaw,
    }
}

/// Predict `next` from `now` with `stepper` and score it. The step into
/// `next` is driven by the inputs and step length recorded in `next`, not in
/// `now`. The wave ticks before the rider, so the step also sees `next`'s
/// wave globals, and `next`'s rider as the oracle for any value it cannot
/// compute (see `step::oracle_reads`).
pub fn score_step(
    now: &Frame,
    next: &Frame,
    setup: Option<&WaveSetup>,
    stepper: impl Fn(&RiderState, &Inputs, f32, &World) -> RiderState,
) -> PairScore {
    let world = World {
        setup,
        wave: &next.wave,
        oracle: Some(&next.rider),
        prev_buttons: now.inputs.buttons,
        prev_wave: Some(&now.wave),
        timers: now.timers.as_deref(),
    };
    let predicted = stepper(&now.rider, &next.inputs, next.h, &world);
    score_pair(now, next, &predicted)
}

/// Whether `next` follows `now` as one ordinary step.
pub fn consecutive(now: &Frame, next: &Frame) -> bool {
    consecutive_but_teleport(now, next)
        && dist(now.rider.body_pos, next.rider.body_pos) <= TELEPORT_SPEED * next.dt
        && !placed_node(now, next)
}

/// A recording artefact, not a step: from `0x57` or `0x59`, record N+1's
/// rider node is off the board node's up axis (more than
/// [`POS_P95_LIMIT`] from where the node mirror puts it,
/// [`super::ride::rider_node_deviation`]). Measured on every
/// `0x57`/`0x59` pair of the corpus (`checks/smallports/node_rel.py`,
/// `mask57.py`): all 3042 such pairs lie in the recorder's placed trials of
/// two coverage recordings, none in any live recording; on each the node
/// sits exactly 0.61922 from the board node (the rider node's length) in
/// another direction, while next state, speed and yaw agree. The placement
/// writes the rider's regions but not the skeleton that poses the node.
pub fn placed_node(now: &Frame, next: &Frame) -> bool {
    matches!(now.rider.state, 0x57 | 0x59) && super::ride::rider_node_deviation(&next.rider) > POS_P95_LIMIT
}

/// A respawn pair: the real rider goes from the wipe-out (`0x54`) to state 4
/// and the body teleports to the respawn point (LIMITS.md section 4), in two
/// records that are otherwise consecutive. These pairs are scored in their
/// own row ([`RESPAWN_ROW`]) instead of being skipped as a teleport.
pub fn respawn_pair(now: &Frame, next: &Frame) -> bool {
    now.rider.state == 0x54
        && next.rider.state == 4
        && consecutive_but_teleport(now, next)
        && !consecutive(now, next)
}

/// Score a respawn pair in the respawn row (see [`respawn_pair`]).
pub fn score_respawn(
    now: &Frame,
    next: &Frame,
    setup: Option<&WaveSetup>,
    stepper: impl Fn(&RiderState, &Inputs, f32, &World) -> RiderState,
) -> PairScore {
    // The respawn zeroes the body's step length, so record N+1 reads
    // `h` = 0; the frame ran with the step length of the frames around it
    // (`h` is 1/60 throughout these recordings): record N's.
    let world = World {
        setup,
        wave: &next.wave,
        oracle: Some(&next.rider),
        prev_buttons: now.inputs.buttons,
        prev_wave: Some(&now.wave),
        timers: now.timers.as_deref(),
    };
    let h = if next.h > 0.0 { next.h } else { now.h };
    let predicted = stepper(&now.rider, &next.inputs, h, &world);
    PairScore {
        state: RESPAWN_ROW,
        ..score_pair(now, next, &predicted)
    }
}

/// Every test of [`consecutive`] but the body's speed.
fn consecutive_but_teleport(now: &Frame, next: &Frame) -> bool {
    if next.frame != now.frame.wrapping_add(1) {
        return false;
    }
    if (now.flags | next.flags) & (PAUSED | DEMO) != 0 || next.flags & WRITTEN != 0 {
        return false;
    }
    let dt = next.dt;
    // The body moves a step at a time; the node can jump on real steps.
    dt.is_finite() && dt > 0.0
}

#[derive(Debug, Default)]
pub struct Table {
    by_state: BTreeMap<u32, Vec<PairScore>>,
    skipped: usize,
}

/// The value at index `round((n-1)*q)` of the sorted values (0 when empty).
fn p(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = (((sorted.len() - 1) as f32) * q).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn sorted_of(v: &[PairScore], f: impl Fn(&PairScore) -> f32) -> Vec<f32> {
    let mut s: Vec<f32> = v.iter().map(f).collect();
    s.sort_by(|a, b| a.total_cmp(b));
    s
}

impl Table {
    pub fn add(&mut self, s: PairScore) {
        self.by_state.entry(s.state).or_default().push(s);
    }

    pub fn skipped(&mut self) {
        self.skipped += 1;
    }

    pub fn render(&self) -> String {
        let mut rows: Vec<(&u32, &Vec<PairScore>)> = self.by_state.iter().collect();
        rows.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
        let mut out = String::from(
            "| state | frames | next-state % | pos p50 | pos p95 | speed p95 | yaw p95 | verdict |\n\
             |---|---|---|---|---|---|---|---|\n",
        );
        let (mut scored, mut judged, mut passing) = (0usize, 0usize, 0usize);
        for (state, v) in rows {
            scored += v.len();
            let pos = sorted_of(v, |s| s.pos_err);
            let speed = sorted_of(v, |s| s.speed_err_rel);
            let yaw = sorted_of(v, |s| s.yaw_err);
            let ok = v.iter().filter(|s| s.next_state_ok).count();
            let pct = 100.0 * ok as f32 / v.len() as f32;
            let (p50, p95, sp95, yp95) =
                (p(&pos, 0.5), p(&pos, 0.95), p(&speed, 0.95), p(&yaw, 0.95));
            let verdict = if v.len() < MIN_FRAMES {
                "too few to judge"
            } else {
                judged += 1;
                if pct >= NEXT_STATE_PASS_PCT && p95 < POS_P95_LIMIT && sp95 < SPEED_P95_LIMIT {
                    passing += 1;
                    "pass"
                } else {
                    "fail"
                }
            };
            let name = if *state == RESPAWN_ROW {
                "respawn".to_string()
            } else {
                format!("{state:#x}")
            };
            let _ = writeln!(
                out,
                "| {name} | {} | {pct:.1} | {p50:.4} | {p95:.4} | {sp95:.4} | {yp95:.4} | {verdict} |",
                v.len()
            );
        }
        let _ = write!(
            out,
            "\npairs scored: {scored}, pairs skipped: {}, states passing: {passing} of {judged} judged\n",
            self.skipped
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::tests::sample_frame;

    fn pair() -> (Frame, Frame) {
        let now = sample_frame();
        let mut next = now.clone();
        next.frame = now.frame + 1;
        (now, next)
    }

    fn with_yaw(mut r: RiderState, a: f32) -> RiderState {
        r.rot[0] = [-a.cos(), 0.0, -a.sin()];
        r
    }

    #[test]
    fn identical_prediction_scores_zero() {
        let (now, next) = pair();
        let s = score_pair(&now, &next, &next.rider.clone());
        assert_eq!(s.state, now.rider.state);
        assert!(s.next_state_ok);
        assert_eq!((s.pos_err, s.speed_err_rel, s.yaw_err), (0.0, 0.0, 0.0));
    }

    #[test]
    fn position_error_is_distance() {
        let (now, next) = pair();
        let mut pred = next.rider.clone();
        pred.pos[0] += 3.0;
        pred.pos[1] += 4.0;
        assert!((score_pair(&now, &next, &pred).pos_err - 5.0).abs() < 1e-5);
    }

    #[test]
    fn speed_error_is_relative_with_floor() {
        let (now, mut next) = pair();
        next.rider.mass = 1.0;
        next.rider.momentum = [0.5, 0.0, 0.0];
        let mut pred = next.rider.clone();
        pred.momentum = [1.0, 0.0, 0.0];
        assert!((score_pair(&now, &next, &pred).speed_err_rel - 0.5).abs() < 1e-6);
    }

    #[test]
    fn yaw_error_wraps() {
        let (now, mut next) = pair();
        let pi = std::f32::consts::PI;
        next.rider = with_yaw(next.rider.clone(), -pi + 0.01);
        let pred = with_yaw(next.rider.clone(), pi - 0.01);
        let e = score_pair(&now, &next, &pred).yaw_err;
        assert!((e - 0.02).abs() < 1e-4, "{e}");
    }

    #[test]
    fn skips_non_consecutive_pairs() {
        let (now, next) = pair();
        assert!(consecutive(&now, &next));
        let mut n = next.clone();
        n.frame += 1;
        assert!(!consecutive(&now, &n), "frame gap");
        for (name, flag) in [("paused", PAUSED), ("demo", DEMO)] {
            let mut n = next.clone();
            n.flags |= flag;
            assert!(!consecutive(&now, &n), "{name} on next");
            let mut a = now.clone();
            a.flags |= flag;
            assert!(!consecutive(&a, &next), "{name} on now");
        }
        let mut n = next.clone();
        n.flags |= WRITTEN;
        assert!(!consecutive(&now, &n), "written");
        let mut n = next.clone();
        n.rider.body_pos[0] += 100.0;
        assert!(!consecutive(&now, &n), "teleport");
        let mut n = next.clone();
        n.rider.pos[0] += 100.0;
        assert!(
            consecutive(&now, &n),
            "node jump with the body in step is not a teleport"
        );
        for dt in [0.0, f32::NAN, f32::INFINITY] {
            let mut n = next.clone();
            n.dt = dt;
            assert!(!consecutive(&now, &n), "dt {dt}");
        }
    }

    #[test]
    fn step_gets_the_next_records_inputs_and_h() {
        let (mut now, mut next) = pair();
        next.inputs = Inputs {
            stick_x: -1.0,
            stick_y: 0.0,
            buttons: 4,
        };
        now.inputs.buttons = 2;
        next.h = 0.03;
        assert_ne!(now.inputs, next.inputs);
        assert_ne!(now.h, next.h);
        let seen = std::cell::RefCell::new(None);
        score_step(&now, &next, None, |r, i, h, w| {
            assert!(std::ptr::eq(w.wave, &next.wave), "the next record's wave");
            assert!(
                std::ptr::eq(w.oracle.unwrap(), &next.rider),
                "the next record's rider"
            );
            assert_eq!(w.prev_buttons, now.inputs.buttons, "this record's buttons");
            assert!(
                std::ptr::eq(w.prev_wave.unwrap(), &now.wave),
                "this record's wave"
            );
            *seen.borrow_mut() = Some((i.clone(), h));
            r.clone()
        });
        assert_eq!(seen.into_inner(), Some((next.inputs.clone(), 0.03)));
    }

    fn ps(state: u32, ok: bool, pos: f32, speed: f32) -> PairScore {
        PairScore {
            state,
            next_state_ok: ok,
            pos_err: pos,
            speed_err_rel: speed,
            yaw_err: 0.0,
        }
    }

    #[test]
    fn marks_thin_states() {
        let mut t = Table::default();
        for _ in 0..29 {
            t.add(ps(1, true, 0.0, 0.0));
        }
        for _ in 0..30 {
            t.add(ps(2, true, 0.0, 0.0));
        }
        let md = t.render();
        let row = |s: &str| md.lines().find(|l| l.starts_with(s)).unwrap().to_string();
        assert!(row("| 0x1 ").contains("too few to judge"));
        assert!(row("| 0x2 ").contains("pass"));
    }

    #[test]
    fn verdict_thresholds() {
        let render = |pos: f32, bad: usize| {
            let mut t = Table::default();
            for i in 0..1000 {
                t.add(ps(1, i >= bad, pos, 0.0));
            }
            t.render()
        };
        assert!(render(0.019, 0).contains("| pass |"));
        assert!(render(0.021, 0).contains("| fail |"));
        assert!(render(0.019, 11).contains("| fail |"), "98.9% fails");
        assert!(render(0.019, 10).contains("| pass |"), "99.0% passes");
    }

    #[test]
    fn speed_gate_decides_the_verdict() {
        let render = |speed: f32| {
            let mut t = Table::default();
            for _ in 0..1000 {
                t.add(ps(1, true, 0.0, speed));
            }
            t.render()
        };
        assert!(render(0.019).contains("| pass |"));
        assert!(render(0.021).contains("| fail |"));
    }

    #[test]
    fn percentiles_of_varying_data() {
        // 100 distinct position errors 0.001..=0.100, added out of order.
        let mut t = Table::default();
        for i in (1..=100).rev() {
            let v = i as f32 * 0.001;
            t.add(ps(1, true, v, v));
        }
        let md = t.render();
        // index round(99*0.5)=50 -> 0.051; round(99*0.95)=94 -> 0.095
        assert!(
            md.contains("| 100 | 100.0 | 0.0510 | 0.0950 | 0.0950 |"),
            "{md}"
        );
    }

    #[test]
    fn footer_and_ordering() {
        let mut t = Table::default();
        t.add(ps(1, true, 0.0, 0.0));
        for _ in 0..30 {
            t.add(ps(2, true, 0.0, 0.0));
        }
        t.skipped();
        let md = t.render();
        assert!(md.find("| 0x2 ").unwrap() < md.find("| 0x1 ").unwrap());
        assert!(md.contains("pairs scored: 31, pairs skipped: 1, states passing: 1 of 1 judged"));
    }
}
