//! The beach census's take-off check as a test: rows named by number, the
//! level table read at run time (`examples/common/census_carve.rs`).

use ksps_formats::engine::Session;
use ksps_formats::engine::testdata;

#[path = "../examples/common/census_carve.rs"]
mod census_carve;
use census_carve::{Outcome, Takeoff, Tracker, carve, level_table};

/// The census carve on level-table row `row` with `seed`: the first
/// take-off that starts after the first respawn and ends, within `cap`
/// ticks.
///
/// The session-start take-off (tick 1: the script holds the stand-up button
/// on the first tick in state 5) is left out: it classes late on 18 of the
/// 25 rows, the recorded rows 11 and 12 among them, so it says nothing
/// about one beach (`beach_census`, "first take-off rides").
fn first_takeoff_after_respawn(row: usize, seed: u32, cap: usize) -> Option<Takeoff> {
    let game = testdata::game();
    let Some(game) = game else {
        testdata::skip("no game install for the census take-off");
        return None;
    };
    let levels = level_table(&game).expect("the level table");
    let level = levels.get(row).expect("the row");
    let mut s = Session::with_seed(&game, &level.id, seed).expect("the session");
    let mut tracker = Tracker::default();
    tracker.begin(s.rider().state);
    let mut prone = 0usize;
    let mut respawned: Option<usize> = None;
    for t in 0..cap {
        let state = s.rider().state;
        prone = if matches!(state, 5 | 6) { prone + 1 } else { 0 };
        let slot = s.timeline().wave;
        let seeds = s.seeds().len();
        s.tick(carve(t, state, prone.saturating_sub(1), 0));
        if respawned.is_none() && s.seeds().len() > seeds {
            respawned = Some(t + 1);
        }
        tracker.after(t + 1, slot, s.rider());
        if let Some(r) = respawned
            && let Some(k) = tracker
                .takeoffs
                .iter()
                .find(|k| k.tick > r && k.outcome.is_some())
        {
            return Some(*k);
        }
    }
    panic!("row {row} seed {seed}: no take-off after a respawn ended in {cap} ticks");
}

/// Row 6 is level 6, whose take-off ratio has `v` doubled
/// (`FUN_004cdc10`, TAKEOFF.md 2.1). With the census carve its first
/// take-off after a respawn rides, on every census seed; with `v` not
/// doubled it classes 8 and goes late (`0x56`), then wipes out.
#[test]
fn row_6_first_takeoff_rides() {
    for seed in [1, 7, 13] {
        let Some(k) = first_takeoff_after_respawn(6, seed, 1800) else {
            return;
        };
        assert_eq!(k.outcome, Some(Outcome::Rides), "seed {seed}: {k:?}");
        assert!(k.class < 5, "seed {seed}: class {} is late", k.class);
    }
}
