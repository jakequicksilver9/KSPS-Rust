//! The asset pack: the files a session needs, brotli-compressed and named by
//! content hash, with a manifest. Paths are relative to `Game/Data`.
//!
//! The file set is not a hand list: it is what the engine opens
//! (`beach_files`, which runs the session start's loads on a recording
//! install), per beach that starts, plus the default surfer, plus the
//! derived tables file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ksps_formats::engine::exe_tables::{ExeTables, PACK_NAME, beach_files, beach_ids, shared_files};
use ksps_formats::engine::session::Session;
use ksps_formats::install::{DirInstall, Install, MemInstall};
use std::collections::HashMap;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The surfer's stash the viewer pairs with every beach by default.
pub const DEFAULT_SURFER: &str = "SURFERS/KELLYSLA.ST2";

pub type Result<T> = std::result::Result<T, String>;

/// The path with everything up to and including its `Data/` folder dropped.
pub fn pack_path(p: &str) -> String {
    let p = p.replace('\\', "/");
    match p.to_ascii_uppercase().rfind("DATA/") {
        Some(i) => p[i + 5..].to_string(),
        None => p,
    }
}

/// A directory install with its listing taken once. `DirInstall::read` walks
/// the whole tree on any miss of an exact-case path, which makes a session
/// start's many probes slow; this answers them from the one listing.
pub struct Listed {
    inner: DirInstall,
    files: Vec<String>,
    by_upper: HashMap<String, String>,
}

impl Listed {
    pub fn new(game: &Path) -> Listed {
        let inner = DirInstall::new(game);
        let files = inner.files();
        let by_upper = files.iter().map(|f| (f.to_ascii_uppercase(), f.clone())).collect();
        Listed { inner, files, by_upper }
    }
}

impl Install for Listed {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        let real = self.by_upper.get(&path.replace('\\', "/").to_ascii_uppercase())?;
        self.inner.read(real)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }
    fn id(&self) -> Option<u64> {
        self.inner.id()
    }
}

/// W1b FILLS THIS: the viewer/asset files (`assets::load_beach`) a start at
/// `beach` needs, as paths of `install.files()`. G3's `load_beach` does not
/// exist yet, so for now it is empty.
pub fn asset_files(_install: &dyn Install, _beach: &str) -> Vec<String> {
    Vec::new()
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

/// The file set of `inst` (in pack paths, mapped back by the returned lookup).
/// Only beaches whose session starts are listed.
pub fn file_set(inst: &Listed) -> Result<(FileSet, BTreeMap<String, String>)> {
    let mut real: BTreeMap<String, String> = BTreeMap::new(); // pack path -> install path
    let mut add = |f: &str| -> String {
        let p = pack_path(f);
        real.insert(p.clone(), f.to_string());
        p
    };
    let all = inst.files();
    let surfers: Vec<String> = all
        .iter()
        .filter(|f| f.to_ascii_uppercase().ends_with(DEFAULT_SURFER))
        .map(|f| add(f))
        .collect();
    if surfers.is_empty() {
        return Err(format!("no {DEFAULT_SURFER} in the install"));
    }
    let shared: Vec<String> = shared_files(inst).iter().map(|f| add(f)).collect();
    let mut beaches = BTreeMap::new();
    for id in beach_ids(inst) {
        if Session::from_install(inst, &id, 7).is_err() {
            eprintln!("{id}: does not start; not in the pack");
            continue;
        }
        let mut v: BTreeSet<String> = beach_files(inst, &id).iter().map(|f| add(f)).collect();
        for f in asset_files(inst, &id) {
            v.insert(add(&f));
        }
        beaches.insert(id, v.into_iter().collect());
    }
    check_set(real.keys().cloned())?;
    Ok((FileSet { shared, beaches, surfers }, real))
}

/// The tables' byte form, refusing a version 1 file (it lacks the scan
/// results, so a session start from the pack would scan every stash).
pub fn check_tables_v2(bytes: &[u8]) -> Result<()> {
    let v = bytes.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if bytes.get(0..4) != Some(b"KXT1") || v != Some(2) {
        return Err(format!("{PACK_NAME}: version {v:?}; only version 2 is packed"));
    }
    ExeTables::from_bytes(bytes).ok_or_else(|| format!("{PACK_NAME}: does not parse"))?;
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

/// Writes `out/manifest.json` and `out/f/<hash>.br` from the install at `game`
/// (the `Game/Data` folder, or any folder above it).
pub fn build_pack(game: &Path, out: &Path) -> Result<Built> {
    let inst = Listed::new(game);
    let (set, real) = file_set(&inst)?;
    let tables = ExeTables::derive(&inst).ok_or("the install has no executable tables")?;
    let tables_bytes = tables.to_bytes();
    check_tables_v2(&tables_bytes)?;

    std::fs::create_dir_all(out.join("f")).map_err(|e| e.to_string())?;
    // Every file with its content hash; identical contents are stored once.
    let mut entries: Vec<(String, String, Arc<[u8]>)> = Vec::new(); // (pack path, hash, bytes)
    let hash_of = |b: &[u8]| -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect::<String>()[..16].to_string()
    };
    entries.push((PACK_NAME.to_string(), hash_of(&tables_bytes), tables_bytes.clone().into()));
    for (p, r) in &real {
        let bytes = inst.read(r).ok_or_else(|| format!("{r}: unreadable"))?;
        entries.push((p.clone(), hash_of(&bytes), bytes));
    }
    // Brotli q11 is slow: compress the unique contents on all cores, and
    // keep a `.br` already on disk (its name is its content's hash).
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
                let n = match std::fs::metadata(&path) {
                    Ok(m) if m.len() > 0 => m.len(),
                    _ => {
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

/// The pack restricted to shared + `beach` + surfers (all beaches when `None`).
pub fn read_pack_for(dir: &Path, beach: Option<&str>) -> Result<MemInstall> {
    let m = read_manifest(dir)?;
    let mut want: BTreeSet<String> = str_list(&m["shared"]).into_iter().chain(str_list(&m["surfers"])).collect();
    match beach {
        Some(b) => want.extend(str_list(&m["beaches"][b])),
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
        if p == PACK_NAME {
            check_tables_v2(&raw)?;
            mem.set_tables(ExeTables::from_bytes(&raw).ok_or("tables")?);
        } else {
            mem.insert(p, Arc::from(raw));
        }
    }
    Ok(mem)
}
