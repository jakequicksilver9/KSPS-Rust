//! Where the engine reads an install from.
//!
//! Everything the engine reads from the game's files goes through [`Install`]:
//! a directory on disk ([`DirInstall`]), a set of files in memory
//! ([`MemInstall`], what a browser has after downloading a pack) or a wrapper
//! that remembers which files were opened ([`RecordingInstall`], which is how
//! a pack is defined: by what the engine opens, not by a hand list).
//!
//! The executable is never a file of the install as far as the engine is
//! concerned; it is reached only through [`Install::exe_tables`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::engine::exe_tables::ExeTables;

/// The executable names, tried in this order in each folder.
const EXE_NAMES: [&str; 2] = ["kspsOLD.exe", "ksps.exe"];

pub trait Install: Send + Sync {
    /// Every file, as '/'-separated paths relative to the root, original case.
    fn files(&self) -> Vec<String>;
    /// A file's bytes; the lookup ignores ASCII case.
    fn read(&self, path: &str) -> Option<Arc<[u8]>>;
    /// The executable's tables: the crash table and the trick rows and lists
    /// (`ExeTables::from_exe`), or a pack's copy of them (`ExeTables::from_bytes`).
    fn exe_tables(&self) -> Option<ExeTables>;
    /// The identity of this install's contents, under which per-install
    /// results (clip facts, the trick table, the score constants) are cached
    /// for the life of the process, or `None` to read afresh each time. Two
    /// installs with different contents never share an id; an install whose
    /// contents change gives a new id.
    fn id(&self) -> Option<u64> {
        None
    }
    /// The derived tables (`ExeTables::derive`: clip facts and the small
    /// stash files) when the install carries them, as a pack does. The
    /// session start reads them instead of scanning every stash. A
    /// directory install has none and is scanned, as before.
    fn pack_tables(&self) -> Option<&ExeTables> {
        None
    }
}

/// The paths of the install's `.ST2` stashes (any case of the extension),
/// in `files()` order.
pub fn st2_paths(inst: &dyn Install) -> Vec<String> {
    inst.files()
        .into_iter()
        .filter(|p| {
            Path::new(p)
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("st2"))
        })
        .collect()
}


fn is_exe(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".exe")
}

/// An install in a directory on disk.
pub struct DirInstall {
    root: PathBuf,
}

impl DirInstall {
    pub fn new(game_dir: &Path) -> DirInstall {
        DirInstall {
            root: game_dir.to_path_buf(),
        }
    }

    fn walk(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![(self.root.clone(), String::new())];
        while let Some((dir, rel)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                let r = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                };
                if p.is_dir() {
                    stack.push((p, r));
                } else if !is_exe(&name) {
                    out.push(r);
                }
            }
        }
        out.sort();
        out
    }
}

impl Install for DirInstall {
    fn files(&self) -> Vec<String> {
        self.walk()
    }

    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        if let Ok(b) = std::fs::read(self.root.join(path)) {
            return Some(b.into());
        }
        let hit = self
            .walk()
            .into_iter()
            .find(|f| f.eq_ignore_ascii_case(path))?;
        std::fs::read(self.root.join(hit)).ok().map(Into::into)
    }

    /// The first executable of the expected build in the root, its `Game`
    /// folder or its parent (`kspsOLD.exe`, else `ksps.exe`).
    fn exe_tables(&self) -> Option<ExeTables> {
        let mut dirs = vec![self.root.clone(), self.root.join("Game")];
        if let Some(parent) = self.root.parent() {
            dirs.push(parent.to_path_buf());
        }
        for d in &dirs {
            for name in EXE_NAMES {
                let Ok(bytes) = std::fs::read(d.join(name)) else {
                    continue;
                };
                if let Some(t) = ExeTables::from_exe(&bytes) {
                    return Some(t);
                }
            }
        }
        None
    }

    fn id(&self) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let root = std::fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // Distinct from the in-memory ids, which count up from 1.
        0xd1_u8.hash(&mut h);
        root.hash(&mut h);
        Some(h.finish() | (1 << 63))
    }
}

/// An install held in memory.
pub struct MemInstall {
    /// Upper-cased path to (original path, bytes).
    map: BTreeMap<String, (String, Arc<[u8]>)>,
    tables: Option<ExeTables>,
    id: u64,
}

/// In-memory ids: unique per instance and per change of contents.
fn next_mem_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Default for MemInstall {
    fn default() -> MemInstall {
        MemInstall {
            map: BTreeMap::new(),
            tables: None,
            id: next_mem_id(),
        }
    }
}

impl MemInstall {
    pub fn new() -> MemInstall {
        MemInstall::default()
    }

    pub fn insert(&mut self, path: &str, bytes: Arc<[u8]>) {
        let p = path.replace('\\', "/");
        self.map.insert(p.to_ascii_uppercase(), (p, bytes));
        self.id = next_mem_id();
    }

    pub fn set_tables(&mut self, t: ExeTables) {
        self.tables = Some(t);
        self.id = next_mem_id();
    }
}

impl Install for MemInstall {
    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = self.map.values().map(|(p, _)| p.clone()).collect();
        v.sort();
        v
    }

    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        let key = path.replace('\\', "/").to_ascii_uppercase();
        self.map.get(&key).map(|(_, b)| b.clone())
    }

    fn exe_tables(&self) -> Option<ExeTables> {
        self.tables.clone()
    }

    fn pack_tables(&self) -> Option<&ExeTables> {
        self.tables.as_ref()
    }

    fn id(&self) -> Option<u64> {
        Some(self.id)
    }
}

/// An install that remembers which files were read from it. It gives no
/// id, so a cached result never hides a read from it.
pub struct RecordingInstall<I: Install> {
    inner: I,
    opened: Mutex<BTreeSet<String>>,
}

impl<I: Install> RecordingInstall<I> {
    pub fn new(inner: I) -> RecordingInstall<I> {
        RecordingInstall {
            inner,
            opened: Mutex::new(BTreeSet::new()),
        }
    }

    /// The paths read so far, sorted, unique.
    pub fn opened(&self) -> Vec<String> {
        self.opened
            .lock()
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }
}

impl<I: Install> Install for RecordingInstall<I> {
    fn files(&self) -> Vec<String> {
        self.inner.files()
    }

    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        let b = self.inner.read(path)?;
        if let Ok(mut s) = self.opened.lock() {
            s.insert(path.to_string());
        }
        Some(b)
    }

    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }

    fn pack_tables(&self) -> Option<&ExeTables> {
        self.inner.pack_tables()
    }
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod install_tests;
