use super::*;
use crate::engine::session::Session;
use crate::engine::state::Inputs;
use crate::engine::testdata;

/// A deterministic input stream: alternating carves, the paddle, and the
/// trick buttons in turn (tricks and crashes), 3000 ticks.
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

fn mem_of(dir: &DirInstall) -> MemInstall {
    let mut m = MemInstall::new();
    for f in dir.files() {
        m.insert(&f, dir.read(&f).expect("file readable"));
    }
    m.set_tables(dir.exe_tables().expect("executable tables"));
    m
}

fn hash_of(s: &Session) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", s.rider()).hash(&mut h);
    format!("{:?}", s.wave()).hash(&mut h);
    format!("{:?}", s.pelvis_bone()).hash(&mut h);
    format!("{:?}", s.notes()).hash(&mut h);
    format!("{:?}", s.seeds()).hash(&mut h);
    format!("{:?}", s.timers()).hash(&mut h);
    h.finish()
}

fn setup_facts(s: &Session) -> String {
    let u = s.setup();
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        u.crash_table, u.tricks, u.clip_lengths, u.clip_roots, u.clip_pelvis, u.tuning
    )
}

fn frames_equal(game: &std::path::Path, mem: &MemInstall, beach: &str) {
    let mut a = Session::with_seed(game, beach, 7).expect("dir session");
    let mut b = Session::from_install(mem, beach, 7).expect("mem session");
    assert!(a.setup().crash_table.is_some() && a.setup().tricks.is_some());
    assert_eq!(setup_facts(&a), setup_facts(&b), "{beach}: setup tables");
    let mut chain = 0u64;
    for (t, i) in stream().into_iter().enumerate() {
        a.tick(i.clone());
        b.tick(i);
        assert_eq!(hash_of(&a), hash_of(&b), "{beach}: state at tick {t}");
        chain = chain.rotate_left(5) ^ hash_of(&a);
    }
    eprintln!("{beach}: chain {chain:016x}");
}

#[test]
fn from_install_matches_with_seed() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let mem = mem_of(&DirInstall::new(&game));
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR", "PIPELINE"] {
        frames_equal(&game, &mem, beach);
    }
}

/// Every wave setup of a beach and its level data, as text.
fn all_setups_and_level(inst: &dyn Install, beach: &str) -> (Vec<String>, String) {
    use crate::engine::surface::WaveSetup;
    let first = WaveSetup::load_in(inst, beach, 0).expect("setup 0");
    let n = first.beach_rows;
    let mut v = vec![format!("{first:?}")];
    for w in 1..n {
        v.push(format!("{:?}", WaveSetup::load_in(inst, beach, w).expect("setup")));
    }
    let level = format!("{:?}", crate::levelobj::LevelData::load_in(inst, beach).expect("level"));
    (v, level)
}

