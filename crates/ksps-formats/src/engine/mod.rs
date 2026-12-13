//! The new rider core: pure-Rust state types and a step function, scored
//! against real frames from the snapshot recorder. No Bevy, no I/O.

pub mod air;
pub mod duck;
pub mod exe_tables;
pub mod face;
pub mod freerun;
pub mod fturn;
pub mod jturn;
pub mod leftover;
pub mod limits;
pub mod objects;
pub mod points;
pub mod ride;
pub mod score;
pub mod session;
pub mod state;
pub mod step;
pub mod surface;
pub mod takeoff;
pub mod testdata;
pub mod tube;
pub mod trick;
pub mod timeline;

pub use state::{Frame, Inputs, RiderState, WaveGlobals, WaveQuery, frame_from};
pub use step::{World, oracle_reads, step, step_with_timers};
pub use session::Session;
pub use surface::{SurfaceHit, WaveSetup, query};
