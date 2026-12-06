//! Mode 6's launch and flight arms (`0x11`, `0x12`, `0x25`) and the flight
//! orientation `FUN_004d5bc0`, as `tools/compare/AIR.md` reads them. Lane A.
//! Empty at the seam (plan 6, Task 1).

use super::super::ride::Sim;

impl Sim<'_> {
    /// The arm of `state` in `FUN_004d48d0`, if this file ports it. True
    /// when it ran (the pass is over for [`Sim::mode6`]); false hands the
    /// state on to the flip arms.
    pub(super) fn air_flight_arm(&mut self, state: u32) -> bool {
        let _ = state;
        false
    }
}
