//! The rider's state machine, named from what each state plays.
//!
//! `FUN_004cf580` switches on `player + 0x2c` across **56 arms** — dispatcher
//! at `0x4cfe6a`, a 94-byte index at `0x4d46c8` into 56 dword targets at
//! `0x4d45e4`, bias 2 — and the replay's per-frame record carries that same
//! id in its low seven bits. Both of those were already decoded. What the arms
//! *mean* is not written anywhere in the binary.
//!
//! It is written in the demos, though. Every recorded frame names the state
//! **and** the animation clip the rider was playing, and the clip names follow
//! the game's own scheme: `LIE_PADDEL` paddling, `BAS_STAND` standing,
//! `TRN_*` turns, `TRK_*` tricks, `AIR_*` airs, `W_1_*` stances. Cross-tabulate
//! the two over the three demos — 10,546 frames, 176 seconds — and each state
//! names itself.
//!
//! That is the evidence for every name in [`STATES`]: **the clips that state
//! actually played**, not a reading of the disassembly. The `examples/states`
//! program prints the table it came from. 36 ids appear out of the 94 the
//! index covers; the rest are not reached by any shipped recording and are
//! left unnamed rather than guessed at.
//!
//! # What it is good for
//!
//! The states are what gate the rest of the rider. The thrust in
//! `FUN_004aefb0` only runs in one of them, `FUN_004af8d0`'s vertical
//! one-shots are selected by another field entirely, and 17 of the dispatcher
//! arms call the turn. A reimplementation that has no state machine has to
//! apply those unconditionally, which is why this viewer's thrust ran away
//! until it was given a ceiling the engine does not have.

/// What a state is for, as the clips it plays describe it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// Lying on the board, paddling for the wave.
    Paddling,
    /// Lying still, waiting.
    Lying,
    /// Getting to his feet as the wave picks him up.
    TakeOff,
    /// Up and riding, no particular input.
    Riding,
    /// Standing, the surfer's own idle stance.
    Standing,
    /// Crouching.
    Crouching,
    /// Turning, with the direction it goes.
    Turning(Side),
    /// A carve.
    Carving(Side),
    /// A snap.
    Snap(Side),
    /// A tail slide.
    TailSlide(Side),
    /// A cutback.
    Cutback(Side),
    /// In the air.
    Air,
    /// Falling, which is the air with nothing under it.
    Falling,
    /// An aerial, going up or coming down.
    Aerial,
    /// A floater, riding along the breaking lip.
    Floater,
    /// A trick inside the tube.
    TubeTrick,
}

/// Which way a turning state goes, **as its clips are named** (`_R`, `_L`).
///
/// This is the animation's side, not the stick's. In the live game at
/// Sebastian the Left key (stick -1) holds `0x1c`, named `Right` here, and the
/// Right key holds `0x3d`, named `Left` (871:21 and 673:20 rows in
/// `captures/compare/real_sebastian_live1.csv`). The rebuild's state machine
/// picks the id from the stick the game's way; these names are left as the
/// clips give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Every state the shipped recordings reach, and what it played.
///
/// `(id, activity, the share of recorded frames it held)`. The share is what
/// makes this more than a list: a tenth of all recorded time is spent falling,
/// and 15% in the air, which is the shape of how the game is actually played.
pub const STATES: [(u8, Activity, f32); 36] = [
    (0x01, Activity::Air, 15.3),
    (0x02, Activity::TakeOff, 1.9),
    (0x04, Activity::Riding, 2.9),
    (0x05, Activity::Lying, 2.8),
    (0x06, Activity::Paddling, 1.1),
    (0x0b, Activity::Falling, 9.9),
    (0x0c, Activity::Air, 0.0),
    (0x0e, Activity::Floater, 1.7),
    (0x11, Activity::Aerial, 5.6),
    (0x12, Activity::Air, 1.1),
    (0x14, Activity::Snap(Side::Right), 4.3),
    (0x17, Activity::Cutback(Side::Right), 0.9),
    (0x18, Activity::Cutback(Side::Right), 1.4),
    (0x1c, Activity::Turning(Side::Right), 7.9),
    (0x1d, Activity::Turning(Side::Left), 4.0),
    (0x23, Activity::Crouching, 1.6),
    (0x24, Activity::TubeTrick, 0.3),
    (0x25, Activity::Aerial, 0.4),
    (0x29, Activity::TailSlide(Side::Right), 0.9),
    (0x2a, Activity::TailSlide(Side::Left), 1.4),
    (0x2f, Activity::Turning(Side::Left), 1.9),
    (0x32, Activity::Carving(Side::Right), 5.3),
    (0x35, Activity::Snap(Side::Left), 2.4),
    (0x38, Activity::Cutback(Side::Left), 0.9),
    (0x39, Activity::Cutback(Side::Left), 0.7),
    (0x3c, Activity::Cutback(Side::Right), 0.5),
    (0x3d, Activity::Turning(Side::Left), 9.4),
    (0x3e, Activity::Turning(Side::Left), 2.7),
    (0x42, Activity::Cutback(Side::Right), 0.3),
    (0x43, Activity::Cutback(Side::Left), 0.1),
    (0x46, Activity::Cutback(Side::Right), 0.2),
    (0x4a, Activity::Standing, 6.0),
    (0x4c, Activity::TubeTrick, 1.1),
    (0x4e, Activity::TubeTrick, 1.0),
    (0x4f, Activity::TubeTrick, 2.2),
    (0x57, Activity::Falling, 0.1),
];

