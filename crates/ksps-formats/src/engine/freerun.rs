//! Free run: how long the rebuilt rider stays with the real one when it
//! carries its own prediction forward instead of reloading the recording.

use std::collections::BTreeMap;

use super::score::{consecutive, respawn_pair};
use super::state::{Frame, RiderState};
use super::step::ported;

/// Body-position distances, in world units, at which the runs are said to part.
pub const THRESHOLDS: [f32; 4] = [0.01, 0.1, 1.0, 5.0];

/// Where a run is seeded from the recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seed {
    /// A record in state `0x4a` (plan 2's seed).
    Riding,
    /// A state-4 record right after a `0x54` record: the respawn.
    Respawn,
    /// The first `0x54` record of a wipe-out in view (the record before it
    /// is not a consecutive `0x54` one): the takeoff recordings start each
    /// wipe-out after a gap, 30 records before the respawn.
    Wipe,
}

/// How many steps apart a rebuild respawn may be from the real one and
/// still be matched to it.
pub const RESPAWN_MATCH: i64 = 600;

/// Why a run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    /// The recording ended (or its next record was not a rider frame).
    Recording,
    /// A skipped pair: not consecutive, paused, demo, written or an
    /// unexplained teleport.
    Gap,
    /// The real rider entered a state the step does not port.
    RealLeft,
    /// The rebuilt rider entered a state the step does not port.
    RebuildLeft,
    /// The stepper could not run (no setup or no `wave2` region).
    Unrunnable,
}

/// What a free-run step hands back.
#[derive(Debug, Clone)]
pub struct StepOut {
    pub state: RiderState,
    /// The `timers` region to carry into the next step.
    pub timers: Option<Vec<u8>>,
    /// The oracle / unported notes this step counted.
    pub notes: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub seed: Seed,
    /// Seconds from the seed until the body positions part by each threshold.
    pub parted: [Option<f32>; 4],
    /// Seconds the run lasted.
    pub length: f32,
    pub frames: usize,
    pub end: End,
    /// The state that ended the run: the real rider's for `RealLeft`, the
    /// rebuild's for `RebuildLeft`, the rebuild's last state otherwise.
    pub end_state: u32,
    /// Respawn pairs crossed with the rebuild also in state 4 afterwards.
    pub respawns: usize,
    /// Body distance between rebuild and real right after each respawn pair.
    pub respawn_dist: Vec<f32>,
    /// For each real respawn pair the run went through: the rebuild's own
    /// respawn (`0x54 -> 4`) frame minus the real one (negative: early), or
    /// `None` when the rebuild did not respawn within [`RESPAWN_MATCH`]
    /// steps of it before the run ended.
    pub respawn_offsets: Vec<Option<i64>>,
    /// Steps that counted each note (oracle reads, unported paths).
    pub notes: BTreeMap<String, usize>,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

struct Active {
    pred: RiderState,
    timers: Option<Vec<u8>>,
    t: f32,
    frames: usize,
    parted: [Option<f32>; 4],
    seed: Seed,
    last_state: u32,
    respawns: usize,
    respawn_dist: Vec<f32>,
    /// Step numbers of the real and the rebuild respawns.
    real_resp: Vec<i64>,
    pred_resp: Vec<i64>,
    notes: BTreeMap<String, usize>,
}

impl Active {
    fn finish(self, end: End) -> Run {
        let mut used = vec![false; self.pred_resp.len()];
        let respawn_offsets = self
            .real_resp
            .iter()
            .map(|&r| {
                let best = self
                    .pred_resp
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| !used[*i] && (**p - r).abs() <= RESPAWN_MATCH)
                    .min_by_key(|(_, p)| (**p - r).abs())
                    .map(|(i, p)| (i, *p - r));
                best.map(|(i, d)| {
                    used[i] = true;
                    d
                })
            })
            .collect();
        Run {
            respawn_offsets,
            seed: self.seed,
            parted: self.parted,
            length: self.t,
            frames: self.frames,
            end,
            end_state: self.last_state,
            respawns: self.respawns,
            respawn_dist: self.respawn_dist,
            notes: self.notes,
        }
    }
}

