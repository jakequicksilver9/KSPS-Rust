//! The asset pack: the files a session needs, brotli-compressed and named by
//! content hash, with a manifest. Paths are relative to `Game/Data`.
//!
//! The file set is not a hand list: it is what the engine opens
//! (`beach_files`, which runs the session start's loads on a recording
//! install) and what the viewer's beach load opens (`asset_files`, the same
//! on `assets::load_beach`), per beach that starts, plus the default surfer,
//! plus the derived tables file. Both loads run on an install that carries
//! the pack's own tables (the engine's scan results, the texture index and
//! the demo map), so they open what a load from the pack will open and not
//! every stash. Files every beach opens are the shared set.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ksps_formats::engine::exe_tables::{ExeTables, PACK_NAME, beach_files, beach_ids, shared_files};
use ksps_formats::engine::session::Session;
use ksps_formats::install::{DirInstall, Install, MemInstall, RecordingInstall};
use ksps_game::data::{GameData, Tabled};
use std::collections::HashMap;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The surfer's stash the viewer pairs with every beach by default.
pub const DEFAULT_SURFER: &str = "SURFERS/KELLYSLA.ST2";

pub type Result<T> = std::result::Result<T, String>;

/// The path with everything up to and including its last `Data` folder
/// dropped (a folder named `Data`, any case; not one that merely ends so).
pub fn pack_path(p: &str) -> String {
    let p = p.replace('\\', "/");
    let parts: Vec<&str> = p.split('/').collect();
    match parts.iter().rposition(|c| c.eq_ignore_ascii_case("Data")) {
        Some(i) if i + 1 < parts.len() => parts[i + 1..].join("/"),
        _ => p,
    }
}

/// The install's `Game/Data` folder when `game` is the install's top
/// folder, else `game` itself.
pub fn data_dir(game: &Path) -> PathBuf {
    let d = game.join("Game").join("Data");
    if d.is_dir() { d } else { game.to_path_buf() }
}

fn hash_of(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect::<String>()[..16].to_string()
}

/// A directory install with its listing taken once. `DirInstall::read` walks
/// the whole tree on any miss of an exact-case path, which makes a session
/// start's many probes slow; this answers them from the one listing.
pub struct Listed {
    root: PathBuf,
    inner: DirInstall,
    files: Vec<String>,
    by_upper: HashMap<String, String>,
}

impl Listed {
    pub fn new(game: &Path) -> Listed {
        let inner = DirInstall::new(game);
        let files = inner.files();
        let by_upper = files.iter().map(|f| (f.to_ascii_uppercase(), f.clone())).collect();
        Listed { root: game.to_path_buf(), inner, files, by_upper }
    }

    fn real(&self, path: &str) -> Option<&String> {
        self.by_upper.get(&path.replace('\\', "/").to_ascii_uppercase())
    }
}

impl Install for Listed {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        self.inner.read(self.real(path)?)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }
    fn pack_tables(&self) -> Option<&ExeTables> {
        self.inner.pack_tables()
    }
    /// Its own id, not the directory install's: the same files, but a
    /// cache filled through one must not answer for the other in a test
    /// that compares them.
    fn id(&self) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        ("ksps-pack Listed", self.inner.id()?).hash(&mut h);
        Some(h.finish() | (1 << 63))
    }
}

impl GameData for Listed {
    fn request(&self, _path: &str) {}
    fn ready(&self, path: &str) -> bool {
        self.real(path).is_some()
    }
    fn failed(&self, _path: &str) -> bool {
        false
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
    fn read_range(&self, path: &str, offset: u64, len: usize) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(self.root.join(self.real(path)?)).ok()?;
        f.seek(SeekFrom::Start(offset)).ok()?;
        let mut b = vec![0u8; len];
        f.read_exact(&mut b).ok()?;
        Some(b)
    }
}

