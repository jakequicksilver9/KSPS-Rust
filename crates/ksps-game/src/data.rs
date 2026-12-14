//! Every file read the game code makes goes through here.
//!
//! Today this is `std::fs`; the web build has no file system, so this is the one
//! place whose body changes when the install moves behind `ksps_formats`'s
//! `Install` trait. Game modules name `crate::data`, never `std::fs`.
use std::sync::Arc;

use bevy::prelude::Resource;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::install::{DirInstall, Install};

/// What the game reads its install through. Natively every file is on disk
/// already; in the browser files arrive by fetch, so a reader asks first.
pub trait GameData: Install {
    /// Start fetching `path` (no-op natively).
    fn request(&self, path: &str);
    /// Bytes are available to `read()`.
    fn ready(&self, path: &str) -> bool;
    /// The fetch gave up (404, network, CORS).
    fn failed(&self, path: &str) -> bool;
    /// Bytes done, bytes wanted.
    fn progress(&self) -> (u64, u64);
    /// `len` bytes at `offset` of `path`, for reading one payload of a stash
    /// without loading the rest; `None` when the file is absent or shorter.
    /// The default slices [`Install::read`] (an in-memory install, a recording
    /// one); a directory install seeks, and the browser's will answer with a
    /// ranged fetch.
    fn read_range(&self, path: &str, offset: u64, len: usize) -> Option<Vec<u8>> {
        let all = self.read(path)?;
        let start = usize::try_from(offset).ok()?;
        all.get(start..start.checked_add(len)?).map(<[u8]>::to_vec)
    }
}

impl GameData for ksps_formats::install::MemInstall {
    fn request(&self, _path: &str) {}
    fn ready(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
    fn failed(&self, _path: &str) -> bool {
        false
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
}

/// A recording install is game data too, so the files a beach load opens can
/// be listed (`RecordingInstall::opened`).
impl<I: Install> GameData for ksps_formats::install::RecordingInstall<I> {
    fn request(&self, _path: &str) {}
    fn ready(&self, path: &str) -> bool {
        self.files().iter().any(|f| f.eq_ignore_ascii_case(path))
    }
    fn failed(&self, _path: &str) -> bool {
        false
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
}

#[derive(Resource, Clone)]
pub struct Data(pub Arc<dyn GameData>);

/// An install in a directory on disk: nothing to fetch, ready means exists.
pub struct DirData {
    root: PathBuf,
    inner: DirInstall,
}

impl DirData {
    pub fn new(game_dir: &Path) -> DirData {
        DirData {
            root: game_dir.to_path_buf(),
            inner: DirInstall::new(game_dir),
        }
    }
}

impl Install for DirData {
    fn files(&self) -> Vec<String> {
        self.inner.files()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        self.inner.read(path)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }
    fn id(&self) -> Option<u64> {
        self.inner.id()
    }
}

impl GameData for DirData {
    fn request(&self, _path: &str) {}
    fn ready(&self, path: &str) -> bool {
        self.root.join(path).exists() || self.inner.read(path).is_some()
    }
    fn failed(&self, _path: &str) -> bool {
        false
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
    fn read_range(&self, path: &str, offset: u64, len: usize) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(self.root.join(path)).ok().or_else(|| {
            let hit = self.inner.files().into_iter().find(|f| f.eq_ignore_ascii_case(path))?;
            std::fs::File::open(self.root.join(hit)).ok()
        })?;
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut bytes = vec![0u8; len];
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }
}

#[cfg(test)]
mod game_data_tests {
    use super::*;

    #[test]
    fn dir_data_is_ready_when_the_file_exists() {
        let dir = std::env::temp_dir().join("ksps_dirdata_test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("A.bin"), [1u8, 2]).unwrap();
        let d = DirData::new(&dir);
        d.request("A.bin");
        assert!(d.ready("A.bin"));
        assert!(d.ready("a.BIN"));
        assert!(!d.ready("missing.bin"));
        assert!(!d.failed("missing.bin"));
        assert_eq!(&*d.read("A.bin").unwrap(), &[1u8, 2]);
        let data = Data(Arc::new(d));
        assert_eq!(data.0.progress(), (0, 0));
    }
}

use std::io;
use std::path::{Path, PathBuf};


pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    std::fs::read_to_string(path)
}
pub fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}
pub fn exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}


/// Every file under `root` (an install directory), as paths joined onto
/// `root`, in the install's own sorted order. Lists through [`Install::files`]
/// rather than walking directories, so the same code lists a browser's pack.
pub fn files(root: &Path) -> Vec<PathBuf> {
    DirData::new(root)
        .files()
        .into_iter()
        .map(|rel| root.join(rel))
        .collect()
}

/// The files under `root/dir` with extension `ext` (any case), by prefix and
/// suffix filter on [`Install::files`].
pub fn files_in(root: &Path, dir: &str, ext: &str) -> Vec<PathBuf> {
    let prefix = format!("{}/", dir.trim_end_matches('/'));
    DirData::new(root)
        .files()
        .into_iter()
        .filter(|rel| {
            rel.len() > prefix.len()
                && rel[..prefix.len()].eq_ignore_ascii_case(&prefix)
                && Path::new(rel).extension().is_some_and(|x| x.eq_ignore_ascii_case(ext))
        })
        .map(|rel| root.join(rel))
        .collect()
}

/// Every `.ST2` stash under `root`.
pub fn st2_files(root: &Path) -> Vec<PathBuf> {
    files(root)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")))
        .collect()
}

/// The first file under `root` whose name is `name` (any case).
pub fn find_by_name(root: &Path, name: &str) -> Option<PathBuf> {
    files(root).into_iter().find(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    })
}

