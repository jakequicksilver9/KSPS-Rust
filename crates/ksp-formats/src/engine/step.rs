//! The rider's step. Placeholder: predicts that nothing changes.

use super::state::{Inputs, RiderState};

/// The rider state one step after `now`.
///
/// `inputs` and `h` are the ones the step itself uses, which the real game
/// records in the frame the step lands on (N+1), not in the frame it starts
/// from (N): the input is sampled at the stop before the step runs, and the
/// step length at body+0x80 is stored during the step. So to predict record
/// N+1 from record N, pass N+1's `Frame.inputs` and `Frame.h`.
pub fn step(now: &RiderState, _inputs: &Inputs, _h: f32) -> RiderState {
    now.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::tests::sample_frame;

    #[test]
    fn step_is_identity_for_now() {
        let f = sample_frame();
        assert_eq!(step(&f.rider, &f.inputs, f.h), f.rider);
    }
}
