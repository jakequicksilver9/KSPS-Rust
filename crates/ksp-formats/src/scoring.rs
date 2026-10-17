//! Matching a player's buttons against the game's trick table.
//!
//! [`crate::trickdata`] reads `TRICKDATA.DAT`: 95 rows, each a combo of up to
//! three pad tokens and a score from 100 to 2400, with the tokens spelled out
//! in the file. The combos and the scores are the game's.
//!
//! **When the engine evaluates a combo is not recovered.** Nothing read so far
//! opens or closes one, and nothing consumes the first integer in each row —
//! which tracks combo length and reads like a timing window but is not
//! attributed. So the matching policy here is a reimplementation's choice, not
//! a reading, and it is kept in one place so it can be replaced when the
//! engine's own is found.
//!
//! The policy: tokens accumulate as they are pressed, the buffer is matched
//! **longest first** so a three-token trick beats the two-token one inside it,
//! and a match scores and clears. A buffer that cannot begin any trick is
//! dropped rather than left to block the next attempt.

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
