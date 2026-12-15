use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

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
            eprintln!("first load (shared+SEBASTIAN+surfer): {first} B");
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
    // The full install with no tables: the viewer's scan.
    let scan: Arc<dyn ksps_game::data::GameData> = Arc::new(Listed::new(&game));
    let beaches = pack_beaches(&dir).unwrap();
    assert!(beaches.len() >= 20, "{} beaches", beaches.len());
    for beach in &beaches {
        let t0 = std::time::Instant::now();
        let sub = read_pack_for(&dir, Some(beach)).unwrap();
        // Its own stash, and another beach's only where the full install
        // resolves one of its textures there (a variant such as BELLSNIGHT
        // takes its day beach's art: the first stash in path order wins).
        let tables = sub.pack_tables().expect("the pack's tables").clone();
        let stash = beach_stash(&sub, &tables, beach).unwrap();
        assert!(sub.files().contains(&stash), "{beach}: no {stash}");
        let others: Vec<String> = sub
            .files()
            .into_iter()
            .filter(|f| f.to_ascii_uppercase().starts_with("BEACHES/") && *f != stash)
            .collect();
        if !others.is_empty() {
            let idx = tables.texture_index().unwrap();
            for o in &others {
                assert!(idx.iter().any(|e| e.stash == *o), "{beach}: holds {o}, which no texture resolves to");
            }
            eprintln!("{beach}: also {others:?} (textures resolve there)");
        }
        let mut a = Session::from_install(&full, beach, 7).unwrap();
        let mut b = Session::from_install(&sub, beach, 7).unwrap();
        same_frames(&mut a, &mut b, beach, 600);
        let n = sub.files().len();
        // The game's load of the beach, rider and board included, from the
        // same files: every texture it decodes is the full install's.
        let s = load_with_rider(Arc::new(sub), &stash).unwrap_or_else(|e| panic!("{beach}: {e}"));
        let f = load_with_rider(scan.clone(), &stash).unwrap_or_else(|e| panic!("{beach} full: {e}"));
        let images = |r: &ksps_game::assets::LoadedBeach| {
            let mut v: Vec<(String, Option<Vec<u8>>)> =
                r.record.images.iter().map(|(k, i)| (k.clone(), i.data.clone())).collect();
            v.sort();
            v
        };
        let (si, fi) = (images(&s), images(&f));
        assert_eq!(
            si.iter().map(|x| &x.0).collect::<Vec<_>>(),
            fi.iter().map(|x| &x.0).collect::<Vec<_>>(),
            "{beach}: decoded textures differ"
        );
        assert!(si == fi, "{beach}: texture bytes differ");
        assert!(s.index.cached_bytes() > 0);
        eprintln!("{beach}: {n} files, 600 ticks equal, beach and rider load, {} textures ({:?})", si.len(), t0.elapsed());
    }
}

/// W1 step 2: the first load (shared + SEBASTIAN + surfer, brotli) is at
/// most 25 MB.
#[test]
fn first_load_is_at_most_25_mb() {
    let Some(dir) = pack_dir() else { return };
    let first = load_br(&dir, "SEBASTIAN").unwrap();
    eprintln!("first load {first} B");
    assert!(first <= 25_000_000, "first load {first} B");
    for b in pack_beaches(&dir).unwrap() {
        eprintln!("  {b}: {} B with shared and surfer", load_br(&dir, &b).unwrap());
    }
    assert!(read_pack_for(&dir, Some("NOWHERE")).is_err());
}

#[test]
fn refuses_v1_tables_and_bad_files() {
    let mut v1 = b"KXT1".to_vec();
    v1.extend_from_slice(&1u32.to_le_bytes());
    v1.extend_from_slice(&0u32.to_le_bytes());
    assert!(check_tables_v2(&v1).is_err());
    // Version 2 with the derived sections empty.
    let mut v2 = b"KXT1".to_vec();
    v2.extend_from_slice(&2u32.to_le_bytes());
    v2.extend_from_slice(&0u32.to_le_bytes());
    assert!(check_tables_v2(&v2).is_err());
    assert_eq!(pack_path("Game/Data/BEACHES/X.ST2"), "BEACHES/X.ST2");
    assert_eq!(pack_path("Game\\data\\SYSTEM.ST2"), "SYSTEM.ST2");
    assert_eq!(pack_path("MYDATA/X.ST2"), "MYDATA/X.ST2");
    assert_eq!(pack_path("BEACHES/X.ST2"), "BEACHES/X.ST2");
}

#[test]
fn listed_has_its_own_id() {
    let Some(game) = data_dir() else { return testdata::skip("no game install") };
    let l = Listed::new(&game);
    let d = ksps_formats::install::DirInstall::new(&game);
    assert!(l.id().is_some());
    assert_ne!(l.id(), d.id());
}

#[test]
fn set_has_no_exe_or_sounds() {
    let Some(dir) = pack_dir() else { return };
    let files = pack_files(&dir).unwrap();
    assert!(files.iter().any(|p| p.eq_ignore_ascii_case(DEFAULT_SURFER)));
    for p in &files {
        let u = p.to_ascii_uppercase();
        assert!(!u.ends_with(".EXE") && !u.starts_with("SOUNDS/"), "{p}");
    }
}

/// The ride's clip names come from DEMOS/REPLAY8.RPL: every beach's start
/// reads it, so it is shared, and a rider loaded from the first load's
/// subset (shared + SEBASTIAN + surfer) has its clips by name.
#[test]
fn clip_names_ship_with_the_first_load() {
    let Some(dir) = pack_dir() else { return };
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).expect("manifest")).expect("json");
    let shared: Vec<&str> = m["shared"].as_array().expect("shared").iter().filter_map(|v| v.as_str()).collect();
    assert!(shared.contains(&"DEMOS/REPLAY8.RPL"), "shared: {shared:?}");
    let sub = read_pack_for(&dir, Some("SEBASTIAN")).expect("subset");
    let (rider, board) = ksps_game::ride::clip_names(&sub);
    assert!(!rider.is_empty(), "no rider clip names in the subset");
    assert!(!board.is_empty(), "no board clip names in the subset");
}
