//! `WAVEDATA.DAT` — the per-beach wave parameter block.
//!
//! The `.BEACH` table's `wavedata` column names a line in this one global
//! file, which lives in `SYSTEM.ST2`. Where `.WAVE` is the wave's *shape*,
//! this is everything else about it, and it is the largest single table of
//! tuning values the game ships.
//!
//! The loader is `FUN_005c2850`, and it is about as simple as a loader gets:
//!
//! ```text
//! read "wavedata.dat"
//! cursor = 0x92c6c8
//! do {
//!     sscanf(line, "%[^,], %f, %f, ... ", cursor + 0x00, cursor + 0x20, ...)
//!     line = strchr(line, '\n') + 1
//!     cursor += 0x248
//! } while (cursor < 0x930fc0)
//! ```
//!
//! Three numbers in that loop pin the format down with nothing left to guess:
//!
//! - The stride is `0x248`. A `0x20`-byte name buffer plus 138 four-byte
//!   values is `0x20 + 0x228 = 0x248` exactly, so the record is entirely
//!   accounted for.
//! - `(0x930fc0 - 0x92c908) / 0x248` is exactly 31, so the table holds
//!   **31 records** — and the shipped file has exactly 31 lines.
//! - The format string at `0x684cb8` has exactly **139 conversions**, and the
//!   shipped lines have exactly 139 fields.
//!
//! ## The conversions are not all floats
//!
//! The format string reads most values with `%f`, but seven with `%x` and
//! three with `%d`, which write integers into those same four-byte slots. The
//! file agrees exactly: the columns holding `0x`-prefixed literals are
//! **precisely** the seven the format string reads with `%x`, with no
//! misalignment anywhere. [`Record::values`] therefore keeps each slot as the
//! kind the engine read it as, rather than pretending the record is 138
//! floats.
//!
//! Slot numbers here and in the constants below are **value indices**: slot 0
//! is the first number after the name, so it is one less than the field's
//! column in the file.
//!
//! The seven `%x` slots form three `colour, 0, colour` triples (31/32/33,
//! 61/62/63, 91/92/93) whose alpha bytes take 0x00, 0x20, 0x40, 0x7f and
//! 0x80 — so alpha carries meaning. They are hand-authored: the same file
//! mixes `0x00D2E3F8` and `0x00a0a8a0`.
//!
//! ## Structure recovered from the shape of the data
//!
//! Across the 25 real beaches (the file also ships six developer entries
//! named `test_big_wave`, `test_buoy`, `test_icon`, `test_moving_wave`,
//! `test_no_tube` and `test_small_wave`, and the binary has a `Test Big Wave`
//! debug-menu string to reach them), 32 of the 138 values are zero in every
//! beach, 26 are constant and non-zero, and 80 vary.
//!
//! Those constants fall into a pattern. Slots 52, 56 and 60 are constant at
//! 15, 1 and 1, and so are 82, 86 and 90 — exactly 30 later. The second
//! colour triple is 30 after the first. Comparing the two spans slot by slot,
//! **25 of 30 agree on both conversion type and shape** (zero / constant /
//! varying), including the colour triple's position and a nine-slot zero tail.
//! The five that differ are all at the trailing edge, where the shared
//! structure runs out.
//!
//! So the record contains two parallel 30-slot sub-blocks at 52 and 82, each
//! laid out as a constant, three varying values, a constant, three more
//! varying, a constant, a colour triple, a few varying values, and a run of
//! zeros. That shape — counts, sizes, lifetimes and a colour ramp — is what a
//! particle emitter's parameters look like, and the wave has visible spray off
//! the lip and off the board. They are exposed as [`SUB_BLOCKS`].
//!
//! **Correction** (VISUALS.md section 1.1, read in the binary): there are
//! **three** such blocks, not two, and they are particle emitter types, not
//! just shaped like them. `FUN_005b20f0` copies slots 22..51, 52..81 and
//! 82..111 of the level's record into the particle type rows 0, 1 and 2 at
//! `0x94e6c0 + 0x80 * type` (slot 22 = `0x92c740` -> `0x94e6c0`), then sets
//! each row's blend (`+0x78`) and flags (`+0x7c`); type 3 is a copy of
//! type 2. The first block's colour triple is the one at 31/32/33, nine
//! slots in, as in the other two. See [`PARTICLE_BLOCKS`]; the field map of
//! a type row is VISUALS.md section 1.1.
//!
//! ## What is not known
//!
//! What most individual slots *mean*. The loader reads all 138 positionally
//! and never names one, so attributing them needs either the readers in the
//! wave subsystem (`0x5bb1e0`..`0x5c70a0`) or a recording of the engine's own
//! behaviour to compare against.
//!
//! Ten are attributed so far. The four oscillator slots ([`OSC_SLOTS`]) came
//! from the surface evaluator. Slots 2, 3, 6, 7, 8 and 9 are the wave's
//! velocity and its ease ([`SPEED_X_SLOT`], [`SPEED_Z_SLOT`],
//! [`SPEED_EASE_SLOTS`], [`SPEED_SCALE_SLOTS`]) — two of them carry labels the
//! game's own debug menu supplies — and slots 4 and 5 duplicate two of those
//! ([`SPEED_DUPLICATE_SLOTS`]). Every other slot is exposed exactly and typed
//! correctly, with nothing claimed about it.

