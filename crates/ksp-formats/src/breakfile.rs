//! `.BREAK` -- how the wave breaks, as a timeline of weighted dice rolls.
//!
//! `.WAVE` gives one static grid. This gives the motion: a short list of
//! keyframes, each a time and a **probability distribution** over six named
//! break shapes. At the start of a wave the engine rolls once per keyframe to
//! decide which shape that break will use, or whether it happens at all.
//!
//! ## Where the model comes from
//!
//! The parser is `FUN_004ab0f0`, which reads `<name>.break` and dispatches on
//! three keywords -- `spawn`, `event` and `break` -- and prints
//! `Unexpected token "%s"` for anything else. For `break` it reads a name,
//! then a `%f` time, then a `%f` third column which **defaults to 1.0** if
//! the line omits it, and calls `FUN_005bd630`.
//!
//! `FUN_005bd630` stores it:
//!
//! 1. It resolves the name against a six-entry pointer table at
//!    `PTR_DAT_00684318`, giving the index order in [`Mode`]. A name that
//!    matches none of the six makes it **return without recording anything**,
//!    with no warning -- the comparison is exact, so case matters.
//! 2. It finds the keyframe for that time in a list kept sorted by time,
//!    appending a new one if there is none.
//! 3. It **adds** the third column to that keyframe's slot for that mode.
//! 4. Then it clamps the six to total 1.0:
//!
//! ```text
//! fVar5 = weight; for (6 times) fVar5 += keyframe.mode[i];
//! if (1.01 < fVar5)  weight = weight - (fVar5 - 1.0);
//! ```
//!
//! ## The six values are probabilities, and one mode wins
//!
//! `FUN_005bddf0` is what consumes them, once per keyframe:
//!
//! ```text
//! *rng = *rng * 0x41c64e6d + 0x3039;
//! iVar4 = 0; fVar2 = 0.0;
//! do {
//!     fVar2 += *pfVar6;
//!     if ((rng_high & 0x7fff) * 3.051851e-05 < fVar2) break;
//!     iVar4++; pfVar6++;
//! } while (iVar4 < 6);
//! keyframe.field_at_0 = iVar4;
//! ```
//!
//! `3.051851e-05` is `[0x62e364]` = `0x38000100` = f32(1/32767), so that is a
//! uniform value in [0, 1] (the top draw, 32767, gives 1.0) walked
//! against the **cumulative** weights: roulette-wheel sampling. Exactly one
//! mode fires per break, chosen at random with the authored odds, and the
//! index is written into the keyframe's first dword.
//!
//! When the weights total less than one the loop can fall through all six and
//! leave the index at **6**, meaning no mode at all. `FUN_005bd8a0` confirms
//! that reading outright -- it skips keyframes whose index is 6, advancing the
//! cursor until it finds a real one:
//!
//! ```text
//! while (DAT_00684310 == 6) { DAT_00938748 += 8; DAT_00684310 = *DAT_00938748; }
//! ```
//!
//! So a total below one is deliberate. Jaws' second keyframe totals 0.90, and
//! that is a **10% chance the break does not happen**. Of 395 shipped
//! keyframes, 354 total under 1.0 and only 41 are certain to fire.
//!
//! That is also why the clamp exists and why the totals behave: the six are a
//! probability mass, so pulling them back to 1.0 is normalisation. The
//! `.BREAK` files' own comment calls the column a duration, which it is not.
//! This module calls it a weight, because what the arithmetic does with it is
//! sample from it.
//!
//! ## The keyframe record
//!
//! The per-wave record has a stride of `0x10c`, with the keyframe count at
//! `+0x04` and the keyframes from `+0x08`. Each keyframe is 8 dwords: the
//! **chosen mode index**, the time, then the six weights. So a record holds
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
//!   case, so the engine matches none and the file contributes no keyframes.
//!   Those are the only twelve lowercase names in the corpus, and the
//!   consequence is exact: with every weight zero the cumulative sum never
//!   passes the roll, the index lands on 6 every time, and Jefferson Bay's C
//!   wave -- the highest-scoring one -- never breaks.
//! - **`JAWS2_C.BREAK` at time 130** is the one keyframe in the game that
//!   trips the clamp: Tongue 0.10 + Surge 0.70 + Rush 0.30 = 1.10, so the
//!   engine quietly reduces Rush to 0.20.
//! - **The three `Big*` modes are never used.** Zero occurrences across all 95
//!   files, including `JAWSBIG` and `MAVBIG`, which use the plain names. Half
//!   the mode table is dead.
//!
//! ## What is still unknown
//!
//! What the six shapes *do*. The names resolve to indices, the sampling picks
//! one, and `DAT_00684310` holds the winner for the rest of the wave code to
//! read -- but what that code then does to the grid is in the update path,
//! which has not been read. Until it is, nothing here can deform a wave.
//!
//! The unit of `time` is likewise unattributed: the values run from 10 to 165
//! in steps of 5 and hold that range regardless of a wave's physical extent,
//! so they are a position along the ride rather than a distance along the
//! crest. That much was checked and the distance reading ruled out.

