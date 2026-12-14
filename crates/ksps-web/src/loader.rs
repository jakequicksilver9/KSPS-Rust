//! What the browser build has of the asset pack: a pure state machine (no
//! I/O) over the pack's manifest and the results of fetches.
//!
//! The pack (`tools/pack`, `ksps_pack::build_pack`) is `manifest.json` plus
//! `f/<hash>.br` per distinct content. The manifest is
//!
//! ```json
//! { "version": 1,
//!   "files":   { "<pack path>": { "hash": "<16 hex>", "size": <raw bytes>, "br": <brotli bytes> } },
//!   "shared":  ["shared/TABLES.KXT", ...],
//!   "beaches": { "<beach id>": ["<pack path>", ...] },
//!   "surfers": ["SURFERS/KELLYSLA.ST2"] }
//! ```
//!
//! where `hash` is the first 8 bytes of the content's SHA-256, in hex. The
//! host sends each `.br` with `Content-Encoding: br`, so a fetch delivers the
//! raw content; the loader checks it against `size` and `hash` as delivered.
//!
//! The driver (`web_data::WebData`) asks with [`Loader::want`], starts the
//! fetches [`Loader::take_requests`] hands out, reports each with
//! [`Loader::on_fetched`] and moves the checked bytes
//! [`Loader::take_delivered`] hands out into its install.

use std::collections::{BTreeMap, HashMap};

use ksps_formats::engine::exe_tables::PACK_NAME;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The manifest's path in the pack, and its name in [`Loader::state`].
pub const MANIFEST: &str = "manifest.json";
/// The derived tables' pack path.
pub const TABLES: &str = PACK_NAME;
/// The one message for "the pack's host did not answer".
pub const UNREACHABLE: &str = "Can't reach the game data right now.";

/// Why a file is not there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    /// The request got no answer: network, DNS, CORS (the browser's text).
    Unreachable(String),
    /// The host answered with a status other than 2xx (a 404, say).
    Status(u16),
    /// Bytes arrived but are not the manifest's (size, hash, or a tables
    /// file this build does not read).
    Integrity(String),
    /// The manifest arrived but is not one this build reads.
    BadManifest(String),
    /// The path is not in the pack.
    NotInPack(String),
}

impl FetchError {
    /// The text the page shows.
    pub fn message(&self) -> String {
        match self {
            FetchError::Unreachable(_) | FetchError::Status(_) => UNREACHABLE.to_string(),
            FetchError::Integrity(d) => format!("The game data on the server is damaged: {d}"),
            FetchError::BadManifest(d) => format!("The game data on the server is not a pack this build reads: {d}"),
            FetchError::NotInPack(p) => format!("{p} is not in the game data"),
        }
    }
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Unreachable(d) => write!(f, "{UNREACHABLE} ({d})"),
            FetchError::Status(s) => write!(f, "{UNREACHABLE} (HTTP {s})"),
            _ => f.write_str(&self.message()),
        }
    }
}

/// Where one path stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    Missing,
    Fetching,
    Ready,
    Failed(FetchError),
}

/// One file of the manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    /// The pack path, in the manifest's case.
    pub path: String,
    /// First 8 bytes of the content's SHA-256, lower-case hex.
    pub hash: String,
    /// Raw (delivered) bytes.
    pub size: u64,
    /// Brotli bytes on the host.
    pub br: u64,
}

/// The pack's manifest.
#[derive(Clone, Debug, Default)]
pub struct Manifest {
    /// Upper-cased path to its entry.
    files: BTreeMap<String, FileEntry>,
    shared: Vec<String>,
    beaches: BTreeMap<String, Vec<String>>,
    surfers: Vec<String>,
}

/// Lookups ignore ASCII case and take either slash, as an install does.
fn key(path: &str) -> String {
    path.replace('\\', "/").to_ascii_uppercase()
}

/// The manifest's hash of `bytes`.
pub fn hash_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..8].iter().map(|x| format!("{x:02x}")).collect()
}