#[test]
fn every_setup_and_the_level_match_across_installs() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let dir = DirInstall::new(&game);
    let full = mem_of(&dir);
    for beach in ["SEBASTIAN", "TRESTLES", "INDOOR", "PIPELINE"] {
        // The subset: only the files the engine opens for this beach.
        let rec = RecordingInstall::new(DirInstall::new(&game));
        let want = all_setups_and_level(&rec, beach);
        let mut subset = MemInstall::new();
        for f in rec.opened() {
            subset.insert(&f, dir.read(&f).expect("opened file readable"));
        }
        subset.set_tables(dir.exe_tables().expect("executable tables"));
        assert!(want.0.len() >= 1);
        assert_eq!(all_setups_and_level(&full, beach), want, "{beach}: full install");
        assert_eq!(all_setups_and_level(&subset, beach), want, "{beach}: subset install");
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

/// The first copy of `SYSTEM.ST2` in `base` with its scoring text's
/// numbers changed (digit by digit, so every length stays).
fn with_other_scoring(base: &MemInstall) -> MemInstall {
    let name = base
        .files()
        .into_iter()
        .find(|f| f.to_ascii_uppercase().ends_with("SYSTEM.ST2"))
        .expect("SYSTEM.ST2");
    let mut bytes = base.read(&name).unwrap().to_vec();
    let (start, len) = {
        let stash = crate::st2::Stash::parse(&bytes).unwrap();
        let e = stash
            .entries
            .iter()
            .find(|e| e.name().is_ok_and(|n| n.to_ascii_uppercase().ends_with("SCORING.DAT")))
            .expect("SCORING.DAT");
        let p = stash.payload(e).unwrap();
        (p.as_ptr() as usize - bytes.as_ptr() as usize, p.len())
    };
    // Every numeric value token (the odd words, before any `//`).
    let text = bytes[start..start + len].to_vec();
    let (mut word, mut at, mut comment) = (0usize, 0usize, false);
    while at < text.len() {
        if text[at] == b'\n' {
            comment = false;
        }
        if comment || text[at].is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if text[at] == b'/' && text.get(at + 1) == Some(&b'/') {
            comment = true;
            continue;
        }
        let end = (at..text.len()).find(|&i| text[i].is_ascii_whitespace()).unwrap_or(text.len());
        if word % 2 == 1 && std::str::from_utf8(&text[at..end]).is_ok_and(|w| w.parse::<f32>().is_ok()) {
            for i in at..end {
                if bytes[start + i].is_ascii_digit() {
                    bytes[start + i] = b'0' + (bytes[start + i] - b'0' + 1) % 10;
                }
            }
        }
        word += 1;
        at = end;
    }
    let mut m = MemInstall::new();
    for f in base.files() {
        if f == name {
            m.insert(&f, bytes.clone().into());
        } else {
            m.insert(&f, base.read(&f).unwrap());
        }
    }
    m.set_tables(base.exe_tables().unwrap());
    m
}

#[test]
fn two_installs_score_with_their_own_constants() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let a_inst = mem_of(&DirInstall::new(&game));
    let b_inst = with_other_scoring(&a_inst);
    let ta = crate::engine::points::tuning_of(&a_inst).expect("tuning A");
    let tb = crate::engine::points::tuning_of(&b_inst).expect("tuning B");
    assert_ne!(ta, tb, "the patched scoring table must differ");
    // Both sessions alive; the later start must not change the earlier.
    let mut a = Session::from_install(&a_inst, "SEBASTIAN", 7).unwrap();
    let mut b = Session::from_install(&b_inst, "SEBASTIAN", 7).unwrap();
    assert_eq!(a.setup().tuning.as_deref(), Some(&*ta));
    assert_eq!(b.setup().tuning.as_deref(), Some(&*tb));
    for i in stream().into_iter().take(600) {
        a.tick(i.clone());
        b.tick(i);
    }
    assert_eq!(a.setup().tuning.as_deref(), Some(&*ta));
    assert_eq!(b.setup().tuning.as_deref(), Some(&*tb));
    // A fresh session on A after B ran matches the one that ran alongside B.
    let mut a2 = Session::from_install(&a_inst, "SEBASTIAN", 7).unwrap();
    for i in stream().into_iter().take(600) {
        a2.tick(i);
    }
    assert_eq!(hash_of(&a), hash_of(&a2));
}

/// The path with everything up to and including its `Data/` folder dropped,
/// as a pack names it.
fn pack_path(p: &str) -> String {
    match p.to_ascii_uppercase().rfind("DATA/") {
        Some(i) => p[i + 5..].to_string(),
        None => p.to_string(),
    }
}

/// The surfer's stash the viewer pairs with every beach by default.
const DEFAULT_SURFER: &str = "SURFERS/KELLYSLA.ST2";

/// A session on shared files + one beach's files + the default surfer + the
/// derived tables matches the full install, tick for tick, at every beach
/// that starts. The files are named by the engine (`beach_files`).
#[test]
fn subset_matches_full_install() {
    use crate::engine::exe_tables::{ExeTables, beach_files, beach_ids, shared_files};
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let dir = DirInstall::new(&game);
    let tables = ExeTables::derive(&dir).expect("derived tables");
    let ids = beach_ids(&dir);
    assert_eq!(ids.len(), 25, "{ids:?}");
    let shared = shared_files(&dir);
    eprintln!("shared files: {shared:?}");
    let mut started = 0;
    for beach in &ids {
        let Ok(mut full) = Session::with_seed(&game, beach, 7) else {
            eprintln!("{beach}: does not start on the full install; skipped");
            continue;
        };
        let mut m = MemInstall::new();
        let mut names: Vec<String> = shared.clone();
        names.extend(beach_files(&dir, beach));
        names.extend(
            dir.files()
                .into_iter()
                .filter(|f| f.to_ascii_uppercase().ends_with(&DEFAULT_SURFER.to_ascii_uppercase())),
        );
        for f in &names {
            m.insert(&pack_path(f), dir.read(f).expect("file readable"));
        }
        assert!(
            m.files().len() <= 3,
            "{beach}: {} files in the subset: {:?}",
            m.files().len(),
            m.files()
        );
        m.set_tables(ExeTables::from_bytes(&tables.to_bytes()).expect("tables round trip"));
        let mut sub = Session::from_install(&m, beach, 7).expect("subset session");
        assert_eq!(setup_facts(&full), setup_facts(&sub), "{beach}: setup tables");
        let mut chain = 0u64;
        for (t, i) in stream().into_iter().take(1200).enumerate() {
            full.tick(i.clone());
            sub.tick(i);
            assert_eq!(hash_of(&full), hash_of(&sub), "{beach}: state at tick {t}");
            chain = chain.rotate_left(5) ^ hash_of(&full);
        }
        eprintln!("{beach}: {} files, chain {chain:016x}", m.files().len());
        started += 1;
    }
    eprintln!("subset matches on {started}/{}", ids.len());
    assert!(started >= 20, "only {started} beaches start");
}