/// Every run in a recording: each starts at a `seed` record and goes on while
/// consecutive records (a respawn pair counts as consecutive) stay in states
/// `step::ported` knows. `stepper` predicts `next` from the rebuild's own
/// state and `timers` and the real `prev`/`next` records (their inputs, `h`,
/// wave globals, buttons); `None` ends the run as `Unrunnable`. `None` frames
/// are records with no rider. A seed record without a `timers` region gets
/// its controller from `seed_timers(prev, seed)` (TAKEOFF.md 3.6: at a
/// respawn, the get-up clip by rule); `None` leaves the run without one.
pub fn free_runs(
    frames: impl IntoIterator<Item = Option<Frame>>,
    seed: Seed,
    mut stepper: impl FnMut(&RiderState, Option<&[u8]>, &Frame, &Frame) -> Option<StepOut>,
    mut seed_timers: impl FnMut(&Frame, &Frame) -> Option<Vec<u8>>,
) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut active: Option<Active> = None;
    let mut prev: Option<Frame> = None;
    for cur in frames {
        let mut may_start = true;
        if let Some(mut a) = active.take() {
            let end = match (&prev, &cur) {
                (Some(p), Some(c)) if consecutive(p, c) || respawn_pair(p, c) => {
                    let respawn = !consecutive(p, c);
                    if !ported(c.rider.state) {
                        a.last_state = c.rider.state;
                        may_start = false;
                        Some(End::RealLeft)
                    } else if let Some(out) = stepper(&a.pred, a.timers.as_deref(), p, c) {
                        let step = a.frames as i64 + 1;
                        if a.pred.state == 0x54 && out.state.state == 4 {
                            a.pred_resp.push(step);
                        }
                        if respawn {
                            a.real_resp.push(step);
                        }
                        a.pred = out.state;
                        a.last_state = a.pred.state;
                        a.timers = out.timers;
                        for (k, n) in out.notes {
                            *a.notes.entry(k).or_default() += n;
                        }
                        a.t += c.dt;
                        a.frames += 1;
                        let d = dist(a.pred.body_pos, c.rider.body_pos);
                        for (slot, th) in a.parted.iter_mut().zip(THRESHOLDS) {
                            if slot.is_none() && d >= th {
                                *slot = Some(a.t);
                            }
                        }
                        if respawn && a.pred.state == 4 {
                            a.respawns += 1;
                            a.respawn_dist.push(d);
                        }
                        if ported(a.pred.state) {
                            None
                        } else {
                            may_start = false;
                            Some(End::RebuildLeft)
                        }
                    } else {
                        may_start = false;
                        Some(End::Unrunnable)
                    }
                }
                (_, None) => Some(End::Recording),
                _ => Some(End::Gap),
            };
            match end {
                Some(e) => runs.push(a.finish(e)),
                None => active = Some(a),
            }
        }
        if active.is_none() && may_start {
            if let Some(c) = &cur {
                let starts = match seed {
                    Seed::Riding => c.rider.state == 0x4a,
                    Seed::Respawn => {
                        c.rider.state == 4 && prev.as_ref().is_some_and(|p| respawn_pair(p, c))
                    }
                    Seed::Wipe => {
                        c.rider.state == 0x54
                            && !prev
                                .as_ref()
                                .is_some_and(|p| p.rider.state == 0x54 && consecutive(p, c))
                    }
                };
                if starts {
                    let timers = c
                        .timers
                        .clone()
                        .or_else(|| prev.as_ref().and_then(|p| seed_timers(p, c)));
                    active = Some(Active {
                        pred: c.rider.clone(),
                        timers,
                        t: 0.0,
                        frames: 0,
                        parted: [None; 4],
                        seed,
                        last_state: c.rider.state,
                        respawns: 0,
                        respawn_dist: Vec::new(),
                        real_resp: Vec::new(),
                        pred_resp: Vec::new(),
                        notes: BTreeMap::new(),
                    });
                }
            }
        }
        prev = cur;
    }
    if let Some(a) = active {
        runs.push(a.finish(End::Recording));
    }
    runs
}

