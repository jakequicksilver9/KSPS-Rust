//! The new rider core: pure-Rust state types and a step function, scored
//! against real frames from the snapshot recorder. No Bevy, no I/O.

pub mod score;
pub mod state;
pub mod step;

pub use state::{Frame, Inputs, RiderState, WaveGlobals, WaveQuery, frame_from};
pub use step::step;
