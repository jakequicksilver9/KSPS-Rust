//! The board's own clip (RIDER_STEP-adjacent; TAKEOFF.md 3.5, EXTRA.md,
//! CARRIED.md 5: the player holds a second clip id, `clip2` at `P+0x216`,
//! with its own controller).
//!
//! Every rider clip has a companion board clip in `SYSTEM.ST2` (two nodes,
//! `MAIN` and `BOARD`, e.g. `ALL_W_1_L_GOBB`, `ALL_AIR_LIEN_1B`). `clip2`
//! indexes the second manifest of `DEMOS/REPLAY8.RPL` (`BOARD_000`,
//! `ALL_DUMMY_ANIM1_SB`, `ALL_AIR_JUDO_1B`, ...), not the rider clip table.
//! The clips were authored against the rider: the board slides and tilts
//! under him through a climb back on (`GOBB`) or a grab. The viewer drew
//! the board rigid on the engine's board node.

use bevy::prelude::*;
use ksps_formats::anmx;
use std::collections::HashMap;

use crate::{AssetIndex, anim, engine_mode::Engine};

/// The `BOARD` bone's pose in the rider's clip frame: the board mesh's
/// local frame, relative to the board node.
#[derive(Resource)]
pub struct BoardPose {
    pub pos: Vec3,
    pub rot: Quat,
}

impl Default for BoardPose {
    fn default() -> Self {
        BoardPose {
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
        }
    }
}

#[derive(Resource, Default)]
pub struct BoardClips {
    cache: HashMap<String, Option<anmx::Animation>>,
}

/// `clip2` of the player (`P+0x216`).
fn clip2(player: &[u8]) -> u16 {
    player
        .get(0x216..0x218)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

/// Pose the `BOARD` bone at the rider clip's time (the two controllers are
/// started together and the paired clips have one length).
pub fn pick_board(
    engine: NonSend<Engine>,
    index: Option<ResMut<AssetIndex>>,
    rig: Option<Res<anim::Rig>>,
    mut clips: ResMut<BoardClips>,
    mut pose: ResMut<BoardPose>,
) {
    *pose = BoardPose::default();
    let (Some(mut index), Some(rig)) = (index, rig) else { return };
    let id = clip2(&engine.session.rider().raw_player);
    let Some(name) = engine.board_clip_name(id) else { return };
    let file = format!("{name}.ANMX");
    let slot = clips.cache.entry(file.clone()).or_insert_with(|| {
        let parsed = index.0.exact(&file).map(|b| anmx::Animation::parse(&b));
        match parsed {
            Some(Ok(c)) => Some(c),
            _ => {
                info!("board clip {id:#x} {file} is not in the viewer; the board stays rigid");
                None
            }
        }
    });
    let Some(clip) = slot else { return };
    *pose = sample(clip, rig.time);
}

/// The `BOARD` bone at clip time `t` (held at the ends); the identity for a
/// clip with no such bone or stream.
pub fn sample(clip: &anmx::Animation, t: f32) -> BoardPose {
    let mut pose = BoardPose::default();
    let Some(node) = clip.find("BOARD").and_then(|n| n.track.as_ref()) else { return pose };
    let t = t.clamp(0.0, clip.duration.max(0.0));
    if let Some(anmx::Value::Position(p)) = node.stream(anmx::Channel::Position).and_then(|s| s.sample(t)) {
        pose.pos = Vec3::from(p);
    }
    if let Some(anmx::Value::Rotation(q)) = node.stream(anmx::Channel::Rotation).and_then(|s| s.sample(t)) {
        pose.rot = anim::quat(q);
    }
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksps_formats::engine::testdata;

    /// `clip2` ids the engine's accounts name (TAKEOFF.md 3.5: `0x5f`/`0x60`
    /// with the get-up; EXTRA.md: `0x84`; the idle and paddle clips; the
    /// aerial hop) resolve in the board table to the companion clips.
    #[test]
    fn clip2_ids_index_the_board_table() {
        let require = testdata::require_data();
        let Some(game) = testdata::game() else {
            testdata::skip_with(require, "no game install");
            return;
        };
        let (_, board) = crate::engine_mode::clip_names(&game.join("Game/Data"));
        if board.is_empty() {
            testdata::skip_with(require, "no REPLAY8.RPL");
            return;
        }
        for (id, name) in [
            (0x59u16, "ALL_IDLE_LAYING_1B"),
            (0x5a, "ALL_LIE_PADDEL_1B"),
            (0x5f, "ALL_W_1_L_GOBB"),
            (0x60, "ALL_W_1_R_GOBB"),
            (0x62, "ALL_TAKE_OFF_WEAK_1B"),
            (0x6d, "ALL_TRK_AERIAL_HOP_UP_SB"),
            (0x84, "ALL_W_1_TAK_FLAT_WOBBLEB"),
        ] {
            assert_eq!(board.get(&id).map(String::as_str), Some(name), "clip2 {id:#x}");
        }
    }

    fn load(file: &str) -> Option<anmx::Animation> {
        let game = testdata::game()?;
        let root = game.join("Game/Data");
        let mut index = crate::textures::TextureIndex::build(&root, &root.join("SYSTEM.ST2"));
        let bytes = index.exact(file)?;
        anmx::Animation::parse(&bytes).ok()
    }

    /// The climb back on: the board sinks and slides away from the rider
    /// (about 0.44 down at the middle) and comes back to rest under him; the
    /// viewer held it rigid, so the rider's hands went through the deck.
    #[test]
    fn get_on_board_clip_moves_the_board() {
        let require = testdata::require_data();
        let Some(clip) = load("ALL_W_1_L_GOBB.ANMX") else {
            testdata::skip_with(require, "no ALL_W_1_L_GOBB");
            return;
        };
        let start = sample(&clip, 0.0);
        let mid = sample(&clip, clip.duration / 2.0);
        let end = sample(&clip, clip.duration);
        assert!(start.pos.length() < 0.05, "starts under the rider: {:?}", start.pos);
        assert!(mid.pos.y < -0.3, "sinks at the middle: {:?}", mid.pos);
        assert!(mid.pos.xz().length() > 0.3, "slides off at the middle: {:?}", mid.pos);
        assert!(end.pos.y > -0.15 && end.pos.y < 0.0, "rests at the end: {:?}", end.pos);
    }

    /// A grab's board clip tilts the board under the rider (the aerial hop
    /// lifts it 0.18 to his feet).
    #[test]
    fn air_clips_lift_and_tilt_the_board() {
        let require = testdata::require_data();
        let (Some(hop), Some(lien)) = (load("ALL_TRK_AERIAL_HOP_UP_SB.ANMX"), load("ALL_AIR_LIEN_1B.ANMX"))
        else {
            testdata::skip_with(require, "no air board clips");
            return;
        };
        assert!(sample(&hop, 0.2).pos.y > 0.15, "hop lifts the board");
        let tilt = sample(&lien, 0.0).rot.angle_between(Quat::IDENTITY).to_degrees();
        assert!(tilt > 30.0, "lien tilts the board: {tilt} deg");
    }
}
