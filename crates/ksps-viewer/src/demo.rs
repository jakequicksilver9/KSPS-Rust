//! Playing a shipped `.RPL` demo.
//!
//! The viewer's board moves under handling constants this project invented,
//! because the real ones are not recovered yet. The demos are the opposite:
//! three recordings of what the original game actually did, on wave data the
//! viewer already loads. Playing one puts a real ride on screen with nothing
//! invented, and gives the eventual reimplementation something to be wrong
//! against.
//!
//! Two things are driven from the file:
//!
//! - the **wave's phase**, from the per-frame track, so the water is in
//!   exactly the state it was in when the ride was recorded rather than in
//!   whatever state the viewer's own clock would produce;
//! - the **board's transform**, from the rider samples, interpolated the way
//!   the engine interpolates them.
//!
//! The engine's own interpolator (`FUN_004eb420`) lerps the positions, slerps
//! the two quaternions, and — before lerping a position — checks whether the
//! two samples differ by more than 10 units on any axis and snaps instead.
//! That teleport test is reproduced, because a replay that smooths across a
//! wipeout respawn would look wrong in a way that is easy to mistake for a
//! physics error.
//!
//! # Coordinates and conventions
//!
//! The **positions are in the same space as the `.WAVE` grid**, which is why
//! this works at all. Bells' recording runs x 21.8..99.7 and z -49.8..-21.1,
//! inside that grid's x -36.4..140.5 and z -55.7..2.9; the y reaches 11.6
//! against a wave 4.8 high, which is a rider in the air.
//!
//! The quaternions are **`(w, x, y, z)`**, and the engine applies them as
//! **matrix rows**. Both come from the code rather than from the data:
//! `FUN_0049ee20` builds a 4x4 from a quaternion and reproduces the standard
//! rotation matrix in all nine entries under that component order, with every
//! off-diagonal sign matching; and `FUN_00599f50`'s multiply computes
//! `v' = v . M`, the row-vector convention, with the translation in the last
//! row. So a node's local axes are the matrix's **rows**, which under the
//! usual column-vector formula is the **conjugate** rotation. That is what
//! [`rotation`] applies.
//!
//! The data agrees, and it is a good check because the convention was decided
//! without it. Taking each node's axes as rows rather than columns and scoring
//! them against the recorded velocity direction lifts the best mean alignment
//! from 0.08 to **0.44**, and — the part that matters — makes the answer the
//! same in all three demos instead of a different axis in each: **node A's
//! local -X and node B's local +Z are the direction of travel**, with
//! identical scores, so the two nodes differ by a fixed quarter turn.
//!
//! It is 0.44 and not 1.0 because a surfer carving across a wave genuinely
//! does not point along their velocity. A board slides.
//!
//! # The two nodes
//!
//! What they are is **not** settled. The offset between them has a constant
//! length of 0.6192 whose direction is free in the world frame and in both
//! body frames, so they are not rigidly attached to each other, and 0.6192 is
//! **not a constant anywhere in the executable** — a sweep of every float in
//! `.rdata` and `.data` finds no match within 2e-4.
//!
//! That fits them being two bones of one rigged character, with the offset
//! living in the model data as a rest-pose translation, which no quaternion in
//! the snapshot would describe. The project already knows `BOARD` at
//! `0x65df04` is a **bone name**, so the board is rigged to the surfer rather
//! than being a separate object. Neither field's assignment has been found, so
//! that remains a hypothesis.

use bevy::prelude::*;
use ksps_formats::replay::{self, Replay};

/// A loaded demo and where it is up to.
#[derive(Resource)]
pub struct Demo {
    pub replay: Replay,
    /// Which file it came from, for the overlay.
    pub name: String,
    /// Seconds into the recording.
    pub clock: f32,
    /// Whether the recording is driving the board.
    ///
    /// Off by default. While it is on the board's transform comes from the
    /// recorded samples, so anything the player does is computed and then
    /// overwritten — which reads as dead controls rather than as a demo.
    pub playing: bool,
}

/// The jump that makes the engine snap rather than interpolate, in world
/// units on any one axis.
pub const TELEPORT: f32 = 10.0;

