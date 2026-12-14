//! Types the game code shares with the viewer's older rider model. They live here so
//! game modules need not name `surf`, which is viewer-only.
use bevy::prelude::*;


/// The scale the board is drawn at.
///
/// 1.0, because the board is now the game's own `BOARD.XBMESH` and the rider
/// is the game's own mesh, so both are already in the game's units. It was 3.0
/// while the board was a generated stand-in that had to read against the
/// water, and with a surfer standing on it that scale was visibly three times
/// his height.
pub const BOARD_SCALE: f32 = 1.0;

/// Marks the board.
#[derive(Component)]
pub struct Board;


/// What the rider is doing, as the engine's own state.
///
/// The ids and their meanings are `ksps_formats::state`, which reads them off
/// the recordings. **What moves between them is this viewer's**: the
/// recordings show which states follow which but not what triggers them, and
/// the dispatcher's 56 arms have not been read.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rider {
    /// The engine's state id, as recorded in a replay.
    pub state: u8,
    /// Frames spent in it, for the transitions that are timed.
    pub frames: u32,
}

impl Default for Rider {
    fn default() -> Self {
        // 0x06 is paddling, which is where a ride starts.
        Rider {
            state: 0x06,
            frames: 0,
        }
    }
}

impl Rider {
    /// What the state is for.
    pub fn activity(&self) -> Option<ksps_formats::state::Activity> {
        ksps_formats::state::activity(self.state)
    }

    /// Whether the thrust applies.
    ///
    /// On the water, prone or standing. It was gated to paddling alone on the
    /// reading that `FUN_004aefb0`'s thrust branch is one rider state -- but
    /// that gate is `*(this+0x9c0)->[0x34] == 7` on a **different object**,
    /// and it chooses thrust over turn rather than naming a rider state.
    ///
    /// The game's own tutorial settles it: *"HOLD UP OR @X TO GAIN SPEED.
    /// THIS WILL GET YOU OUT OF THE TUBE."* That is an instruction to a rider
    /// who is up and surfing, not to one lying down paddling. Gating it to
    /// paddling left a standing player with no control but the turn, his
    /// speed bleeding away until he dropped back to his stomach -- which is
    /// what made it unplayable.
    pub fn can_thrust(&self) -> bool {
        self.activity()
            .is_some_and(|a| a.is_prone() || a.is_surfing())
    }

    /// Whether the turn applies.
    pub fn can_turn(&self) -> bool {
        self.activity().is_some_and(|a| a.is_surfing())
    }

