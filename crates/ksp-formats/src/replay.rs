//! `.RPL` — the shipped replay demos, read against their own writer.
//!
//! Three of these ship in `Game/Data/DEMOS`, and the attract mode plays them
//! in rotation. They matter out of proportion to their size: they are the only
//! shipped artefact that records **what the game actually did over time**, so
//! they are ground truth for motion that no amount of reading tuning tables
//! can supply.
//!
//! # The layout is the writer's, not a guess
//!
//! `FUN_004ec220` saves a replay by calling a write primitive
//! `FUN_004a06d0(ptr, size)` field by field, so the file's shape is stated
//! rather than inferred:
//!
//! ```text
//! +0x00  u32      surfer id      <- object +0x08, from game +0x294
//! +0x04  u32      board id       <- object +0x0c, from game +0x28c
//! +0x08  32 bytes the first 32 bytes of the career record
//!                 at 0x6683a8 + level * 0xdc, which begin with its name
//! +0x28  76 bytes object +0x74 .. +0xbf
//! +0x74  u32      frames         <- object +0x4c
//! +0x78  u32      samples        <- object +0x50
//! +0x7c  u32      alt_samples    <- object +0x54
//! +0x80  u32                     <- object +0x10
//! +0x84  frames  * 12  wave track        <- object +0x58
//!        frames  * 12  second track      <- object +0x5c
//!        samples * 80  rider samples     <- object +0x64
//!        [when object +0x48 is set]
//!            frames      * 12  third track   <- object +0x60
//!            alt_samples * 80  alt samples   <- object +0x68
//!        u32 n, n bytes   32-byte text lines
//!        u32 m, m bytes   32-byte text lines
//! ```
//!
//! That arithmetic lands on the **exact byte length** of all three shipped
//! files, with the two trailing text blocks where it says and their lengths
//! both multiples of 32. Nothing is left over and nothing is fitted. The
//! second-player arrays are absent in all three (the flag is clear), so this
//! reader exposes them as empty rather than claiming to have seen them.
//!
//! The loader at `FUN_004b64c0` reads the same header back and confirms it
//! from the other side: it takes the NUL-terminated name at `+0x08` and looks
//! it up in that same 32-entry, `0xdc`-stride career table, then passes
//! `+0x00` to the surfer setter and `+0x04` to the board setter. The ids
//! resolve to real people — `REPLAY4`'s surfer id 3 is row 3 of
//! `SURFERDATA.DAT`, Kelly Slater — which is a third independent agreement.
//!
//! The two text blocks are a build manifest: 32-byte NUL-padded names
//! terminated `\r\n`, the first block all `PLACE HOLDER` and the second a list
//! of board and animation assets. Their lengths differ between files because
//! the build that recorded them had a different manifest, which is why they
//! are read from their own length prefixes and not from a constant.
//!
//! # What playback does with each array
//!
//! The layout above is the writer’s. What each array *means* comes from the
//! playback side, which is separate code and therefore a separate witness.
//! `FUN_004ec5d0(flag, dt)` is the replay tick, dispatching on a state word:
//! record, play, or stop. Playback (`FUN_004ed3e0`) keeps a frame cursor and
//! indexes the two sample arrays as `cursor >> 2` and `cursor >> 3` — which is
//! where the four-frames-per-sample rule comes from. It is a shift in the
//! code, not a ratio fitted to three files.
//!
//! # The wave track
//!
//! The first array holds one 12-byte record per frame: a value and **the same
//! time twice**. The duplication is the file’s, not a misread stride — the two
//! words are bit-identical in every record of every file.
//!
//! Playback interpolates the first float straight into `DAT_00938758`, the
//! engine’s **wave phase accumulator**, the global both surface oscillators
//! and the ripple read. So this array is the wave’s animation phase, sampled
//! every frame because it is the one quantity a replay cannot afford to
//! interpolate. The other two floats go to the wave-clock module at
//! `0x5778a0`/`0x5778c0`.
//!
//! The phase’s **rate** is where this file earns its keep. It eases up from
//! rest over five seconds and then holds dead flat for the remaining 70 to 90.
//! The engine’s own formula for it, read out of `FUN_005beac0`, is
//!
//! ```text
//! building:  v = SpeedZ * p * (1 + ease * (1 - p))
//! standing:  v = SpeedZ
//! closing:   v = SpeedZ * (1 - p)
//! ```
//!
//! with `SpeedZ` and `ease` from `WAVEDATA.DAT`
//! ([`crate::wavedata::SPEED_X_SLOT`], [`crate::wavedata::SPEED_EASE_SLOTS`])
//! and `p` the progress through a five-second phase. Evaluating that against
//! the recorded channel — code constants against data neither produced — gives
//! a **mean error of 0.017 to 0.024** across the whole build, under 0.2% of
//! `SpeedZ`. [`crate::wavemode::WaveVelocity`] is that formula.
//!
//! The sign differs between beaches, which is the shape of a wave that can
//! break either way.
//!
//! The second array is a **packed per-frame record** — partly controller
//! state, partly animation commands, partly event flags. See [`FrameRecord`],
//! which also explains how the split between the two kinds was established.
//!
//! Controller state together with the state it produced is what a differential
//! harness needs, which makes this the most useful array here.
//!
//! # The rider samples
//!
//! One 80-byte record per four frames. Twenty floats, and the grouping is
//! confirmed by the interpolator `FUN_004eb420(a, b, out, t)`: it lerps most
//! of the record componentwise but hands **two four-float groups**, at floats
//! 6 and 10, to a different routine — a slerp, which only makes sense for
//! quaternions. Independently, every one of those groups in every shipped
//! record has norm within `1.2e-6` of 1.
//!
//! | floats | what | how it is known |
//! | --- | --- | --- |
//! | 0..3 | a position | built into a transform with floats 6..10 |
//! | 3..6 | a second position | built into a transform with floats 10..14 |
//! | 6..10 | a unit quaternion | slerped, and unit to 1.2e-6 |
//! | 10..14 | a second unit quaternion | likewise |
//! | 14 | the wave phase rate | equals the track’s derivative, every record |
//! | 15, 16 | two scalars | stored beside float 14 on the player |
//! | 17..20 | a velocity | written to the player’s motion sub-object |
//!
//! `FUN_004eb2f0(player)` is the assignment. It builds a transform from
//! *(position, quaternion, unit scale)* twice — from floats 0 and 6, and from
//! floats 3 and 10 — and sets each on a **different rigged node** of the
//! player. So the two position-and-quaternion pairs are two nodes of one
//! rider, not a point and a surface projection. Floats 14, 15 and 16 go to
//! three adjacent player fields; floats 17..20 to the player’s motion
//! sub-object.
//!
//! That settles what the statistics could not. The two positions keep a
//! constant separation of 0.6192 whose *direction* varies freely — including
//! in both quaternions’ own body frames, so they are not two fixed points on
//! one rigid body, but two independently oriented nodes a fixed distance
//! apart, which is what a surfer and a board are.
//!
//! Float 14 equalling the wave track’s derivative at the matching frame in
//! **100%** of records across all three files is the strongest internal check
//! here: two independently written arrays agreeing.
//!
//! Floats 15 and 16 sit mostly in 0..10 and are uncorrelated with each other
//! and with speed. **Not** attributed beyond where they are stored.
//!
//! At rest the quaternions read `(0.70711, 0, 0.70711, 0)` and `(0, 0, 1, 0)`,
//! clean rotations about one axis if the component order is `(w, x, y, z)`.
//! The unit norm is a measurement; that order is a reading.
//!
//! One detail of playback worth keeping: before interpolating a position it
//! tests whether the two samples differ by more than **10.0** on any axis and,
//! if so, snaps instead. A replay does not smooth across a teleport.
//!
//! # What this does not contain
//!
//! No handling constants. The ceiling that float 14 saturates at is a wave
//! property, and sweeping all eight shipped `.DAT` tables keyed by both surfer
//! id and board id finds no column that reproduces the three demos' values.

