//! The beach census's shared parts: the level table read from an install,
//! the scripted *carve* input, and the take-off tracker. Shared by
//! `beach_census` and `tests/census_takeoff.rs` (`#[path]` include; not an
//! example of its own). No beach name is written here: rows are read at run
//! time and named by number.
#![allow(dead_code)]

use std::path::Path;

use ksps_formats::engine::{Inputs, RiderState};

/// The riding states a take-off ends in when it rides (`0x4a`, `0x1c`,
/// `0x3d`).
pub const RIDING: [u32; 3] = [0x4a, 0x1c, 0x3d];

/// The late take-off state (EXTRA.md 2).
pub const LATE_STATE: u32 = 0x56;

/// The wipe-out state.
pub const WIPE_STATE: u32 = 0x54;

/// The take-off class word (`trunc(3 ratio)`, TAKEOFF.md 2.1).
pub const CLASS_WORD: usize = 0x168;

/// One row of the level table, as the census needs it.
pub struct Level {
    pub display: String,
    pub id: String,
    pub stash: String,
    /// A stash file named after the row's stash column is in the install
    /// (the viewer and the web pack find a beach by it).
    pub stash_found: bool,
}

/// The level table, from the first stash under `game` that holds it.
pub fn level_table(game: &Path) -> Option<Vec<Level>> {
    let mut stack = vec![game.to_path_buf()];
    let mut stashes = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                stashes.push(p);
            }
        }
    }
    // Small stashes first: the table sits in a small one.
    stashes.sort_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX));
    let stems: Vec<String> = stashes
        .iter()
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_ascii_uppercase()))
        .collect();
    for p in stashes {
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        let Ok(stash) = ksps_formats::st2::Stash::parse(&bytes) else {
            continue;
        };
        for entry in &stash.entries {
            let Ok(name) = entry.name() else { continue };
            if !name.to_ascii_uppercase().ends_with("BEACHDATA.DAT") {
                continue;
            }
            let rows = ksps_formats::beachdata::parse(stash.payload(entry).ok()?).ok()?;
            return Some(
                rows.iter()
                    .map(|b| Level {
                        display: b.display_name().to_string(),
                        id: b.id().to_string(),
                        stash: b.stash().to_string(),
                        stash_found: stems.contains(&b.stash().to_ascii_uppercase()),
                    })
                    .collect(),
            );
        }
    }
    None
}

/// The scripted *carve* input for tick `t` in rider state `state`, `prone`
/// ticks after the last entry to state 5 or 6 (0 on the first such tick).
///
/// In the lying / paddling states (5, 6): stick up; with `paddle == 0` the
/// stand-up button (bit 0) is held 30 ticks out of 60 (by `t`), else it
/// stays up for `paddle` ticks and is held from then on. In any other state:
/// alternate turns (stick right / left, 60 ticks each) with the carve button
/// (bit 3) held.
pub fn carve(t: usize, state: u32, prone: usize, paddle: usize) -> Inputs {
    if matches!(state, 5 | 6) {
        let buttons = if paddle == 0 {
            if (t / 30) % 2 == 0 { 1 } else { 0 }
        } else if prone < paddle {
            0
        } else {
            1
        };
        Inputs {
            stick_x: 0.0,
            stick_y: -1.0,
            buttons,
        }
    } else {
        Inputs {
            stick_x: if (t / 60) % 2 == 0 { 1.0 } else { -1.0 },
            stick_y: 0.0,
            buttons: 8,
        }
    }
}

/// How a take-off (state 5 or 6 to the stand-up, state 2) ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Reached a riding state.
    Rides,
    /// Went to the late take-off state.
    Late,
    /// Wiped out from the stand-up.
    Wipe,
    /// Left the stand-up for another state (named).
    Other(u32),
}

/// One take-off: the tick it started, the wave slot, its class word, and
/// how it ended (`None` while it runs).
#[derive(Clone, Copy, Debug)]
pub struct Takeoff {
    pub tick: usize,
    pub slot: u32,
    pub class: u32,
    pub outcome: Option<Outcome>,
}

/// Follows a session's take-offs tick by tick.
#[derive(Default)]
pub struct Tracker {
    prev: Option<u32>,
    pub takeoffs: Vec<Takeoff>,
}

impl Tracker {
    /// The rider's state before the first tick.
    pub fn begin(&mut self, state: u32) {
        self.prev = Some(state);
    }

    /// The rider after tick `t` (1-based count of ticks run), on wave slot
    /// `slot`.
    pub fn after(&mut self, t: usize, slot: u32, r: &RiderState) {
        let st = r.state;
        if let Some(prev) = self.prev {
            if matches!(prev, 5 | 6) && st == 2 {
                let class = r
                    .raw_player
                    .get(CLASS_WORD..CLASS_WORD + 4)
                    .map_or(u32::MAX, |b| u32::from_le_bytes(b.try_into().unwrap()));
                self.takeoffs.push(Takeoff {
                    tick: t,
                    slot,
                    class,
                    outcome: None,
                });
            } else if let Some(k) = self.takeoffs.last_mut().filter(|k| k.outcome.is_none()) {
                if st != 2 {
                    k.outcome = Some(if RIDING.contains(&st) {
                        Outcome::Rides
                    } else if st == LATE_STATE {
                        Outcome::Late
                    } else if st == WIPE_STATE {
                        Outcome::Wipe
                    } else {
                        Outcome::Other(st)
                    });
                }
            }
        }
        self.prev = Some(st);
    }

    /// The first take-off that has ended.
    pub fn first(&self) -> Option<&Takeoff> {
        self.takeoffs.iter().find(|k| k.outcome.is_some())
    }
}