/// The pack's derived tables for `inst`: the engine's scan results, the
/// texture index and the demo map (`ksps_game::data::pack_tables_for`), with
/// paths as pack paths.
pub fn pack_tables(inst: &Listed) -> Result<ExeTables> {
    let mut t = ksps_game::data::pack_tables_for(inst).ok_or("the install has no executable tables")?;
    let idx = t.texture_index().ok_or("no texture index")?;
    let idx: Vec<_> = idx
        .into_iter()
        .map(|mut e| {
            e.stash = pack_path(&e.stash);
            e
        })
        .collect();
    t.set_texture_index(&idx);
    let demos: Vec<_> = t.demo_map().ok_or("no demo map")?.into_iter().map(|(b, p)| (b, pack_path(&p))).collect();
    t.set_demo_map(&demos);
    Ok(t)
}

/// The stash path of beach `id` (its `BEACHDATA` row's stash) in `inst`.
pub fn beach_stash(inst: &dyn Install, tables: &ExeTables, id: &str) -> Result<String> {
    let text = tables.beachdata().ok_or("no BEACHDATA.DAT in the tables")?;
    let rows = ksps_formats::beachdata::parse(&text).map_err(|e| format!("BEACHDATA.DAT: {e:?}"))?;
    let row = rows.iter().find(|r| r.id().eq_ignore_ascii_case(id)).ok_or_else(|| format!("{id}: no BEACHDATA row"))?;
    let want = format!("BEACHES/{}.ST2", row.stash()).to_ascii_uppercase();
    inst.files()
        .into_iter()
        .find(|f| f.to_ascii_uppercase().ends_with(&want))
        .ok_or_else(|| format!("{id}: no {want}"))
}

/// The beach in `stash` loaded as the game loads it: the level and the
/// rider with his board (`RideHooks::game`), through `data` alone.
pub fn load_with_rider(data: Arc<dyn GameData>, stash: &str) -> Result<ksps_game::assets::LoadedBeach> {
    use ksps_game::assets::{LoadError, RideHooks, load_beach_in};
    if !data.ready(stash) {
        return Err(LoadError::Missing(stash.to_string()).to_string());
    }
    let mut app = bevy::app::App::new();
    app.add_plugins((
        bevy::app::TaskPoolPlugin::default(),
        bevy::asset::AssetPlugin::default(),
    ));
    let index = ksps_game::textures::TextureIndex::build(&data, stash);
    load_beach_in(&mut app, data, stash, Some(RideHooks::game()), index).map_err(|e| e.to_string())
}

/// The game's files for a start at `beach`: what [`load_with_rider`] opens
/// on `install` with `tables` laid over it, as paths of `install.files()`.
/// With the tables' texture index and demo map that is the beach's stash,
/// the rider's and the payloads' stashes, not every stash.
pub fn asset_files(install: Arc<dyn Install>, tables: &ExeTables, beach: &str) -> Result<Vec<String>> {
    let stash = beach_stash(&*install, tables, beach)?;
    let rec = Arc::new(RecordingInstall::new(Tabled::new(install, tables.clone())));
    load_with_rider(rec.clone() as Arc<dyn GameData>, &stash).map_err(|e| format!("{beach}: {e}"))?;
    // The ride's start reads the clip names (`ride::start_with` ->
    // `clip_names`, DEMOS/REPLAY8.RPL); without them the rider holds a
    // neutral pose.
    let _ = ksps_game::ride::clip_names(&*rec);
    Ok(rec.opened())
}

/// What the pack holds, by group, as pack paths.
pub struct FileSet {
    pub shared: Vec<String>,
    pub beaches: BTreeMap<String, Vec<String>>,
    pub surfers: Vec<String>,
}

fn check_set(paths: impl Iterator<Item = String>) -> Result<()> {
    for p in paths {
        let u = p.to_ascii_uppercase();
        if u.ends_with(".EXE") {
            return Err(format!("{p}: an executable is not a pack file"));
        }
        if u.starts_with("SOUNDS/") || u.contains("/SOUNDS/") {
            return Err(format!("{p}: SOUNDS/ is not a pack file"));
        }
    }
    Ok(())
}

