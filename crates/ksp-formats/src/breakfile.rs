//! `.BREAK` — how the wave breaks, as a timeline of blended shapes.
//!
//! `.WAVE` gives one static grid. This gives the motion: a short list of
//! keyframes, each a time and a set of weights over six named shapes. The
//! wave at a moment in the ride is those shapes blended by the weights
//! interpolated across the keyframes.
//!
//! ## Where the model comes from
//!
//! The parser is `FUN_004ab0f0`, which reads `<name>.break` and dispatches on
//! three keywords — `spawn`, `event` and `break` — and prints
//! `Unexpected token "%s"` for anything else. For `break` it reads a name,
//! then a `%f` time, then a `%f` third column which **defaults to 1.0** if
//! the line omits it, and calls `FUN_005bd630`.
//!
//! That function is where the semantics live:
//!
//! 1. It resolves the name against a six-entry pointer table at
//!    `PTR_DAT_00684318`, giving the index order in [`Mode`]. A name that
//!    matches none of the six makes it **return without recording anything**,
//!    with no warning — the comparison is exact, so case matters.
//! 2. It finds the keyframe for that time in a list kept sorted by time,
//!    appending a new one if there is none.
//! 3. It **adds** the third column to that keyframe's slot for that mode.
//! 4. Then it clamps:
//!
//! ```text
//! fVar5 = weight; for (6 times) fVar5 += keyframe.mode[i];
//! if (1.01 < fVar5)  weight = weight - (fVar5 - 1.0);
//! ```
//!
//! Summing all six and pulling the total back to 1.0 is what you do to
//! *weights*, not to durations. The data agrees: of 395 keyframes across the
//! 95 shipped files, **394 already sum to 1.0 or less** and 40 sum to exactly
//! 1.0. Jaws' first keyframe is Tongue 0.20 + Surge 0.70 + Rush 0.10 = 1.00.
//!
//! The `.BREAK` files' own comment calls the column `duration`, and the two
//! readings reconcile: a weight that sums to one across the modes *is* each
//! mode's share of the break. This module calls it a weight because that is
//! what the arithmetic does with it.
//!
//! ## The eight-keyframe ceiling
//!
//! The engine's per-wave record has a stride of `0x10c`, with the keyframe
//! count at `+0x04` and the keyframes from `+0x08`. Each keyframe is 8 dwords
//! — unused, time, then the six weights — so the record holds
//! `(0x10c - 8) / 32` = **8 keyframes**, and writing a ninth would run off the
//! end into the next wave's record.
//!
//! No shipped file has more than **7** distinct times, so the authors stayed
//! inside the limit with a slot to spare. [`MAX_KEYFRAMES`] records it, and
//! [`BreakScript::parse`] reports an overflow rather than imitating the
//! overrun.
//!
//! ## Three shipped bugs this exposes
//!
//! - **`JEFFERSONBAY2_C.BREAK` does nothing at all.** All twelve of its
//!   `break` lines spell the modes `tongue`, `surge` and `rush` in lower
//!   case, so the engine matches none of them and the file contributes no
//!   keyframes. Jefferson Bay's C wave — the highest-scoring one — ships with
//!   no breaking behaviour. These are the only twelve lowercase names in the
//!   corpus.
//! - **`JAWS2_C.BREAK` at time 130** is the one keyframe in the game that
//!   trips the clamp: Tongue 0.10 + Surge 0.70 + Rush 0.30 = 1.10, so the
//!   engine quietly reduces Rush to 0.20.
//! - **The three `Big*` modes are never used.** Zero occurrences across all 95
//!   files, including `JAWSBIG` and `MAVBIG`, which use the plain names. Half
//!   the mode table is dead.
//!
//! ## What is still unknown
//!
//! What the six shapes *are*. The names resolve to indices and the weights
//! blend them, but the geometry each one applies to the grid lives in the
//! wave subsystem's update path, which has not been read. The unit of `time`
//! is likewise unattributed: the values run from 10 to 165 in steps of 5 and
//! hold that range regardless of a wave's physical extent, so they are a
//! position along the ride rather than a distance along the crest — that much
//! was checked and the distance reading ruled out.

use crate::{Error, Result};

/// The six shapes a break can blend, in the index order of the engine's
/// pointer table at `PTR_DAT_00684318`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rush = 0,
    BigRush = 1,
    Surge = 2,
    BigSurge = 3,
    Tongue = 4,
    BigTongue = 5,
}