/// The number of distinct targets in `FUN_004cf580`'s jump table.
///
/// Several ids share an arm, which is why [`IDS`] is larger: the 94-byte
/// index at `0x4d46c8` maps an id onto one of these 56 dword targets at
/// `0x4d45e4`.
pub const ARMS: usize = 56;

/// How many ids the dispatcher's index table covers, so the highest valid
/// state is `IDS - 1`.
pub const IDS: usize = 94;

/// What a state is for, or `None` if no shipped recording reaches it.
pub fn activity(state: u8) -> Option<Activity> {
    STATES.iter().find(|(id, ..)| *id == state).map(|(_, a, _)| *a)
}

/// The share of recorded time spent in a state, as a percentage.
pub fn share(state: u8) -> f32 {
    STATES
        .iter()
        .find(|(id, ..)| *id == state)
        .map_or(0.0, |(_, _, s)| *s)
}

impl Activity {
    /// Whether the rider is on his feet, riding the wave.
    ///
    /// The thrust and the turn only make sense here. Paddling has its own
    /// propulsion and the air has neither.
    pub fn is_surfing(self) -> bool {
        matches!(
            self,
            Activity::Riding
                | Activity::Standing
                | Activity::Crouching
                | Activity::Turning(_)
                | Activity::Carving(_)
                | Activity::Snap(_)
                | Activity::TailSlide(_)
                | Activity::Cutback(_)
        )
    }

    /// Whether the rider is off the water.
    pub fn is_airborne(self) -> bool {
        matches!(
            self,
            Activity::Air | Activity::Falling | Activity::Aerial
        )
    }

    /// Whether the rider is lying on the board.
    pub fn is_prone(self) -> bool {
        matches!(self, Activity::Paddling | Activity::Lying)
    }

    /// Which way a directional state goes, if it has a direction.
    pub fn side(self) -> Option<Side> {
        match self {
            Activity::Turning(s)
            | Activity::Carving(s)
            | Activity::Snap(s)
            | Activity::TailSlide(s)
            | Activity::Cutback(s) => Some(s),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_is_within_the_jump_table() {
        for (id, ..) in STATES {
            assert!(
                (id as usize) < IDS,
                "{id:#x} is past the dispatcher's {IDS}-entry index"
            );
        }
    }

    #[test]
    fn the_table_is_in_order_and_has_no_duplicates() {
        for w in STATES.windows(2) {
            assert!(w[0].0 < w[1].0, "{:#x} then {:#x}", w[0].0, w[1].0);
        }
    }

    #[test]
    fn the_shares_account_for_the_recordings() {
        let total: f32 = STATES.iter().map(|(_, _, s)| s).sum();
        // Rounding each to a tenth of a percent loses a little; what matters
        // is that these 36 states are nearly all of the recorded time, so no
        // large unnamed state is missing.
        assert!((total - 100.0).abs() < 2.0, "shares total {total}");
    }

    #[test]
    fn a_state_knows_what_it_is_doing() {
        assert_eq!(activity(0x06), Some(Activity::Paddling));
        assert!(activity(0x06).unwrap().is_prone());
        assert!(!activity(0x06).unwrap().is_surfing());

        assert_eq!(activity(0x1c), Some(Activity::Turning(Side::Right)));
        assert!(activity(0x1c).unwrap().is_surfing());
        assert_eq!(activity(0x1c).unwrap().side(), Some(Side::Right));

        assert!(activity(0x0b).unwrap().is_airborne());
        // Not every arm is reached by a recording, and those are not guessed.
        assert_eq!(activity(0x07), None);
    }

    /// Falling and flying are most of what the recordings do, which is worth
    /// asserting because it is the shape of the game rather than a detail.
    #[test]
    fn a_third_of_recorded_time_is_off_the_water() {
        let airborne: f32 = STATES
            .iter()
            .filter(|(_, a, _)| a.is_airborne())
            .map(|(_, _, s)| s)
            .sum();
        assert!(airborne > 30.0, "only {airborne}% airborne");
    }
}