use crate::{Error, Result};

/// Bytes per record in the engine's table.
pub const RECORD_SIZE: usize = 0x248;

/// Bytes of the record given to the name.
pub const NAME_SIZE: usize = 0x20;

/// Values after the name, as the format string counts them.
pub const VALUES: usize = 138;

/// Records the table holds, from the loader's loop bound.
pub const RECORDS: usize = 31;

/// The two parallel 30-slot sub-blocks, as half-open value ranges. The
/// last two of [`PARTICLE_BLOCKS`], which supersedes this.
pub const SUB_BLOCKS: [(usize, usize); 2] = [(52, 82), (82, 112)];

/// The particle emitter types 0, 1 and 2 as half-open value ranges:
/// `FUN_005b20f0` copies each 30-slot block, in order, into the type row
/// `0x94e6c0 + 0x80 * type` (row `+0x00..+0x74`; VISUALS.md section 1.1).
pub const PARTICLE_BLOCKS: [(usize, usize); 3] = [(22, 52), (52, 82), (82, 112)];

/// Value slots the format string reads with `%x`.
/// The four slots driving the wave surface's two oscillators.
///
/// `FUN_005be520` applies a multiplicative `scale` and an additive `offset` to
/// the surface it evaluates, and the two helpers that produce them each read a
/// **pair** of fields — a rate inside the sine's argument and an amplitude
/// multiplying its output:
///
/// ```text
/// FUN_005be820:  scale  = SINE[(phase/TAU * rate * 1000) % 1000] * amp + 1.0
/// FUN_005be8f0:  offset = SINE[(phase/TAU * rate * 1000) % 1000] * amp
/// ```
///
/// The `+ 1.0` on one and not the other is exactly right for a multiplicative
/// against an additive term: the scale oscillates about unity, the offset
/// about zero. (`phase` is `rw_phase` plus the query x; WAVE_QUERY.md.)
///
/// Locating these needed the record base, which is easy to get wrong.
/// `FUN_005c2850`'s cursor starts at `0x92c908` and steps `0x248` while below
/// `0x930fc0`, but that cursor points *past* each record: the name buffer is
/// at `cursor - 0x240` and the first float at `cursor - 0x220`. So record 0
/// begins at `0x92c6c8`, slot 0 sits at `0x92c6e8`, and a displayed address
/// converts as `slot = (addr - 0x92c6e8) / 4`. Treating the cursor as the base
/// makes every field offset come out negative.
pub const OSC_SLOTS: OscillatorSlots = OscillatorSlots {
    offset_amp: 10,
    offset_rate: 11,
    scale_amp: 12,
    scale_rate: 13,
};

/// Slot numbers for the surface oscillators. See [`OSC_SLOTS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OscillatorSlots {
    pub offset_amp: usize,
    pub offset_rate: usize,
    pub scale_amp: usize,
    pub scale_rate: usize,
}