/// A tables file this build reads: `KXT1`, version 2 or later. Version 1
/// lacks the scan results, so a start from it would scan every stash.
pub fn check_tables(bytes: &[u8]) -> Result<(), String> {
    if bytes.get(0..4) != Some(b"KXT1") {
        return Err(format!("{TABLES}: not a tables file"));
    }
    let v = bytes.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    match v {
        Some(v) if v >= 2 => Ok(()),
        _ => Err(format!("{TABLES}: version {v:?}; version 1 is not read")),
    }
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Manifest, FetchError> {
        let bad = |d: String| FetchError::BadManifest(d);
        let m: Value = serde_json::from_slice(bytes).map_err(|e| bad(e.to_string()))?;
        if m["version"] != 1 {
            return Err(bad(format!("manifest version {}", m["version"])));
        }
        let mut files = BTreeMap::new();
        for (p, f) in m["files"].as_object().ok_or_else(|| bad("no files".into()))? {
            let hash = f["hash"].as_str().unwrap_or_default();
            if hash.len() != 16 || !hash.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
                return Err(bad(format!("{p}: hash {hash:?}")));
            }
            let size = f["size"].as_u64().ok_or_else(|| bad(format!("{p}: no size")))?;
            let br = f["br"].as_u64().unwrap_or(0);
            let e = FileEntry { path: p.clone(), hash: hash.to_string(), size, br };
            if files.insert(key(p), e).is_some() {
                return Err(bad(format!("{p}: listed twice")));
            }
        }
        let list = |v: &Value, what: &str| -> Result<Vec<String>, FetchError> {
            let a = v.as_array().ok_or_else(|| bad(format!("{what}: not a list")))?;
            a.iter()
                .map(|x| {
                    let p = x.as_str().ok_or_else(|| bad(format!("{what}: not a path")))?;
                    if !files.contains_key(&key(p)) {
                        return Err(bad(format!("{what}: {p} is not in files")));
                    }
                    Ok(p.to_string())
                })
                .collect()
        };
        let shared = list(&m["shared"], "shared")?;
        let surfers = list(&m["surfers"], "surfers")?;
        let mut beaches = BTreeMap::new();
        for (b, v) in m["beaches"].as_object().ok_or_else(|| bad("no beaches".into()))? {
            beaches.insert(b.clone(), list(v, b)?);
        }
        Ok(Manifest { files, shared, beaches, surfers })
    }

    pub fn entry(&self, path: &str) -> Option<&FileEntry> {
        self.files.get(&key(path))
    }

    /// Every file, in the manifest's case.
    pub fn files(&self) -> impl Iterator<Item = &FileEntry> {
        self.files.values()
    }

    pub fn shared(&self) -> &[String] {
        &self.shared
    }

    pub fn surfers(&self) -> &[String] {
        &self.surfers
    }

    /// The beach ids.
    pub fn beaches(&self) -> impl Iterator<Item = &str> {
        self.beaches.keys().map(String::as_str)
    }

    /// The files of a start at `beach`: the shared set, the surfers and the
    /// beach's own list (which may hold other beaches' stashes), each once,
    /// in that order. `None` for a beach the pack does not have.
    pub fn beach_files(&self, beach: &str) -> Option<Vec<String>> {
        let own = self.beaches.iter().find(|(b, _)| b.eq_ignore_ascii_case(beach))?.1;
        let mut seen = std::collections::HashSet::new();
        Some(
            self.shared
                .iter()
                .chain(&self.surfers)
                .chain(own)
                .filter(|p| seen.insert(key(p)))
                .cloned()
                .collect(),
        )
    }

    /// The beach a load of `stash` starts: of the beaches whose list holds
    /// it, the one with the fewest `BEACHES/` stashes (a beach whose list
    /// also carries another's stash, as one with ANTARCTI does, is not that
    /// stash's beach), ties by id.
    pub fn beach_of_stash(&self, stash: &str) -> Option<&str> {
        let k = key(stash);
        let stashes = |v: &[String]| v.iter().filter(|p| key(p).starts_with("BEACHES/")).count();
        self.beaches
            .iter()
            .filter(|(_, v)| v.iter().any(|p| key(p) == k))
            .min_by_key(|(_, v)| stashes(v))
            .map(|(b, _)| b.as_str())
    }

    /// Shared and surfer files: every start needs them, so they are never
    /// evicted.
    pub fn is_base(&self, path: &str) -> bool {
        let k = key(path);
        self.shared.iter().chain(&self.surfers).any(|p| key(p) == k)
    }

    /// The URL of `path`'s content, relative to the pack's root.
    pub fn url_of(&self, path: &str) -> Option<String> {
        self.entry(path).map(|e| format!("f/{}.br", e.hash))
    }
}

