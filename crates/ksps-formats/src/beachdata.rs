//! `BEACHDATA.DAT` — the per-beach table, decoded against its own parser.
//!
//! One line per beach in `SYSTEM.ST2`, 25 of them, read by a single `sscanf`
//! whose format string sits at `0x670798`. That string is the authority on the
//! layout, exactly as it was for [`crate::wavedata`]:
//!
//! ```text
//! %[^,] x7, then 81 numbers: 64 %f, 10 %d and 7 %x
//! ```
//!
//! 88 conversions, and every shipped row has **exactly 88 fields**. The two
//! agreeing is what makes this a reading rather than a guess.
//!
//! # What the columns are
//!
//! Only some are attributed, and the rest are left as measured values rather
//! than given invented names.
//!
//! The seven leading strings are names: an id, a display name, the `.ST2`
//! stem, and further spellings used by the front end. Two of them are the
//! same on every line — `BOTTOM` and `BOTTOM_WALL`, which are the underwater
//! set this project identified from the scene graph long before this table was
//! read. A per-beach table whose constant columns name exactly that set is
//! good evidence it is what it looks like.
//!
//! The engine **keeps** all seven (an earlier version of this header said they
//! were parsed and dropped). The parser `FUN_004ad6a0` hands `sscanf` their
//! buffers in the level's 532-byte stride, in the 208 bytes just before the
//! numeric record (argument order at `0x4ad8b2..0x4ad8c0`, CAMERA.md section
//! 10): see [`NAME_BUFFERS`]. Column 1 is read back by `FUN_0050df30` as the
//! level's name, and the wave loader falls back to it when the `.BEACH` row's
//! grid is missing: [`Beach::level_name`], [`crate::wave::resolve_wave_file`].
//!
//! **16 of the 88 columns are identical across all 25 beaches.** Constants
//! parked in a per-beach table are usually engine defaults someone never
//! lifted out, and they are listed in [`CONSTANT_COLUMNS`] so a reimplementation
//! can treat them as such rather than plumbing them per beach.
//!
//! Two blocks stand out by shape. Columns 47 and 68 each begin a run that
//! starts with **two ARGB colours**, continues with pairs of small signed
//! floats, and includes a constant mid-grey `0xff808080`. Layered water and
//! sky material parameters are the obvious reading — a colour pair plus
//! scroll rates — but the loader has not been read to confirm it, so the
//! reader exposes them positionally and says no more.

use crate::{Error, Result};

/// The first column stored in the engine's parsed record.
///
/// Each row's numbers become a record at `0x6e9910 + 532 * level`, and the
/// record begins at **column 7**: the seven leading `%[^,]` strings are kept
/// in their own buffers in the 208 bytes before it ([`NAME_BUFFERS`]), so the
/// level's whole 532-byte stride starts at `0x6e9840`. So `record dword k` is
/// `column 7 + k`, every stored field being four bytes wide whether the
/// format calls it `%d`, `%f` or `%x`.
///
/// That alignment is not assumed, it is measured. An x87 instruction reading a
/// field proves the field is a float; a `cmp` proves it is an int; and the
/// format string declares its own type for all 88 columns. Sweeping `.text`
/// for references into the first record's address range yields 16 offsets
/// whose type is known from the instruction, and at this alignment **all 16
/// agree**. Every other alignment from 0 to 15 mismatches at least four. A
/// plain `mov` carries no type information — a block copy moves floats with
/// integer instructions — so those 41 offsets are not evidence either way.
pub const RECORD_FIRST_COLUMN: usize = 7;

/// Bytes per level in the engine's BEACHDATA table (`532`, the stride both
/// the name buffers and the numeric record are indexed by).
pub const LEVEL_STRIDE: u32 = 532;

/// Where `FUN_004ad6a0` stores the seven leading strings of level 0, as
/// `(address, buffer bytes)`; level `L` adds `532 * L` ([`LEVEL_STRIDE`]).
///
/// Read from the `sscanf` argument order at `0x4ad8b2..0x4ad8c0` (CAMERA.md
/// section 10): column 0 at `0x6e9840`, 1 at `0x6e9860`, 2 at `0x6e9880`
/// (16 bytes, the 8.3 stash stem), 3..6 at `0x6e9890..0x6e98f0`, 32 bytes
/// each. The last ends at `0x6e9910`, where the numeric record begins.
pub const NAME_BUFFERS: [(u32, usize); NAME_FIELDS] = [
    (0x6e9840, 32),
    (0x6e9860, 32),
    (0x6e9880, 16),
    (0x6e9890, 32),
    (0x6e98b0, 32),
    (0x6e98d0, 32),
    (0x6e98f0, 32),
];