/// Slot 6: the wave's velocity along X, **named `SpeedX` by the game itself**.
///
/// `FUN_005baa60` registers each of these globals on the wave debug menu with
/// `FUN_004eebf0(label, &global, -50.0, 50.0, 1.0)`, and the inline label
/// block at `0x684b40` spells the names out: `StaticWave, ShowRegions,
/// ShowGridLines, SpeedZ, SpeedX, Shadows, RestartWave, ReloadWave,
/// ProfileYBias, ProfileIndex, PrintInfo, OneWave`.
///
/// The label block lists `SpeedZ` before `SpeedX`, and reading the order off
/// the block is how these two constants came to be named the wrong way round
/// for a while. The order in the block is not the order of registration. The
/// calls settle it: `0x5baa94` pushes the label `SpeedX` with the global
/// `0x6842bc`, which `FUN_005bba60` loads from **slot 6**, and `0x5baad6`
/// pushes `SpeedZ` with `0x6842c0`, slot 7.
///
/// So this slot is `SpeedX`, and it reads 12 at Bells. Attribution did not
/// start from the name either way; it started from the shipped `.RPL` demos,
/// which record the wave's phase every frame (see [`crate::replay`]). See
/// [`SPEED_EASE_SLOTS`] for the measurement that ties the two together.
pub const SPEED_X_SLOT: usize = 6;

/// Slot 7: the wave's velocity along Z, the game's `SpeedZ`.
///
/// Global `0x6842c0`, pushed with the label `SpeedZ` at `0x5baad6`. It reads
/// `-7` on every beach in the shipped table, so the wave always drifts the
/// same way in Z; that it is a velocity component and not the other end of a
/// range is settled by the code, which consumes slots 6 and 7 together and
/// scales each by its own factor.
pub const SPEED_Z_SLOT: usize = 7;

/// Slots 8 and 9: the ease applied to [`SPEED_X_SLOT`] and [`SPEED_Z_SLOT`]
/// while the wave builds.
///
/// `FUN_005beac0` writes the wave's current velocity from the phase
/// ([`crate::wavemode::WavePhase`]) as
///
/// ```text
/// building:  v = base * p * (1 + ease * (1 - p))
/// standing:  v = base
/// closing:   v = base * (1 - p)
/// ```
///
/// with `p` the progress through a phase whose duration is
/// [`crate::wavemode::BUILD_DURATION`] = 5.0.
///
/// **This is the check that made the attribution stick.** Taking `SpeedZ` and
/// the ease from this table and 5.0 from the binary, and evaluating that
/// formula against the wave channel recorded in the demos — three files that
/// had no hand in either — gives a mean error of **0.017 to 0.024** over the
/// whole five-second build, under 0.2% of `SpeedZ`, with the standing phase
/// flat to 0.1. Dropping the ease term multiplies the mean error by about 70.
///
/// | beach | `SpeedZ` | ease | predicted slope at t=0 | measured |
/// | --- | --- | --- | --- | --- |
/// | Mundaka Cloudy | 10 | 1.0 | 4.00 | 3.98 |
/// | Pipeline 2 | 12 | 0.7 | 4.08 | 4.06 |
/// | Bells | 12 | 0.5 | 3.60 | 3.51 |
///
/// `OPENSEA`, the flat-water entry whose oscillator amplitudes are also zero
/// ([`OSC_SLOTS`]), has both the speed and the ease at 0 — no motion at all.
pub const SPEED_EASE_SLOTS: [usize; 2] = [8, 9];

/// Slots 2 and 3: the numerators that convert `SpeedZ` and `SpeedX` into grid
/// units.
///
/// `FUN_005bbb30` forms `kz = ±slot2 / (x_last - x_first)` and
/// `kx = slot3 / (0x6840c0 - 0x6840bc)`, then stores `SpeedZ * kz` and
/// `SpeedX * kx`. The sign on `kz` comes from `DAT_00952a20`, the flag for
/// which way the wave breaks — and the demos agree: the recorded phase rate is
/// positive on two beaches and negative on the third.
///
/// The recorded rate matches **raw** `SpeedZ`, not the scaled value, and the
/// ease table above only fits with the raw figure, so the quantity a replay
/// records is the unscaled one.
pub const SPEED_SCALE_SLOTS: [usize; 2] = [2, 3];

/// Slots 4 and 5: bit-identical copies of [`SPEED_X_SLOT`] and
/// [`SPEED_Z_SLOT`] on all 31 rows.
///
/// They are read by different code (`0x4b8960`, `0x4b8970`, and three sites in
/// `0x515825`..`0x51583e`) and not by the wave module, so they are a second
/// copy for another consumer rather than a different quantity. Which consumer,
/// and whether it can ever disagree with slots 6 and 7, is not known.
pub const SPEED_DUPLICATE_SLOTS: [usize; 2] = [4, 5];

