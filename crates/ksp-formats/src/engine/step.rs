//! The rider's step: one game frame of the player update, for the states
//! ported so far, and the identity for every other state.

use super::ride;
use super::state::{Inputs, RiderState, WaveGlobals};
use super::surface::WaveSetup;

/// What a step reads besides the rider itself.
///
/// The wave ticks before the rider (RIDER_STEP.md, "Frame order"), so the
/// step from record N to N+1 sees record N+1's wave globals: `wave` is the
/// next record's. `oracle` is record N+1's rider, read only for the
/// `ORACLE-FED` values ([`oracle_reads`]) when the recording has no `wave2`
/// region and the query cannot run.
#[derive(Debug, Clone, Copy)]
pub struct World<'a> {
    /// The shipped tables for the wave being ridden: the surface query, the
    /// marker points and the beach's constants. `None` leaves the ported
    /// states as the identity.
    pub setup: Option<&'a WaveSetup>,
    pub wave: &'a WaveGlobals,
    pub oracle: Option<&'a RiderState>,
    /// The buttons polled the frame before (record N's `Inputs::buttons`).
    /// The controls' edge read `FUN_004c8ca0` compares the device's current
    /// value with its previous poll (`FUN_00597640`, vtable `+0x14`/`+0x18`),
    /// and the recorder polls once per frame.
    pub prev_buttons: u32,
    /// Record N's wave globals: the state the step starts from. The query
    /// reads the global iteration cap `0x68455c` as it stands when the
    /// query runs, which is record N's value (the query itself may change
    /// it before record N+1 is taken); `surface::check_frame` does the same.
    /// `None` falls back to `wave` (counted as `iter_cap:next-record`).
    pub prev_wave: Option<&'a WaveGlobals>,
}

/// The rider state one step after `now`.
///
/// `inputs` and `h` are the ones the step itself uses, which the real game
/// records in the frame the step lands on (N+1), not in the frame it starts
/// from (N): the input is sampled at the stop before the step runs, and the
/// step length at body+0x80 is stored during the step. So to predict record
/// N+1 from record N, pass N+1's `Frame.inputs` and `Frame.h`.
///
/// States `0x4a`, `0x1c`, `0x3d` and `0x32` run the ported update
/// (`ride.rs`); every other state, and a ported state without a setup, comes
/// back unchanged.
pub fn step(now: &RiderState, inputs: &Inputs, h: f32, world: &World) -> RiderState {
    if ride::RIDING.contains(&now.state) {
        if let Some(next) = ride::ride_step(now, inputs, h, world) {
            return next;
        }
    }
    now.clone()
}

/// The field names a step reads from record N+1 (`World::oracle`) instead of
/// computing them. Only used when the record has no `wave2` region.
pub fn oracle_reads() -> &'static [&'static str] {
    ride::ORACLE_READS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::tests::sample_frame;

    #[test]
    fn step_without_setup_is_identity() {
        let f = sample_frame();
        let w = World {
            setup: None,
            wave: &f.wave,
            oracle: None,
            prev_buttons: 0,
            prev_wave: None,
        };
        assert_eq!(step(&f.rider, &f.inputs, f.h, &w), f.rider);
    }
}
