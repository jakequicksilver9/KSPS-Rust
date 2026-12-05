//! The new rider core: pure-Rust state types and a step function, scored
//! against real frames from the snapshot recorder. No Bevy, no I/O.

pub mod freerun;
pub mod limits;
pub mod ride;
pub mod score;
pub mod state;
pub mod step;
pub mod surface;
pub mod takeoff;

pub use state::{Frame, Inputs, RiderState, WaveGlobals, WaveQuery, frame_from};
pub use step::{World, oracle_reads, step, step_with_timers};
pub use surface::{SurfaceHit, WaveSetup, query};