/// Slots whose values the wave initialiser `FUN_005bba60` copies into globals,
/// by the same `slot = (addr - 0x92c6e8) / 4` conversion.
///
/// All six are now attributed: 2 and 3 are [`SPEED_SCALE_SLOTS`], 6 and 7 are
/// [`SPEED_X_SLOT`] and [`SPEED_Z_SLOT`], 8 and 9 are [`SPEED_EASE_SLOTS`].
/// Their globals are `0x6842e4`, `0x6842e8`, `0x6842bc`, `0x6842c0`,
/// `0x6841d8` and `0x6841dc`.
pub const COPIED_SLOTS: [usize; 6] = [2, 3, 6, 7, 8, 9];

pub const HEX_SLOTS: [usize; 7] = [31, 32, 33, 61, 63, 91, 93];

/// Value slots the format string reads with `%d`.
pub const INT_SLOTS: [usize; 3] = [62, 92, 124];

/// One value, kept as the kind the engine's format string read it as.
///
/// This matters because `%x` and `%d` write integers into slots that sit in
/// the same array as the floats. Treating slot 32 as an `f32` would reinterpret
/// a colour's bits as a denormal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Float(f32),
    Int(i32),
    /// A `%x` slot. Authored as `0xAARRGGBB`.
    Color(u32),
}

impl Value {
    /// The value as a float, or `None` if the engine did not read it as one.
    pub fn as_float(self) -> Option<f32> {
        match self {
            Value::Float(f) => Some(f),
            _ => None,
        }
    }

    /// The value as a colour, or `None` if the engine did not read it as one.
    pub fn as_color(self) -> Option<u32> {
        match self {
            Value::Color(c) => Some(c),
            _ => None,
        }
    }
}

/// Which conversion the format string uses for a value slot.
fn kind_of(slot: usize) -> &'static str {
    if HEX_SLOTS.contains(&slot) {
        "x"
    } else if INT_SLOTS.contains(&slot) {
        "d"
    } else {
        "f"
    }
}

/// One line: a beach's parameter block.
#[derive(Debug, Clone)]
pub struct Record {
    /// The name the `.BEACH` `wavedata` column matches, e.g. `JAWS`. Read with
    /// `%[^,]`, so it is everything up to the first comma.
    pub name: String,
    /// All [`VALUES`] values, in file order.
    pub values: Vec<Value>,
}

impl Record {
    /// A slot as a float, or `None` when out of range or read as an integer.
    pub fn float(&self, slot: usize) -> Option<f32> {
        self.values.get(slot)?.as_float()
    }

    /// A slot as a colour, or `None` when out of range or read as a float.
    pub fn color(&self, slot: usize) -> Option<u32> {
        self.values.get(slot)?.as_color()
    }

    /// True for the six `test_*` entries the developers left in the file.
    pub fn is_test_entry(&self) -> bool {
        self.name.starts_with("test_")
    }
}

/// Parse `WAVEDATA.DAT`.
///
/// Blank lines are skipped, which the engine does not do — it reads exactly
/// 31 lines and the file has exactly 31, so a trailing newline never reaches
/// its loop. Skipping is the same behaviour on well-formed input and refuses
/// to silently absorb a short file, since a line that does not yield all 138
/// values is an error here.
pub fn parse(text: &[u8]) -> Result<Vec<Record>> {
    let text = core::str::from_utf8(text).map_err(|_| Error::Grammar {
        detail: "wavedata: not text".into(),
    })?;
    // The engine hands the payload to `sscanf` and `strchr` as a C string, so
    // the file ends at its first NUL. The stash payload carries the
    // terminator, and without this the trailing byte parses as a 32nd line.
    let text = text.split('\0').next().unwrap_or("");
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        out.push(parse_record(line)?);
    }
    Ok(out)
}

