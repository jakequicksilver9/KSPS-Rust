//! `WaveSetup::load` on the levels whose files the loader used to miss:
//! G-Land's two sessions (the `.BEACH` is named by BEACHDATA column 1,
//! `G-LAND`, not the id `GLAND`) and Open Sea (no `wave` line at all).

use ksps_formats::engine::surface::WaveSetup;
use ksps_formats::engine::testdata;
use std::path::PathBuf;

fn install() -> Option<PathBuf> {
    let g = testdata::game();
    if g.is_none() {
        testdata::skip("no game install for the beach loader");
    }
    g
}

/// GLAND's `.BEACH` is `G-LAND.BEACH` and GLAND2's `G-LAND2.BEACH`: the
/// names the engine opens.
#[test]
fn gland_sessions_load_by_level_name() {
    let Some(g) = install() else { return };
    for id in ["GLAND", "GLAND2"] {
        for slot in 0..3 {
            let s = WaveSetup::load(&g, id, slot).unwrap_or_else(|e| panic!("{id} {slot}: {e}"));
            assert_eq!(s.beach, id);
            assert_eq!(s.beach_rows, 3, "{id}");
            assert_eq!(s.beach_row.as_ref().map(|b| b.id()), Some(id));
            assert_eq!(s.wavedata.as_ref().map(|r| r.name.as_str()), Some(id));
            assert!(s.wave_file.eq_ignore_ascii_case("GLAND.WAVE"), "{}", s.wave_file);
        }
        assert!(WaveSetup::load(&g, id, 3).is_err());
    }
    // The level name reaches the same row and the same wave.
    let a = WaveSetup::load(&g, "GLAND", 1).unwrap();
    let b = WaveSetup::load(&g, "G-LAND", 1).unwrap();
    assert_eq!(b.beach_row.as_ref().map(|r| r.id()), Some("GLAND"));
    assert_eq!(format!("{:?}", a.row), format!("{:?}", b.row));
    assert_eq!(a.plane_y, b.plane_y);
}

/// Open Sea's `.BEACH` has no `wave` line: one default wave (`B`, scale 1,
/// life 60), the grid by the level name, WAVEDATA by BEACHDATA column 0, no
/// break script.
#[test]
fn open_sea_takes_the_default_wave() {
    let Some(g) = install() else { return };
    let s = WaveSetup::load(&g, "OPENSEA", 0).unwrap();
    assert_eq!(s.beach_rows, 1);
    assert_eq!(s.row.score, "B");
    assert_eq!(s.row.wave, ksps_formats::wave::DEFAULT_WAVE);
    assert_eq!(s.row.scale, 1.0);
    assert_eq!(s.row.life, 60.0);
    assert_eq!(s.wave_file, "OPEN SEA.WAVE");
    assert_eq!(s.wavedata.as_ref().map(|r| r.name.as_str()), Some("OPENSEA"));
    assert!(s.breaks.is_none());
    assert!(WaveSetup::load(&g, "OPENSEA", 1).is_err());
}

/// Names that already loaded pick the same file: spaced level names, and a
/// second `.BEACH` with no BEACHDATA row.
#[test]
fn beach_file_pick_keeps_the_old_names() {
    let Some(g) = install() else { return };
    for name in ["TEAEVE", "TEA EVE", "BELLSNIGHT", "JAWS2"] {
        let s = WaveSetup::load(&g, name, 0).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(s.beach_rows, 3, "{name}");
    }
}