use crate::{Error, Result};

/// The six shapes a break samples from, in the index order of the engine's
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

/// A mode's construction-time constants, read out of the shipped image.
///
/// Each mode is a C++ object at a fixed BSS address, so the stores that
/// initialise it are `mov dword [absolute], imm32` with a computable
/// destination, and the values are plain constants in `.data`. The six
/// records sit back to back, 0x38 bytes apart for the four simple modes and
/// 0x68 for the two Tongues, which need more room because Tongue carries a
/// second spline.
///
/// See `docs/text-formats.md` 4c for the full layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModeParams {
    /// The two values the mode's vtable slot 0 samples an engine spline at
    /// when it rebuilds its curve, from `this+0x1b8` and `this+0x1bc`.
    pub sample_at: [f32; 2],
    /// Durations of lifecycle stages 1 to 5.
    ///
    /// The per-frame stage machine `FUN_005bece0` indexes this array **by the
    /// current stage**:
    ///
    /// ```text
    /// dur = params[stage]
    /// if (dur == 0) k = 1.0                              // advance at once
    /// else k = (clock - stage_start[stage]) / dur
    /// ```
    ///
    /// so entry `n` is stage `n`'s length. Stage 0's is omitted here because
    /// the engine overwrites it at install time with the wait until the
    /// scheduled break, making its value in the image a placeholder.
    ///
    /// The last entry is stage 5's, the ease-out. It is 10 for every plain
    /// mode and 12 for every `Big*` one, and an earlier pass recorded it as a
    /// `big_marker` on exactly that basis — a name read off the values rather
    /// than the role. `FUN_005bece0` indexes it like every other duration,
    /// and the look-ahead test at `0x5bee2d` adds `params[5]` to
    /// `stage_start[5]` to get the moment the whole break ends, which only
    /// makes sense for a length.
    pub stage_durations: [f32; 5],
    /// Tongue's two authored column tables, from `this+0x254` and
    /// `this+0x258`, or `None` for the modes that have no second shape.
    ///
    /// Only Tongue and BigTongue carry these, which is why their records are
    /// `0x68` bytes against the simple modes' `0x38`: the two tables are
    /// prepended to the otherwise identical layout.
    ///
    /// Both hold **fractional column positions**, mapped through the
    /// index-to-x spline when the shape is built. The first is the knots and
    /// the second the values, and the second is deliberately **not
    /// monotonic** — its fourth entry drops below its third, so the shape
    /// folds backwards in the middle of the crest. That fold is the tongue.
    pub second_shape: Option<([f32; 6], [f32; 6])>,
    /// The six multipliers at `this+0x1b4` that slot 0 scales its curve by.
    ///
    /// All six modes share the same table, so this is the same array six
    /// times. It is kept per mode because the pointer is per mode, and
    /// nothing guarantees a modified wave would share it.
    pub multipliers: [f32; 6],
}

/// The six multipliers every mode scales its curve by, from `this+0x1b4`.
///
/// Read from each mode's own pointer rather than by assuming a stride, and
/// identical for all six. The repeat at indices 2 and 3 is neither a mistake
/// nor padding. Slot 0 writes both knots and values from this table, which
/// would make the two equal, and then nudges the repeated **knot** up by
/// `delta` before fitting. Equal knots and values would give the identity
/// function; the nudge is what opens a plateau in the curve, and the plateau
/// is the break.
pub const MULTIPLIERS: [f32; 6] = [0.0, 0.25, 0.5, 0.5, 2.75, 3.75];

/// Tongue's intermediate shape folds backwards, and that is deliberate.
#[cfg(test)]
mod second_shape_tests {
    use super::*;