fn parse_record(line: &str) -> Result<Record> {
    let mut fields = line.split(',').map(str::trim);
    let name = fields
        .next()
        .ok_or_else(|| Error::Grammar {
            detail: "wavedata: empty line".into(),
        })?
        .to_string();

    let mut values = Vec::with_capacity(VALUES);
    for slot in 0..VALUES {
        let raw = fields.next().filter(|f| !f.is_empty()).ok_or_else(|| {
            Error::Grammar {
                detail: format!("wavedata: {name} has {slot} values, expected {VALUES}"),
            }
        })?;
        let bad = || Error::Grammar {
            detail: format!(
                "wavedata: {name} slot {slot} is {raw:?}, which %{} cannot read",
                kind_of(slot)
            ),
        };
        values.push(match kind_of(slot) {
            "x" => Value::Color(parse_hex(raw).ok_or_else(bad)?),
            "d" => Value::Int(raw.parse::<i32>().map_err(|_| bad())?),
            _ => Value::Float(raw.parse::<f32>().map_err(|_| bad())?),
        });
    }
    Ok(Record { name, values })
}

/// A `%x` field, accumulated the way a `scanf` implementation does.
///
/// Every shipped value carries the `0x` prefix, which `%x` accepts. One of
/// them does not fit in 32 bits: `GLAND2` has `0x7fdefefef`, nine hex digits,
/// which is a stray-digit typo and the only malformed literal in the file.
///
/// Rejecting it is not an option, because the engine does not — so this
/// accumulates digit by digit with wrapping, which is what a naive accumulator
/// does and yields `0xfdefefef`. That turns an intended half alpha of `0x7f`
/// into a near-opaque `0xfd`, so if the slot is a blended colour the bug is
/// visible in the shipped game. The exact behaviour of the original's `%x` on
/// an overflowing literal is implementation-defined, so this is the likely
/// reading rather than a confirmed one.
fn parse_hex(raw: &str) -> Option<u32> {
    let digits = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .unwrap_or(raw);
    if digits.is_empty() {
        return None;
    }
    let mut value = 0u32;
    for c in digits.chars() {
        let d = c.to_digit(16)?;
        value = value.wrapping_mul(16).wrapping_add(d);
    }
    Some(value)
}

/// Find a record by the name a `.BEACH` gives in its `wavedata` column.
///
/// Case-insensitive: the `.BEACH` files spell it `jaws` while the table says
/// `JAWS`.
pub fn find<'a>(records: &'a [Record], wavedata: &str) -> Option<&'a Record> {
    records
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case(wavedata))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_size_accounts_for_every_byte() {
        assert_eq!(NAME_SIZE + VALUES * 4, RECORD_SIZE);
    }

    #[test]
    fn the_loader_loop_bound_gives_the_record_count() {
        // The loop starts its cursor at 0x92c908 and runs while it is below
        // 0x930fc0, stepping by the record size.
        assert_eq!((0x930fc0 - 0x92c908) / RECORD_SIZE, RECORDS);
    }

    #[test]
    fn the_overflowing_literal_wraps_the_way_the_engine_would() {
        // GLAND2's stray ninth digit, the only malformed value in the file.
        assert_eq!(parse_hex("0x7fdefefef"), Some(0xfdefefef));
        assert_eq!(parse_hex("0x7f000000"), Some(0x7f00_0000));
        assert_eq!(parse_hex("0x"), None);
        assert_eq!(parse_hex("0xzz"), None);
    }

    #[test]
    fn the_sub_blocks_are_the_same_length() {
        let [(a0, a1), (b0, b1)] = SUB_BLOCKS;
        assert_eq!(a1 - a0, 30);
        assert_eq!(b1 - b0, 30);
        assert_eq!(a1, b0, "the blocks are adjacent");
        // The colour triple sits at the same offset within each.
        assert!(HEX_SLOTS.contains(&(a0 + 9)) && HEX_SLOTS.contains(&(b0 + 9)));
    }

    #[test]
    fn the_particle_blocks_are_adjacent_with_a_colour_triple_each() {
        for w in PARTICLE_BLOCKS.windows(2) {
            assert_eq!(w[0].1, w[1].0, "adjacent");
        }
        for (a, b) in PARTICLE_BLOCKS {
            assert_eq!(b - a, 30);
            // birth and death colours, row +0x24 and +0x2c
            assert!([9, 11].iter().all(|k| HEX_SLOTS.contains(&(a + k))), "block {a}");
        }
        assert_eq!(&PARTICLE_BLOCKS[1..], &SUB_BLOCKS[..]);
    }
}
