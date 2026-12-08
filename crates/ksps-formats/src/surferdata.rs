//! `SURFERDATA.DAT` — the roster, decoded against its own parser.
//!
//! One line per surfer in `SYSTEM.ST2`, fourteen of them, read by a single
//! `sscanf` whose format string sits immediately before the `surferdata.dat`
//! literal in `.rdata`:
//!
//! ```text
//! %[^,] x7, %d x8, %[^,] x2, %d x3, %[^,], %d
//! ```
//!
//! 22 conversions, and every shipped row has exactly 22 fields. The two
//! agreeing is what makes this a reading rather than a guess, the same test
//! [`crate::beachdata`] and [`crate::wavedata`] are held to.
//!
//! # Why the order matters
//!
//! **A surfer's id is their line number.** The `.RPL` demos record the surfer
//! they were ridden by as an index, and the clips those recordings name are
//! prefixed with that surfer's initials — column 6. `REPLAY8.RPL` records
//! surfer 5 and names clips like `NF_TRN_R_5`; line 5 is Nathan Fletcher,
//! whose initials are `NF`. That is two independent things agreeing on the
//! same indexing, and it is what lets a replay be shown with the right
//! surfer's model.
//!
//! Column 2 is the `.ST2` stem under `SURFERS`, and column 0 is the name the
//! mesh and entity files are called after: `KellySlater` gives
//! `KELLYSLATER.XBMESH` and `KELLYSLATER.ENT` inside `KELLYSLA.ST2`.
//!
//! # What the columns are
//!
//! Attributed: 0 the id and mesh stem, 1 the personality object, 2 the stash
//! stem, 3 and 4 the given and family names, 5 the display name, 6 the
//! initials used as the animation prefix, 15 and 16 board names, 20 the
//! possessive the front end uses. The eight numbers at 7..15 are left as read
//! — they are plainly ratings and flags, with 9 looking like a height in
//! centimetres and 11..15 like a four-way stat spread, but nothing in the
//! binary has been followed to confirm which is which, so they are not named.

use crate::{Error, Result};

/// Fields in a row, from the format string.
pub const FIELDS: usize = 22;

/// Column 0: the id, and the stem the mesh and entity are named after.
pub const NAME_COLUMN: usize = 0;
/// Column 2: the `.ST2` stem under `SURFERS`.
pub const STASH_COLUMN: usize = 2;
/// Column 5: the display name.
pub const DISPLAY_COLUMN: usize = 5;
/// Column 6: the initials, which prefix this surfer's animation clips.
pub const INITIALS_COLUMN: usize = 6;
/// Column 15: the board mesh name.
pub const BOARD_COLUMN: usize = 15;

/// Which conversion the format string uses for a column.
fn is_number(column: usize) -> bool {
    matches!(column, 7..=14 | 17..=19 | 21)
}

/// One row: one surfer.
#[derive(Debug, Clone, PartialEq)]
pub struct Surfer {
    /// The line number, which is the id a replay records.
    pub id: usize,
    /// The text of every field, in order.
    pub fields: Vec<String>,
}

impl Surfer {
    fn field(&self, column: usize) -> &str {
        self.fields.get(column).map_or("", String::as_str)
    }

    /// Column 0: the id, and the stem the mesh and entity are named after.
    pub fn name(&self) -> &str {
        self.field(NAME_COLUMN)
    }

    /// Column 5: the display name.
    pub fn display_name(&self) -> &str {
        self.field(DISPLAY_COLUMN)
    }

    /// Column 2: the `.ST2` stem under `SURFERS`.
    pub fn stash_stem(&self) -> &str {
        self.field(STASH_COLUMN)
    }

    /// Column 6: the initials that prefix this surfer's clips.
    pub fn initials(&self) -> &str {
        self.field(INITIALS_COLUMN)
    }

    /// The mesh file this surfer is drawn from, e.g. `KELLYSLATER.XBMESH`.
    pub fn mesh_file(&self) -> String {
        format!("{}.XBMESH", self.name().to_ascii_uppercase())
    }

    /// The entity file that binds this surfer's bones, e.g. `KELLYSLATER.ENT`.
    pub fn entity_file(&self) -> String {
        format!("{}.ENT", self.name().to_ascii_uppercase())
    }

    /// A number read from the row, or `None` if that column is not one.
    pub fn number(&self, column: usize) -> Option<i32> {
        if !is_number(column) {
            return None;
        }
        self.fields.get(column)?.parse().ok()
    }
}

/// Parse `SURFERDATA.DAT`.
pub fn parse(text: &[u8]) -> Result<Vec<Surfer>> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let text = core::str::from_utf8(&text[..end]).map_err(|_| Error::Grammar {
        detail: "SURFERDATA.DAT is not ASCII".to_string(),
    })?;

    let mut out = Vec::new();
    for line in text.lines() {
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
                    "SURFERDATA.DAT line {}: {} fields, the format string has {FIELDS}",
                    out.len() + 1,
                    cells.len()
                ),
            });
        }
        out.push(Surfer {
            id: out.len(),
            fields: cells.into_iter().map(str::to_string).collect(),
        });
    }
    Ok(out)
}

/// The surfer a replay's id refers to.
pub fn by_id(roster: &[Surfer], id: usize) -> Option<&Surfer> {
    roster.get(id)
}

/// Find a surfer by their column-0 id, ignoring case.
pub fn find<'a>(roster: &'a [Surfer], name: &str) -> Option<&'a Surfer> {
    roster
        .iter()
        .find(|s| s.name().eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: &str = "\
KellySlater, PersonalityKS, KELLYSLA, Kelly, Slater, Kelly Slater, KS, 0, 1, \
202, 1, 9, 12, 12, 9, board, KSPS_Board, 1, 1, 1, KELLY'S, 0,
NathanFletcher, PersonalityNF, NATHANFL, Nathan, Fletcher, Nathan Fletcher, \
NF, 1, 0, 197, 1, 9, 11, 9, 13, board, NFP_Board, 1, 1, 1, NATHAN'S, 4,
";

    #[test]
    fn a_row_has_the_format_string_s_field_count() {
        let roster = parse(ROWS.as_bytes()).expect("parse");
        assert_eq!(roster.len(), 2);
        for s in &roster {
            assert_eq!(s.fields.len(), FIELDS);
        }
    }

    #[test]
    fn the_id_is_the_line_number() {
        let roster = parse(ROWS.as_bytes()).expect("parse");
        assert_eq!(roster[0].id, 0);
        assert_eq!(roster[1].id, 1);
        assert_eq!(by_id(&roster, 1).expect("second").initials(), "NF");
    }

    #[test]
    fn the_mesh_is_named_after_the_first_column() {
        let roster = parse(ROWS.as_bytes()).expect("parse");
        assert_eq!(roster[0].mesh_file(), "KELLYSLATER.XBMESH");
        assert_eq!(roster[0].entity_file(), "KELLYSLATER.ENT");
        assert_eq!(roster[0].stash_stem(), "KELLYSLA");
        assert_eq!(roster[0].display_name(), "Kelly Slater");
    }

    #[test]
    fn numbers_read_only_where_the_format_says_a_number() {
        let roster = parse(ROWS.as_bytes()).expect("parse");
        assert_eq!(roster[0].number(9), Some(202));
        // Column 6 is `%[^,]`, so it is not a number however it looks.
        assert_eq!(roster[0].number(6), None);
    }

    #[test]
    fn a_short_row_is_rejected() {
        assert!(parse(b"OnlyOne, Two, Three,\n").is_err());
    }
}
