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


/// Which way `BOARD.XBMESH` points, and where its origin sits.
///
/// Measured from the shipped mesh: `x -1.39..0.58`, `y -0.14..0.10`,
/// `z -0.25..0.25`. So the board's **length is its local X** (1.97 units), its
/// width is Z (0.49) and its thickness Y (0.25) -- and the origin is a long
/// way off the middle, 1.39 towards one end and 0.58 towards the other.
///
/// Both facts were wrong in the transform. It mapped the direction of travel
/// to the model's **+Z**, which is the width, so the board rode rail-first;
/// and it seated the model at the rider's point, which with an origin that
/// far off centre put his feet off the middle of the deck.
///
/// The nose is taken to be -X, the longer side of the origin, since the rider
/// stands behind the middle of a surfboard.
pub const BOARD_NOSE_IS_MINUS_X: bool = true;

/// Build a simple board: a pointed, slightly rockered outline.
///
/// Generated rather than loaded, so a playable prototype does not wait on the
/// surfer and board meshes being wired up. It is a stand-in and looks like
/// one.
pub fn board_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    const LEN: f32 = 2.1;
    const WIDE: f32 = 0.52;
    const SEGS: usize = 14;

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Outline: widest just behind the middle, pointed at both ends, with a
    // little rocker lifting nose and tail.
    for i in 0..=SEGS {
        let t = i as f32 / SEGS as f32;
        let along = (t - 0.5) * LEN;
        let taper = (1.0 - (2.0 * (t - 0.45)).abs().powf(1.7)).max(0.0);
        let half = WIDE * 0.5 * taper;
        let rocker = ((t - 0.5) * 2.0).powi(2) * 0.10;
        for side in [-1.0f32, 1.0] {
            positions.push([side * half, rocker, along]);
            normals.push([0.0, 1.0, 0.0]);
        }
    }
    for i in 0..SEGS {
        let a = (i * 2) as u32;
        indices.extend_from_slice(&[a, a + 1, a + 3, a, a + 3, a + 2]);
        // and the underside, so it reads from below too
        indices.extend_from_slice(&[a, a + 3, a + 1, a, a + 2, a + 3]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// The clips the free ride picks between, named for whoever is riding.
///
/// The names come from the game's own scheme — `{II}_BAS_STAND_n` and
/// `{II}_TRN_CARVE_{L,R}_n`, with the shared `ALL_W_1_{L,R}_GOB` stance as a
/// fallback for surfers who ship no aux stash. **Which clip the engine plays
/// in which state is not recovered**; this reads the naming, not the state
/// machine, and a recording is always preferred to it.
#[derive(Resource)]
pub struct RiderClips {
    pub stand: String,
    pub carve_left: String,
    pub carve_right: String,
    pub paddle: String,
    pub take_off: String,
    pub tube: String,
    pub floater: String,
    pub aerial: String,
    pub snap_left: String,
    pub snap_right: String,
    pub slide_left: String,
    pub slide_right: String,
    pub falling: String,
}

/// What the rider's bones hang from, so the whole rig follows the board.
///
/// Translation and rotation only. The board is a generated stand-in drawn at
/// `surf::BOARD_SCALE`, and inheriting that would scale the surfer with it.
///
/// The value is how far to lift him along the board's up axis so that he
/// stands on it, and it corrects itself: the mesh's origin is at his pelvis
/// rather than his feet, and how far below it they are depends entirely on
/// what he is doing. Standing, lying down paddling and carving each put his
/// lowest point somewhere different, so the lift follows the lowest bone
/// instead of assuming a pose.
#[derive(Component)]
pub struct RiderAnchor(pub f32);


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
        move_held: Option<crate::input::Move>,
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
                    (Some(crate::input::Move::TailSlide), true, _) => 0x29,
                    (Some(crate::input::Move::TailSlide), _, true) => 0x2a,
                    (Some(crate::input::Move::GrabTurn), true, _) => 0x14,
                    (Some(crate::input::Move::GrabTurn), _, true) => 0x35,
                    // A carve has only a right-handed id in the recordings;
                    // left falls back to the plain turn rather than invent
                    // one.
                    (Some(crate::input::Move::Carve), true, _) => 0x32,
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
