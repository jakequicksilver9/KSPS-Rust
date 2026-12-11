//! The objects family: collision with level objects
//! (`tools/compare/OBJECTS.md`). A stub from the plan-9 seam: no states
//! yet; lane D fills it.

use super::step::{Family, Handler};

/// The states this module adds to the step (none yet).
pub const STATES: [u32; 0] = [];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "objects",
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