/// The rider's five per-beach handling constants: `(column, global)`.
///
/// `FUN_004add10` (`0x4add40..0x4add85`) copies these out of the level's
/// record into the globals the handling code reads, so they are per-beach
/// rather than fixed. The binary addresses them absolutely, as
/// `0x214 * level + 0x6e991c`, `+0x6e9920`, `+0x6e9924`, `+0x6e992c` and
/// `+0x6e9930`; the record base is `0x6e9910` (`0x4aeff6`), so the record
/// offsets are `0xc`, `0x10`, `0x14`, `0x1c` and `0x20`:
///
/// ```text
/// 0x6682a4 = *(float *)(0x214 * L + 0x6e991c)   // base + 0x0c: dword 3
/// 0x6682a8 = *(float *)(0x214 * L + 0x6e9920)   // base + 0x10: dword 4
/// 0x6682ac = *(float *)(0x214 * L + 0x6e9924)   // base + 0x14: dword 5
/// 0x66a270 = *(float *)(0x214 * L + 0x6e992c)   // base + 0x1c: dword 7
/// 0x66a274 = *(float *)(0x214 * L + 0x6e9930)   // base + 0x20: dword 8
/// ```
///
/// which through [`RECORD_FIRST_COLUMN`] are columns 10, 11, 12, 14 and 15.
/// (An earlier version of this table added the `0x6e99xx` offsets to the base
/// a second time and so named columns 14, 15, 16, 18 and 19. Columns 16 to 19
/// are the camera's; see [`Beach::camera`].) The format string declares all
/// five `%f`, as it must.
///
/// Only the last is attributed to an expression: column 15 is the second
/// factor in the turn rate, `rider::TURN_FACTOR`, whose image default is `0.6`;
/// the shipped table varies it per beach (Bells holds `0.55`).
pub const HANDLING_COLUMNS: [(usize, u32); 5] = [
    (10, 0x6682a4),
    (11, 0x6682a8),
    (12, 0x6682ac),
    (14, 0x66a270),
    (15, 0x66a274),
];

/// Columns 47 and 48: the beach's **light** colours, ground then sky.
///
/// `FUN_005c4b10` splits each into RGBA scaled by `1/255`, and `FUN_005c5050`
/// hands both on with every RGB component **doubled** and the alpha passed
/// through. The stored default is `0.5`, which doubles to exactly 1.0 — a
/// neutral light. A surface colour would be stored at the value it is drawn
/// with, so the doubling is what says these are lights.
///
/// Reading the values back agrees: Bells gives a dim olive and a brighter
/// blue, which is a ground colour and a sky colour. So does the world —
/// `the_beach_colours_darken_at_night` holds them to being darker at night,
/// and Currens Point, a sunset level, carries an orange.
///
/// Where the engine finally puts them is **not** traced. The setter writes
/// BSS globals that nothing reads by absolute address, so they are reached
/// through a pointer this has not followed.
pub const LIGHT_COLOUR_COLUMNS: [usize; 2] = [47, 48];

/// How the engine scales a stored light component, from `FUN_005c5050`.
pub const LIGHT_SCALE: f32 = 2.0;

/// Columns 49 to 60: three four-value groups, each with its own setter.
///
/// `FUN_005c5050` passes columns 49..52, 53..56 and 57..60 to three different
/// setters, and the **last component of the third group is scaled by a
/// distance fade** computed as `(far - current) / (far - near)` and clamped to
/// `[0, 1]`.
///
/// Every one of the three has the shape `(a, b, 0, c)`: columns 51, 55 and 59
/// are zero on all 25 beaches, and 52 and 56 are constant at 1.0 and 0.8. The
/// first two of each vary and the second is small and often negative, between
/// `-1.0` and `0.2`.
///
/// A pair of small signed numbers, a zero, and a per-group strength, installed
/// three times over, reads as **three layers with scroll rates** — which is
/// what the earlier survey of this table guessed from the shape alone. It is
/// not confirmed: the setters write BSS that nothing reads by absolute
/// address. The shape is recorded; the meaning is not claimed.
pub const LAYER_GROUPS: [[usize; 4]; 3] = [[49, 50, 51, 52], [53, 54, 55, 56], [57, 58, 59, 60]];