use crate::{Error, Result};

/// Bytes before the first array.
pub const BODY: usize = 0x84;

/// Bytes of the career record copied into the header at `+0x08`.
pub const NAME_FIELD: usize = 0x20;

/// Bytes of the opaque block at `+0x28`, written from the object's `+0x74`.
pub const BLOCK: usize = 0x4c;

/// Bytes per wave-track record: a value and the time, twice.
pub const TRACK_RECORD: usize = 12;

/// Bytes per rider sample.
pub const SAMPLE_RECORD: usize = 80;

/// Floats per rider sample.
pub const SAMPLE_FLOATS: usize = SAMPLE_RECORD / 4;

/// Frames per rider sample: `samples == frames.div_ceil(SAMPLE_EVERY)`.
pub const SAMPLE_EVERY: u32 = 4;

/// Bytes per line in the two trailing manifest blocks.
pub const MANIFEST_LINE: usize = 32;

/// The separation between a sample's two positions, in world units.
///
/// Measured: constant to within 0.004 across every record of every shipped
/// file, with the variation confined to moments when the rider is off the
/// surface.
pub const POSITION_SEPARATION: f32 = 0.6192;

/// One frame of the wave track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The wave's position along the beach.
    pub value: f32,
    /// Seconds since the replay began.
    pub time: f32,
}

