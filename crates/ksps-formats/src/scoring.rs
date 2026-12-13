//! The install's scoring table, and a retired button-buffer policy.
//!
//! **The tuning file.** At start-up `FUN_004f5f00` reads `SCORING.DAT` from
//! `SYSTEM.ST2`, a text file of `key value` lines with `//` comments, and
//! stores each value over a global of the image (tools/compare/SCORE.md
//! section 3). [`read_tuning`] finds and parses it; the engine's score object
//! (`engine::points`) maps the keys to its constants. Nothing here holds a
//! value from the file.
//!
//! **Retired: the buffer policy below.** [`Combo`] was a reimplementation's
//! guess (a longest-first token buffer) made before the game's own matcher
//! was read. The game matches combos in its trick-input matcher (TRICK.md,
//! `engine::trick`) and scores them through the score object
//! (`engine::points`, SCORE.md); the buffer has no counterpart in the game
//! and the engine does not use it. It stays only for the viewer's readout,
//! which has not moved to the score object yet.

use std::collections::BTreeMap;
use std::path::Path;

use crate::install::{DirInstall, Install};

/// `key value` pairs of a tuning text (`FUN_004f5f00`'s reader): words split
/// on white space with everything after `//` on a line dropped, taken in
/// pairs. A value that does not parse as a number is skipped.
pub fn parse_tuning(text: &[u8]) -> BTreeMap<String, f32> {
    let text = String::from_utf8_lossy(text);
    let mut words = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("");
        words.extend(line.split_whitespace().map(str::to_string));
    }
    let mut out = BTreeMap::new();
    for pair in words.chunks(2) {
        if let [k, v] = pair {
            if let Ok(x) = v.parse::<f32>() {
                out.insert(k.clone(), x);
            }
        }
    }
    out
}

/// Whether `path` is the system stash (any folder, any case).
pub(crate) fn is_system_stash(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|n| n.eq_ignore_ascii_case("SYSTEM.ST2"))
}

fn stashes_under(inst: &dyn Install) -> Vec<String> {
    inst.files().into_iter().filter(|p| is_system_stash(p)).collect()
}

/// The install's scoring table (`SCORING.DAT` in `SYSTEM.ST2`), parsed by
/// [`parse_tuning`]. `game_dir` may be the install root or any directory
/// above the stash.
pub fn read_tuning(game_dir: &Path) -> crate::Result<BTreeMap<String, f32>> {
    read_tuning_in(&DirInstall::new(game_dir))
}

/// [`read_tuning`] over any install.
pub fn read_tuning_in(inst: &dyn Install) -> crate::Result<BTreeMap<String, f32>> {
    if let Some(text) = inst.pack_tables().and_then(|t| t.scoring()) {
        return Ok(parse_tuning(&text));
    }
    for path in stashes_under(inst) {
        let Some(bytes) = inst.read(&path) else {
            continue;
        };
        let Ok(stash) = crate::st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            let Ok(name) = e.name() else { continue };
            let upper = name.to_ascii_uppercase();
            let base = upper.rsplit(['\\', '/']).next().unwrap_or(&upper);
            if base == "SCORING.DAT" {
                if let Ok(p) = stash.payload(e) {
                    return Ok(parse_tuning(p));
                }
            }
        }
    }
    Err(crate::Error::Grammar {
        detail: "no scoring table in the install".to_string(),
    })
}

use crate::trickdata::{Button, Trick};

/// How many tokens a combo can hold, from the format string's three.
pub const COMBO: usize = 3;

/// A player's pending combo.
#[derive(Debug, Clone, Default)]
pub struct Combo {
    tokens: Vec<Button>,
}

/// What a pressed token did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scored {
    /// Nothing yet; the combo may still grow into a trick.
    Pending,
    /// A trick landed, worth this much.
    Trick { index: usize, score: i32 },
    /// Nothing this can grow into; the buffer was dropped.
    Dropped,
}

impl Combo {
    /// Start with nothing held.
    pub fn new() -> Combo {
        Combo::default()
    }