    #[test]
    fn only_the_tongues_have_a_second_shape() {
        for (i, p) in MODE_PARAMS.iter().enumerate() {
            let expect = matches!(i, 4 | 5);
            assert_eq!(
                p.second_shape.is_some(),
                expect,
                "{} second shape",
                MODE_NAMES[i]
            );
        }
    }

    /// The knots are monotonic and span the whole crest; the values fold.
    #[test]
    fn the_second_shape_folds_in_the_middle() {
        for m in [Mode::Tongue, Mode::BigTongue] {
            let (knots, values) = MODE_PARAMS[m as usize].second_shape.expect("tables");
            assert!(
                knots.windows(2).all(|w| w[1] > w[0]),
                "{m:?} knots must be strictly increasing: {knots:?}"
            );
            // Column 0 to 14 is the full range of a 15-column grid, so the
            // shape's domain is exactly the crest and needs no clamp.
            assert_eq!((knots[0], knots[5]), (0.0, 14.0), "{m:?} spans the crest");
            assert_eq!((values[0], values[5]), (0.0, 14.0), "{m:?} ends match");
            // The fold: one value drops below its predecessor.
            let folds: Vec<usize> = (1..6).filter(|&i| values[i] < values[i - 1]).collect();
            assert_eq!(folds, [3], "{m:?} should fold exactly once, at index 3");
        }
    }
}

/// The index slot 0 nudges: the last whose value repeats its predecessor.
pub const NUDGED_KNOT: usize = 3;

/// Every mode's constants, indexed by [`Mode`].
///
/// The zero durations are not padding. A mode's stages carry non-zero length
/// exactly where its vtable slot 1 does something different: Rush and Surge
/// treat stages 2 to 4 alike and are given zero for 3 and 4, while Tongue is
/// the only mode whose code distinguishes all four and the only one given a
/// non-zero duration for each. The dispatch table and this data table
/// corroborate each other.
///
/// Summing a mode's five durations gives the whole break's length: 22.5 units
/// for Rush and Surge, 28 for Tongue. Jaws' keyframes are 20 to 35 units
/// apart, so each break finishes just about as the next is due — which is a
/// structural check on reading these as durations at all.
pub const MODE_PARAMS: [ModeParams; 6] = [
    // Rush
    ModeParams {
        second_shape: None,
        sample_at: [5.0, 10.3],
        stage_durations: [10.0, 2.5, 0.0, 0.0, 10.0],
        multipliers: MULTIPLIERS,
    },
    // BigRush
    ModeParams {
        second_shape: None,
        sample_at: [4.5, 11.0],
        stage_durations: [12.0, 2.5, 0.0, 0.0, 12.0],
        multipliers: MULTIPLIERS,
    },
    // Surge
    ModeParams {
        second_shape: None,
        sample_at: [5.0, 10.3],
        stage_durations: [10.0, 2.5, 0.0, 0.0, 10.0],
        multipliers: MULTIPLIERS,
    },
    // BigSurge
    ModeParams {
        second_shape: None,
        sample_at: [4.5, 11.0],
        stage_durations: [10.0, 2.5, 0.0, 0.0, 12.0],
        multipliers: MULTIPLIERS,
    },
    // Tongue
    ModeParams {
        second_shape: Some((
            [0.0, 7.0, 9.5, 11.0, 12.0, 14.0],
            [0.0, 7.0, 9.5, 5.5, 11.5, 14.0],
        )),
        sample_at: [4.5, 11.0],
        stage_durations: [8.0, 1.0, 8.0, 1.0, 10.0],
        multipliers: MULTIPLIERS,
    },
    // BigTongue
    ModeParams {
        second_shape: Some((
            [0.0, 7.0, 10.0, 11.5, 12.0, 14.0],
            [0.0, 7.0, 10.0, 5.5, 10.5, 14.0],
        )),
        sample_at: [4.7, 11.5],
        stage_durations: [8.0, 1.0, 8.0, 1.0, 12.0],
        multipliers: MULTIPLIERS,
    },
];

/// Keyframes a wave record holds: `(0x10c - 8) / 32`.
pub const MAX_KEYFRAMES: usize = 8;

/// The total the engine pulls the weights back to, and the threshold it uses.
pub const WEIGHT_TOTAL: f32 = 1.0;
const CLAMP_THRESHOLD: f32 = 1.01;