/// The file set of `inst` (in pack paths, mapped back by the returned
/// lookup), with `tables` (from [`pack_tables`]) laid over it for the
/// viewer's loads. Only beaches whose session starts are listed. A file
/// every listed beach opens is shared and not repeated in the beaches.
pub fn file_set(inst: &Arc<Listed>, tables: &ExeTables) -> Result<(FileSet, BTreeMap<String, String>)> {
    let mut real: BTreeMap<String, String> = BTreeMap::new(); // pack path -> install path
    let mut add = |f: &str| -> Result<String> {
        let p = pack_path(f);
        match real.get(&p) {
            Some(r) if r != f => return Err(format!("{f} and {r} are both {p} in the pack")),
            _ => {}
        }
        real.insert(p.clone(), f.to_string());
        Ok(p)
    };
    let all = inst.files();
    let surfers: Vec<String> = all
        .iter()
        .filter(|f| f.to_ascii_uppercase().ends_with(DEFAULT_SURFER))
        .map(|f| add(f))
        .collect::<Result<_>>()?;
    if surfers.is_empty() {
        return Err(format!("no {DEFAULT_SURFER} in the install"));
    }
    let mut shared: BTreeSet<String> = shared_files(&**inst).iter().map(|f| add(f)).collect::<Result<_>>()?;
    let mut beaches: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let dyn_inst: Arc<dyn Install> = inst.clone();
    for id in beach_ids(&**inst) {
        if Session::from_install(&**inst, &id, 7).is_err() {
            eprintln!("{id}: does not start; not in the pack");
            continue;
        }
        let mut v: BTreeSet<String> = beach_files(&**inst, &id).iter().map(|f| add(f)).collect::<Result<_>>()?;
        for f in asset_files(dyn_inst.clone(), tables, &id)? {
            v.insert(add(&f)?);
        }
        beaches.insert(id, v);
    }
    let mut common: Option<BTreeSet<String>> = None;
    for v in beaches.values() {
        common = Some(match common {
            None => v.clone(),
            Some(c) => c.intersection(v).cloned().collect(),
        });
    }
    if beaches.len() > 1 {
        shared.extend(common.unwrap_or_default());
    }
    let beaches = beaches
        .into_iter()
        .map(|(b, v)| (b, v.into_iter().filter(|p| !shared.contains(p)).collect()))
        .collect();
    check_set(real.keys().cloned())?;
    Ok((FileSet { shared: shared.into_iter().collect(), beaches, surfers }, real))
}

/// The tables' byte form: version 2 with every derived section filled
/// (`CLIP`, `SYSF`, `TIDX`, `DEMO`). Version 1, or an empty section, lacks
/// the scan results, so a start from the pack would scan every stash.
pub fn check_tables_v2(bytes: &[u8]) -> Result<()> {
    let u32_at = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let v = u32_at(4);
    if bytes.get(0..4) != Some(b"KXT1") || v != Some(2) {
        return Err(format!("{PACK_NAME}: version {v:?}; only version 2 is packed"));
    }
    ExeTables::from_bytes(bytes).ok_or_else(|| format!("{PACK_NAME}: does not parse"))?;
    let mut filled = BTreeSet::new();
    let mut at = 12;
    for _ in 0..u32_at(8).unwrap_or(0) {
        let (Some(tag), Some(len)) = (bytes.get(at..at + 4), u32_at(at + 4)) else { break };
        if len > 0 {
            filled.insert(tag.to_vec());
        }
        at += 8 + len as usize;
    }
    for tag in [b"CLIP", b"SYSF", b"TIDX", b"DEMO"] {
        if !filled.contains(&tag[..]) {
            return Err(format!("{PACK_NAME}: section {} is empty", String::from_utf8_lossy(tag)));
        }
    }
    Ok(())
}