/// One rider sample: the twenty floats, grouped as far as they are understood.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Floats 0..3.
    pub position: [f32; 3],
    /// Floats 3..6, a constant [`POSITION_SEPARATION`] from `position`, and
    /// the second rigged node's origin.
    pub position_b: [f32; 3],
    /// Floats 6..10, unit to 1.2e-6. Component order is a reading.
    pub rotation: [f32; 4],
    /// Floats 10..14, likewise.
    pub rotation_b: [f32; 4],
    /// Float 14: the wave's phase rate, equal to the track's derivative.
    pub wave_speed: f32,
    /// Floats 15 and 16. Unattributed.
    pub unknown: [f32; 2],
    /// Floats 17..20: the rider's **momentum**, mass times velocity.
    ///
    /// Read from `*(player + 0x374) + 0x6c`, a rigid body whose `+0x00` is its
    /// mass: `FUN_004aefb0` divides this triple by that mass to get a
    /// velocity, which is what makes it momentum rather than velocity.
    ///
    /// In the shipped demos the two are nearly the same thing. Regressing this
    /// triple against a finite difference of the recorded positions gives a
    /// scale of **0.9866 to 1.0199** on `REPLAY8`, the one file whose frame
    /// pacing is clean, so the rider's mass is 1 or very near it. The other
    /// two demos drop frames (1.55 and 1.48 keys per frame), which is why they
    /// give a scale near 0.57 and cannot be used for this.
    ///
    /// Use [`Sample::velocity`] when a velocity is wanted, so the assumption
    /// about mass is in one place.
    pub momentum: [f32; 3],
}

impl Sample {
    /// The rider's velocity, from [`Sample::momentum`] and a mass.
    ///
    /// The mass is a parameter because this crate has not recovered it: the
    /// demos are consistent with 1.0 to about 1.5%, and the field it comes
    /// from on the live player has not been traced to where it is set.
    pub fn velocity(&self, mass: f32) -> [f32; 3] {
        if mass == 0.0 {
            return [0.0; 3];
        }
        [
            self.momentum[0] / mass,
            self.momentum[1] / mass,
            self.momentum[2] / mass,
        ]
    }
}

/// A parsed `.RPL`.
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// Header `+0x00`, the index the surfer setter is called with.
    pub surfer: u32,
    /// Header `+0x04`, likewise for the board.
    pub board: u32,
    /// The career record's name, from the 32 bytes at `+0x08`.
    pub level: String,
    /// The 76 opaque bytes at `+0x28`, unattributed but read as floats because
    /// the recognisable values in them are floats.
    pub block: [f32; BLOCK / 4],
    /// Header `+0x80`. Build-machine residue in every shipped file.
    pub tail_word: u32,
    /// One entry per frame.
    pub track: Vec<Frame>,
    /// The second `frames * 12` array, one record per frame. See
    /// [`FrameRecord`].
    pub input: Vec<FrameRecord>,
    /// One entry per [`SAMPLE_EVERY`] frames.
    pub samples: Vec<Sample>,
    /// The two trailing manifests, as their 32-byte lines with padding
    /// stripped.
    pub manifests: [Vec<String>; 2],
}

impl Replay {
    /// Seconds the replay covers, from the last frame's clock.
    pub fn duration(&self) -> f32 {
        self.track.last().map_or(0.0, |f| f.time)
    }

    /// The rate the wave track settles at: the largest magnitude its
    /// derivative reaches.
    ///
    /// This is the beach's `SpeedZ` ([`crate::wavedata::SPEED_X_SLOT`]), up to
    /// the sign and about 1% of discretisation overshoot.
    pub fn plateau_speed(&self) -> Option<f32> {
        let mut best = None::<f32>;
        for w in self.track.windows(2) {
            let dt = w[1].time - w[0].time;
            if dt <= 0.0 {
                continue;
            }
            let v = (w[1].value - w[0].value) / dt;
            if best.is_none_or(|b| v.abs() > b.abs()) {
                best = Some(v);
            }
        }
        best
    }