/// The index the sampler lands on when no mode wins, which `FUN_005bd8a0`
/// treats as "skip this break".
pub const NO_MODE: usize = 6;

/// The engine's random generator, as `FUN_005bddf0` steps it.
///
/// A plain linear congruential generator with the constants `rand` has used
/// since V7 Unix. The engine takes bits 16..30 of the state and scales by
/// `[0x62e364]` = `0x38000100` = f32(1/32767) (WAVE_TIMELINE.md section 3,
/// "Rolls"), so a draw is a 15-bit value in [0, 1]: the top draw is 1.0.
///
/// Reproducing it exactly matters: which break a wave uses is one of these
/// draws, so a faithful reimplementation has to roll the same numbers in the
/// same order from the same seed, or it will not replay a recorded ride.
#[derive(Debug, Clone, Copy)]
pub struct Lcg {
    pub state: u32,
}

impl Lcg {
    pub fn new(seed: u32) -> Lcg {
        Lcg { state: seed }
    }

    /// Step the state, then return the draw -- in that order, as the engine
    /// does it.
    pub fn next_unit(&mut self) -> f32 {
        self.state = self.state.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        let bits = (self.state >> 16) & 0x7fff;
        bits as f32 * ROLL_SCALE
    }

    /// The raw 15-bit draw (bits 16..30 of the stepped state).
    pub fn next_draw(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        (self.state >> 16) & 0x7fff
    }
}

/// `[0x62e364]`: the roll scale, f32(1/32767) (`0x38000100`), not 1/32768.
pub const ROLL_SCALE: f32 = f32::from_bits(0x3800_0100);