/// Value at index `round((n-1)*q)` of the sorted values.
pub fn percentile(sorted: &[f32], q: f32) -> Option<f32> {
    if sorted.is_empty() {
        return None;
    }
    let i = (((sorted.len() - 1) as f32) * q).round() as usize;
    Some(sorted[i.min(sorted.len() - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::tests::sample_frame;

    const DT: f32 = 1.0 / 60.0;

    /// `len` consecutive 0x4a records from frame number `first`; the real body
    /// sits at x = 0 until record `jump` (if any), then at 0.02.
    fn run(first: u32, len: usize, jump: Option<usize>) -> Vec<Option<Frame>> {
        (0..len)
            .map(|i| {
                let mut f = sample_frame();
                f.rider.state = 0x4a;
                f.rider.body_pos = [0.0; 3];
                f.flags = 0;
                f.dt = DT;
                f.frame = first + i as u32;
                if jump.is_some_and(|j| i >= j) {
                    f.rider.body_pos[0] = 0.02;
                }
                Some(f)
            })
            .collect()
    }

    /// A rebuild that stands still.
    fn still(pred: &RiderState, t: Option<&[u8]>, _: &Frame, _: &Frame) -> Option<StepOut> {
        Some(StepOut {
            state: pred.clone(),
            timers: t.map(<[u8]>::to_vec),
            notes: BTreeMap::new(),
        })
    }

    #[test]
    fn parting_times_on_a_synthetic_run() {
        let mut seq = Vec::new();
        let mut first = 100;
        for jump in [Some(10), Some(20), Some(30), None] {
            seq.extend(run(first, 40, jump));
            first += 1000;
        }
        let runs = free_runs(seq, Seed::Riding, still, |_, _| None);
        assert_eq!(runs.len(), 4);
        for (i, (r, k)) in runs
            .iter()
            .zip([Some(10), Some(20), Some(30), None])
            .enumerate()
        {
            assert_eq!(
                r.parted[0],
                k.map(|k: usize| (0..k).map(|_| DT).sum::<f32>()),
                "{r:?}"
            );
            assert_eq!(&r.parted[1..], &[None; 3]);
            assert_eq!(r.frames, 39);
            assert_eq!(r.end, if i == 3 { End::Recording } else { End::Gap });
        }
        // 10 steps of 1/60 summed as f32, as the run does.
        let t10: f32 = (0..10).map(|_| DT).sum();
        assert_eq!(runs[0].parted[0], Some(t10));
    }

    #[test]
    fn a_skipped_pair_ends_the_run() {
        // 40 records, frame number skips at record 15; the real body moves at 20.
        let mut a = run(0, 15, None);
        let mut b = run(16, 25, Some(5));
        // after the gap the new run starts from a body already at 0 and moves
        // at its record 5, 20 records in; the rebuild is reseeded there.
        a.append(&mut b);
        let runs = free_runs(a, Seed::Riding, still, |_, _| None);
        assert_eq!(runs[0].end, End::Gap);
        assert_eq!(runs[0].frames, 14);
        assert_eq!(runs[0].parted, [None; 4], "ended before the move");
        assert_eq!(runs[1].frames, 24);
        let t5: f32 = (0..5).map(|_| DT).sum();
        assert_eq!(runs[1].parted[0], Some(t5));
        assert_eq!(runs.len(), 2);
    }

    #[test]
    fn leaving_the_ported_states_ends_the_run() {
        let mut seq = run(0, 10, None);
        seq[6].as_mut().unwrap().rider.state = 0x5e;
        let runs = free_runs(seq, Seed::Riding, still, |_, _| None);
        // a second run starts at the next 0x4a record
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].end, runs[0].frames), (End::RealLeft, 5));
        assert_eq!((runs[1].end, runs[1].frames), (End::Recording, 2));
        let runs = free_runs(
            run(0, 10, None),
            Seed::Riding,
            |_, _, _, _| None,
            |_, _| None,
        );
        assert_eq!((runs[0].end, runs[0].frames), (End::Unrunnable, 0));
    }

    #[test]
    fn runs_continue_through_respawn() {
        // 0x4a x5, 0x54 x3, then the respawn (state 4, body teleported), 0x4 x3.
        let mut seq = Vec::new();
        for i in 0..12u32 {
            let mut f = sample_frame();
            f.rider.state = match i {
                0..=4 => 0x4a,
                5..=7 => 0x54,
                _ => 4,
            };
            f.rider.body_pos = if i >= 8 { [50.0, 0.0, 0.0] } else { [0.0; 3] };
            f.flags = 0;
            f.dt = DT;
            f.frame = i;
            seq.push(Some(f));
        }
        // a rebuild that follows the real state and body
        let follow = |pred: &RiderState, t: Option<&[u8]>, _: &Frame, n: &Frame| {
            let mut s = pred.clone();
            s.state = n.rider.state;
            s.body_pos = n.rider.body_pos;
            Some(StepOut {
                state: s,
                timers: t.map(<[u8]>::to_vec),
                notes: BTreeMap::new(),
            })
        };
        let runs = free_runs(seq.clone(), Seed::Riding, follow, |_, _| None);
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert_eq!((runs[0].end, runs[0].frames), (End::Recording, 11));
        assert_eq!(runs[0].respawns, 1);
        assert_eq!(runs[0].respawn_dist, vec![0.0]);
        assert_eq!(runs[0].parted, [None; 4]);
        // a rebuild that stays put does not follow the teleport: it parts
        let runs = free_runs(
            seq.clone(),
            Seed::Riding,
            |p, t, _, n| {
                let mut o = still(p, t, n, n)?;
                o.state.state = n.rider.state;
                Some(o)
            },
            |_, _| None,
        );
        assert_eq!(runs[0].respawns, 1);
        assert!(runs[0].parted[3].is_some());
        // seeded at the respawn itself
        let runs = free_runs(seq, Seed::Respawn, follow, |_, _| None);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].seed, runs[0].frames, runs[0].respawns),
            (Seed::Respawn, 3, 0)
        );
    }

    #[test]
    fn percentiles() {
        let v = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile(&v, 0.5), Some(3.0));
        assert_eq!(percentile(&v, 0.1), Some(1.0));
        assert_eq!(percentile(&v, 0.9), Some(5.0));
        assert_eq!(percentile(&[], 0.5), None);
    }
}