    /// Advance one frame, given what the rider is doing.
    ///
    /// `move_held` is the turn modifier down this frame, which picks a
    /// tighter turn's state. Returns true if the state changed.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        speed: f32,
        // No longer read: the turn states come from the stick, not from how
        // fast the board has come round. See `TURN_STATE_RATE`.
        _turn_rate: f32,
        // Which way he is turning: the stick times `Handling::turn_hand`,
        // positive raising the heading (and the grid's yaw).
        steer: f32,
        dt: f32,
        move_held: Option<crate::pad::Move>,
        airborne: bool,
        tubed: bool,
        rising: bool,
        on_the_lip: bool,
    ) -> bool {
        use ksps_formats::state::{Activity, Side};
        let was = self.state;
        self.frames += 1;
        let held = self.frames as f32 * dt;

        // Off the water, everything else waits. 0x01 is the air and 0x0b is
        // falling, and the recordings move between them that way round: 0x01
        // gives way to 0x0b twenty-nine times.
        if airborne {
            // 0x01 going up, 0x0b coming down. Falling means descending,
            // which needs no timer -- and a timer got the split badly wrong:
            // the recordings divide their air time 15.3% to 9.9% between the
            // two, and a fixed 0.4 seconds gave 24.9% to 1.5%.
            // A held modifier in the air is an aerial: 0x25 going up and
            // 0x11 coming down, which is the pair the recordings use and
            // which they spend 6% of their time in between them.
            let want = match (move_held.is_some(), rising) {
                (true, true) => 0x25,
                (true, false) => 0x11,
                (false, true) => 0x01,
                (false, false) => 0x0b,
            };
            if self.state != want {
                self.state = want;
                self.frames = 0;
                return true;
            }
            return false;
        }
        if self.activity().is_some_and(|a| a.is_airborne()) {
            // Landed.
            self.state = 0x4a;
            self.frames = 0;
            return true;
        }

        self.state = match self.activity() {
            // Paddling until the wave has him, then up.
            Some(a) if a.is_prone() => {
                if speed >= TAKE_OFF_SPEED {
                    0x02
                } else {
                    self.state
                }
            }
            // Taking off runs for about a clip, then he is standing.
            Some(Activity::TakeOff) => {
                if held >= TAKE_OFF_SECONDS {
                    0x4a
                } else {
                    self.state
                }
            }
            // Up and riding: the turn rate picks the state, and a held
            // modifier picks a tighter one. These are the ids the recordings
            // hold while doing each of these things.
            // In the barrel. 0x4c is the state the recordings hold most of
            // their tube time in, and it outranks a turn: being in there is
            // what the rider is doing.
            Some(a) if a.is_surfing() && tubed => 0x4c,
            // Riding along the breaking lip is a floater, 0x0e.
            Some(a) if a.is_surfing() && on_the_lip => 0x0e,
            Some(Activity::Floater) if !on_the_lip => 0x4a,
            Some(Activity::TubeTrick) if !tubed => 0x4a,
            Some(a) if a.is_surfing() => {
                // The turn's sign, and only that. See `TURN_STATE_RATE`.
                // `right` is a turn that raises the grid's yaw: the shipped
                // demos (`real_demos_extra.csv`, the tap's playback of all
                // three) hold 0x1c, 0x1d, 0x14, 0x29 while the yaw rises
                // (+165, +165, +134, +297 deg/s at Bells) and 0x3d, 0x3e,
                // 0x35, 0x2a while it falls (-158, -146, -145, -296), and
                // the same on Mundaka and Pipeline, which break the other
                // way. So the state follows the turn, not the raw stick.
                let right = steer > 0.0;
                let left = steer < 0.0;
                match (move_held, right, left) {
                    (Some(crate::pad::Move::TailSlide), true, _) => 0x29,
                    (Some(crate::pad::Move::TailSlide), _, true) => 0x2a,
                    (Some(crate::pad::Move::GrabTurn), true, _) => 0x14,
                    (Some(crate::pad::Move::GrabTurn), _, true) => 0x35,
                    // A carve has only a right-handed id in the recordings;
                    // left falls back to the plain turn rather than invent
                    // one.
                    (Some(crate::pad::Move::Carve), true, _) => 0x32,
                    // A rising yaw is 0x1c, a falling one 0x3d. At
                    // Sebastian that puts the Left key (stick -1, which
                    // `turn_hand` -1 makes a rising yaw) in 0x1c, as the
                    // live game does (`real_sebastian_live1.csv`, keys
                    // injected: Left held 0x1c on 871 rows and 0x3d on 21;
                    // Right 0x3d on 673 and 0x1c on 21).
                    (_, true, _) => 0x1c,
                    (_, _, true) => 0x3d,
                    _ => 0x4a,
                }
            }
            _ => self.state,
        };

        // Falling back off the wave returns him to paddling.
        if self.can_turn() && speed < 1.0 {
            self.state = 0x06;
        }
        let _ = Side::Left;

        if self.state != was {
            self.frames = 0;
            true
        } else {
            false
        }
    }
}

/// How long taking off lasts, in seconds.
///
/// The recordings spend 1.9% of their time in the take-off state against 1.1%
/// paddling, and a take-off clip runs about a second, so this is sized from
/// the recordings rather than chosen.
pub const TAKE_OFF_SECONDS: f32 = 1.0;

/// The speed at which a paddling rider is picked up by the wave.
///
/// **The engine does not do this.** Take-off is a button: `FUN_004cdd00`
/// moves a paddling rider to state 2 when input `0xba` is pressed, and
/// nothing about his speed enters into it. A speed threshold stands in here
/// until that input is plumbed through, because the scripted pilot has no
/// buttons to press.
///
/// It has to sit **below** the paddle's own pinned speed. The engine's paddle
/// stroke drives the board along itself and pins the along-board component at
/// exactly 4 (`DAT_006682b8`), so a threshold of 4 is one a paddling rider
/// can never cross: he paddled for ever at 4.0 and never stood up, which took
/// the measured median speed of a whole ride to 4.10.
pub const TAKE_OFF_SPEED: f32 = 3.0;
