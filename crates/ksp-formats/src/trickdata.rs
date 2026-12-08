//! `TRICKDATA.DAT` — the trick table: button combos, thresholds and scores.
//!
//! One line per trick in `SYSTEM.ST2`, read by a single `sscanf` whose format
//! string at `0x679034` is
//!
//! ```text
//! %[^,], %[^,], %[^,], %d, %d,
//! ```
//!
//! Three button tokens then two integers, and all 95 shipped rows have exactly
//! those five fields.
//!
//! # The buttons name themselves
//!
//! This table settles a question the binary did not. The engine's own control
//! reader has not been found, and the field in a replay record that looked
//! like a button mask turned out to be the rider's state id. But the tokens
//! here are spelled out:
//!
//! ```text
//! PAD_SQUARE  PAD_CIRCLE  PAD_TRIANGLE  PAD_CROSS   PAD_L1  PAD_R1
//! PAD_U  PAD_D  PAD_L  PAD_R  PAD_UL  PAD_UR  PAD_DL  PAD_DR
//! PAD_NONE  PAD_LAUNCH  PAD_RELEASE
//! ```
//!
//! Square, Circle, Triangle, Cross, L1 and R1 is a **PlayStation** pad, which
//! fits a PS2-led title. It also confirms, from a second and independent file,
//! what the `@` placeholders in `GLOBALTEXT.DAT`'s tutorial text are: `@S`,
//! `@C`, `@T` and `@X` are those same four face buttons. That had been a
//! reading from the letters; it is now a fact.
//!
//! `PAD_LAUNCH` and `PAD_RELEASE` are not buttons but moments — the tutorial
//! describes holding Cross up the face and *releasing it at the lip*, so a
//! combo can be keyed to the release rather than the press.
//!
//! # The two numbers
//!
//! The first is small (0, 4, 7, 8, 20, 26 or 35) and the second is a score
//! (100 to 2400). The first reads as a difficulty or a timing window and is
//! **not attributed**: nothing read so far consumes it. What can be said is
//! that it tracks the combo's length — single-button rows are almost all 0,
//! two-token rows cluster at 4 to 20, and three-token rows at 26 or 35.
//!
//! # What is not here
//!
//! The tricks' **names**. The table is positional, and a sweep of
//! `GLOBALTEXT.DAT` finds no list of 95 trick names. What does name them is
//! the animation clip table — see [`crate::replay::Replay::clip_name`].

use crate::{Error, Result};

/// Rows in the shipped table.
pub const ROWS: usize = 95;

/// Fields per row, from the format string at `0x679034`.
pub const FIELDS: usize = 5;

/// A token in a trick's combo.
///
/// Spelled as the file spells them, minus the `PAD_` prefix. The names are the
/// game's, so they are a PlayStation pad's; see the module docs for the Xbox
/// correspondence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Button {
    /// No token: the combo is shorter than three.
    None,
    Square,
    Circle,
    Triangle,
    Cross,
    L1,
    R1,
    Up,
    Down,
    Left,
    Right,
    UpLeft,
    UpRight,
    DownLeft,
    DownRight,
    /// Not a button: the moment the rider leaves the wave.
    Launch,
    /// Not a button: the moment a held button is let go.
    Release,
}

impl Button {
    /// Parse a `PAD_*` token.
    pub fn parse(token: &str) -> Option<Button> {
        Some(match token.trim() {
            "PAD_NONE" => Button::None,
            "PAD_SQUARE" => Button::Square,
            "PAD_CIRCLE" => Button::Circle,
            "PAD_TRIANGLE" => Button::Triangle,
            "PAD_CROSS" => Button::Cross,
            "PAD_L1" => Button::L1,
            "PAD_R1" => Button::R1,
            "PAD_U" => Button::Up,
            "PAD_D" => Button::Down,
            "PAD_L" => Button::Left,
            "PAD_R" => Button::Right,
            "PAD_UL" => Button::UpLeft,
            "PAD_UR" => Button::UpRight,
            "PAD_DL" => Button::DownLeft,
            "PAD_DR" => Button::DownRight,
            "PAD_LAUNCH" => Button::Launch,
            "PAD_RELEASE" => Button::Release,
            _ => return None,
        })
    }

    /// Whether this is a direction rather than a button or a moment.
    pub fn is_direction(self) -> bool {
        matches!(
            self,
            Button::Up
                | Button::Down
                | Button::Left
                | Button::Right
                | Button::UpLeft
                | Button::UpRight
                | Button::DownLeft
                | Button::DownRight
        )
    }