    /// The name of an animation clip, by its id.
    ///
    /// **The first manifest is the clip table, in clip-id order.** That was a
    /// guess worth testing and it held: every clip id used by every shipped
    /// demo is in range and resolves to a real surfing animation —
    /// `ALL_BAS_CROUCH`, `ALL_TRK_TUBE_SPITOUT_1`, `ALL_AIR_ROASTBEEF`,
    /// `ALL_AIR_RODEO_1` — 92, 75 and 92 distinct ids, none landing on a
    /// placeholder or off the end.
    ///
    /// That is also an independent check on the field boundary: a wrong mask
    /// for [`FrameRecord::clip_a`] would give ids that resolve to nonsense or
    /// run past the table.
    ///
    /// The names follow a scheme — `ALL_BAS_*` basics, `ALL_TRK_FACE_*` face
    /// tricks, `ALL_TRK_TUBE_*` tube tricks, `ALL_AIR_*` and
    /// `ALL_TRK_AERIAL_*` airs, `ALL_TRN_*` turns, `ALL_TRK_FLOAT_*` floaters
    /// — with `_L_n` and `_R_n` suffixes for left and right variants.
    pub fn clip_name(&self, id: u16) -> Option<&str> {
        let name = self.manifests[0].get(id as usize)?;
        (!name.is_empty() && name != "PLACE HOLDER").then_some(name.as_str())
    }

    /// The clip playing on channel A at `frame`, by name.
    pub fn clip_at(&self, frame: usize) -> Option<&str> {
        self.clip_name(self.input.get(frame)?.clip_a())
    }

    /// The sample covering `frame`, by the writer's four-frames-per-sample
    /// rule.
    pub fn sample_for_frame(&self, frame: usize) -> Option<&Sample> {
        self.samples.get(frame / SAMPLE_EVERY as usize)
    }
}

/// One frame of the packed per-frame record.
///
/// Word 0's low eleven bits are sampled off the player each frame, with the
/// previous frame kept beside the current. The rest is animation commands and
/// event flags.
///
/// What settles the split is a one-line function. `FUN_004eb830` does
/// `word1 &= 0x3e1fc000`, which **keeps** bits 14..20 and 25..29 and
/// **clears** bits 0..13, 21..24, 30 and 31 — and the bits it keeps are
/// exactly the bits the packer `FUN_004eb840` writes, with no overlap and
/// nothing left over. `FUN_004ed290` calls it at frame 0 and again for the
/// next frame after each sample. So the cleared fields are not sampled from
/// anything: they are **accumulated during the frame by whatever performs the
/// event**, and wiped before the next one.
///
/// Three predictions of this map hold in the shipped data, which is what makes
/// it worth exposing rather than merely plausible:
///
/// - word 2 is written by nothing and read by nothing, and is zero in every
///   frame of all three demos;
/// - word 0's top three bits are likewise untouched by both sides, and clear;
/// - the four-bit field never takes the value 3, which is the one value
///   playback has a special case for — so that branch is dead in all three.
///
/// None of this is controller input, as it turns out. The seven-bit field is
/// the rider's **state id** and the four-bit field its sub-state; see
/// [`FrameRecord::state`]. A replay therefore replays the state machine's
/// output rather than the player's hands, which is why it can be played back
/// without re-simulating anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameRecord {
    /// The three words as stored.
    pub words: [u32; 3],
}

