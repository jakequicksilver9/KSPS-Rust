//! Every file read the game code makes goes through here.
//!
//! Today this is `std::fs`; the web build has no file system, so this is the one
//! place whose body changes when the install moves behind `ksps_formats`'s
//! `Install` trait. Game modules name `crate::data`, never `std::fs`.
use std::io;
use std::path::{Path, PathBuf};

use ksps_formats::st2;

pub use std::fs::{File, ReadDir};

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    std::fs::read_to_string(path)
}
pub fn read_dir(path: impl AsRef<Path>) -> io::Result<ReadDir> {
    std::fs::read_dir(path)
}
pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    std::fs::write(path, contents)
}
pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::create_dir_all(path)
}
pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::remove_file(path)
}
pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    std::fs::canonicalize(path)
}
pub fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}
pub fn is_dir(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_dir()
}
pub fn exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}

/// The game's `Game/Data` folder: `KSPS_DATA`, else the located install.
pub fn data_root() -> PathBuf {
    if let Some(p) = crate::dev_env::var_os("KSPS_DATA") {
        return PathBuf::from(p);
    }
    ksps_formats::engine::testdata::game()
        .map(|g| g.join("Game/Data"))
        .unwrap_or_default()
}

/// Read once per data root.
pub fn find_beachdata(root: &Path) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    // Read once per data root: the search reads whole stashes until it finds
    // the table, and a beach load asks for it a dozen times.
    type Table = Option<Vec<ksps_formats::beachdata::Beach>>;
    static FOUND: std::sync::Mutex<Vec<(PathBuf, Table)>> = std::sync::Mutex::new(Vec::new());
    if let Ok(found) = FOUND.lock()
        && let Some((_, t)) = found.iter().find(|(r, _)| r == root)
    {
        return t.clone();
    }
    let t = find_beachdata_uncached(root);
    if let Ok(mut found) = FOUND.lock() {
        found.push((root.to_path_buf(), t.clone()));
    }
    t
}

fn find_beachdata_uncached(root: &Path) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = self::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                continue;
            }
            let Ok(bytes) = self::read(&p) else { continue };
            let Ok(stash) = ksps_formats::st2::Stash::parse(&bytes) else {
                continue;
            };
            for entry in &stash.entries {
                if entry
                    .name()
                    .is_ok_and(|n| n.to_ascii_uppercase().ends_with("BEACHDATA.DAT"))
                {
                    return ksps_formats::beachdata::parse(stash.payload(entry).ok()?).ok();
                }
            }
        }
    }
    None
}