    /// Whether this is a face button.
    pub fn is_face(self) -> bool {
        matches!(
            self,
            Button::Square | Button::Circle | Button::Triangle | Button::Cross
        )
    }
}

/// One trick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trick {
    /// The combo, in order. [`Button::None`] pads a short one out.
    pub combo: [Button; 3],
    /// The first integer. Small, tracks combo length, **unattributed**.
    pub threshold: i32,
    /// The second integer: the trick's score.
    pub score: i32,
}

impl Trick {
    /// How many real tokens the combo has.
    pub fn length(&self) -> usize {
        self.combo.iter().filter(|b| **b != Button::None).count()
    }
}

/// Parse `TRICKDATA.DAT`.
pub fn parse(text: &[u8]) -> Result<Vec<Trick>> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let text = core::str::from_utf8(&text[..end]).map_err(|_| Error::Grammar {
        detail: "TRICKDATA.DAT is not ASCII".to_string(),
    })?;

    let mut out = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let mut cells: Vec<&str> = line.split(',').map(str::trim).collect();
        // The format string ends with a comma, so every line has a trailing
        // empty cell, exactly as in the other tables.
        while cells.last().is_some_and(|c| c.is_empty()) {
            cells.pop();
        }
        if cells.len() != FIELDS {
            return Err(Error::Grammar {
                detail: format!(
                    "TRICKDATA.DAT line {}: {} fields, the format string has {FIELDS}",
                    line_no + 1,
                    cells.len()
                ),
            });
        }
        let mut combo = [Button::None; 3];
        for (i, slot) in combo.iter_mut().enumerate() {
            *slot = Button::parse(cells[i]).ok_or_else(|| Error::Grammar {
                detail: format!("TRICKDATA.DAT: {:?} is not a PAD_ token", cells[i]),
            })?;
        }
        out.push(Trick {
            combo,
            threshold: cells[3].parse().map_err(|_| Error::Grammar {
                detail: format!("TRICKDATA.DAT: {:?} is not an integer", cells[3]),
            })?,
            score: cells[4].parse().map_err(|_| Error::Grammar {
                detail: format!("TRICKDATA.DAT: {:?} is not an integer", cells[4]),
            })?,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Invented rows in the file's grammar: no shipped combo, window or score
    // (the all-`PAD_NONE` combo excepted, which the length-0 case needs).
    const ROWS_TEXT: &str = "PAD_NONE, PAD_NONE, PAD_NONE, 1, 3,\n\
         PAD_DR, PAD_NONE, PAD_NONE, 3, 333,\n\
         PAD_UL, PAD_DR, PAD_CIRCLE, 13, 1234,\n\
         PAD_LAUNCH, PAD_CROSS, PAD_CIRCLE, 11, 77,\n\
         PAD_RELEASE, PAD_SQUARE, PAD_NONE, 17, 919,\n";

    #[test]
    fn parses_every_token_kind() {
        let t = parse(ROWS_TEXT.as_bytes()).expect("parse");
        assert_eq!(t.len(), 5);
        assert_eq!(t[0].combo, [Button::None; 3]);
        assert_eq!(t[0].length(), 0);
        assert_eq!(t[1].combo[0], Button::DownRight);
        assert_eq!(t[1].length(), 1);
        assert_eq!(t[1].score, 333);
        assert_eq!(t[2].combo, [Button::UpLeft, Button::DownRight, Button::Circle]);
        assert_eq!(t[2].length(), 3);
        assert_eq!(t[2].threshold, 13);
        assert_eq!(t[3].combo[0], Button::Launch);
        assert_eq!(t[4].combo[0], Button::Release);
    }

    #[test]
    fn directions_and_faces_are_told_apart() {
        assert!(Button::Up.is_direction());
        assert!(Button::DownRight.is_direction());
        assert!(!Button::Square.is_direction());
        assert!(Button::Cross.is_face());
        assert!(!Button::L1.is_face());
        // The two moments are neither.
        assert!(!Button::Launch.is_face() && !Button::Launch.is_direction());
        assert!(!Button::Release.is_face() && !Button::Release.is_direction());
    }

    #[test]
    fn an_unknown_token_is_refused() {
        assert!(parse(b"PAD_WIGGLE, PAD_NONE, PAD_NONE, 0, 0,").is_err());
        assert!(parse(b"PAD_SQUARE, PAD_NONE, 0, 0,").is_err());
    }
}
