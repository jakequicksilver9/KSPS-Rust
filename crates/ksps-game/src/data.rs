//! Every file read the game code makes goes through here: the host's
//! [`GameData`] (the viewer's directory install, the browser's fetched pack),
//! never a file system of its own.
use std::sync::Arc;

use bevy::prelude::Resource;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::install::Install;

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
    /// Drop `path`'s bytes from memory; a later `request` fetches it again.
    /// No-op where nothing is held (a directory install).
    fn evict(&self, _path: &str) {}
    /// Every file a beach needs beyond the shared files and the surfers: its
    /// stash, and any other beach stash its textures or demo are read from.
    /// The default is the stash alone; the browser's answers from its
    /// manifest.
    fn beach_files(&self, stash: &str) -> Vec<String> {
        vec![stash.to_string()]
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

#[cfg(test)]
pub use crate::test_dir::DirData;

#[cfg(test)]
mod pack_load_tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use bevy::prelude::{Image, Mesh};
    use ksps_formats::engine::testdata;
    use ksps_formats::install::{Install, MemInstall, RecordingInstall};

    use super::*;
    use crate::assets::load_beach;

    const BEACH: &str = "BEACHES/SEBASTIA.ST2";

    fn image_key(i: &Image) -> (String, Option<Vec<u8>>) {
        (format!("{:?}", i.texture_descriptor), i.data.clone())
    }

    fn mesh_key(m: &Mesh) -> (Vec<u8>, Option<Vec<usize>>) {
        (m.create_packed_vertex_buffer_data(), m.indices().map(|i| i.iter().collect()))
    }

    /// A beach loads from the files its load opens on an install carrying the
    /// pack's tables, and nothing else; those files hold no other beach's
    /// stash; and every texture and mesh it resolves is the full install's,
    /// key for key and byte for byte.
    #[test]
    fn load_beach_from_its_own_files() {
        let Some(game) = testdata::game() else {
            return testdata::skip("the game folder");
        };
        let root = game.join("Game/Data");
        let dir: Arc<dyn Install> = Arc::new(DirData::new(&root));
        if !dir.files().iter().any(|f| f.eq_ignore_ascii_case(BEACH)) {
            return testdata::skip("BEACHES/SEBASTIA.ST2");
        }
        // The full install, as the viewer loads it: every stash indexed.
        let full = load_beach(Arc::new(DirData::new(&root)), BEACH).expect("loads from disk");

        let dd = DirData::new(&root);
        let tables = pack_tables_for(&dd).expect("tables");
        assert!(tables.texture_index().is_some_and(|t| t.len() > 1000));
        let rec = Arc::new(RecordingInstall::new(Tabled::new(dir.clone(), tables.clone())));
        load_beach(rec.clone() as Arc<dyn GameData>, BEACH).expect("loads with the tables");
        let opened = rec.opened();
        eprintln!("opened: {opened:?}");
        assert!(opened.iter().any(|f| f.eq_ignore_ascii_case(BEACH)));
        for f in &opened {
            let u = f.to_ascii_uppercase();
            assert!(!u.starts_with("BEACHES/") || u == BEACH, "{f}: another beach's stash");
            assert!(!u.starts_with("SOUNDS/"), "{f}");
        }
        assert!(opened.len() <= 6, "{opened:?}");

        let mut mem = MemInstall::new();
        for f in &opened {
            mem.insert(f, dir.read(f).expect("an opened file reads"));
        }
        mem.set_tables(tables);
        let sub = load_beach(Arc::new(mem), BEACH).expect("loads from its own files");

        let images = |r: &crate::prepare::Record| -> BTreeMap<String, (String, Option<Vec<u8>>)> {
            r.images.iter().map(|(k, v)| (k.clone(), image_key(v))).collect()
        };
        let meshes = |r: &crate::prepare::Record| -> BTreeMap<String, (Vec<u8>, Option<Vec<usize>>)> {
            r.meshes.iter().map(|(k, v)| (k.clone(), mesh_key(v))).collect()
        };
        let (fi, si) = (images(&full.record), images(&sub.record));
        assert!(fi.len() > 50, "{} images", fi.len());
        assert_eq!(fi.keys().collect::<Vec<_>>(), si.keys().collect::<Vec<_>>());
        for (k, v) in &fi {
            assert!(si[k] == *v, "{k}: image differs");
        }
        let (fm, sm) = (meshes(&full.record), meshes(&sub.record));
        assert!(!fm.is_empty());
        assert_eq!(fm.keys().collect::<Vec<_>>(), sm.keys().collect::<Vec<_>>());
        for (k, v) in &fm {
            assert!(sm[k] == *v, "{k}: mesh differs");
        }
        // The two indexes name the same payload for every key.
        assert_eq!(full.index.locations(), sub.index.locations());
    }

    /// For every beach, the index laid over the prebuilt one names the same
    /// payload for every key as the full install's scan. Headers only.
    #[test]
    fn every_beach_indexes_as_the_full_install() {
        use crate::textures::TextureIndex;
        let Some(game) = testdata::game() else {
            return testdata::skip("the game folder");
        };
        let root = game.join("Game/Data");
        let full: Arc<dyn GameData> = Arc::new(DirData::new(&root));
        let tables = pack_tables_for(&*full).expect("tables");
        let tabled: Arc<dyn GameData> = Arc::new(Tabled::new(Arc::new(DirData::new(&root)), tables.clone()));
        let beaches = list_in(&*full, "BEACHES", "st2");
        assert!(beaches.len() >= 25, "{beaches:?}");
        for b in &beaches {
            let a = TextureIndex::build(&full, b).locations();
            assert!(a.iter().any(|l| l.1 == *b), "{b}: owns nothing");
            assert!(a == TextureIndex::build(&tabled, b).locations(), "{b}: indexes differ");
        }
        // A preferred stash that is not there: the scan of what is there,
        // not the prebuilt entries minus that stash's names.
        let mut mem = MemInstall::new();
        mem.insert("SYSTEM.ST2", full.read("SYSTEM.ST2").expect("SYSTEM.ST2"));
        mem.set_tables(tables);
        let mem: Arc<dyn GameData> = Arc::new(mem);
        let idx = TextureIndex::build(&mem, "BEACHES/SEBASTIA.ST2").locations();
        assert!(!idx.is_empty());
        assert!(idx.iter().all(|l| l.1 == "SYSTEM.ST2"), "a name resolved outside the install");
    }

    /// The scan cache keeps a few installs, not one per in-memory insert.
    #[test]
    fn beachdata_cache_is_bounded() {
        let mut mem = MemInstall::new();
        for i in 0..20u8 {
            mem.insert(&format!("X{i}.BIN"), Arc::from(vec![i]));
            assert!(beachdata_in(&mem).is_none());
        }
        assert!(FOUND.lock().unwrap().len() <= BEACHDATA_KEEP);
    }
}

