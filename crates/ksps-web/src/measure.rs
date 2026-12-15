//! How long a beach's preparation takes a step at a time on the web pack:
//! the longest single item of each stage, the number that decides whether
//! the browser's per-frame budget (`beach_switch::WEB_BUDGET`) holds. The
//! page runs it with `?measure=<BEACH>[,<BEACH>...]` and logs the result;
//! a native test runs it over the same pack.

use std::time::Duration;

use bevy::platform::time::Instant;
use ksps_game::beach_switch::{Preparation, Step};
use ksps_game::data::GameData;

/// The longest step of each stage, in the order the stages came.
#[derive(Clone, Debug, Default)]
pub struct Longest(pub Vec<(String, Duration)>);

impl Longest {
    fn note(&mut self, stage: String, d: Duration) {
        match self.0.iter_mut().find(|(s, _)| *s == stage) {
            Some((_, m)) => *m = (*m).max(d),
            None => self.0.push((stage, d)),
        }
    }

    /// The longest step of all, with its stage.
    pub fn worst(&self) -> Option<&(String, Duration)> {
        self.0.iter().max_by_key(|(_, d)| *d)
    }

    /// One line for the log: `stage ms, ...`.
    pub fn line(&self) -> String {
        self.0
            .iter()
            .map(|(s, d)| format!("{s} {:.1} ms", d.as_secs_f64() * 1e3))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Step `prep` (over `data`) one item a step (a zero budget), timing each,
/// until it is done (`Some(Ok)`), fails (`Some(Err)`: a file it waits for
/// failed, e.g. a beach not in the pack), or waits for a download (`None`:
/// call again once more has arrived). Time spent waiting is not a step.
pub fn step_items(prep: &mut Preparation, data: &dyn GameData, longest: &mut Longest) -> Option<Result<(), String>> {
    loop {
        if prep.waiting() {
            return prep
                .files()
                .iter()
                .find(|f| data.failed(f))
                .map(|f| Err(format!("{f} could not be fetched")));
        }
        let stage = prep.stage();
        let t = Instant::now();
        let step = prep.step(Duration::ZERO);
        longest.note(stage, t.elapsed());
        match step {
            Step::Working => {}
            Step::Done(_) => return Some(Ok(())),
            Step::Failed(e) => return Some(Err(e.to_string())),
        }
    }
}