#[cfg(test)]
mod lcg_scale_tests {
    #[test]
    fn roll_scale_is_the_images_constant() {
        assert_eq!(super::ROLL_SCALE, (1.0f64 / 32767.0) as f32);
    }
}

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

    /// The mode at an index, or `None` for [`NO_MODE`] and beyond.
    pub fn from_index(i: usize) -> Option<Mode> {
        [
            Mode::Rush,
            Mode::BigRush,
            Mode::Surge,
            Mode::BigSurge,
            Mode::Tongue,
            Mode::BigTongue,
        ]
        .get(i)
        .copied()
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
    /// The weights' total: the probability that this break happens at all.
    /// The engine holds it at or below 1.0, and `1.0 - total()` is the chance
    /// the sampler lands on [`NO_MODE`] and the break is skipped.
    pub fn total(&self) -> f32 {
        self.weights.iter().sum()
    }

    /// Roll this keyframe's mode, exactly as `FUN_005bddf0` does.
    ///
    /// `None` is the engine's index 6: every weight lost, so the break is
    /// skipped.
    pub fn sample(&self, rng: &mut Lcg) -> Option<Mode> {
        let roll = rng.next_unit();
        let mut cumulative = 0.0;
        // A do-while in the original: the first weight is added before any
        // test, so an index of 6 means every one of them lost.
        for (i, w) in self.weights.iter().enumerate() {
            cumulative += w;
            if roll < cumulative {
                return Mode::from_index(i);
            }
        }
        None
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

    /// Roll every keyframe, as the engine does once at the start of a wave.
    ///
    /// Returns one choice per keyframe, `None` where the break is skipped.
    /// The engine steps its generator once per keyframe in list order, so
    /// this does too.
    pub fn roll(&self, rng: &mut Lcg) -> Vec<Option<Mode>> {
        self.keyframes.iter().map(|k| k.sample(rng)).collect()
    }

    /// The break in effect at a time, given a set of rolls.
    ///
    /// `FUN_005bd8a0` walks the cursor forward past any keyframe whose roll
    /// came up [`NO_MODE`], so a skipped break leaves the previous one in
    /// place rather than stopping the wave.
    pub fn mode_at(&self, time: f32, rolls: &[Option<Mode>]) -> Option<Mode> {
        let mut current = None;
        for (frame, roll) in self.keyframes.iter().zip(rolls) {
            if frame.time > time {
                break;
            }
            if let Some(mode) = roll {
                current = Some(*mode);
            }
        }
        current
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
    fn a_certain_keyframe_always_picks_a_mode() {
        // Weight 1.0 on one mode: no draw in [0, 1) can lose to it.
        let mut s = BreakScript::default();
        s.add("Surge", 20.0, 1.0).unwrap();
        let mut rng = Lcg::new(1);
        for _ in 0..1000 {
            assert_eq!(s.keyframes[0].sample(&mut rng), Some(Mode::Surge));
        }
    }

    #[test]
    fn an_all_zero_keyframe_never_picks_one() {
        // The JEFFERSONBAY2_C case, once its names are dropped: nothing to
        // win, so the index lands on 6 and the break is skipped.
        let frame = Keyframe {
            time: 10.0,
            weights: [0.0; 6],
        };
        let mut rng = Lcg::new(12345);
        for _ in 0..1000 {
            assert_eq!(frame.sample(&mut rng), None);
        }
    }

    #[test]
    fn sampling_follows_the_authored_odds() {
        // Jaws' first keyframe: Tongue .20, Surge .70, Rush .10, totalling 1.
        let mut s = BreakScript::default();
        s.add("Tongue", 20.0, 0.20).unwrap();
        s.add("Surge", 20.0, 0.70).unwrap();
        s.add("Rush", 20.0, 0.10).unwrap();
        let mut rng = Lcg::new(0x1234_5678);
        let mut hits = [0usize; 7];
        const N: usize = 200_000;
        for _ in 0..N {
            let i = s.keyframes[0]
                .sample(&mut rng)
                .map_or(NO_MODE, |m| m as usize);
            hits[i] += 1;
        }
        // The order the cumulative walk uses is the table's, so Rush is first
        // and takes its 10% from the bottom of the range.
        let frac = |i: usize| hits[i] as f64 / N as f64;
        assert!((frac(Mode::Rush as usize) - 0.10).abs() < 0.01, "{hits:?}");
        assert!((frac(Mode::Surge as usize) - 0.70).abs() < 0.01, "{hits:?}");
        assert!((frac(Mode::Tongue as usize) - 0.20).abs() < 0.01, "{hits:?}");
        // A total of 1.0 fires on every draw but the top one: 32767 scales
        // to r = 1.0 exactly and equality does not win (WAVE_TIMELINE.md
        // section 3), about one draw in 32768.
        assert!(hits[NO_MODE] * 32768 <= 3 * N, "{hits:?}");
    }

    #[test]
    fn a_partial_total_leaves_room_for_no_break() {
        // Jaws' second keyframe totals 0.90, so one break in ten is skipped.
        let mut s = BreakScript::default();
        s.add("Tongue", 40.0, 0.70).unwrap();
        s.add("Surge", 40.0, 0.10).unwrap();
        s.add("Rush", 40.0, 0.10).unwrap();
        assert!((s.keyframes[0].total() - 0.90).abs() < 1e-6);
        let mut rng = Lcg::new(99);
        let mut skipped = 0;
        const N: usize = 200_000;
        for _ in 0..N {
            if s.keyframes[0].sample(&mut rng).is_none() {
                skipped += 1;
            }
        }
        let rate = skipped as f64 / N as f64;
        assert!((rate - 0.10).abs() < 0.01, "skip rate {rate}");
    }

    #[test]
    fn a_skipped_break_leaves_the_previous_one_in_place() {
        // FUN_005bd8a0 walks past a NO_MODE keyframe rather than stopping.
        let mut s = BreakScript::default();
        s.add("Surge", 10.0, 1.0).unwrap();
        s.add("Rush", 20.0, 1.0).unwrap();
        s.add("Tongue", 30.0, 1.0).unwrap();
        let rolls = [Some(Mode::Surge), None, Some(Mode::Tongue)];
        assert_eq!(s.mode_at(5.0, &rolls), None);
        assert_eq!(s.mode_at(10.0, &rolls), Some(Mode::Surge));
        assert_eq!(s.mode_at(25.0, &rolls), Some(Mode::Surge));
        assert_eq!(s.mode_at(30.0, &rolls), Some(Mode::Tongue));
    }

    #[test]
    fn the_generator_matches_the_engines_constants() {
        // seed * 0x41c64e6d + 0x3039, then bits 16..30 times f32(1/32767).
        let mut rng = Lcg::new(1);
        let first = rng.next_unit();
        assert_eq!(rng.state, 1u32.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039));
        assert_eq!(first, ((rng.state >> 16) & 0x7fff) as f32 * ROLL_SCALE);
        // Every draw is a 15-bit fraction of 32767, so inside [0, 1].
        for _ in 0..10_000 {
            let v = rng.next_unit();
            assert!((0.0..=1.0).contains(&v), "draw {v}");
        }
        assert_eq!(32767.0 * ROLL_SCALE, 1.0);
    }
}

#[cfg(test)]
mod mode_param_tests {
    use super::*;

    /// A mode's stage durations are non-zero exactly where its vtable slot 1
    /// does something different. This is the cross-check that makes the
    /// recovered table believable: the stage *dispatch* lives in code at
    /// `0x5c6d50`/`0x5c6be0`/`0x5c7240`, and these durations live in a data
    /// table 2 MB away in the image, yet they agree about which stages exist.
    #[test]
    fn zero_durations_match_the_stages_code_cannot_tell_apart() {
        // Rush and Surge collapse stages 2..4 into one behaviour, so stages 3
        // and 4 are given no time at all.
        for m in [Mode::Rush, Mode::BigRush, Mode::Surge, Mode::BigSurge] {
            let p = MODE_PARAMS[m as usize];
            assert!(p.stage_durations[0] > 0.0, "{m:?} stage 1");
            assert!(p.stage_durations[1] > 0.0, "{m:?} stage 2");
            assert_eq!(p.stage_durations[2], 0.0, "{m:?} stage 3 must be unused");
            assert_eq!(p.stage_durations[3], 0.0, "{m:?} stage 4 must be unused");
            assert!(p.stage_durations[4] > 0.0, "{m:?} stage 5 eases out");
        }
        // Tongue is the only mode whose slot 1 distinguishes all four, and the
        // only one given time for all four.
        for m in [Mode::Tongue, Mode::BigTongue] {
            let p = MODE_PARAMS[m as usize];
            assert!(
                p.stage_durations.iter().all(|&d| d > 0.0),
                "{m:?} needs every stage: {:?}",
                p.stage_durations
            );
        }
    }

    /// Stage 5's duration is the one value that separates each `Big*` mode
    /// from its code-identical twin: 10 for plain, 12 for `Big*`.
    ///
    /// That is a fact about the values, not their role. `FUN_005bece0` indexes
    /// this array by stage like any other duration, which is why it is stored
    /// as one.
    #[test]
    fn stage_five_is_what_separates_the_big_modes() {
        for (i, p) in MODE_PARAMS.iter().enumerate() {
            let expect = if i % 2 == 1 { 12.0 } else { 10.0 };
            assert_eq!(
                p.stage_durations[4], expect,
                "{} stage 5",
                MODE_NAMES[i]
            );
        }
        // The pairing is (0,1), (2,3), (4,5): a Big mode's stage shape always
        // matches its twin's, which is why the vtables can be identical.
        for pair in [(0usize, 1usize), (2, 3), (4, 5)] {
            let (a, b) = (MODE_PARAMS[pair.0], MODE_PARAMS[pair.1]);
            let shape = |d: [f32; 5]| d.map(|v| v > 0.0);
            assert_eq!(
                shape(a.stage_durations),
                shape(b.stage_durations),
                "{} and {} must have the same stage shape",
                MODE_NAMES[pair.0],
                MODE_NAMES[pair.1]
            );
        }
        // A whole break runs 22.5 units for Rush and Surge and 28 for Tongue,
        // against Jaws' keyframe gaps of 20 to 35: each break completes about
        // as the next falls due.
        let total = |m: Mode| MODE_PARAMS[m as usize].stage_durations.iter().sum::<f32>();
        assert_eq!(total(Mode::Rush), 22.5);
        assert_eq!(total(Mode::Surge), 22.5);
        assert_eq!(total(Mode::Tongue), 28.0);
    }

    /// All six modes share one multiplier table, and its repeat is the
    /// feature the curve depends on.
    #[test]
    fn every_mode_shares_one_multiplier_table() {
        for (i, p) in MODE_PARAMS.iter().enumerate() {
            assert_eq!(
                p.multipliers, MULTIPLIERS,
                "{} should share the one table",
                MODE_NAMES[i]
            );
        }
        assert!(
            MULTIPLIERS.windows(2).all(|w| w[1] >= w[0]),
            "multipliers must be monotonic"
        );
        // Exactly one repeat, and it is the knot slot 0 nudges.
        let repeats: Vec<usize> = (1..6)
            .filter(|&i| MULTIPLIERS[i] == MULTIPLIERS[i - 1])
            .collect();
        assert_eq!(repeats, [NUDGED_KNOT], "the one repeated multiplier");
    }
}