/// Columns 64, 65 and 66: the beach's **light direction**, unnormalised.
///
/// `FUN_005c5050` reads these three, normalises them, and passes the result to
/// a direction setter. Three things say that is what they are:
///
/// - the engine normalises them, and the shipped values are **not** unit
///   length — 1.044 on most beaches and 1.459 at Pipeline — which is why it
///   has to;
/// - 23 of the 25 carry the same default `(0, 0.3, 1)`, and the two that do
///   not are the ones you would expect: **Bells at night** drops the middle
///   term to `0.1`, putting the light lower, and **Pipeline** turns it to
///   `(-0.8, -0.7, 1)`;
/// - they are `%f` where the colours either side of them are `%x`.
pub const LIGHT_DIRECTION_COLUMNS: [usize; 3] = [64, 65, 66];

/// Column 7: **which way the wave breaks**. 1 is a right, 0 a left.
///
/// `FUN_005bafcb` sets the engine's `DAT_00952a20` from the first dword of a
/// 532-byte per-beach record at `0x6e9910`, indexed by the level:
///
/// ```text
/// i   = *(DAT_0071bff4 + 0x268)              // the level
/// DAT_00952a20 = *(u32 *)(0x6e9910 + i * 532) != 0
/// ```
///
/// and `FUN_005be2b0` uses that flag to mirror the breaking line through
/// `(b4 + b8) - x`. The table is filled at run time, so the column had to be
/// found from the other end — and three independent things agree on this one:
///
/// - **The shipped demos.** Reconstructing the wave under each recorded rider
///   and counting how often they end up buried in it says Bells is mirrored
///   (3.9% buried against 1.9% when mirrored) and Pipeline is not (4.5%
///   against 22.3%). Column 7 reads 1 for Bells and 0 for Pipeline.
/// - **The real world.** Of the 25 beaches, 19 are real surf breaks whose
///   handedness is a matter of record. Column 7 matches **all 19**: Pipeline,
///   Mundaka, G-Land and Teahupoo are lefts and read 0; Bells, Jaws, Kirra,
///   Mavericks, Trestles, Currens Point and Jefferson Bay are rights and read
///   1, as do their night and big variants.
/// - **The record layout.** [`RECORD_FIRST_COLUMN`] puts column 7 at the
///   record's first dword, which is the dword `FUN_005bafcb` tests — so the
///   identification no longer rests on the two measurements above alone.
/// - **How the flag is used.** `0x4b0163` picks `+1` or `-1` from it and adds
///   the result to the body's position x, and `0x4aeff6` negates the steering
///   input on it. Both are what a handedness flag is for.
/// - It is 0 or 1 on every row, which a direction flag must be.
///
/// Two other columns, 40 and 42, are also boolean and also fit the three
/// demo-measured beaches. They match the real world on 11 of 19, which is
/// chance. That is what makes column 7 the answer rather than merely a
/// candidate.
pub const BREAK_DIRECTION_COLUMN: usize = 7;

/// Fields in a row, from the format string at `0x670798`.
pub const FIELDS: usize = 88;

/// Leading `%[^,]` string fields.
pub const NAME_FIELDS: usize = 7;

/// Beaches in the shipped table.
pub const ROWS: usize = 25;

/// Columns whose value is the same on every shipped line.
///
/// Measured, not assumed. See the module docs.
pub const CONSTANT_COLUMNS: [usize; 16] = [5, 6, 18, 39, 51, 52, 55, 56, 59, 61, 66, 76, 81, 84, 85, 86];

/// Column indices that the format string reads with `%x`.
pub const HEX_COLUMNS: [usize; 7] = [47, 48, 61, 68, 69, 76, 83];

/// Column indices that the format string reads with `%d`.
pub const INT_COLUMNS: [usize; 10] = [7, 31, 35, 40, 41, 42, 43, 44, 45, 82];

/// One field, typed the way the parser reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// A `%[^,]` name.
    Name(String),
    /// A `%f`.
    Float(f32),
    /// A `%d`.
    Int(i32),
    /// A `%x`, almost always ARGB.
    Hex(u32),
}