/// A fetch the driver is to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The path to report the result under ([`Loader::on_fetched`]).
    pub path: String,
    /// Relative to the pack's root.
    pub url: String,
}

enum Want {
    Path(String),
    Beach(String),
}

pub struct Loader {
    manifest: Option<Manifest>,
    /// The manifest's own state.
    boot: FileState,
    /// Wants made before the manifest arrived.
    queued: Vec<Want>,
    /// Upper-cased path to state; absent is Missing.
    states: HashMap<String, FileState>,
    /// Beaches asked for that the manifest does not have.
    bad_beaches: Vec<String>,
    outbox: Vec<Request>,
    delivered: Vec<(String, Vec<u8>)>,
}

impl Loader {
    /// A loader over a manifest already in hand.
    pub fn new(manifest: Manifest) -> Loader {
        Loader {
            manifest: Some(manifest),
            boot: FileState::Ready,
            queued: Vec::new(),
            states: HashMap::new(),
            bad_beaches: Vec::new(),
            outbox: Vec::new(),
            delivered: Vec::new(),
        }
    }

    /// A loader whose first request is the manifest ([`MANIFEST`]); wants
    /// made before it arrives are kept and made when it does.
    pub fn awaiting_manifest() -> Loader {
        Loader {
            manifest: None,
            boot: FileState::Fetching,
            queued: Vec::new(),
            states: HashMap::new(),
            bad_beaches: Vec::new(),
            outbox: vec![Request { path: MANIFEST.to_string(), url: MANIFEST.to_string() }],
            delivered: Vec::new(),
        }
    }

