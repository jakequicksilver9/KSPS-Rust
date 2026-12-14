//! Plan 11 Task 6 (B3): the wave timeline on the beach rows recorded live in
//! b3-batch1/b3-batch2 (`captures/compare/plan11_b3_row*.snap`). The full
//! check is `timelinecheck` (single and free runs, rolls ORACLE-FED); this
//! test keeps the single steps, from each record's own words
//! (WAVE_TIMELINE.md 7 "Starting from a record"), bit-exact on every row
//! listed in `CHECKED_BEACHES` by this task, skipping the ticks that install
//! a keyframe or start a wave (their rolls are ORACLE-FED).

use ksps_formats::engine::state::WaveGlobals;
use ksps_formats::engine::testdata;
use ksps_formats::engine::timeline::{CHECKED_BEACHES, Rolls, Timeline, w2};
use ksps_formats::engine::{WaveSetup, frame_from};
use ksps_formats::snapshot;

/// (level-table row, the level id the recording's header names, files).
const ROWS: &[(u32, &str, &[&str])] = &[
    (0, "ANTARCTICA", &["a", "b"]),
    (1, "BELLS", &["a", "b"]),
    (2, "CORTESBANK", &["a", "b"]),
    (3, "GLAND", &["a", "b"]),
    (4, "JAWS", &["a", "b"]),
    (5, "JEFFERSONBAY", &["a", "b"]),
    (6, "MAVERICKS", &["a", "c"]),
    (7, "MUNDAKA", &["a", "b"]),
    (23, "TEAEVE", &["a", "b"]),
];

fn check_file(game: &std::path::Path, id: &str, file: &str) -> usize {
    let snap = testdata::captures().join("compare").join(file);
    let Ok((header, records)) = snapshot::open(&snap) else {
        testdata::skip(&format!("no recording {file}"));
        return usize::MAX;
    };
    assert_eq!(header.beach.to_ascii_uppercase(), id, "{file}");
    let first = WaveSetup::load(game, id, 0).unwrap();
    let mut setups = vec![first];
    for w in 1..setups[0].beach_rows {
        setups.push(WaveSetup::load(game, id, w).unwrap());
    }
    let refs: Vec<&WaveSetup> = setups.iter().collect();
    let frames: Vec<_> = records.map(|r| frame_from(&header, &r)).collect();
    let mut checked = 0;
    for pair in frames.windows(2) {
        let (Some(a), Some(b)) = (&pair[0], &pair[1]) else {
            continue;
        };
        if b.frame != a.frame + 1 {
            continue;
        }
        let mut t = Timeline::from_wave(&refs, &a.wave, Rolls::Lcg(0)).unwrap();
        let before = (t.mode, t.cursor, t.starts[t.mode as usize]);
        t.tick(b.dt, Some(a.rider.body_pos[0]));
        if b.wave.clock == 0.0 || (t.mode, t.cursor, t.starts[t.mode as usize]) != before {
            continue;
        }
        let mut w = a.wave.clone();
        t.write(&mut w);
        assert_eq!(w.raw, b.wave.raw, "{file} frame {}", b.frame);
        let e = |w: &WaveGlobals, o: usize, n: usize| w.extra.as_ref().unwrap()[o..o + n].to_vec();
        assert_eq!(e(&w, 0, 4), e(&b.wave, 0, 4), "{file} c, frame {}", b.frame);
        assert_eq!(
            e(&w, w2::COLS, 200),
            e(&b.wave, w2::COLS, 200),
            "{file} render columns, frame {}",
            b.frame
        );
        checked += 1;
    }
    checked
}

#[test]
fn b3_rows_single_steps_match_their_recordings() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    for &(row, id, files) in ROWS {
        assert!(CHECKED_BEACHES.contains(&id), "row {row} {id} not in CHECKED_BEACHES");
        for s in files {
            let file = format!("plan11_b3_row{row}_{s}.snap");
            let n = check_file(&game, id, &file);
            if n == usize::MAX {
                return;
            }
            assert!(n > 500, "{file}: only {n} single steps checked");
        }
    }
}