fn compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let params = brotli::enc::BrotliEncoderParams {
        quality: 11,
        lgwin: 24,
        ..Default::default()
    };
    brotli::BrotliCompress(&mut &data[..], &mut out, &params).expect("brotli");
    out
}

/// What `build_pack` wrote.
pub struct Built {
    pub total_br: u64,
    pub total_raw: u64,
    /// Per beach: brotli bytes of that beach's own files.
    pub beach_br: BTreeMap<String, u64>,
    /// Shared + surfers + tables, brotli bytes.
    pub base_br: u64,
}

/// A `.br` already on disk is kept only if it decodes to the content its
/// name is the hash of.
fn br_is(path: &Path, hash: &str) -> Option<u64> {
    let c = std::fs::read(path).ok().filter(|c| !c.is_empty())?;
    let mut raw = Vec::new();
    brotli::BrotliDecompress(&mut &c[..], &mut raw).ok()?;
    (hash_of(&raw) == hash).then_some(c.len() as u64)
}

/// Writes `out/manifest.json` and `out/f/<hash>.br` from the install at `game`
/// (the install's top folder or its `Game/Data` folder).
pub fn build_pack(game: &Path, out: &Path) -> Result<Built> {
    let inst = Arc::new(Listed::new(&data_dir(game)));
    let tables = pack_tables(&inst)?;
    let tables_bytes = tables.to_bytes();
    check_tables_v2(&tables_bytes)?;
    let (set, real) = file_set(&inst, &tables)?;

    std::fs::create_dir_all(out.join("f")).map_err(|e| e.to_string())?;
    // Every file with its content hash; identical contents are stored once.
    let mut entries: Vec<(String, String, Arc<[u8]>)> = Vec::new(); // (pack path, hash, bytes)
    entries.push((PACK_NAME.to_string(), hash_of(&tables_bytes), tables_bytes.clone().into()));
    for (p, r) in &real {
        let bytes = inst.read(r).ok_or_else(|| format!("{r}: unreadable"))?;
        entries.push((p.clone(), hash_of(&bytes), bytes));
    }
    // Brotli q11 is slow: compress the unique contents on all cores, and
    // keep a `.br` already on disk that decodes to its name's content.
    let mut unique: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
    for (_, h, b) in &entries {
        unique.entry(h.clone()).or_insert_with(|| b.clone());
    }
    let work: Vec<(String, Arc<[u8]>)> = unique.into_iter().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let sizes = std::sync::Mutex::new(BTreeMap::<String, u64>::new());
    let failure = std::sync::Mutex::new(None::<String>);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((h, bytes)) = work.get(i) else { break };
                let path = out.join("f").join(format!("{h}.br"));
                let n = match br_is(&path, h) {
                    Some(n) => n,
                    None => {
                        let c = compress(bytes);
                        let tmp = path.with_extension("tmp");
                        if let Err(e) = std::fs::write(&tmp, &c).and_then(|_| std::fs::rename(&tmp, &path)) {
                            *failure.lock().unwrap() = Some(e.to_string());
                            break;
                        }
                        c.len() as u64
                    }
                };
                sizes.lock().unwrap().insert(h.clone(), n);
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    let done = sizes.into_inner().unwrap();
    let mut files = serde_json::Map::new();
    let mut br_of: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_raw = 0u64;
    for (p, h, b) in &entries {
        total_raw += b.len() as u64;
        br_of.insert(p.clone(), done[h]);
        files.insert(p.clone(), json!({ "hash": h, "size": b.len(), "br": done[h] }));
    }
    let mut shared = vec![PACK_NAME.to_string()];
    shared.extend(set.shared.iter().cloned());
    let manifest = json!({
        "version": 1,
        "files": files,
        "shared": shared,
        "beaches": set.beaches,
        "surfers": set.surfers,
    });
    std::fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&manifest).unwrap())
        .map_err(|e| e.to_string())?;

    let size = |ps: &[String]| ps.iter().map(|p| br_of.get(p).copied().unwrap_or(0)).sum::<u64>();
    let base: BTreeSet<&String> = shared.iter().chain(set.surfers.iter()).collect();
    let base_br = base.iter().map(|p| br_of[*p]).sum();
    let beach_br = set
        .beaches
        .iter()
        .map(|(b, v)| (b.clone(), size(&v.iter().filter(|p| !base.contains(p)).cloned().collect::<Vec<_>>())))
        .collect();
    Ok(Built { total_br: done.values().sum(), total_raw, beach_br, base_br })
}

