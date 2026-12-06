//! The rider's step: one game frame of the player update, for the states
//! ported so far, and the identity for every other state.

use super::limits;
use super::ride;
use super::state::{Inputs, RiderState, WaveGlobals};
use super::surface::WaveSetup;
use super::takeoff;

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
    /// Record N's `timers` region (`Frame::timers`): the animation
    /// controller the clip-timed exits test (`FUN_004cd070`; LIMITS.md
    /// section 4.4). The world update advances it after the player update,
    /// so record N holds what frame N+1's update reads. Added for the limits
    /// (plan 3): no other source holds it. `None` for recordings without the
    /// region; those exits then come from record N+1 (`ORACLE-FED:
    /// clip_finished`).
    pub timers: Option<&'a [u8]>,
}

/// The rider state one step after `now`.
///
/// `inputs` and `h` are the ones the step itself uses, which the real game
/// records in the frame the step lands on (N+1), not in the frame it starts
/// from (N): the input is sampled at the stop before the step runs, and the
/// step length at body+0x80 is stored during the step. So to predict record
/// N+1 from record N, pass N+1's `Frame.inputs` and `Frame.h`.
///
/// States `0x4a`, `0x1c`, `0x3d`, `0x32` and the pick states `0x32` chains
/// into (`ride::PICK`; `ride.rs`), the limits
/// `0x53`, `0x54`, `0x24`, `0x47` (`limits.rs`) and the take-off `0x4`,
/// `0x5`, `0x6`, `0x2`, `0xe` (`takeoff.rs`) run the ported update; every
/// other state, and a ported state without a setup, comes back unchanged.
pub fn step(now: &RiderState, inputs: &Inputs, h: f32, world: &World) -> RiderState {
    step_with_timers(now, inputs, h, world).0
}

/// [`step`], and the `timers` region after it, to carry into the next step
/// as its `World::timers` (TAKEOFF.md section 3): the rider controller as
/// the frame's clip sets and the world update's advance leave it. A region
/// is built from nothing when a clip is set with none in (the respawn's
/// get-up clip, TAKEOFF.md 3.6). States the step leaves as the identity
/// hand the region on advanced by `h`.
pub fn step_with_timers(
    now: &RiderState,
    inputs: &Inputs,
    h: f32,
    world: &World,
) -> (RiderState, Option<Vec<u8>>) {
    if ported(now.state) {
        if let Some(next) = ride::ride_step_timers(now, inputs, h, world) {
            return next;
        }
    }
    let timers = world.timers.map(|t| {
        let mut t = t.to_vec();
        if let Some(mut tr) = limits::Track::read(&t) {
            tr.advance(h);
            tr.write(&mut t);
        }
        t
    });
    (now.clone(), timers)
}

/// Whether `step` runs the ported update from `state`.
pub fn ported(state: u32) -> bool {
    ride::RIDING.contains(&state)
        || ride::PICK.contains(&state)
        || limits::LIMITS.contains(&state)
        || takeoff::TAKEOFF.contains(&state)
}

/// The field names a step reads from record N+1 (`World::oracle`) instead of
/// computing them: the query outputs (`ride.rs`, only when the record has no
/// `wave2` region), then the limits' reads of what the snapshot does not
/// hold (`limits.rs`).
pub fn oracle_reads() -> Vec<&'static str> {
    ride::ORACLE_READS
        .iter()
        .chain(limits::ORACLE_READS)
        .chain(takeoff::ORACLE_READS)
        .copied()
        .collect()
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
            timers: None,
        };
        assert_eq!(step(&f.rider, &f.inputs, f.h, &w), f.rider);
    }
}