impl Demo {
    pub fn new(name: String, replay: Replay) -> Demo {
        // `KSPS_DEMO_START=<seconds>` starts playback that far into the
        // recording, for capturing a chosen stretch of it. Only the demo's
        // own clock moves: the wave timeline starts at 0 as always.
        let start = crate::dev_env::var("KSPS_DEMO_START")
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|s| s.is_finite())
            .map_or(0.0, |s| s.clamp(0.0, replay.duration().max(0.0)));
        if start > 0.0 {
            info!("demo {name}: KSPS_DEMO_START, playback starts {start:.2} s in");
        }
        Demo {
            replay,
            name,
            clock: start,
            // Paused by default so the board is the player's on launch.
            // `KSPS_DEMO=1` starts it playing, which is how a capture gets to
            // see the recording without a keypress.
            playing: crate::dev_env::var_os("KSPS_DEMO").is_some(),
        }
    }

    /// Seconds the recording covers.
    pub fn duration(&self) -> f32 {
        self.replay.duration()
    }

    /// Advance, looping at the end so a demo can be watched without
    /// restarting the viewer.
    pub fn advance(&mut self, dt: f32) {
        if !self.playing {
            return;
        }
        self.clock += dt;
        let end = self.duration();
        if end > 0.0 && self.clock > end {
            self.clock = 0.0;
        }
    }

    /// The frame index the clock is in, and how far through it.
    ///
    /// The track carries its own timestamps, which are *not* a uniform 1/60 —
    /// two of the three demos drop frames — so this searches the recorded
    /// times rather than dividing by a nominal step.
    fn frame_at(&self, t: f32) -> (usize, f32) {
        let track = &self.replay.track;
        if track.len() < 2 {
            return (0, 0.0);
        }
        let i = track.partition_point(|f| f.time <= t).saturating_sub(1);
        let i = i.min(track.len() - 2);
        let span = track[i + 1].time - track[i].time;
        let frac = if span > 0.0 {
            ((t - track[i].time) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (i, frac)
    }

    /// The wave's phase accumulator at the current clock, interpolated the way
    /// playback does: a plain lerp into `DAT_00938758`.
    pub fn phase(&self) -> f32 {
        let (i, frac) = self.frame_at(self.clock);
        let track = &self.replay.track;
        if track.len() < 2 {
            return 0.0;
        }
        track[i].value + (track[i + 1].value - track[i].value) * frac
    }

    /// The rider's velocity at the current clock.
    ///
    /// The file stores momentum, and the rider's mass is 1.0 exactly
    /// (`FUN_004adb50` stores `0x3f800000` into the body), so the two are the
    /// same numbers. Taken through [`ksps_formats::rider::MASS`] anyway, so the
    /// assumption is in one place.
    ///
    /// Worth having separately from the orientation: the recorded quaternions'
    /// component order is **not settled** (see the module docs), while the
    /// velocity needs no convention at all. Anything that only wants to know
    /// which way the rider is going should use this.
    #[allow(dead_code)] // the chase camera no longer reads it
    pub fn velocity(&self) -> Option<Vec3> {
        let (frame, _) = self.frame_at(self.clock);
        let i = frame / replay::SAMPLE_EVERY as usize;
        let s = self.replay.samples.get(i)?;
        Some(Vec3::from(s.velocity(ksps_formats::rider::MASS)))
    }

    /// The animation clip playing right now, by name.
    ///
    /// The recording carries a clip id per frame and its own first manifest is
    /// the clip table, so a demo can say what trick the surfer is doing:
    /// `ALL_TRK_TUBE_SPITOUT_1`, `ALL_AIR_ROASTBEEF`, and so on. Clips
    /// prefixed with a surfer's initials rather than `ALL_` are that surfer's
    /// own.
    pub fn clip(&self) -> Option<&str> {
        let (i, _) = self.frame_at(self.clock);
        self.replay.clip_at(i)
    }

    /// The rider's state id at the current clock, for the overlay.
    pub fn state(&self) -> u8 {
        let (i, _) = self.frame_at(self.clock);
        self.replay.input.get(i).map_or(0, |r| r.state())
    }

    /// The two rigged nodes' transforms at the current clock, as
    /// `(surfer, board)`.
    ///
    /// Samples are one per four frames, so the fraction spans four frames
    /// rather than one.
    pub fn nodes(&self) -> Option<(Transform, Transform)> {
        let (frame, frac) = self.frame_at(self.clock);
        let step = replay::SAMPLE_EVERY as usize;
        let i = frame / step;
        let within = (frame % step) as f32 + frac;
        let t = (within / step as f32).clamp(0.0, 1.0);
        let a = self.replay.samples.get(i)?;
        let b = self.replay.samples.get(i + 1).unwrap_or(a);
        Some((
            node(a.position, a.rotation, b.position, b.rotation, t),
            node(a.position_b, a.rotation_b, b.position_b, b.rotation_b, t),
        ))
    }

}

/// A recorded quaternion as a Bevy rotation.
///
/// Two conversions at once. The file stores `(w, x, y, z)` and Bevy wants
/// `(x, y, z, w)`; and the engine's local axes are its matrix's *rows*, so
/// under Bevy's column-vector convention the rotation to apply is the
/// **conjugate**. See the module docs for how both were established.
pub fn rotation(q: [f32; 4]) -> Quat {
    Quat::from_xyzw(-q[1], -q[2], -q[3], q[0])
}

/// Interpolate one rigged node, with the engine's teleport test.
fn node(pa: [f32; 3], qa: [f32; 4], pb: [f32; 3], qb: [f32; 4], t: f32) -> Transform {
    let a = Vec3::from(pa);
    let b = Vec3::from(pb);
    // `FUN_004eb420` tests each axis separately, so a jump on one axis snaps
    // the whole position.
    let jumped = (0..3).any(|k| (pa[k] - pb[k]).abs() > TELEPORT);
    let translation = if jumped { a } else { a.lerp(b, t) };
    let qa = rotation(qa);
    let qb = rotation(qb);
    let rotation = if jumped { qa } else { qa.slerp(qb, t) };
    Transform {
        translation,
        rotation,
        scale: Vec3::ONE,
    }
}

/// Load the demo recorded on a given beach, if one was.
///
/// The demo's level field is a **career display name**, not a beach stem —
/// "Mundaka Cloudy" is the beach `MUNDAKA2` — so the match goes through
/// `CAREERDATA.DAT` the way the engine's own loader does. Matching stems by
/// prefix picks `MUNDAKA` for "Mundaka Cloudy", which is a different wave.
pub fn load_for(root: &std::path::Path, beach_stem: &str) -> Option<Demo> {
    let career = career_names(root);
    let dir = root.join("DEMOS");
    let mut paths: Vec<std::path::PathBuf> = crate::data::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
        .collect();
    paths.sort();

    // The caller hands over the .BEACH entry's name, which carries a path and
    // an extension; the career table holds a bare id.
    let wanted = beach_stem
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(beach_stem)
        .trim_end_matches(".BEACH")
        .trim_end_matches(".beach")
        .to_ascii_uppercase()
        .replace(' ', "");
    for path in paths {
        let Ok(bytes) = crate::data::read(&path) else {
            continue;
        };
        let Ok(replay) = replay::parse(&bytes) else {
            continue;
        };
        let id = career
            .iter()
            .find(|(display, _)| display.eq_ignore_ascii_case(&replay.level))
            .map(|(_, id)| id.to_ascii_uppercase().replace(' ', ""));
        if id.as_deref() != Some(wanted.as_str()) {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        info!(
            "demo {name}: {} on {}, {:.0} s, surfer {} board {}",
            replay.level,
            wanted,
            replay.duration(),
            replay.surfer,
            replay.board
        );
        return Some(Demo::new(name, replay));
    }
    None
}

/// `(display name, beach id)` from `CAREERDATA.DAT`.
fn career_names(root: &std::path::Path) -> Vec<(String, String)> {
    use ksps_formats::st2;

    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = crate::data::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if crate::data::is_dir(&p) {
                stack.push(p);
                continue;
            }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                continue;
            }
            let Ok(bytes) = crate::data::read(&p) else { continue };
            let Ok(stash) = st2::Stash::parse(&bytes) else {
                continue;
            };
            for entry in &stash.entries {
                if !entry
                    .name()
                    .is_ok_and(|n| n.to_ascii_uppercase().ends_with("CAREERDATA.DAT"))
                {
                    continue;
                }
                let Ok(text) = stash.payload(entry) else {
                    continue;
                };
                let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
                for line in String::from_utf8_lossy(&text[..end]).lines() {
                    let cells: Vec<&str> = line.split(',').map(str::trim).collect();
                    if cells.len() > 2 && !cells[0].is_empty() {
                        out.push((cells[1].to_string(), cells[0].to_string()));
                    }
                }
                return out;
            }
        }
    }
    out
}
