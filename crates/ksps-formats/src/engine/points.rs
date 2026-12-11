//! The score-object family: the score object `P+0x1008`, its calls and
//! the special meter (`tools/compare/SCORE.md`). Named `points` because
//! `engine::score` is the scoreboard. A stub from the plan-9 seam: no
//! states yet; lane B fills it.

use super::step::{Family, Handler};

/// The states this module adds to the step (none yet).
pub const STATES: [u32; 0] = [];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "points",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain handlers of [`STATES`]: none yet.
fn chain(_state: u32) -> Option<Handler> {
    None
}
