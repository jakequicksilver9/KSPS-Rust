use super::*;
use crate::engine::session::Session;
use crate::engine::state::Inputs;
use crate::engine::testdata;
use crate::install::{DirInstall, Install, MemInstall};

fn exe_of(game: &std::path::Path) -> Vec<u8> {
    for d in [game.to_path_buf(), game.join("Game")] {
        for n in ["kspsOLD.exe", "ksps.exe"] {
            if let Ok(b) = std::fs::read(d.join(n)) {
                if ExeTables::from_exe(&b).is_some() {
                    return b;
                }
            }
        }
    }
    panic!("no executable of the expected build");
}

#[test]
fn tables_roundtrip() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let t = ExeTables::from_exe(&exe_of(&game)).unwrap();
    let bytes = t.to_bytes();
    assert_eq!(ExeTables::from_bytes(&bytes), Some(t.clone()));
    assert!(bytes.len() < 20_000, "{} bytes", bytes.len());
    eprintln!("TABLES.KXT: {} bytes", bytes.len());
}

/// Tables with both required sections at their sizes.
fn valid() -> ExeTables {
    ExeTables {
        crash: vec![0; CRASH_LEN],
        rows: vec![0; ROW_TABLE.2 * ROW_USED],
        ..Default::default()
    }
}

#[test]
fn empty_required_sections_are_rejected() {
    assert!(ExeTables::from_bytes(&ExeTables::default().to_bytes()).is_none());
    let mut t = valid();
    t.rows.clear();
    assert!(ExeTables::from_bytes(&t.to_bytes()).is_none());
    let mut t = valid();
    t.crash.clear();
    assert!(ExeTables::from_bytes(&t.to_bytes()).is_none());
    // A section length that would overflow the offset.
    let mut b = valid().to_bytes();
    b[8] = 1;
    b.truncate(12);
    b.extend_from_slice(b"ZZZZ");
    b.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(ExeTables::from_bytes(&b).is_none());
}

#[test]
fn texture_index_and_demo_map_roundtrip() {
    let mut t = valid();
    assert_eq!(t.texture_index(), None);
    assert_eq!(t.demo_map(), None);
    let idx = vec![
        TextureEntry { key: "A.DDS".into(), stash: "B/C.ST2".into(), offset: 0x1_0000_0010, size: 7 },
        TextureEntry { key: "D.IFL".into(), stash: "E.ST2".into(), offset: 3, size: u32::MAX },
    ];
    let demos = vec![("ONE".to_string(), "DEMOS/X.rpl".to_string())];
    t.set_texture_index(&idx);
    t.set_demo_map(&demos);
    let back = ExeTables::from_bytes(&t.to_bytes()).unwrap();
    assert_eq!(back.texture_index(), Some(idx));
    assert_eq!(back.demo_map(), Some(demos));
    assert_eq!(back, t);
    // Derived but empty is a zero count, not "not derived".
    let mut e = valid();
    e.set_texture_index(&[]);
    e.set_demo_map(&[]);
    let back = ExeTables::from_bytes(&e.to_bytes()).unwrap();
    assert_eq!(back.texture_index(), Some(Vec::new()));
    assert_eq!(back.demo_map(), Some(Vec::new()));
    // A truncated section does not parse.
    let mut bad = t.to_bytes();
    let at = bad.windows(4).position(|w| w == b"TIDX").unwrap();
    let len = u32::from_le_bytes(bad[at + 4..at + 8].try_into().unwrap());
    bad[at + 4..at + 8].copy_from_slice(&(len - 1).to_le_bytes());
    bad.remove(at + 8 + len as usize - 1);
    assert!(ExeTables::from_bytes(&bad).is_none());
}