    pub fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref()
    }

    /// Ask for `path`. A path already asked for (fetching, ready or failed)
    /// is not asked again; a path not in the pack fails at once.
    pub fn want(&mut self, path: &str) {
        let Some(m) = &self.manifest else {
            if self.boot == FileState::Fetching {
                self.queued.push(Want::Path(path.to_string()));
            }
            return;
        };
        let k = key(path);
        if self.states.contains_key(&k) {
            return;
        }
        match m.entry(path) {
            Some(e) => {
                self.outbox.push(Request { path: e.path.clone(), url: format!("f/{}.br", e.hash) });
                self.states.insert(k, FileState::Fetching);
            }
            None => {
                self.states.insert(k, FileState::Failed(FetchError::NotInPack(path.to_string())));
            }
        }
    }

    /// Ask for every file of a start at `beach` ([`Manifest::beach_files`]).
    /// False when the manifest is in and has no such beach; that beach then
    /// fails ([`Loader::beach_error`], [`Loader::error`]), and so does one
    /// asked for before the manifest arrived once it does.
    pub fn want_beach(&mut self, beach: &str) -> bool {
        let Some(m) = &self.manifest else {
            if self.boot == FileState::Fetching {
                self.queued.push(Want::Beach(beach.to_string()));
            }
            return true;
        };
        let Some(files) = m.beach_files(beach) else {
            if !self.bad_beaches.iter().any(|b| b.eq_ignore_ascii_case(beach)) {
                self.bad_beaches.push(beach.to_string());
            }
            return false;
        };
        for f in &files {
            self.want(f);
        }
        true
    }

    /// Why a start at `beach` cannot be had: the manifest's failure, the
    /// beach not being in the pack, or the first of its files that failed.
    pub fn beach_error(&self, beach: &str) -> Option<FetchError> {
        if let FileState::Failed(e) = &self.boot {
            return Some(e.clone());
        }
        if self.bad_beaches.iter().any(|b| b.eq_ignore_ascii_case(beach)) {
            return Some(FetchError::NotInPack(beach.to_string()));
        }
        let files = self.manifest.as_ref()?.beach_files(beach)?;
        files.iter().find_map(|f| match self.state(f) {
            FileState::Failed(e) => Some(e),
            _ => None,
        })
    }

    /// Every file of a start at `beach` is ready.
    pub fn beach_ready(&self, beach: &str) -> bool {
        let Some(files) = self.manifest.as_ref().and_then(|m| m.beach_files(beach)) else {
            return false;
        };
        files.iter().all(|f| self.state(f) == FileState::Ready)
    }

    /// The result of the fetch of `path` (the manifest's under
    /// [`MANIFEST`]). The bytes are as delivered (decoded by the browser);
    /// they must match the manifest's size and hash, else the path fails.
    /// A result for a path not being fetched (evicted meanwhile) is dropped.
    pub fn on_fetched(&mut self, path: &str, result: Result<Vec<u8>, FetchError>) {
        if path == MANIFEST && self.manifest.is_none() {
            if self.boot != FileState::Fetching {
                return;
            }
            match result.and_then(|b| Manifest::parse(&b)) {
                Ok(m) => {
                    self.manifest = Some(m);
                    self.boot = FileState::Ready;
                    for w in std::mem::take(&mut self.queued) {
                        match w {
                            Want::Path(p) => self.want(&p),
                            Want::Beach(b) => {
                                self.want_beach(&b);
                            }
                        }
                    }
                }
                Err(e) => {
                    // The queued wants stay, for a retry.
                    self.boot = FileState::Failed(e);
                }
            }
            return;
        }
        let k = key(path);
        if self.states.get(&k) != Some(&FileState::Fetching) {
            return;
        }
        let Some(e) = self.manifest.as_ref().and_then(|m| m.entry(path)).cloned() else {
            return;
        };
        let checked = result.and_then(|b| {
            if b.len() as u64 != e.size {
                return Err(FetchError::Integrity(format!("{}: {} bytes, the manifest says {}", e.path, b.len(), e.size)));
            }
            if hash_of(&b) != e.hash {
                return Err(FetchError::Integrity(format!("{}: hash differs from the manifest", e.path)));
            }
            if key(&e.path) == key(TABLES) {
                check_tables(&b).map_err(FetchError::Integrity)?;
            }
            Ok(b)
        });
        match checked {
            Ok(b) => {
                self.states.insert(k, FileState::Ready);
                self.delivered.push((e.path, b));
            }
            Err(err) => {
                self.states.insert(k, FileState::Failed(err));
            }
        }
    }

    /// Ask again for a path that failed ([`MANIFEST`] included; shared files
    /// too): it goes back to Missing and is wanted again. A transient
    /// network error then needs no reload. A path not failed is left alone.
    pub fn retry(&mut self, path: &str) {
        if path == MANIFEST {
            if self.manifest.is_none() && matches!(self.boot, FileState::Failed(_)) {
                self.boot = FileState::Fetching;
                self.outbox.push(Request { path: MANIFEST.to_string(), url: MANIFEST.to_string() });
            }
            return;
        }
        let k = key(path);
        if matches!(self.states.get(&k), Some(FileState::Failed(_))) {
            self.states.remove(&k);
            self.want(path);
        }
    }

    /// Mark `path` failed after delivery (its bytes did not load).
    pub fn fail(&mut self, path: &str, err: FetchError) {
        self.states.insert(key(path), FileState::Failed(err));
    }

    pub fn state(&self, path: &str) -> FileState {
        if path == MANIFEST {
            return self.boot.clone();
        }
        if let FileState::Failed(e) = &self.boot {
            return FileState::Failed(e.clone());
        }
        self.states.get(&key(path)).cloned().unwrap_or(FileState::Missing)
    }

    /// Drop `path` back to Missing (its bytes are no longer held). Shared
    /// and surfer files are never evicted; false for them, for a path not
    /// asked for, and before the manifest is in.
    pub fn evict(&mut self, path: &str) -> bool {
        let Some(m) = &self.manifest else { return false };
        if m.is_base(path) {
            return false;
        }
        let k = key(path);
        if self.states.remove(&k).is_none() {
            return false;
        }
        self.outbox.retain(|r| key(&r.path) != k);
        self.delivered.retain(|(p, _)| key(p) != k);
        true
    }

    /// Raw bytes ready, raw bytes asked for, over every path asked for and
    /// not evicted (a failed one stays in the total).
    pub fn progress(&self) -> (u64, u64) {
        let Some(m) = &self.manifest else { return (0, 0) };
        let (mut done, mut total) = (0, 0);
        for (k, s) in &self.states {
            let Some(e) = m.files.get(k) else { continue };
            total += e.size;
            if *s == FileState::Ready {
                done += e.size;
            }
        }
        (done, total)
    }

    /// The first failure's text, the manifest's first.
    pub fn error(&self) -> Option<String> {
        if let FileState::Failed(e) = &self.boot {
            return Some(e.message());
        }
        let mut failed: Vec<_> = self
            .states
            .iter()
            .filter_map(|(k, s)| match s {
                FileState::Failed(e) => Some((k, e)),
                _ => None,
            })
            .collect();
        failed.sort_by(|a, b| a.0.cmp(b.0));
        failed
            .first()
            .map(|(_, e)| e.message())
            .or_else(|| self.bad_beaches.first().map(|b| FetchError::NotInPack(b.clone()).message()))
    }

    /// The fetches to start, each once.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.outbox)
    }

    /// Checked bytes, by manifest path, each once.
    pub fn take_delivered(&mut self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.delivered)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// A manifest over `files` with the first `n_shared` shared, the rest
    /// beach `B`'s.
    pub(crate) fn manifest_of(files: &[(&str, &[u8])], n_shared: usize) -> Vec<u8> {
        let mut f = serde_json::Map::new();
        for (p, b) in files {
            f.insert(p.to_string(), json!({ "hash": hash_of(b), "size": b.len(), "br": b.len() / 2 }));
        }
        let names: Vec<&str> = files.iter().map(|x| x.0).collect();
        serde_json::to_vec(&json!({
            "version": 1,
            "files": f,
            "shared": names[..n_shared],
            "beaches": { "B": names[n_shared..] },
            "surfers": [],
        }))
        .unwrap()
    }

    const A: &[u8] = b"aaaa";
    const B: &[u8] = b"bbbbbbbbbb";
    const C: &[u8] = b"cc";

    fn loader() -> Loader {
        let m = manifest_of(&[("SYSTEM.ST2", A), ("BEACHES/X.ST2", B), ("BEACHES/Y.ST2", C)], 1);
        Loader::new(Manifest::parse(&m).unwrap())
    }

    #[test]
    fn loader_reports_unreachable() {
        let mut l = Loader::awaiting_manifest();
        assert_eq!(l.take_requests(), vec![Request { path: MANIFEST.into(), url: MANIFEST.into() }]);
        assert_eq!(l.state(MANIFEST), FileState::Fetching);
        l.want_beach("B");
        l.on_fetched(MANIFEST, Err(FetchError::Unreachable("TypeError: Failed to fetch".into())));
        assert!(matches!(l.state(MANIFEST), FileState::Failed(FetchError::Unreachable(_))));
        assert_eq!(l.error().as_deref(), Some("Can't reach the game data right now."));
        // Nothing else is asked for, and every path reports the failure.
        assert!(l.take_requests().is_empty());
        assert!(matches!(l.state("SYSTEM.ST2"), FileState::Failed(_)));
        // A 404 on the manifest reads the same.
        let mut l = Loader::awaiting_manifest();
        l.on_fetched(MANIFEST, Err(FetchError::Status(404)));
        assert_eq!(l.error().as_deref(), Some(UNREACHABLE));
        // A manifest that does not parse is not "unreachable".
        let mut l = Loader::awaiting_manifest();
        l.on_fetched(MANIFEST, Ok(b"{\"version\": 9}".to_vec()));
        assert!(matches!(l.state(MANIFEST), FileState::Failed(FetchError::BadManifest(_))));
    }

    #[test]
    fn loader_reports_missing_file() {
        let mut l = loader();
        l.want("BEACHES/X.ST2");
        l.want("beaches/y.st2");
        l.want("SYSTEM.ST2");
        let reqs = l.take_requests();
        assert_eq!(reqs.len(), 3);
        assert_eq!(reqs[1], Request { path: "BEACHES/Y.ST2".into(), url: format!("f/{}.br", hash_of(C)) });
        l.on_fetched("BEACHES/X.ST2", Err(FetchError::Status(404)));
        l.on_fetched("BEACHES/Y.ST2", Ok(C.to_vec()));
        assert_eq!(l.state("BEACHES/X.ST2"), FileState::Failed(FetchError::Status(404)));
        assert_eq!(l.state("BEACHES/Y.ST2"), FileState::Ready);
        assert_eq!(l.state("SYSTEM.ST2"), FileState::Fetching);
        assert_eq!(l.state(MANIFEST), FileState::Ready);
        assert_eq!(l.take_delivered(), vec![("BEACHES/Y.ST2".to_string(), C.to_vec())]);
        // Asking again does not refetch a failed path.
        l.want("BEACHES/X.ST2");
        assert!(l.take_requests().is_empty());
        // Not in the pack: failed at once, nothing fetched.
        l.want("SOUNDS/X.WAV");
        assert!(matches!(l.state("SOUNDS/X.WAV"), FileState::Failed(FetchError::NotInPack(_))));
        assert!(l.take_requests().is_empty());
        // Wrong bytes (as delivered) fail.
        l.on_fetched("SYSTEM.ST2", Ok(b"aaab".to_vec()));
        assert!(matches!(l.state("SYSTEM.ST2"), FileState::Failed(FetchError::Integrity(_))));
        assert!(l.take_delivered().is_empty());
    }

    #[test]
    fn loader_progress_counts_bytes() {
        let mut l = loader();
        assert_eq!(l.progress(), (0, 0));
        assert!(l.want_beach("B"));
        assert!(!l.want_beach("NOWHERE"));
        assert_eq!(l.take_requests().len(), 3);
        let total = (A.len() + B.len() + C.len()) as u64;
        assert_eq!(l.progress(), (0, total));
        l.on_fetched("BEACHES/X.ST2", Ok(B.to_vec()));
        assert_eq!(l.progress(), (B.len() as u64, total));
        assert!(!l.beach_ready("B"));
        l.on_fetched("SYSTEM.ST2", Ok(A.to_vec()));
        l.on_fetched("BEACHES/Y.ST2", Ok(C.to_vec()));
        assert_eq!(l.progress(), (total, total));
        assert!(l.beach_ready("B"));
        // An evicted file leaves the count; a shared one cannot be evicted.
        assert!(l.evict("BEACHES/Y.ST2"));
        assert!(!l.evict("SYSTEM.ST2"));
        assert_eq!(l.state("BEACHES/Y.ST2"), FileState::Missing);
        assert_eq!(l.progress(), (total - C.len() as u64, total - C.len() as u64));
        // A late result for an evicted path is dropped.
        l.on_fetched("BEACHES/Y.ST2", Ok(C.to_vec()));
        assert_eq!(l.state("BEACHES/Y.ST2"), FileState::Missing);
    }

    #[test]
    fn wants_wait_for_the_manifest() {
        let m = manifest_of(&[("SYSTEM.ST2", A), ("BEACHES/X.ST2", B)], 1);
        let mut l = Loader::awaiting_manifest();
        l.take_requests();
        l.want_beach("B");
        assert_eq!(l.state("SYSTEM.ST2"), FileState::Missing);
        assert!(l.take_requests().is_empty());
        l.on_fetched(MANIFEST, Ok(m));
        let paths: Vec<String> = l.take_requests().into_iter().map(|r| r.path).collect();
        assert_eq!(paths, vec!["SYSTEM.ST2", "BEACHES/X.ST2"]);
    }

    #[test]
    fn retry_after_a_passing_failure() {
        let m = manifest_of(&[("SYSTEM.ST2", A), ("BEACHES/X.ST2", B)], 1);
        // The manifest: a network error, then a retry that gets it, and the
        // beach asked for before it is fetched.
        let mut l = Loader::awaiting_manifest();
        l.take_requests();
        l.want_beach("B");
        l.on_fetched(MANIFEST, Err(FetchError::Unreachable("offline".into())));
        assert!(l.error().is_some());
        l.retry(MANIFEST);
        assert_eq!(l.state(MANIFEST), FileState::Fetching);
        assert_eq!(l.take_requests(), vec![Request { path: MANIFEST.into(), url: MANIFEST.into() }]);
        l.on_fetched(MANIFEST, Ok(m));
        assert_eq!(l.error(), None);
        assert_eq!(l.take_requests().len(), 2);
        // A shared file: fails, is retried, arrives.
        l.on_fetched("SYSTEM.ST2", Err(FetchError::Status(503)));
        l.on_fetched("BEACHES/X.ST2", Ok(B.to_vec()));
        assert!(matches!(l.state("SYSTEM.ST2"), FileState::Failed(_)));
        assert_eq!(l.beach_error("B"), Some(FetchError::Status(503)));
        l.retry("system.st2");
        assert_eq!(l.state("SYSTEM.ST2"), FileState::Fetching);
        assert_eq!(l.take_requests().len(), 1);
        l.on_fetched("SYSTEM.ST2", Ok(A.to_vec()));
        assert!(l.beach_ready("B"));
        assert_eq!(l.beach_error("B"), None);
        // Retrying a path that did not fail does nothing.
        l.retry("SYSTEM.ST2");
        assert_eq!(l.state("SYSTEM.ST2"), FileState::Ready);
        assert!(l.take_requests().is_empty());
    }

    #[test]
    fn unknown_beach_before_the_manifest_fails_visibly() {
        let m = manifest_of(&[("SYSTEM.ST2", A), ("BEACHES/X.ST2", B)], 1);
        let mut l = Loader::awaiting_manifest();
        l.take_requests();
        assert!(l.want_beach("NOWHERE"));
        assert_eq!(l.beach_error("NOWHERE"), None);
        l.on_fetched(MANIFEST, Ok(m));
        assert!(!l.beach_ready("NOWHERE"));
        assert_eq!(l.beach_error("NOWHERE"), Some(FetchError::NotInPack("NOWHERE".into())));
        assert_eq!(l.error().as_deref(), Some("NOWHERE is not in the game data"));
        assert_eq!(l.beach_error("B"), None);
    }

    #[test]
    fn tables_v1_is_refused() {
        let mut v1 = b"KXT1".to_vec();
        v1.extend(1u32.to_le_bytes());
        v1.extend(0u32.to_le_bytes());
        let mut v2 = b"KXT1".to_vec();
        v2.extend(2u32.to_le_bytes());
        v2.extend(0u32.to_le_bytes());
        assert!(check_tables(&v1).is_err());
        assert!(check_tables(&v2).is_ok());
        let m = manifest_of(&[(TABLES, &v1)], 1);
        let mut l = Loader::new(Manifest::parse(&m).unwrap());
        l.want(TABLES);
        l.on_fetched(TABLES, Ok(v1.clone()));
        assert!(matches!(l.state(TABLES), FileState::Failed(FetchError::Integrity(_))));
    }
}
