//! Plan 11 Task 6 (B3): the wave timeline on the beach rows recorded live in
//! b3-batch1/2/3/4 and the long rides (`captures/compare/plan11_b3_row*.snap`). The full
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

/// (level-table row, the level id the recording's header names, files, the
/// highest break stage the files reach: the stage-coverage note on
/// `CHECKED_BEACHES`).
const ROWS: &[(u32, &str, &[&str], u32)] = &[
    (0, "ANTARCTICA", &["a", "b"], 5),
    (1, "BELLS", &["a", "b", "long"], 5),
    (2, "CORTESBANK", &["a", "b", "long"], 0),
    (3, "GLAND", &["a", "b", "long"], 5),
    (4, "JAWS", &["a", "b"], 5),
    (5, "JEFFERSONBAY", &["a", "b", "long"], 5),
    (6, "MAVERICKS", &["a", "c"], 5),
    (7, "MUNDAKA", &["a", "b", "long4"], 5),
    (23, "TEAEVE", &["a", "b", "long2"], 5),
    (8, "PIPELINE", &["a", "b", "long"], 5),
    (10, "TEAHUPOO", &["a", "b", "long"], 5),
    (13, "COSMOS", &["a", "b"], 5),
    (14, "CURRENSPOINT", &["a", "b"], 5),
    (15, "BELLSNIGHT", &["a", "b", "long"], 5),
    (16, "GLAND2", &["a", "b", "long"], 5),
    (18, "KIRRA", &["a", "b"], 5),
    (19, "KIRRA2", &["a", "b"], 5),
    (21, "MUNDAKA2", &["a", "b", "long"], 5),
    (22, "TEANIGHT", &["a", "b", "long"], 5),
];

/// (single steps checked, highest stage recorded).
fn check_file(game: &std::path::Path, id: &str, file: &str) -> (usize, u32) {
    let snap = testdata::captures().join("compare").join(file);
    let Ok((header, records)) = snapshot::open(&snap) else {
        testdata::skip(&format!("no recording {file}"));
        return (usize::MAX, 0);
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
    let top = frames.iter().flatten().map(|f| f.wave.stage).max().unwrap_or(0);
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
    (checked, top)
}

#[test]
fn b3_rows_single_steps_match_their_recordings() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    for &(row, id, files, stage) in ROWS {
        assert!(CHECKED_BEACHES.contains(&id), "row {row} {id} not in CHECKED_BEACHES");
        let mut top = 0;
        for s in files {
            let file = format!("plan11_b3_row{row}_{s}.snap");
            let (n, t) = check_file(&game, id, &file);
            if n == usize::MAX {
                return;
            }
            assert!(n > 500, "{file}: only {n} single steps checked");
            top = top.max(t);
        }
        assert_eq!(top, stage, "row {row} {id}: highest stage recorded");
    }
}
