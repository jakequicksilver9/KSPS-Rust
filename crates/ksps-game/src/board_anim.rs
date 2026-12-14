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

use crate::anim;
use crate::engine_res::Engine;
use crate::viewer_types::AssetIndex;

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

/// The `BOARD` bone at clip time `t` (held at the ends), composed under its
/// parents (`MAIN`); the identity for a clip with no such bone.
///
/// The flips' board clips (`ALL_AIR_FLIP_B_1B`, `_F_1B`, `_L_1_B`,
/// `_R_1_B`) turn `MAIN`, the parent, through 180 degrees at the middle
/// and hold `BOARD` still; every other board clip read so far holds `MAIN`
/// at the identity and moves `BOARD`. Sampling `BOARD` alone left the board
/// rigid through the flips.
pub fn sample(clip: &anmx::Animation, t: f32) -> BoardPose {
    let mut pose = BoardPose::default();
    let Some(board) = clip.nodes.iter().position(|n| n.name.eq_ignore_ascii_case("BOARD")) else { return pose };
    let t = t.clamp(0.0, clip.duration.max(0.0));
    let parent = |i: usize| clip.nodes.iter().position(|n| clip.children(n).contains(&i));
    // Child to root; a malformed tree cannot loop.
    let mut chain = vec![board];
    while let Some(p) = chain.last().and_then(|&i| parent(i)) {
        if chain.contains(&p) {
            break;
        }
        chain.push(p);
    }
    for &i in &chain {
        let (pos, rot) = local(clip, i, t);
        // The parent over the pose so far: p' = pos + rot * p.
        pose.pos = pos + rot * pose.pos;
        pose.rot = rot * pose.rot;
    }
    pose
}

/// A node's own position and rotation at `t` (the identity where it has no
/// such stream).
fn local(clip: &anmx::Animation, i: usize, t: f32) -> (Vec3, Quat) {
    let (mut pos, mut rot) = (Vec3::ZERO, Quat::IDENTITY);
    let Some(track) = clip.nodes.get(i).and_then(|n| n.track.as_ref()) else { return (pos, rot) };
    if let Some(anmx::Value::Position(p)) = track.stream(anmx::Channel::Position).and_then(|s| s.sample(t)) {
        pos = Vec3::from(p);
    }
    if let Some(anmx::Value::Rotation(q)) = track.stream(anmx::Channel::Rotation).and_then(|s| s.sample(t)) {
        rot = anim::quat(q);
    }
    (pos, rot)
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
        let (_, board) = crate::ride::clip_names(&ksps_formats::install::DirInstall::new(&game.join("Game/Data")));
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
        let mut index = crate::textures::TextureIndex::build(
            &(std::sync::Arc::new(crate::data::DirData::new(&root)) as std::sync::Arc<dyn crate::data::GameData>),
            "SYSTEM.ST2",
        );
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

    /// The flips' board clips turn the board over at the middle and back
    /// at the end; the turn is on `MAIN`, `BOARD`'s parent. (The back flip
    /// row plays clip2 15, `ALL_AIR_FLIP_B_1B`, in the L1 air trials.)
    #[test]
    fn flip_board_clips_turn_the_board_over() {
        let require = testdata::require_data();
        for file in ["ALL_AIR_FLIP_B_1B.ANMX", "ALL_AIR_FLIP_F_1B.ANMX", "ALL_AIR_FLIP_L_1_B.ANMX", "ALL_AIR_FLIP_R_1_B.ANMX"] {
            let Some(clip) = load(file) else {
                testdata::skip_with(require, &format!("no {file}"));
                return;
            };
            let deg = |t: f32| sample(&clip, t).rot.angle_between(Quat::IDENTITY).to_degrees();
            assert!(deg(0.0) < 1.0, "{file}: starts level");
            let mid = deg(clip.duration / 2.0);
            assert!(mid > 170.0, "{file}: over at the middle: {mid} deg");
            assert!(deg(clip.duration) < 1.0, "{file}: level at the end");
        }
    }
}