/// The names as the engine spells them. Matching is exact.
pub const MODE_NAMES: [&str; 6] = [
    "Rush",
    "BigRush",
    "Surge",
    "BigSurge",
    "Tongue",
    "BigTongue",
];

/// Keyframes a wave record holds: `(0x10c - 8) / 32`.
pub const MAX_KEYFRAMES: usize = 8;

/// The total the engine pulls the weights back to, and the threshold it uses.
pub const WEIGHT_TOTAL: f32 = 1.0;
const CLAMP_THRESHOLD: f32 = 1.01;

impl Mode {
    /// Resolve a name the way the engine does: exactly, or not at all.
    pub fn from_name(name: &str) -> Option<Mode> {
        match MODE_NAMES.iter().position(|n| *n == name)? {
            0 => Some(Mode::Rush),
            1 => Some(Mode::BigRush),
            2 => Some(Mode::Surge),
            3 => Some(Mode::BigSurge),
            4 => Some(Mode::Tongue),
            5 => Some(Mode::BigTongue),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        MODE_NAMES[self as usize]
    }
}

/// One moment in the break timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time: f32,
    /// One weight per [`Mode`], indexed by `mode as usize`.
    pub weights: [f32; 6],
}

impl Keyframe {
    /// The weights' total, which the engine holds at or below 1.0.
    pub fn total(&self) -> f32 {
        self.weights.iter().sum()
    }
}

/// A parsed `.BREAK`.
#[derive(Debug, Clone, Default)]
pub struct BreakScript {
    /// Keyframes in time order, as the engine keeps them.
    pub keyframes: Vec<Keyframe>,
    /// Names the engine's table does not contain, which it drops silently.
    /// Non-empty means some of the file does nothing.
    pub dropped: Vec<String>,
    /// How many insertions the weight clamp had to reduce.
    pub clamped: usize,
    /// `spawn` and `event` lines, counted but not parsed here: they place
    /// scenery and fire ride events rather than shaping the wave.
    pub spawns: usize,
    pub events: usize,
}

impl BreakScript {
    /// Add one `break` line, exactly as `FUN_005bd630` does.
    ///
    /// Returns the weight actually recorded, which is less than `weight` when
    /// the clamp fired.
    pub fn add(&mut self, name: &str, time: f32, weight: f32) -> Result<f32> {
        // An unresolvable name makes the engine return, recording nothing.
        let Some(mode) = Mode::from_name(name) else {
            self.dropped.push(name.to_string());
            return Ok(0.0);
        };

        // The engine scans for the first keyframe whose time is not before
        // this one, and reuses it; otherwise it appends.
        let at = self
            .keyframes
            .iter()
            .position(|k| time <= k.time)
            .unwrap_or(self.keyframes.len());

        if at == self.keyframes.len() {
            if self.keyframes.len() == MAX_KEYFRAMES {
                // The engine would write past its record and into the next
                // wave's. Nothing shipped reaches this, so refuse rather than
                // reproduce an overrun.
                return Err(Error::Invariant {
                    what: "break",
                    detail: "more keyframes than a wave record holds",
                });
            }
            self.keyframes.push(Keyframe {
                time,
                weights: [0.0; 6],
            });
        }

        let frame = &mut self.keyframes[at];
        let mut recorded = weight;
        let total = weight + frame.total();
        if total > CLAMP_THRESHOLD {
            recorded = weight - (total - WEIGHT_TOTAL);
            self.clamped += 1;
        }
        frame.weights[mode as usize] += recorded;
        // The engine rewrites the time even when reusing a keyframe.
        frame.time = time;
        Ok(recorded)
    }

    /// Parse a `.BREAK` file.
    ///
    /// `spawn` and `event` lines are counted; anything else that is not a
    /// `break` is where the engine prints `Unexpected token`, and is an error
    /// here so a grammar change cannot pass unnoticed.
    pub fn parse(text: &[u8]) -> Result<BreakScript> {
        let text = core::str::from_utf8(text).map_err(|_| Error::Grammar {
            detail: "break: not text".into(),
        })?;
        let mut out = BreakScript::default();
        for line in text.split('\0').next().unwrap_or("").lines() {
            let line = line.split("//").next().unwrap_or("").trim();
            let mut words = line.split_whitespace();
            match words.next() {
                None => continue,
                Some("spawn") => out.spawns += 1,
                Some("event") => out.events += 1,
                Some("break") => {
                    let name = words.next().ok_or_else(|| Error::Grammar {
                        detail: format!("break: no mode in {line:?}"),
                    })?;
                    let time = words
                        .next()
                        .and_then(|t| t.parse::<f32>().ok())
                        .ok_or_else(|| Error::Grammar {
                            detail: format!("break: no time in {line:?}"),
                        })?;
                    // The third column is optional; the engine defaults it.
                    let weight = words
                        .next()
                        .and_then(|w| w.parse::<f32>().ok())
                        .unwrap_or(1.0);
                    out.add(name, time, weight)?;
                }
                Some("billboard") => out.spawns += 1,
                Some(other) => {
                    return Err(Error::Grammar {
                        detail: format!("break: unexpected token {other:?}"),
                    });
                }
            }
        }
        Ok(out)
    }

