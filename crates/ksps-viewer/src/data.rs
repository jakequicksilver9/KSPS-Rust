//! The viewer's install: the game's data access ([`ksps_game::data`]) over a
//! directory on disk ([`DirData`]), the data directory ([`data_root`]) and
//! the file helpers the viewer's own tools use. The game crate reads no file
//! system; this is where the native one comes in.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use ksps_game::data::*;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::install::{DirInstall, Install};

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
    fn pack_tables(&self) -> Option<&ExeTables> {
        self.inner.pack_tables()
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



pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    std::fs::read_to_string(path)
}
pub fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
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


#[cfg(test)]
mod game_data_tests {
    use super::*;
    use std::sync::Arc;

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

