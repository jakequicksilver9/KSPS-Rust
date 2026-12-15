//! Tests' install on disk: the game reads no file system itself, so its
//! tests reach the game folder through `ksps_formats`'s [`DirInstall`],
//! keeping the last few files read so a payload read does not reread its
//! stash. (The viewer's own `DirData` seeks instead.)
use std::path::Path;
use std::sync::{Arc, Mutex};

use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::install::{DirInstall, Install};

use crate::data::GameData;

/// How many whole files [`DirData`] keeps.
const KEEP: usize = 8;

pub struct DirData {
    inner: DirInstall,
    files: Vec<String>,
    kept: Mutex<Vec<(String, Arc<[u8]>)>>,
}

impl DirData {
    pub fn new(game_dir: &Path) -> DirData {
        let inner = DirInstall::new(game_dir);
        let files = inner.files();
        DirData {
            inner,
            files,
            kept: Mutex::new(Vec::new()),
        }
    }
}

impl Install for DirData {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        let key = path.to_ascii_uppercase();
        if let Ok(kept) = self.kept.lock()
            && let Some((_, b)) = kept.iter().find(|(k, _)| *k == key)
        {
            return Some(b.clone());
        }
        let b = self.inner.read(path)?;
        if let Ok(mut kept) = self.kept.lock() {
            if kept.len() >= KEEP {
                kept.remove(0);
            }
            kept.push((key, b.clone()));
        }
        Some(b)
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
        self.files.iter().any(|f| f.eq_ignore_ascii_case(path))
    }
    fn failed(&self, _path: &str) -> bool {
        false
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
}