fn str_list(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// The pack's beaches, as in its manifest.
pub fn pack_beaches(dir: &Path) -> Result<Vec<String>> {
    let m = read_manifest(dir)?;
    Ok(m["beaches"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default())
}

/// Every file path in the pack's manifest.
pub fn pack_files(dir: &Path) -> Result<Vec<String>> {
    let m = read_manifest(dir)?;
    Ok(m["files"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default())
}

fn read_manifest(dir: &Path) -> Result<Value> {
    let m: Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if m["version"] != 1 {
        return Err(format!("manifest version {}", m["version"]));
    }
    Ok(m)
}

/// The whole pack as an install.
pub fn read_pack(dir: &Path) -> MemInstall {
    read_pack_for(dir, None).expect("read pack")
}

/// The brotli bytes a first load fetches: shared + `beach` + surfers, each
/// distinct content once.
pub fn load_br(dir: &Path, beach: &str) -> Result<u64> {
    let m = read_manifest(dir)?;
    let own = m["beaches"].get(beach).ok_or_else(|| format!("{beach}: not in the pack"))?;
    let mut by_hash: BTreeMap<String, u64> = BTreeMap::new();
    for p in str_list(&m["shared"]).iter().chain(str_list(own).iter()).chain(str_list(&m["surfers"]).iter()) {
        let f = &m["files"][p];
        let h = f["hash"].as_str().ok_or_else(|| format!("{p}: not in the manifest"))?;
        by_hash.insert(h.to_string(), f["br"].as_u64().unwrap_or(0));
    }
    Ok(by_hash.values().sum())
}

/// The pack restricted to shared + `beach` + surfers (all beaches when
/// `None`); a beach the pack does not have is an error. Each file is checked
/// against its size and hash in the manifest.
pub fn read_pack_for(dir: &Path, beach: Option<&str>) -> Result<MemInstall> {
    let m = read_manifest(dir)?;
    let mut want: BTreeSet<String> = str_list(&m["shared"]).into_iter().chain(str_list(&m["surfers"])).collect();
    match beach {
        Some(b) => want.extend(str_list(m["beaches"].get(b).ok_or_else(|| format!("{b}: not in the pack"))?)),
        None => {
            for v in m["beaches"].as_object().into_iter().flat_map(|o| o.values()) {
                want.extend(str_list(v));
            }
        }
    }
    let mut mem = MemInstall::new();
    for p in &want {
        let hash = m["files"][p]["hash"].as_str().ok_or_else(|| format!("{p}: not in the manifest"))?;
        let c = std::fs::read(dir.join("f").join(format!("{hash}.br"))).map_err(|e| format!("{p}: {e}"))?;
        let mut raw = Vec::new();
        brotli::BrotliDecompress(&mut &c[..], &mut raw).map_err(|e| format!("{p}: {e}"))?;
        if raw.len() as u64 != m["files"][p]["size"].as_u64().unwrap_or(u64::MAX) {
            return Err(format!("{p}: size differs from the manifest"));
        }
        if hash_of(&raw) != hash {
            return Err(format!("{p}: hash differs from the manifest"));
        }
        if p == PACK_NAME {
            check_tables_v2(&raw)?;
            mem.set_tables(ExeTables::from_bytes(&raw).ok_or("tables")?);
        } else {
            mem.insert(p, Arc::from(raw));
        }
    }
    Ok(mem)
}
