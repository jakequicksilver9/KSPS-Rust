//! The air family: mode 6's handler `FUN_004d48d0` in `kspsOLD.exe`, one
//! shared prologue and one arm per state. Its states are `0x11`, `0x12`,
//! `0x25` (launch and flight, with the flight orientation `FUN_004d5bc0`)
//! and `0x58`, `0x59`, `0x5e`, `1`, `2`, `0xb`, `0xc` (upside down and
//! landing).
//!
//! Two accounts read it: `tools/compare/AIR.md` (the prologue, the
//! launch/flight arms and `FUN_004d5bc0`; ported in `air/flight.rs` and the
//! prologue here) and `tools/compare/FLIP.md` (the upside-down and landing
//! arms; ported in `air/flip.rs`). SETTLE.md 1 and 3 give the prologue and
//! the `0x25` / `0x12` entry values, JTURN.md the hand-overs from mode 5.
//!
//! The state machine (`ride.rs`, `FUN_004d6f30`) dispatches mode 6 here by
//! mode, as it does modes 3, 4 and 5: [`Sim::mode6`] runs the prologue, then
//! the flight arms, then the flip arms. This is the seam (plan 6, Task 1):
//! no state is ported yet, so every state ends the chain on the "not ported"
//! path (`unported:chain to <state>`), as before mode 6 had a dispatch.

use super::ride::{Sim, note};
use super::step::{Family, Handler};

mod flight;
mod flip;

/// The states this module steps. None yet: the lanes add them as their
/// arms land.
pub const STATES: [u32; 0] = [];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
/// Mode 6's handler reaches its states by mode, not by the chain's switch.
pub const FAMILY: Family = Family {
    name: "air",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain dispatches none of mode 6's states: mode 6 does
/// ([`Sim::mode6`]).
fn chain(_: u32) -> Option<Handler> {
    None
}

impl Sim<'_> {
    /// Mode 6, `FUN_004d48d0`: the prologue, then the state's arm in
    /// `air/flight.rs` or `air/flip.rs`; a state neither arms ends the chain
    /// as not ported.
    pub(super) fn mode6(&mut self) {
        if self.air_prologue() {
            return;
        }
        let state = self.state();
        if self.air_flight_arm(state) {
            return;
        }
        if self.air_flip_arm(state) {
            return;
        }
        note(&format!("unported:chain to {state:#x}"));
        self.done = true;
    }

    /// The mode-6 prologue (AIR.md). Empty at the seam. True when it ended
    /// the pass (left mode 6 or ended the chain).
    fn air_prologue(&mut self) -> bool {
        false
    }
}