/// The game's `Game/Data` folder: `KSPS_DATA`, else `KSPS_GAME`'s `Game/Data`,
/// else the install next to where the viewer is run. Tests also fall back to
/// the shared test-data lookup (a worktree finds the main checkout's install).
pub fn data_root() -> PathBuf {
    if let Some(p) = crate::dev_env::var_os("KSPS_DATA") {
        return PathBuf::from(p);
    }
    if let Some(g) = crate::dev_env::var_os("KSPS_GAME") {
        return PathBuf::from(g).join("Game/Data");
    }
    #[cfg(test)]
    if let Some(g) = ksps_formats::engine::testdata::game() {
        return g.join("Game/Data");
    }
    PathBuf::from("Kelly Slater's Pro Surfer/Game/Data")
}

/// `BEACHDATA.DAT`'s rows, read through the install; see [`beachdata_in`].
pub fn find_beachdata(root: &Path) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    beachdata_in(&DirInstall::new(root))
}

/// `BEACHDATA.DAT`'s rows from whichever stash holds it.
///
/// Read once per install (by [`Install::id`]): the search reads whole stashes
/// until it finds the table, and a beach load asks for it a dozen times. An
/// install without an id is read afresh each time.
pub fn beachdata_in(inst: &dyn Install) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    type Table = Option<Vec<ksps_formats::beachdata::Beach>>;
    static FOUND: std::sync::Mutex<Vec<(u64, Table)>> = std::sync::Mutex::new(Vec::new());
    let id = inst.id();
    if let Some(id) = id
        && let Ok(found) = FOUND.lock()
        && let Some((_, t)) = found.iter().find(|(r, _)| *r == id)
    {
        return t.clone();
    }
    let t = find_beachdata_uncached(inst);
    if let Some(id) = id
        && let Ok(mut found) = FOUND.lock()
    {
        found.push((id, t.clone()));
    }
    t
}

fn find_beachdata_uncached(inst: &dyn Install) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    for p in ksps_formats::install::st2_paths(inst) {
        let Some(bytes) = inst.read(&p) else { continue };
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
    None
}

/// The files of an install under `dir` with extension `ext` (any case), as
/// install paths, sorted.
pub fn list_in(inst: &dyn Install, dir: &str, ext: &str) -> Vec<String> {
    let prefix = format!("{}/", dir.trim_end_matches('/'));
    let mut v: Vec<String> = inst
        .files()
        .into_iter()
        .filter(|rel| {
            rel.len() > prefix.len()
                && rel[..prefix.len()].eq_ignore_ascii_case(&prefix)
                && Path::new(rel).extension().is_some_and(|x| x.eq_ignore_ascii_case(ext))
        })
        .collect();
    v.sort();
    v
}