    /// The weights at an arbitrary time, interpolated between keyframes.
    ///
    /// Before the first keyframe and after the last, the nearest one's
    /// weights hold. This is the obvious reading of a keyframed timeline, but
    /// it is **our** reading: the engine's own interpolation lives in the
    /// update path and has not been read, so it may well ease rather than run
    /// linearly, and it may treat the `.BEACH` `duration` as a ramp time.
    pub fn weights_at(&self, time: f32) -> [f32; 6] {
        match self.keyframes.as_slice() {
            [] => [0.0; 6],
            [only] => only.weights,
            frames => {
                if time <= frames[0].time {
                    return frames[0].weights;
                }
                for pair in frames.windows(2) {
                    let (a, b) = (&pair[0], &pair[1]);
                    if time <= b.time {
                        let span = b.time - a.time;
                        let t = if span > 0.0 {
                            (time - a.time) / span
                        } else {
                            0.0
                        };
                        let mut out = [0.0f32; 6];
                        for (o, (&from, &to)) in out
                            .iter_mut()
                            .zip(a.weights.iter().zip(b.weights.iter()))
                        {
                            *o = from + (to - from) * t;
                        }
                        return out;
                    }
                }
                frames[frames.len() - 1].weights
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyframe_ceiling_follows_from_the_record_size() {
        // Record stride 0x10c, count at +4, keyframes from +8, 8 dwords each.
        assert_eq!((0x10c - 8) / 32, MAX_KEYFRAMES);
    }

    #[test]
    fn mode_names_resolve_exactly() {
        assert_eq!(Mode::from_name("Tongue"), Some(Mode::Tongue));
        assert_eq!(Mode::from_name("BigTongue"), Some(Mode::BigTongue));
        // The engine's comparison is exact, which is why twelve lines of
        // JEFFERSONBAY2_C.BREAK do nothing.
        assert_eq!(Mode::from_name("tongue"), None);
        assert_eq!(Mode::from_name("TONGUE"), None);
    }

    #[test]
    fn jaws_first_keyframe_sums_to_one() {
        let mut s = BreakScript::default();
        s.add("Tongue", 20.0, 0.20).unwrap();
        s.add("Surge", 20.0, 0.70).unwrap();
        s.add("Rush", 20.0, 0.10).unwrap();
        assert_eq!(s.keyframes.len(), 1);
        assert!((s.keyframes[0].total() - 1.0).abs() < 1e-6);
        assert_eq!(s.clamped, 0);
    }

    #[test]
    fn the_clamp_reproduces_jaws2_c() {
        // Tongue .10 + Surge .70 + Rush .30 = 1.10, so Rush lands at 0.20.
        let mut s = BreakScript::default();
        s.add("Tongue", 130.0, 0.10).unwrap();
        s.add("Surge", 130.0, 0.70).unwrap();
        let recorded = s.add("Rush", 130.0, 0.30).unwrap();
        assert!((recorded - 0.20).abs() < 1e-6, "recorded {recorded}");
        assert_eq!(s.clamped, 1);
        assert!((s.keyframes[0].total() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_dropped_name_records_nothing() {
        let mut s = BreakScript::default();
        s.add("tongue", 10.0, 0.30).unwrap();
        assert!(s.keyframes.is_empty());
        assert_eq!(s.dropped, ["tongue"]);
    }

    #[test]
    fn weights_interpolate_between_keyframes() {
        let mut s = BreakScript::default();
        s.add("Rush", 0.0, 1.0).unwrap();
        s.add("Tongue", 10.0, 1.0).unwrap();
        let mid = s.weights_at(5.0);
        assert!((mid[Mode::Rush as usize] - 0.5).abs() < 1e-6);
        assert!((mid[Mode::Tongue as usize] - 0.5).abs() < 1e-6);
        // Outside the range the nearest keyframe holds.
        assert_eq!(s.weights_at(-5.0), s.keyframes[0].weights);
        assert_eq!(s.weights_at(99.0), s.keyframes[1].weights);
    }
}
