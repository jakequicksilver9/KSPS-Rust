//! Mode 6's upside-down and landing arms (`0x58`, `0x59`, `0x5e`, `1`, `2`,
//! `0xb`, `0xc`), as `tools/compare/FLIP.md` reads them. Lane B.
//! Empty at the seam (plan 6, Task 1).

use super::super::ride::Sim;

impl Sim<'_> {
    /// The arm of `state` in `FUN_004d48d0`, if this file ports it. True
    /// when it ran (the pass is over for [`Sim::mode6`]); false leaves the
    /// state not ported.
    pub(super) fn air_flip_arm(&mut self, state: u32) -> bool {
        let _ = state;
        false
    }
}