impl FrameRecord {
    /// Word 0 bits 0..7: the **rider's state id**, from the player's `+0x2c`
    /// with the previous frame at `+0x30`.
    ///
    /// `FUN_004d48d0(dt)` is the rider state machine: it switches on this
    /// field and copies `+0x2c` to `+0x30` and `+0x34` to `+0x38` as the
    /// previous frame's values. So what the replay records here is the state
    /// machine, not the controller.
    ///
    /// Its arms and assigned states are 1, `0xb`, `0xc`, `0x11`, `0x12`,
    /// `0x25`, `0x4a`, `0x57`, `0x58`, `0x59` and `0x5e`. **`0x11` is the main
    /// riding state** — the arm that calls the integrator and, on entry,
    /// zeroes the body's momentum.
    ///
    /// The demos agree: their most frequent values are 1, 11, 17, 28, 50, 61,
    /// 74 and 79, and the **maximum observed is exactly 87 = `0x57`**, a state
    /// the machine assigns. A seven-bit field also implies every state is
    /// under 128, and the highest in the code is `0x5e` = 94.
    ///
    /// An earlier reading had this as a seven-bit button mask, on the evidence
    /// that each bit toggled independently at a frequency between 0.06 and
    /// 0.75. A **dense enum over 1..94 produces the same statistic**, so that
    /// test could never have told the two apart; only the consumer could.
    pub fn state(&self) -> u8 {
        (self.words[0] & 0x7f) as u8
    }

    /// Word 0 bits 7..11: the sub-state, from the player's `+0x34` with the
    /// previous frame at `+0x38`. The state machine writes `= 2` to it in
    /// several arms. Only 2, 4, 5, 6 and 7 occur in the shipped demos, and
    /// what they mean is not known.
    ///
    /// It is **not** the state that gates the integrator: that gate includes
    /// `0x12` = 18, which does not fit in four bits. The better candidate for
    /// that one is the player's `+0xdb4`, which the state machine tests
    /// against 0, 3, 5, 7, 9, `0xb` and `0xc` — and whose `== 9` comparison is
    /// word 1 bit 27 of this very record.
    pub fn substate(&self) -> u8 {
        ((self.words[0] >> 7) & 0xf) as u8
    }

    /// The highest rider state the machine can produce, `0x5e`.
    pub const MAX_STATE: u8 = 0x5e;

    /// Word 0 bits 11..21: the **clip id for animation channel A**, stored at
    /// the player's `+0x210`.
    ///
    /// `FUN_004ccae0` compares this against the stored id and, on a mismatch,
    /// calls `FUN_004ccc70` to start the clip; on a match it advances the
    /// playing one. Comparing an incoming id against a stored one and starting
    /// a clip on mismatch is what makes this an id and not an axis. Values run
    /// 7 to 711, with 75 to 92 distinct per demo.
    pub fn clip_a(&self) -> u16 {
        ((self.words[0] >> 11) & 0x3ff) as u16
    }

    /// Word 0 bits 21..29: the clip id for channel B, at the player's
    /// `+0x216`, started through `FUN_004ccdf0`. Caps at 102 to 106.
    pub fn clip_b(&self) -> u8 {
        ((self.words[0] >> 21) & 0xff) as u8
    }

    /// Word 1 bits 0..7 and 7..14: the two channels' **blend times in
    /// seconds**, each stored as hundredths.
    ///
    /// They reach `FUN_004ccc70` and `FUN_004ccdf0` as the crossfade argument.
    /// In the shipped demos they run 0 to 0.41 and 0 to 0.30 seconds, which is
    /// what an animation crossfade looks like — independent support for the
    /// reading.
    ///
    /// Both are in the half of word 1 that `FUN_004eb830` clears each frame,
    /// so they are set when a clip starts rather than sampled.
    pub fn blend_seconds(&self) -> [f32; 2] {
        [
            (self.words[1] & 0x7f) as f32 * 0.01,
            ((self.words[1] >> 7) & 0x7f) as f32 * 0.01,
        ]
    }

    /// Word 1 bits 14..21: a field written to the player's `+0x1814`, packed
    /// from the low half of `FUN_004d6170()`. Runs 3 to 127. Unattributed.
    pub fn field_1814(&self) -> u8 {
        ((self.words[1] >> 14) & 0x7f) as u8
    }

    /// Word 1 bits 21 and 22: force each channel to restart its clip rather
    /// than continue it — they suppress `FUN_004ccae0`'s continue branch.
    pub fn force_restart(&self) -> [bool; 2] {
        [self.flag(21), self.flag(22)]
    }

    /// Word 1 bits 23 and 24: a further start flag per channel.
    pub fn start_flags(&self) -> [bool; 2] {
        [self.flag(23), self.flag(24)]
    }

