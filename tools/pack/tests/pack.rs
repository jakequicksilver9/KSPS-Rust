use std::path::PathBuf;
use std::sync::OnceLock;

use ksps_formats::engine::session::Session;
use ksps_formats::engine::state::Inputs;
use ksps_formats::engine::testdata;
use ksps_formats::install::Install;
use ksps_pack::*;

/// The tricks stream of the engine's install tests: carves, the paddle and the
/// trick buttons in turn.
fn stream() -> Vec<Inputs> {
    (0..3000u32)
        .map(|t| {
            let turn = (t / 90) % 2;
            let phase = (t % 90) as f32 / 90.0;
            Inputs {
                stick_x: if turn == 0 { 0.2 + 0.7 * phase } else { -0.2 - 0.7 * phase },
                stick_y: if t < 120 { 1.0 } else { 0.9 * (phase * 6.28).sin() },
                buttons: [0, 1, 2, 4, 8, 3, 5, 9][((t / 20) % 8) as usize],
            }
        })
        .collect()
}

fn state_of(s: &Session) -> String {
    format!("{:?}|{:?}|{:?}|{:?}|{:?}|{:?}", s.rider(), s.wave(), s.pelvis_bone(), s.notes(), s.seeds(), s.timers())
}

/// The install's `Game/Data` folder, which is what the tool takes. (Rooted at
/// the install's top folder every probe of the engine's loads misses its
/// first path form and falls back to scanning every stash: minutes, not seconds.)
fn data_dir() -> Option<PathBuf> {
    let game = testdata::game()?;
    Some(game.join("Game").join("Data")).filter(|p| p.exists()).or(Some(game))
}

fn pack_dir() -> Option<PathBuf> {
    static BUILT: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let game = data_dir().or_else(|| {
                testdata::skip("no game install");
                None
            })?;
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pack");
            // KSPS_PACK_REUSE=1: test the pack already in target/pack (a rebuild
            // is the slow part of a rerun).
            if std::env::var_os("KSPS_PACK_REUSE").is_some() && out.join("manifest.json").exists() {
                return Some(out);
            }
            let b = build_pack(&game, &out).expect("build pack");
            eprintln!("pack: raw {} B, brotli {} B, shared+surfer {} B", b.total_raw, b.total_br, b.base_br);
            let mut first = 0;
            for (k, v) in &b.beach_br {
                eprintln!("  {k}: {v} B own brotli");
                if k == "SEBASTIAN" {
                    first = b.base_br + v;
                }
            }
            eprintln!("engine-only first load (shared+SEBASTIAN+surfer): {first} B");
            Some(out)
        })
        .clone()
}

fn same_frames(a: &mut Session, b: &mut Session, what: &str, n: usize) {
    assert_eq!(state_of(a), state_of(b), "{what}: at start");
    for (t, i) in stream().into_iter().take(n).enumerate() {
        a.tick(i.clone());
        b.tick(i);
        assert_eq!(state_of(a), state_of(b), "{what}: tick {t}");
    }
}

#[test]
fn pack_session_matches_install() {
    let (Some(game), Some(dir)) = (data_dir(), pack_dir()) else { return };
    let mem = read_pack(&dir);
    let mut a = Session::with_seed(&game, "SEBASTIAN", 7).unwrap();
    let mut b = Session::from_install(&mem, "SEBASTIAN", 7).unwrap();
    same_frames(&mut a, &mut b, "SEBASTIAN", 1200);
    // Every beach in the manifest starts from the pack.
    for beach in pack_beaches(&dir).unwrap() {
        Session::from_install(&mem, &beach, 7).unwrap_or_else(|e| panic!("{beach}: {e:?}"));
    }
}

#[test]
fn subset_session_matches_install() {
    let (Some(game), Some(dir)) = (data_dir(), pack_dir()) else { return };
    // The same files as the directory, listed once (a directory install walks
    // the tree on every case-miss, which is slow for 25 session starts).
    let full = Listed::new(&game);
    let beaches = pack_beaches(&dir).unwrap();
    assert!(beaches.len() >= 20, "{} beaches", beaches.len());
    for beach in &beaches {
        let t0 = std::time::Instant::now();
        let sub = read_pack_for(&dir, Some(beach)).unwrap();
        assert!(sub.files().len() <= 3, "{beach}: {:?}", sub.files());
        let mut a = Session::from_install(&full, beach, 7).unwrap();
        let mut b = Session::from_install(&sub, beach, 7).unwrap();
        same_frames(&mut a, &mut b, beach, 600);
        eprintln!("{beach}: {} files, 600 ticks equal ({:?})", sub.files().len(), t0.elapsed());
    }
}

#[test]
fn refuses_v1_tables_and_bad_files() {
    let mut v1 = b"KXT1".to_vec();
    v1.extend_from_slice(&1u32.to_le_bytes());
    v1.extend_from_slice(&0u32.to_le_bytes());
    assert!(check_tables_v2(&v1).is_err());
    assert_eq!(pack_path("Game/Data/BEACHES/X.ST2"), "BEACHES/X.ST2");
}

#[test]
fn set_has_no_exe_or_sounds() {
    let Some(game) = data_dir() else { return testdata::skip("no game install") };
    let (set, real) = file_set(&Listed::new(&game)).unwrap();
    for p in real.keys() {
        let u = p.to_ascii_uppercase();
        assert!(!u.ends_with(".EXE") && !u.starts_with("SOUNDS/"), "{p}");
    }
    assert!(!set.surfers.is_empty());
}