    /// What is pending, for a readout.
    pub fn tokens(&self) -> &[Button] {
        &self.tokens
    }

    /// Clear, which a wipeout or a landing should do.
    pub fn clear(&mut self) {
        self.tokens.clear();
    }

    /// Push a token and see whether it completed a trick.
    pub fn press(&mut self, token: Button, table: &[Trick]) -> Scored {
        if token == Button::None {
            return Scored::Pending;
        }
        self.tokens.push(token);
        if self.tokens.len() > COMBO {
            self.tokens.remove(0);
        }

        // Longest first, so a three-token trick wins over the two-token one
        // that is its tail.
        for len in (1..=self.tokens.len()).rev() {
            let tail = &self.tokens[self.tokens.len() - len..];
            if let Some(index) = table.iter().position(|t| matches(t, tail)) {
                let score = table[index].score;
                self.tokens.clear();
                return Scored::Trick { index, score };
            }
        }

        // Could this still become something? If no trick starts with what is
        // held, holding it only blocks the next attempt.
        let live = table.iter().any(|t| starts_with(t, &self.tokens));
        if live {
            Scored::Pending
        } else {
            self.tokens.clear();
            Scored::Dropped
        }
    }
}

/// Whether a trick's combo is exactly these tokens.
fn matches(trick: &Trick, tokens: &[Button]) -> bool {
    let combo: Vec<Button> = trick
        .combo
        .iter()
        .copied()
        .filter(|b| *b != Button::None)
        .collect();
    combo.len() == tokens.len() && combo == tokens
}

/// Whether a trick's combo begins with these tokens.
fn starts_with(trick: &Trick, tokens: &[Button]) -> bool {
    let combo: Vec<Button> = trick
        .combo
        .iter()
        .copied()
        .filter(|b| *b != Button::None)
        .collect();
    combo.len() > tokens.len() && combo[..tokens.len()] == *tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Vec<Trick> {
        vec![
            Trick {
                combo: [Button::Square, Button::None, Button::None],
                threshold: 0,
                score: 100,
            },
            Trick {
                combo: [Button::Square, Button::Circle, Button::None],
                threshold: 4,
                score: 500,
            },
            Trick {
                combo: [Button::Square, Button::Circle, Button::Triangle],
                threshold: 26,
                score: 2400,
            },
        ]
    }

    #[test]
    fn a_single_button_can_be_a_trick() {
        let mut c = Combo::new();
        assert_eq!(
            c.press(Button::Square, &table()),
            Scored::Trick {
                index: 0,
                score: 100
            }
        );
        assert!(c.tokens().is_empty(), "a match clears the buffer");
    }

    /// The longest match wins, which is what makes a three-token trick
    /// reachable at all when its first token is itself a trick.
    #[test]
    fn the_longest_match_wins() {
        // With the single-button trick removed, the pair and the triple are
        // reachable in order.
        let table = vec![table()[1], table()[2]];
        let mut c = Combo::new();
        assert_eq!(c.press(Button::Square, &table), Scored::Pending);
        assert_eq!(
            c.press(Button::Circle, &table),
            Scored::Trick {
                index: 0,
                score: 500
            }
        );
    }

    #[test]
    fn a_dead_combo_is_dropped_rather_than_left_to_block() {
        let mut c = Combo::new();
        // Nothing in the table starts with Triangle.
        assert_eq!(c.press(Button::Triangle, &table()), Scored::Dropped);
        assert!(c.tokens().is_empty());
        // So the next press is not poisoned by it.
        assert_eq!(
            c.press(Button::Square, &table()),
            Scored::Trick {
                index: 0,
                score: 100
            }
        );
    }

    #[test]
    fn the_buffer_never_grows_past_the_combo_length() {
        let empty: Vec<Trick> = Vec::new();
        let mut c = Combo::new();
        for _ in 0..10 {
            c.press(Button::Square, &empty);
        }
        assert!(c.tokens().len() <= COMBO);
    }
}