use std::path::Path;

type BeachTable = Option<Vec<ksps_formats::beachdata::Beach>>;
/// How many installs' scans [`beachdata_in`] keeps.
const BEACHDATA_KEEP: usize = 4;
static FOUND: std::sync::Mutex<Vec<(u64, BeachTable)>> = std::sync::Mutex::new(Vec::new());

/// `BEACHDATA.DAT`'s rows: the install's derived tables' copy when it
/// carries them (a pack), else from whichever stash holds it.
///
/// A scan is kept per install (by [`Install::id`]): the search reads whole
/// stashes until it finds the table, and a beach load asks for it a dozen
/// times. Only the last few installs are kept, because an in-memory
/// install's id changes on every insert. An install without an id is read
/// afresh each time.
pub fn beachdata_in(inst: &dyn Install) -> Option<Vec<ksps_formats::beachdata::Beach>> {
    if let Some(text) = inst.pack_tables().and_then(|t| t.beachdata()) {
        return ksps_formats::beachdata::parse(&text).ok();
    }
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
        if found.len() >= BEACHDATA_KEEP {
            found.remove(0);
        }
        found.push((id, t.clone()));
    }
    t
}

/// The derived tables a pack ships for `data`: the engine's
/// ([`ExeTables::derive`]) plus the viewer's texture index
/// ([`crate::textures::full_install_entries`]) and demo map
/// ([`crate::demo::demo_map`]), with `data`'s own paths. `None` when the
/// install has no executable tables. Reads every stash.
pub fn pack_tables_for(data: &dyn GameData) -> Option<ExeTables> {
    let mut t = ExeTables::derive(data)?;
    t.set_texture_index(&crate::textures::full_install_entries(data));
    t.set_demo_map(&crate::demo::demo_map(data));
    Some(t)
}

/// An install with derived tables laid over another's files, as a pack
/// carries them; reads go to the inner install and are kept, so a payload
/// read (which slices a whole read) does not reread its stash. It gives no
/// id, so no per-install cache answers for it.
pub struct Tabled {
    inner: Arc<dyn Install>,
    tables: ExeTables,
    read: std::sync::Mutex<std::collections::HashMap<String, Arc<[u8]>>>,
}

impl Tabled {
    pub fn new(inner: Arc<dyn Install>, tables: ExeTables) -> Tabled {
        Tabled { inner, tables, read: Default::default() }
    }
}

impl Install for Tabled {
    fn files(&self) -> Vec<String> {
        self.inner.files()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        let key = path.to_ascii_uppercase();
        if let Some(b) = self.read.lock().ok()?.get(&key) {
            return Some(b.clone());
        }
        let b = self.inner.read(path)?;
        self.read.lock().ok()?.insert(key, b.clone());
        Some(b)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        Some(self.tables.clone())
    }
    fn pack_tables(&self) -> Option<&ExeTables> {
        Some(&self.tables)
    }
}

impl GameData for Tabled {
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
