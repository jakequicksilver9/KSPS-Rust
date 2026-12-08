//! The trick family: the trick-input matcher `FUN_004f1c30` in
//! `kspsOLD.exe` (through `FUN_004f1b40` / `FUN_004c8e40`) and the trick
//! table it feeds. The account is `tools/compare/TRICK.md`.
//!
//! The player update `FUN_004cc3d0` runs the matcher once a frame, after
//! the idle timer and before the state machine `FUN_004d6f30` (PRIMER,
//! frame order); `ride.rs`'s frame calls [`Sim::trick_input`] there. This
//! module is the seam (plan 7, Task 1): no states yet, and the matcher does
//! nothing until lane A ports it.

use super::ride::Sim;
use super::step::{Family, Handler};

/// The states this module steps: none yet.
pub const STATES: [u32; 0] = [];

/// Every field read from record N+1 instead of computed: none yet.
pub const ORACLE_READS: &[&str] = &[];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "trick",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: ORACLE_READS,
    chain,
};

/// The chain dispatches no state to this family yet.
fn chain(_: u32) -> Option<Handler> {
    None
}

impl Sim<'_> {
    /// `FUN_004f1c30`, the trick-input matcher, as `FUN_004cc3d0` calls it
    /// between the idle timer and the state machine. Not ported yet: it
    /// changes nothing.
    pub(super) fn trick_input(&mut self) {}
}