    /// Any single-bit flag of word 1, by its shift.
    ///
    /// Beyond the animation flags above: 25 reaches the player's `+0xd74`, 26
    /// its `+0x454`, 27 is `*(int *)(player + 0xdb4) == 9`, 28 its `+0x1910`
    /// (which also gates the interpolator's snap test), 29 its `+0x15b0`, and
    /// 30 and 31 call `FUN_005b41b0(0)` and `FUN_005bdfd0(1)`.
    ///
    /// In the shipped demos 25, 30 and 31 are always clear and 28 is always
    /// set.
    pub fn flag(&self, shift: u32) -> bool {
        debug_assert!((21..=31).contains(&shift), "word 1 flags are bits 21..=31");
        self.words[1] >> shift & 1 == 1
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

fn need(bytes: &[u8], offset: usize, want: usize, what: &'static str) -> Result<()> {
    if bytes.len() < offset + want {
        return Err(Error::Truncated {
            what,
            offset,
            need: want,
            len: bytes.len(),
        });
    }
    Ok(())
}

/// Read 32-byte manifest lines out of `block`.
fn manifest(block: &[u8]) -> Vec<String> {
    block
        .as_chunks::<MANIFEST_LINE>()
        .0
        .iter()
        .map(|line| {
            let end = line.iter().position(|&b| b == 0).unwrap_or(line.len());
            String::from_utf8_lossy(&line[..end]).into_owned()
        })
        .collect()
}

/// Parse a `.RPL`.
///
/// Strict in the two places the writer is exact: the array sizes must fit, and
/// `samples` must be `frames.div_ceil(4)`. The second condition is not needed
/// to find the arrays, but it is the writer's own invariant, so a file that
/// breaks it is a file this reading does not describe and saying so is more
/// useful than reading it anyway.
pub fn parse(bytes: &[u8]) -> Result<Replay> {
    need(bytes, 0, BODY, "RPL header")?;

    let surfer = u32_at(bytes, 0x00);
    let board = u32_at(bytes, 0x04);

    let name = &bytes[0x08..0x08 + NAME_FIELD];
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    let level = String::from_utf8_lossy(&name[..end]).into_owned();

    let mut block = [0.0f32; BLOCK / 4];
    for (i, slot) in block.iter_mut().enumerate() {
        *slot = f32_at(bytes, 0x28 + i * 4);
    }

    let frames = u32_at(bytes, 0x74);
    let samples = u32_at(bytes, 0x78);
    let alt_samples = u32_at(bytes, 0x7c);
    let tail_word = u32_at(bytes, 0x80);

    if samples != frames.div_ceil(SAMPLE_EVERY) {
        return Err(Error::Grammar {
            detail: format!(
                "RPL: {samples} samples for {frames} frames, the writer makes one every \
                 {SAMPLE_EVERY} frames ({})",
                frames.div_ceil(SAMPLE_EVERY)
            ),
        });
    }

    let frames = frames as usize;
    let n_samples = samples as usize;

    let track_bytes = frames
        .checked_mul(TRACK_RECORD)
        .ok_or_else(|| Error::Grammar {
            detail: "RPL: frame count overflows".to_string(),
        })?;
    let sample_bytes = n_samples
        .checked_mul(SAMPLE_RECORD)
        .ok_or_else(|| Error::Grammar {
            detail: "RPL: sample count overflows".to_string(),
        })?;

    let track_at = BODY;
    let second_at = track_at + track_bytes;
    let samples_at = second_at + track_bytes;
    need(bytes, samples_at, sample_bytes, "RPL rider samples")?;

    let mut track = Vec::with_capacity(frames);
    for i in 0..frames {
        let o = track_at + i * TRACK_RECORD;
        track.push(Frame {
            value: f32_at(bytes, o + 0x00),
            time: f32_at(bytes, o + 0x04),
        });
    }

    let mut input = Vec::with_capacity(frames);
    for i in 0..frames {
        let o = second_at + i * TRACK_RECORD;
        input.push(FrameRecord {
            words: [u32_at(bytes, o), u32_at(bytes, o + 4), u32_at(bytes, o + 8)],
        });
    }

    let mut out_samples = Vec::with_capacity(n_samples);
    for i in 0..n_samples {
        let o = samples_at + i * SAMPLE_RECORD;
        let f = |k: usize| f32_at(bytes, o + k * 4);
        out_samples.push(Sample {
            position: [f(0), f(1), f(2)],
            position_b: [f(3), f(4), f(5)],
            rotation: [f(6), f(7), f(8), f(9)],
            rotation_b: [f(10), f(11), f(12), f(13)],
            wave_speed: f(14),
            unknown: [f(15), f(16)],
            momentum: [f(17), f(18), f(19)],
        });
    }

    // The second player's arrays are written only when the object's flag is
    // set. No shipped demo has them, and the flag is not in the file, so their
    // presence is deduced from whether skipping them lands on a plausible
    // manifest.
    let mut at = samples_at + sample_bytes;
    let alt_bytes = track_bytes + (alt_samples as usize) * SAMPLE_RECORD;
    if !looks_like_manifest(bytes, at) && looks_like_manifest(bytes, at + alt_bytes) {
        at += alt_bytes;
    }

    let mut manifests = [Vec::new(), Vec::new()];
    for slot in &mut manifests {
        need(bytes, at, 4, "RPL manifest length")?;
        let n = u32_at(bytes, at) as usize;
        at += 4;
        need(bytes, at, n, "RPL manifest")?;
        if !n.is_multiple_of(MANIFEST_LINE) {
            return Err(Error::Grammar {
                detail: format!("RPL: manifest of {n} bytes is not whole 32-byte lines"),
            });
        }
        *slot = manifest(&bytes[at..at + n]);
        at += n;
    }

    Ok(Replay {
        surfer,
        board,
        level,
        block,
        tail_word,
        track,
        input,
        samples: out_samples,
        manifests,
    })
}

/// Whether `at` begins a length-prefixed block of whole 32-byte lines that
/// fits the file.
fn looks_like_manifest(bytes: &[u8], at: usize) -> bool {
    if bytes.len() < at + 4 {
        return false;
    }
    let n = u32_at(bytes, at) as usize;
    n > 0 && n.is_multiple_of(MANIFEST_LINE) && bytes.len() >= at + 4 + n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a file the way the writer does, so the test exercises the layout
    /// rather than a transcription of it.
    fn synth(frames: u32, level: &str, speed: f32) -> Vec<u8> {
        let samples = frames.div_ceil(SAMPLE_EVERY);
        let mut v = vec![0u8; BODY];
        v[0x00..0x04].copy_from_slice(&3u32.to_le_bytes());
        v[0x04..0x08].copy_from_slice(&7u32.to_le_bytes());
        v[0x08..0x08 + level.len()].copy_from_slice(level.as_bytes());
        v[0x2c..0x30].copy_from_slice(&5.0f32.to_le_bytes());
        v[0x74..0x78].copy_from_slice(&frames.to_le_bytes());
        v[0x78..0x7c].copy_from_slice(&samples.to_le_bytes());
        v[0x7c..0x80].copy_from_slice(&0u32.to_le_bytes());
        v[0x80..0x84].copy_from_slice(&0xdead_beefu32.to_le_bytes());

        for i in 0..frames {
            let t = i as f32 / 60.0;
            v.extend_from_slice(&(speed * t).to_le_bytes());
            v.extend_from_slice(&t.to_le_bytes());
            v.extend_from_slice(&t.to_le_bytes());
        }
        v.extend(std::iter::repeat_n(0u8, frames as usize * TRACK_RECORD));
        for _ in 0..samples {
            let mut f = [0.0f32; SAMPLE_FLOATS];
            f[1] = POSITION_SEPARATION;
            f[6] = 1.0;
            f[10] = 1.0;
            f[14] = speed;
            for x in f {
                v.extend_from_slice(&x.to_le_bytes());
            }
        }
        for lines in [["PLACE HOLDER"], ["BOARD_000"]] {
            let n = (lines.len() * MANIFEST_LINE) as u32;
            v.extend_from_slice(&n.to_le_bytes());
            for name in lines {
                let mut line = [0u8; MANIFEST_LINE];
                line[..name.len()].copy_from_slice(name.as_bytes());
                line[MANIFEST_LINE - 2] = b'\r';
                line[MANIFEST_LINE - 1] = b'\n';
                v.extend_from_slice(&line);
            }
        }
        v
    }

    #[test]
    fn reads_the_writers_layout() {
        let bytes = synth(40, "Bells", 12.0);
        let r = parse(&bytes).expect("parse");
        assert_eq!(r.surfer, 3);
        assert_eq!(r.board, 7);
        assert_eq!(r.level, "Bells");
        assert_eq!(r.track.len(), 40);
        assert_eq!(r.samples.len(), 10);
        assert_eq!(r.input.len(), 40);
        assert_eq!(r.manifests[0], vec!["PLACE HOLDER".to_string()]);
        assert_eq!(r.manifests[1], vec!["BOARD_000".to_string()]);
        // the 5.0 that sits in the opaque block in all three shipped files
        assert_eq!(r.block[1], 5.0);
        assert_eq!(r.tail_word, 0xdead_beef);
    }

    /// One sample per four frames is the writer's own invariant, so a file
    /// that breaks it is not described by this reading.
    #[test]
    fn a_wrong_sample_count_is_refused() {
        let mut bytes = synth(40, "Bells", 12.0);
        bytes[0x78..0x7c].copy_from_slice(&9u32.to_le_bytes());
        assert!(parse(&bytes).is_err());
    }

    #[test]
    fn the_plateau_is_the_tracks_derivative() {
        let r = parse(&synth(40, "Bells", 12.0)).expect("parse");
        let plateau = r.plateau_speed().expect("plateau");
        assert!((plateau - 12.0).abs() < 0.01, "{plateau}");
        // and float 14 of every sample carries the same number
        for s in &r.samples {
            assert!((s.wave_speed - plateau).abs() < 0.01);
        }
    }

    #[test]
    fn samples_cover_four_frames_each() {
        let r = parse(&synth(40, "Bells", 12.0)).expect("parse");
        for frame in 0..40usize {
            assert!(std::ptr::eq(
                r.sample_for_frame(frame).expect("sample"),
                &r.samples[frame / 4]
            ));
        }
        assert!(r.sample_for_frame(40).is_none());
    }

    #[test]
    fn momentum_becomes_velocity_through_the_mass() {
        let s = Sample {
            position: [0.0; 3],
            position_b: [0.0; 3],
            rotation: [1.0, 0.0, 0.0, 0.0],
            rotation_b: [1.0, 0.0, 0.0, 0.0],
            wave_speed: 12.0,
            unknown: [0.0; 2],
            momentum: [6.0, -3.0, 1.5],
        };
        assert_eq!(s.velocity(1.0), [6.0, -3.0, 1.5]);
        assert_eq!(s.velocity(3.0), [2.0, -1.0, 0.5]);
        // A zero mass is the one case with no sensible answer.
        assert_eq!(s.velocity(0.0), [0.0; 3]);
    }

    /// The field boundaries, checked against words with every field set to a
    /// distinct value, so a transposed shift or mask shows up.
    #[test]
    fn frame_record_fields_sit_where_the_masks_say() {
        let w0 = 0x55 | (0xd << 7) | (0x2a9 << 11) | (0x3c << 21);
        let w1 = 0x19 | (0x23 << 7) | (0x4b << 14) | (1 << 22) | (1 << 26) | (1 << 28);
        let r = FrameRecord {
            words: [w0, w1, 0],
        };
        assert_eq!(r.state(), 0x55);
        assert_eq!(r.substate(), 0xd);
        assert_eq!(r.clip_a(), 0x2a9);
        assert_eq!(r.clip_b(), 0x3c);
        assert_eq!(r.blend_seconds(), [0.25, 0.35]);
        assert_eq!(r.field_1814(), 0x4b);
        assert_eq!(r.force_restart(), [false, true]);
        assert_eq!(r.start_flags(), [false, false]);
        assert!(r.flag(26));
        assert!(r.flag(28));
        assert!(!r.flag(29));
    }

    /// The mask `FUN_004eb830` applies keeps exactly the bits the packer
    /// writes. That is the fact the field split rests on, so it is asserted
    /// rather than left in a comment.
    #[test]
    fn the_reset_mask_keeps_exactly_the_packed_bits() {
        const RESET: u32 = 0x3e1f_c000;
        // kept: 14..=20 and 25..=29
        for bit in (14..=20).chain(25..=29) {
            assert!(RESET >> bit & 1 == 1, "bit {bit} should be kept");
        }
        // cleared: 0..=13, 21..=24, 30, 31
        for bit in (0..=13).chain(21..=24).chain(30..=31) {
            assert!(RESET >> bit & 1 == 0, "bit {bit} should be cleared");
        }
    }

    #[test]
    fn a_truncated_file_is_refused() {
        let bytes = synth(40, "Bells", 12.0);
        assert!(parse(&bytes[..BODY + 16]).is_err());
        assert!(parse(&bytes[..4]).is_err());
    }
}
