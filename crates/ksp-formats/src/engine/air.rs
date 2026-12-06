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
//! the flight arms, then the flip arms. A state neither ports ends the chain
//! on the "not ported" path (`unported:chain to <state>`). The rotation
//! driver `FUN_004c7e90` (`air/flight.rs`) runs from the frame between the
//! state machine and the body's RK4 (`ride.rs`, `0x4cc4f2`).

use super::ride::{Sim, note};
use super::step::{Family, Handler};

mod flight;
mod flip;

/// The states this module steps: the flight arms (`air/flight.rs`), then
/// the flip arms (`air/flip.rs`).
pub const STATES: [u32; 8] = [0x25, 0x12, 0x11, 0x58, 0x59, 0xb, 0xc, 1];

/// Every field read from record N+1 instead of computed (`air/flight.rs`):
/// the `0x12` blend test without a `timers` region.
pub const ORACLE_READS: &[&str] = &["clip_blend_done"];

/// `Inputs::buttons` bits of the spin controls (`tap_real.BUTTON_CONTROLS`
/// bits 4 and 5): action `0xbc` on control `0x10` ("Spin Left", key N) and
/// action `0xbf` on control `0x11` ("Spin Right", key M), registered by
/// `FUN_00513730` (AIR.md 6.2). The rotation driver's button clock reads
/// either; the flip arms start the spins on them.
pub const BTN_SPIN_LEFT: u32 = 1 << 4;
pub const BTN_SPIN_RIGHT: u32 = 1 << 5;

thread_local! {
    static SPIN_STARTS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether the flip arms' Spin Left / Right press edges start a spin
/// (`0x4d64e6`/`0x4d6539`, `FUN_004c8070(o, 0, -+1)`). Open by default, as
/// in every recording: on every mode-6 press edge of bits `0x10`/`0x20`
/// in `coverage_sebastian_2` (100 edges, 60 starts, all in `0xb`) the step
/// starts a spin exactly where the recording does
/// (`air::tests::spin_starts_match_recordings`). A [`super::Session`] closes it for its step. *Inference* from
/// live evidence (LIVE_NOTES.md, N/M): keys N/M pressed in the real game
/// start no spin in `0x25`, `0xc`, `0x12` or `0xb`, while their value read
/// runs the button clock. The difference is taken to be the edge read
/// `FUN_004c8ca0` -> `FUN_005974f0` on the live device, which no account
/// reads yet (final review, plan 6, item 3).
pub fn hold_spin_starts(open: bool) {
    SPIN_STARTS.with(|c| c.set(open));
}

fn spin_starts_open() -> bool {
    SPIN_STARTS.with(|c| c.get())
}

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
/// Mode 6's handler reaches its states by mode, not by the chain's switch.
pub const FAMILY: Family = Family {
    name: "air",
    states: &STATES,
    by_mode: &STATES,
    chain_only: &[],
    oracle_reads: ORACLE_READS,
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

    /// The mode-6 prologue (AIR.md 2), on every pass. True when it ended
    /// the pass (it never does: no test in it leaves mode 6).
    fn air_prologue(&mut self) -> bool {
        self.air_prologue_steps();
        false
    }
}

#[cfg(test)]
mod tests;
