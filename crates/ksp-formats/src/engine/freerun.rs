//! Free run: how long the rebuilt rider stays with the real one when it
//! carries its own prediction forward instead of reloading the recording.

use super::ride::RIDING;
use super::score::consecutive;
use super::state::{Frame, RiderState};

/// Body-position distances, in world units, at which the runs are said to part.
pub const THRESHOLDS: [f32; 4] = [0.01, 0.1, 1.0, 5.0];

/// Why a run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    /// The recording ended (or its next record was not a rider frame).
    Recording,
    /// A skipped pair: not consecutive, paused, demo, written or teleport.
    Gap,
    /// The real rider left the four ported states.
    RealLeft,
    /// The rebuilt rider left the four ported states.
    RebuildLeft,
    /// The stepper could not run (no setup or no `wave2` region).
    Unrunnable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// Seconds from the seed until the body positions part by each threshold.
    pub parted: [Option<f32>; 4],
    /// Seconds the run lasted.
    pub length: f32,
    pub frames: usize,
    pub end: End,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

struct Active {
    pred: RiderState,
    t: f32,
    frames: usize,
    parted: [Option<f32>; 4],
}

impl Active {
    fn finish(self, end: End) -> Run {
        Run {
            parted: self.parted,
            length: self.t,
            frames: self.frames,
            end,
        }
    }
}

/// Every run in a recording: each starts at a record in state `0x4a` and goes
/// on while consecutive records stay in the four ported states. `stepper`
/// predicts `next` from the rebuild's own state (`pred`) and the real
/// `prev`/`next` records (their inputs, `h`, wave globals, buttons); `None`
/// ends the run as `Unrunnable`. `None` frames are records with no rider.
pub fn free_runs(
    frames: impl IntoIterator<Item = Option<Frame>>,
    mut stepper: impl FnMut(&RiderState, &Frame, &Frame) -> Option<RiderState>,
) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut active: Option<Active> = None;
    let mut prev: Option<Frame> = None;
    for cur in frames {
        let mut may_start = true;
        if let Some(mut a) = active.take() {
            let end = match (&prev, &cur) {
                (Some(p), Some(c)) if consecutive(p, c) => {
                    if !RIDING.contains(&c.rider.state) {
                        may_start = false;
                        Some(End::RealLeft)
                    } else if let Some(next) = stepper(&a.pred, p, c) {
                        a.pred = next;
                        a.t += c.dt;
                        a.frames += 1;
                        let d = dist(a.pred.body_pos, c.rider.body_pos);
                        for (slot, th) in a.parted.iter_mut().zip(THRESHOLDS) {
                            if slot.is_none() && d >= th {
                                *slot = Some(a.t);
                            }
                        }
                        if RIDING.contains(&a.pred.state) {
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
                if c.rider.state == 0x4a {
                    active = Some(Active {
                        pred: c.rider.clone(),
                        t: 0.0,
                        frames: 0,
                        parted: [None; 4],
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
    fn still(pred: &RiderState, _: &Frame, _: &Frame) -> Option<RiderState> {
        Some(pred.clone())
    }

    #[test]
    fn parting_times_on_a_synthetic_run() {
        let mut seq = Vec::new();
        let mut first = 100;
        for jump in [Some(10), Some(20), Some(30), None] {
            seq.extend(run(first, 40, jump));
            first += 1000;
        }
        let runs = free_runs(seq, still);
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
        let runs = free_runs(a, still);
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
        seq[6].as_mut().unwrap().rider.state = 0x01;
        let runs = free_runs(seq, still);
        // a second run starts at the next 0x4a record
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].end, runs[0].frames), (End::RealLeft, 5));
        assert_eq!((runs[1].end, runs[1].frames), (End::Recording, 2));
        let runs = free_runs(run(0, 10, None), |_, _, _| None);
        assert_eq!((runs[0].end, runs[0].frames), (End::Unrunnable, 0));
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