impl Field {
    pub fn as_float(&self) -> Option<f32> {
        match self {
            Field::Float(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_name(&self) -> Option<&str> {
        match self {
            Field::Name(v) => Some(v),
            _ => None,
        }
    }
}

/// One beach's row.
#[derive(Debug, Clone, PartialEq)]
pub struct Beach {
    pub fields: Vec<Field>,
}

impl Beach {
    /// The row's first name, which is the id other files refer to it by.
    pub fn id(&self) -> &str {
        self.fields.first().and_then(Field::as_name).unwrap_or("")
    }

    /// The display name, the second column.
    pub fn display_name(&self) -> &str {
        self.fields.get(1).and_then(Field::as_name).unwrap_or("")
    }

    /// The `.ST2` stem this beach loads from, the third column.
    pub fn stash(&self) -> &str {
        self.fields.get(2).and_then(Field::as_name).unwrap_or("")
    }
    /// Leading string `column` (0..7), as the engine keeps it in
    /// [`NAME_BUFFERS`]. `None` past the seventh.
    pub fn name(&self, column: usize) -> Option<&str> {
        if column >= NAME_FIELDS {
            return None;
        }
        self.fields.get(column).and_then(Field::as_name)
    }
    /// The seven leading strings, columns 0..7.
    pub fn names(&self) -> [&str; NAME_FIELDS] {
        core::array::from_fn(|c| self.name(c).unwrap_or(""))
    }
    /// The level's name as `FUN_0050df30` returns it: column 1, the string at
    /// `0x6e9860 + 532 * level` (`0x50df67`). The wave loader
    /// `FUN_005bb1e0` looks up `<this>.wave` when the `.BEACH` row's own grid
    /// is missing ([`crate::wave::resolve_wave_file`]): `TEA EVE` for TEAEVE,
    /// `OPEN SEA` for OPENSEA. The same string as [`Self::display_name`].
    pub fn level_name(&self) -> &str {
        self.name(1).unwrap_or("")
    }

    pub fn float(&self, column: usize) -> Option<f32> {
        self.fields.get(column).and_then(Field::as_float)
    }

    /// The beach's light direction, normalised as the engine normalises it.
    ///
    /// `None` if any of [`LIGHT_DIRECTION_COLUMNS`] is missing or not a
    /// float, or if the three are all zero.
    pub fn light_direction(&self) -> Option<[f32; 3]> {
        let mut v = [0.0f32; 3];
        for (i, column) in LIGHT_DIRECTION_COLUMNS.iter().enumerate() {
            v[i] = self.float(*column)?;
        }
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        // The engine's own guard, `1e-10` against the squared length.
        if len * len <= 1e-10 {
            return None;
        }
        Some([v[0] / len, v[1] / len, v[2] / len])
    }

    /// A light colour as linear RGBA, already scaled the way the engine
    /// scales it: RGB doubled, alpha left alone.
    ///
    /// `which` indexes [`LIGHT_COLOUR_COLUMNS`] — 0 is the ground colour and
    /// 1 the sky colour. `None` if that column is not a `%x`, which no
    /// shipped row is.
    pub fn light_colour(&self, which: usize) -> Option<[f32; 4]> {
        let column = *LIGHT_COLOUR_COLUMNS.get(which)?;
        let Field::Hex(argb) = self.fields.get(column)? else {
            return None;
        };
        let byte = |shift: u32| ((argb >> shift) & 0xff) as f32 / 255.0;
        Some([
            byte(16) * LIGHT_SCALE,
            byte(8) * LIGHT_SCALE,
            byte(0) * LIGHT_SCALE,
            byte(24),
        ])
    }

    /// The five per-beach handling constants, in [`HANDLING_COLUMNS`] order.
    ///
    /// `None` if any of them is missing or not a float, which no shipped row
    /// is.
    pub fn handling(&self) -> Option<[f32; 5]> {
        let mut out = [0.0; 5];
        for (i, (column, _)) in HANDLING_COLUMNS.iter().enumerate() {
            out[i] = self.float(*column)?;
        }
        Some(out)
    }

    /// The second factor in the rider's turn rate, column 15.
    ///
    /// The engine's `DAT_0066a274`, which `rider::TURN_FACTOR` records the
    /// image's default for.
    pub fn turn_factor(&self) -> Option<f32> {
        self.float(HANDLING_COLUMNS[4].0)
    }

    /// The four columns the in-ride camera reads, 16 to 19.
    ///
    /// `FUN_004e2770` and `FUN_004e1620` -- the `BEACH_CAM` offset and the
    /// common camera update -- take these from the beach's own record at
    /// `+0x24`, `+0x28`, `+0x2c` and `+0x30`:
    ///
    /// - **16** scales the camera's distance, through `col16 * 0.97`.
    /// - **17** sets the position spring's rate, through
    ///   `col17 * 0.667 * 1.1`.
    /// - **18** is 1.5 on every shipped beach and scales the distance again
    ///   in one sub-branch.
    /// - **19** also appears in the camera's yaw-from-x branch. It is a
    ///   camera column only; it is *not* the rider's turn factor (that is
    ///   column 15, [`Self::turn_factor`]).
    ///
    /// Shipped: Bells 1.0, 1.15, 1.5, -0.64; Antarctica 1.25, 1.8, 1.5,
    /// -0.64; Cortes 1.4, 2.8, 1.5, -0.64; Pipeline 1.1, 1.7, 1.5, -0.64.
    pub fn camera(&self) -> Option<[f32; 4]> {
        let mut out = [0.0; 4];
        for (i, column) in (16..20).enumerate() {
            out[i] = self.float(column)?;
        }
        Some(out)
    }

    /// Whether this wave breaks right, from [`BREAK_DIRECTION_COLUMN`].
    ///
    /// This is the engine's `DAT_00952a20`, which mirrors the breaking line
    /// and negates the steering input.
    pub fn breaks_right(&self) -> bool {
        matches!(
            self.fields.get(BREAK_DIRECTION_COLUMN),
            Some(Field::Int(1))
        )
    }
}

/// Which kind the parser reads a column as.
fn kind_of(column: usize) -> Field {
    if column < NAME_FIELDS {
        Field::Name(String::new())
    } else if HEX_COLUMNS.contains(&column) {
        Field::Hex(0)
    } else if INT_COLUMNS.contains(&column) {
        Field::Int(0)
    } else {
        Field::Float(0.0)
    }
}

/// Parse `BEACHDATA.DAT`.
///
/// Like the other text tables, the payload is NUL-terminated and the cut is
/// made at the first NUL: the bytes after it are whatever the build machine
/// left in the buffer.
pub fn parse(text: &[u8]) -> Result<Vec<Beach>> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let text = core::str::from_utf8(&text[..end]).map_err(|_| Error::Grammar {
        detail: "BEACHDATA.DAT is not ASCII".to_string(),
    })?;

    let mut out = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let mut cells: Vec<&str> = line.split(',').map(str::trim).collect();
        // The format string ends with a comma, so every line has a trailing
        // empty cell. That is the parser's shape, not a malformed row.
        while cells.last().is_some_and(|c| c.is_empty()) {
            cells.pop();
        }
        if cells.len() != FIELDS {
            return Err(Error::Grammar {
                detail: format!(
                    "BEACHDATA.DAT line {}: {} fields, the format string has {FIELDS}",
                    line_no + 1,
                    cells.len()
                ),
            });
        }
        let mut fields = Vec::with_capacity(FIELDS);
        for (i, cell) in cells.iter().enumerate() {
            let field = match kind_of(i) {
                Field::Name(_) => Field::Name((*cell).to_string()),
                Field::Hex(_) => {
                    let body = cell.trim_start_matches("0x").trim_start_matches("0X");
                    Field::Hex(u32::from_str_radix(body, 16).map_err(|_| Error::Grammar {
                        detail: format!("BEACHDATA.DAT: {cell:?} is not hex"),
                    })?)
                }
                Field::Int(_) => Field::Int(cell.parse().map_err(|_| Error::Grammar {
                    detail: format!("BEACHDATA.DAT: {cell:?} is not an integer"),
                })?),
                Field::Float(_) => Field::Float(cell.parse().map_err(|_| Error::Grammar {
                    detail: format!("BEACHDATA.DAT: {cell:?} is not a float"),
                })?),
            };
            fields.push(field);
        }
        out.push(Beach { fields });
    }
    Ok(out)
}

/// Find a beach by its id, the first column.
pub fn find<'a>(beaches: &'a [Beach], id: &str) -> Option<&'a Beach> {
    beaches.iter().find(|b| b.id().eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x4add40..0x4add85` reads `0x6e991c/20/24/2c/30` against the record
    /// base `0x6e9910`: columns 10, 11, 12, 14, 15 (not 14, 15, 16, 18, 19).
    #[test]
    fn handling_columns_are_the_five_the_copy_reads() {
        let record_base = 0x6e9910u32;
        let reads = [0x6e991cu32, 0x6e9920, 0x6e9924, 0x6e992c, 0x6e9930];
        for (i, read) in reads.iter().enumerate() {
            let column = RECORD_FIRST_COLUMN + ((read - record_base) / 4) as usize;
            assert_eq!(HANDLING_COLUMNS[i].0, column);
        }
        let cols: Vec<usize> = HANDLING_COLUMNS.iter().map(|c| c.0).collect();
        assert_eq!(cols, [10, 11, 12, 14, 15]);
    }

    const ROW: &str = "ANTARCTICA, ANTARCTICA, ANTARCTI, ANTARCTICA, ANTARCTICA, BOTTOM, \
        BOTTOM_WALL, 1, 0, 1, .33, 9.6, .6, 108, .6, .6, 1.25, 1.8, 1.5, -.64, 225, -8, 175, \
        -100, -95, 10, 328, -1056, 112, -64, 16, 116, 0, 1000, -3500, 1, -1091.4, 3886.55, \
        3178.38, 180, 0, 0, 1, 1, 30, 1, .6, 0xFF0A2B1E, 0xFF304251, 1, 0, 0, 1, .5, 0, 0, .8, \
        1, -1, 0, .3, 0xff808080, 4, -.3, 0, .3, 1, .13, 0xFF233234, 0xFF607285, 2, 0, .5, 0, \
        1, -1, 0xff808080, 4, -.3, 0, .3, 1, 1, 0xFF2891A1, 10, 0, .75, 1,";

    #[test]
    fn parses_a_row_with_every_field_kind() {
        let beaches = parse(ROW.as_bytes()).expect("parse");
        assert_eq!(beaches.len(), 1);
        let b = &beaches[0];
        assert_eq!(b.fields.len(), FIELDS);
        assert_eq!(b.id(), "ANTARCTICA");
        assert_eq!(b.stash(), "ANTARCTI");
        // the underwater set, constant on every shipped line
        assert_eq!(b.fields[5], Field::Name("BOTTOM".into()));
        assert_eq!(b.fields[6], Field::Name("BOTTOM_WALL".into()));
        assert_eq!(b.fields[7], Field::Int(1));
        // Antarctica breaks right.
        assert!(b.breaks_right());
        assert_eq!(b.fields[18], Field::Float(1.5));
        assert_eq!(b.fields[47], Field::Hex(0xFF0A_2B1E));
        assert_eq!(b.fields[61], Field::Hex(0xff80_8080));
    }

    /// A trailing comma gives every line an empty last cell. Treating that as
    /// a field would make every row one too long.
    #[test]
    fn the_trailing_comma_is_not_a_field() {
        let beaches = parse(ROW.as_bytes()).expect("parse");
        assert_eq!(beaches[0].fields.len(), FIELDS);
        let without = ROW.trim_end_matches(',');
        assert_eq!(parse(without.as_bytes()).expect("parse")[0].fields.len(), FIELDS);
    }

    #[test]
    fn a_short_row_is_refused() {
        assert!(parse(b"ONE, TWO, THREE,").is_err());
    }

    #[test]
    fn the_seven_names_are_kept() {
        let b = &parse(ROW.as_bytes()).expect("parse")[0];
        assert_eq!(
            b.names(),
            ["ANTARCTICA", "ANTARCTICA", "ANTARCTI", "ANTARCTICA", "ANTARCTICA", "BOTTOM", "BOTTOM_WALL"]
        );
        assert_eq!(b.level_name(), "ANTARCTICA");
        assert_eq!(b.name(7), None);
        // The buffers tile the 208 bytes before the numeric record.
        let mut at = NAME_BUFFERS[0].0;
        for (addr, len) in NAME_BUFFERS {
            assert_eq!(addr, at);
            at += len as u32;
        }
        assert_eq!(at, 0x6e9910);
        assert!(b.names().iter().zip(NAME_BUFFERS).all(|(n, (_, len))| n.len() < len));
    }

    #[test]
    fn lookup_is_case_insensitive() {
        let beaches = parse(ROW.as_bytes()).expect("parse");
        assert!(find(&beaches, "antarctica").is_some());
        assert!(find(&beaches, "NOWHERE").is_none());
    }
}
