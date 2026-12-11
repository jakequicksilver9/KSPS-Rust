//! The rider's step: one game frame of the player update, for the states
//! ported so far, and the identity for every other state.

use super::air;
use super::face;
use super::fturn;
use super::jturn;
use super::leftover;
use super::limits;
use super::objects;
use super::points;
use super::ride;
use super::state::{Inputs, RiderState, WaveGlobals};
use super::surface::WaveSetup;
use super::takeoff;
use super::trick;
use super::tube;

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
/// The states of the [`FAMILIES`] table ([`ported`]) run the ported update;
/// every other state, and a ported state without a setup, comes back
/// unchanged.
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

/// A state family's handler for one state in the state machine's chain
/// (`FUN_004cf580`'s switch): it runs the state and sets `done` when the
/// chain ends there.
pub(super) type Handler = for<'a, 'b> fn(&'a mut ride::Sim<'b>);

/// One family of rider states (agent-structure design 2.2): the states one
/// port lane owns, in one engine file. That file defines a `FAMILY` const and
/// [`FAMILIES`] lists it; `ported`, `oracle_reads` and the state machine's
/// dispatch all read this table.
pub struct Family {
    pub name: &'static str,
    /// The states [`step`] runs the ported update from. Every one has a
    /// chain handler unless it is in `by_mode`.
    pub states: &'static [u32],
    /// States in `states` the chain does not dispatch by state: the mode
    /// dispatch reaches them first (mode 3 the wipe-out handler, mode 4 the
    /// prone handler). By state they end the chain as unported.
    pub by_mode: &'static [u32],
    /// States the family's handler runs inside a chain that [`step`] does
    /// not start from (not in `states`, not [`ported`]).
    pub chain_only: &'static [u32],
    /// The fields the family reads from record N+1 instead of computing
    /// them (`ORACLE-FED`), in scoreboard order.
    pub oracle_reads: &'static [&'static str],
    /// The family's handler for a state in the chain, `None` for a state
    /// the family does not dispatch.
    pub(super) chain: fn(u32) -> Option<Handler>,
}

/// Every ported family, in scoreboard order. A port lane adds its family's
/// `FAMILY` here, one line.
pub const FAMILIES: &[Family] = &[
    ride::FAMILY,
    limits::FAMILY,
    takeoff::FAMILY,
    fturn::FAMILY,
    jturn::FAMILY,
    air::FAMILY,
    trick::FAMILY,
    leftover::FAMILY,
    face::FAMILY,
    tube::FAMILY,
    points::FAMILY,
    objects::FAMILY,
];

/// Whether `step` runs the ported update from `state`.
pub fn ported(state: u32) -> bool {
    FAMILIES.iter().any(|f| f.states.contains(&state))
}

/// Every ported state, family by family in table order.
pub fn ported_states() -> impl Iterator<Item = u32> {
    FAMILIES.iter().flat_map(|f| f.states.iter().copied())
}

/// The chain handler for `state`, from the family that dispatches it.
/// `None` ends the chain in a state this port does not step.
pub(super) fn chain_handler(state: u32) -> Option<Handler> {
    FAMILIES.iter().find_map(|f| (f.chain)(state))
}

/// The field names a step reads from record N+1 (`World::oracle`) instead of
/// computing them, family by family: the query outputs (`ride.rs`, only when
/// the record has no `wave2` region), then the limits' reads of what the
/// snapshot does not hold (`limits.rs`), then the take-off's (`takeoff.rs`).
pub fn oracle_reads() -> Vec<&'static str> {
    FAMILIES
        .iter()
        .flat_map(|f| f.oracle_reads.iter().copied())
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

    /// The table, `ported` and the chain dispatch agree on every state id.
    #[test]
    fn family_table_agrees() {
        for f in FAMILIES {
            for s in f.by_mode {
                assert!(
                    f.states.contains(s),
                    "{}: by_mode {s:#x} not in states",
                    f.name
                );
            }
            for s in f.chain_only {
                assert!(
                    !f.states.contains(s),
                    "{}: chain_only {s:#x} in states",
                    f.name
                );
            }
        }
        for state in 0..=0xffu32 {
            let owners: Vec<_> = FAMILIES
                .iter()
                .filter(|f| f.states.contains(&state) || f.chain_only.contains(&state))
                .collect();
            assert!(owners.len() <= 1, "{state:#x} in more than one family");
            let dispatchers: Vec<_> = FAMILIES
                .iter()
                .filter(|f| (f.chain)(state).is_some())
                .collect();
            assert!(
                dispatchers.len() <= 1,
                "{state:#x} dispatched by more than one family"
            );
            let in_table = FAMILIES.iter().any(|f| f.states.contains(&state));
            assert_eq!(ported(state), in_table, "{state:#x}: ported");
            assert_eq!(
                ported_states().any(|s| s == state),
                in_table,
                "{state:#x}: ported_states"
            );
            // Dispatched exactly when a family steps it in the chain.
            let expect = owners.first().is_some_and(|f| !f.by_mode.contains(&state));
            assert_eq!(
                chain_handler(state).is_some(),
                expect,
                "{state:#x}: dispatch"
            );
            if let Some(d) = dispatchers.first() {
                assert_eq!(
                    owners.first().map(|f| f.name),
                    Some(d.name),
                    "{state:#x}: owner"
                );
            }
        }
        let reads = oracle_reads();
        let mut uniq = reads.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), reads.len(), "an oracle read listed twice");
    }
}
