//! The fturn family: states `0x29`, `0x2a`, `0x30`,
//! as `tools/compare/FTURN.md` reads them out of `kspsOLD.exe`.
//!
//! Registered empty by the plan-5 seam (Task 1): no state is ported yet, so
//! [`STATES`] is empty and [`FAMILY`]'s chain dispatches nothing. The port
//! lane fills [`STATES`], `chain` and `oracle_reads` from the account.

use super::step::{Family, Handler};

/// The states this module adds to the step (none yet).
pub const STATES: [u32; 0] = [];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "fturn",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain handlers of [`STATES`] (none yet).
fn chain(_: u32) -> Option<Handler> {
    None
}
