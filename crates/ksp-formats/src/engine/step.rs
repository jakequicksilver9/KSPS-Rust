//! The rider's step. Placeholder: predicts that nothing changes.

use super::state::{Frame, RiderState};

/// The next frame's rider state, predicted from this frame.
pub fn step(now: &Frame) -> RiderState {
    now.rider.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::state::tests::sample_frame;

    #[test]
    fn step_is_identity_for_now() {
        let f = sample_frame();
        assert_eq!(step(&f), f.rider);
    }
}
