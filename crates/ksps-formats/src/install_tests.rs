use super::*;
use crate::engine::session::Session;
use crate::engine::state::Inputs;
use crate::engine::testdata;

/// A deterministic stick stream: alternating carves with the paddle held,
/// 1200 ticks.
fn stream() -> Vec<Inputs> {
    (0..1200u32)
        .map(|t| {
            let turn = (t / 90) % 2;
            let phase = (t % 90) as f32 / 90.0;
            Inputs {
                stick_x: if turn == 0 { 0.2 + 0.7 * phase } else { -0.2 - 0.7 * phase },
                stick_y: if t < 120 { 1.0 } else { 0.3 * (phase * 6.28).sin() },
                buttons: if t % 240 < 40 { 1 } else { 0 },
            }
        })
        .collect()
}

fn mem_of(dir: &DirInstall) -> MemInstall {
    let mut m = MemInstall::new();
    for f in dir.files() {
        m.insert(&f, dir.read(&f).expect("file readable"));
    }
    m.set_tables(dir.exe_tables().expect("executable tables"));
    m
}

fn frames_equal(game: &std::path::Path, mem: &MemInstall, beach: &str) {
    let mut a = Session::with_seed(game, beach, 7).expect("dir session");
    let mut b = Session::from_install(mem, beach, 7).expect("mem session");
    for (t, i) in stream().into_iter().enumerate() {
        a.tick(i.clone());
        b.tick(i);
        assert_eq!(a.rider(), b.rider(), "{beach}: rider at tick {t}");
        assert_eq!(a.wave(), b.wave(), "{beach}: wave at tick {t}");
    }
    assert_eq!(a.seeds(), b.seeds(), "{beach}: seeds");
}

#[test]
fn from_install_matches_with_seed() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let mem = mem_of(&DirInstall::new(&game));
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR"] {
        frames_equal(&game, &mem, beach);
    }
}

#[test]
fn recording_lists_opened_files() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let rec = RecordingInstall::new(DirInstall::new(&game));
    Session::from_install(&rec, "SEBASTIAN", 7).expect("session");
    let opened = rec.opened();
    for want in ["BEACHES/SEBASTIA.ST2", "DEMOS/REPLAY8.RPL"] {
        // The install root is the game folder, so the files sit under `Game/Data/`.
        assert!(opened.iter().any(|p| p.ends_with(want)), "{want} not opened");
    }
    let mut sorted = opened.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(opened, sorted);
}

#[test]
fn mem_install_lookup_ignores_case() {
    let mut m = MemInstall::new();
    m.insert("Data/System.ST2", vec![1u8, 2].into());
    assert_eq!(m.read("DATA/SYSTEM.st2").as_deref(), Some(&[1u8, 2][..]));
    assert_eq!(m.files(), vec!["Data/System.ST2".to_string()]);
    assert!(m.read("DATA/OTHER.ST2").is_none());
    assert!(m.exe_tables().is_none());
}

#[test]
fn subset_install_does_not_get_the_full_installs_cache() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let dir = DirInstall::new(&game);
    // Fill the process caches from the full install first.
    assert!(crate::engine::takeoff::load_clip_lengths_in(&dir).is_some());
    assert!(crate::engine::trick::load_table_in(&dir).is_some());
    assert!(dir.id().is_some());

    let mut m = MemInstall::new();
    for f in dir.files() {
        if !f.to_ascii_uppercase().ends_with("DEMOS/REPLAY8.RPL") {
            m.insert(&f, dir.read(&f).unwrap());
        }
    }
    // No tables set either.
    assert_ne!(m.id(), dir.id());
    assert!(crate::engine::takeoff::load_clip_lengths_in(&m).is_none());
    assert!(crate::engine::trick::load_table_in(&m).is_none());
    // Two instances never share an id; a change gives a new one.
    let before = m.id();
    m.insert("X.TXT", vec![0u8].into());
    assert_ne!(before, m.id());
    assert_ne!(MemInstall::new().id(), MemInstall::new().id());
}