#[test]
fn bytes_are_versioned_and_extensible() {
    assert!(ExeTables::from_exe(&[0u8; 100]).is_none());
    let t = valid();
    let mut b = t.to_bytes();
    assert_eq!(&b[..4], b"KXT1");
    assert_eq!(b[4], 2);
    // Unknown section: kept across a round trip.
    b[8] += 1;
    b.extend_from_slice(b"ZZZZ");
    b.extend_from_slice(&3u32.to_le_bytes());
    b.extend_from_slice(&[1, 2, 3]);
    let u = ExeTables::from_bytes(&b).unwrap();
    assert_eq!(u.to_bytes(), {
        let mut v = b.clone();
        // Known sections first, then extras, as written.
        v.truncate(v.len());
        v
    });
    // Wrong magic, wrong version, truncation, trailing bytes.
    let good = t.to_bytes();
    let mut bad = good.clone();
    bad[0] = b'X';
    assert!(ExeTables::from_bytes(&bad).is_none());
    let mut bad = good.clone();
    bad[4] = 3;
    assert!(ExeTables::from_bytes(&bad).is_none());
    assert!(ExeTables::from_bytes(&good[..good.len() - 1]).is_none());
    let mut bad = good.clone();
    bad.push(0);
    assert!(ExeTables::from_bytes(&bad).is_none());
    // A known section of the wrong size.
    let mut bad = valid().to_bytes();
    bad[8] = 1;
    bad.truncate(12);
    bad.extend_from_slice(b"CRSH");
    bad.extend_from_slice(&1u32.to_le_bytes());
    bad.push(0);
    assert!(ExeTables::from_bytes(&bad).is_none());
}

/// Tricks and crashes: a stick stream with the trick buttons pressed.
fn stream() -> Vec<Inputs> {
    (0..1200u32)
        .map(|t| Inputs {
            stick_x: if (t / 60) % 2 == 0 { 0.8 } else { -0.8 },
            stick_y: if t < 100 { 1.0 } else { ((t % 120) as f32 / 60.0 - 1.0) * 0.9 },
            buttons: [0, 1, 2, 4, 8, 3, 5, 9][((t / 20) % 8) as usize],
        })
        .collect()
}

#[test]
fn session_without_exe_uses_tables() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let dir = DirInstall::new(&game);
    let mut mem = MemInstall::new();
    for f in dir.files() {
        mem.insert(&f, dir.read(&f).unwrap());
    }
    // Through the byte form, as a pack carries it.
    let t = ExeTables::from_bytes(&ExeTables::from_exe(&exe_of(&game)).unwrap().to_bytes()).unwrap();
    mem.set_tables(t);
    let mut a = Session::with_seed(&game, "SEBASTIAN", 7).unwrap();
    let mut b = Session::from_install(&mem, "SEBASTIAN", 7).unwrap();
    for (n, i) in stream().into_iter().enumerate() {
        a.tick(i.clone());
        b.tick(i);
        assert_eq!(a.rider(), b.rider(), "rider at tick {n}");
        assert_eq!(a.wave(), b.wave(), "wave at tick {n}");
    }
    // The tricks table came through: a session without tables has none.
    let bare = {
        let mut m = MemInstall::new();
        for f in dir.files() {
            m.insert(&f, dir.read(&f).unwrap());
        }
        m
    };
    assert!(crate::engine::trick::load_table_in(&bare).is_none());
    assert!(crate::engine::trick::load_table_in(&mem).is_some());
}

#[test]
fn derived_tables_roundtrip() {
    let Some(game) = testdata::game() else {
        testdata::skip("no game install");
        return;
    };
    let t = ExeTables::derive(&DirInstall::new(&game)).expect("derived");
    assert!(!t.clips().expect("clips").is_empty());
    for name in STASH_FILES {
        assert!(t.stash_file(name).is_some(), "{name}");
    }
    assert!(!crate::levelobj::board_files(&DirInstall::new(&game)).is_empty());
    let bytes = t.to_bytes();
    assert_eq!(ExeTables::from_bytes(&bytes), Some(t));
    eprintln!("TABLES.KXT v2: {} bytes", bytes.len());
    // A truncated derived section is refused.
    assert!(ExeTables::from_bytes(&bytes[..bytes.len() - 5]).is_none());
}
