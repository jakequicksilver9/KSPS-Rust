//! The game's data in the browser: [`GameData`] over a [`Loader`] and the
//! [`MemInstall`] the fetched files land in.
//!
//! Each file is fetched from `<pack>/f/<hash>.br`; the host sends it with
//! `Content-Encoding: br`, so the browser decodes it and the loader checks
//! the bytes as delivered against the manifest. `shared/TABLES.KXT` goes to
//! the install's tables (`MemInstall::set_tables`), never in as a file.
//!
//! The fetching itself is behind [`Fetch`]: [`BrowserFetch`] (web-sys
//! `fetch`) in the browser, a file reader in the native tests.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::install::{Install, MemInstall};
use ksps_game::data::GameData;

use crate::loader::{FetchError, FileState, Loader, MANIFEST, Manifest, TABLES};

/// The build's `web.toml`.
pub const WEB_TOML: &str = include_str!("../web.toml");

/// Called once with a fetch's result.
pub type Done = Box<dyn FnOnce(Result<Vec<u8>, FetchError>) + Send>;

/// Starts a fetch of `url` and calls `done` with the body (as delivered,
/// content encoding decoded) or why there is none. `done` may be called
/// before `fetch` returns.
pub trait Fetch: Send + Sync {
    fn fetch(&self, url: String, done: Done);
}

/// The pack's URL: `?pack=<url>` in the page's query (`search`, with or
/// without the leading `?`) when given, else `web.toml`'s `pack_url`.
/// No trailing slash.
pub fn pack_url(web_toml: &str, search: &str) -> String {
    let from_query = search.trim_start_matches('?').split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == "pack" && !v.is_empty()).then(|| percent_decode(v))
    });
    let url = from_query.unwrap_or_else(|| {
        web_toml
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == "pack_url")
            .map(|(_, v)| v.trim().trim_matches('"').to_string())
            .unwrap_or_default()
    });
    url.trim_end_matches('/').to_string()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        match b[i] {
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 3;
                    continue;
                }
                _ => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct Inner {
    loader: Loader,
    mem: MemInstall,
}

struct Shared {
    pack: String,
    fetch: Arc<dyn Fetch>,
    inner: Mutex<Inner>,
    /// The pack's tables, once delivered: kept outside the lock so
    /// [`Install::pack_tables`] can lend them. Shared files are never
    /// evicted, so they are set once (the manifest names one tables file).
    tables: OnceLock<ExeTables>,
    /// The tables are this install's: delivered and not handed away by
    /// [`WebData::take_install`].
    tables_held: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Start the fetches the loader asks for. Never called with the lock held:
    /// a fetch may complete at once.
    fn pump(self: &Arc<Self>) {
        let reqs = self.lock().loader.take_requests();
        for r in reqs {
            let me = self.clone();
            let path = r.path;
            self.fetch.fetch(format!("{}/{}", self.pack, r.url), Box::new(move |res| me.deliver(&path, res)));
        }
    }

    fn deliver(self: &Arc<Self>, path: &str, result: Result<Vec<u8>, FetchError>) {
        {
            let mut g = self.lock();
            let Inner { loader, mem } = &mut *g;
            loader.on_fetched(path, result);
            for (p, bytes) in loader.take_delivered() {
                if p.eq_ignore_ascii_case(TABLES) {
                    match ExeTables::from_bytes(&bytes) {
                        Some(t) => {
                            let _ = self.tables.set(t.clone());
                            self.tables_held.store(true, Ordering::SeqCst);
                            mem.set_tables(t);
                        }
                        None => loader.fail(&p, FetchError::Integrity(format!("{p}: does not parse"))),
                    }
                } else {
                    mem.insert(&p, Arc::from(bytes));
                }
            }
        }
        // The manifest's arrival makes the wants queued before it.
        self.pump();
    }
}

/// [`GameData`] over the pack at a URL.
#[derive(Clone)]
pub struct WebData(Arc<Shared>);

impl WebData {
    /// Start fetching the manifest at `<pack>/manifest.json`.
    pub fn boot(pack: &str, fetch: Arc<dyn Fetch>) -> WebData {
        WebData::start(pack, fetch, Loader::awaiting_manifest())
    }


    /// Over a manifest already in hand.
    pub fn with_manifest(pack: &str, manifest: Manifest, fetch: Arc<dyn Fetch>) -> WebData {
        WebData::start(pack, fetch, Loader::new(manifest))
    }

    fn start(pack: &str, fetch: Arc<dyn Fetch>, loader: Loader) -> WebData {
        let s = Arc::new(Shared {
            pack: pack.trim_end_matches('/').to_string(),
            fetch,
            inner: Mutex::new(Inner { loader, mem: MemInstall::new() }),
            tables: OnceLock::new(),
            tables_held: AtomicBool::new(false),
        });
        s.pump();
        WebData(s)
    }

    /// Where `path` stands ([`MANIFEST`] for the manifest).
    pub fn state(&self, path: &str) -> FileState {
        self.0.lock().loader.state(path)
    }

    /// The manifest is in.
    pub fn manifest_ready(&self) -> bool {
        self.state(MANIFEST) == FileState::Ready
    }

    /// The first failure's text for the page ([`Loader::error`]).
    pub fn error(&self) -> Option<String> {
        self.0.lock().loader.error()
    }

    /// Fetch every file of a start at beach id `beach`: the manifest's list
    /// for it (shared, surfers, and the beach's own, which may hold other
    /// beaches' stashes). False when the manifest is in and lacks the beach.
    pub fn want_beach(&self, beach: &str) -> bool {
        let ok = self.0.lock().loader.want_beach(beach);
        self.0.pump();
        ok
    }

    /// Why a start at beach id `beach` cannot be had ([`Loader::beach_error`]).
    pub fn beach_error(&self, beach: &str) -> Option<FetchError> {
        self.0.lock().loader.beach_error(beach)
    }

    /// Fetch a failed path again ([`MANIFEST`] and shared files included),
    /// so a passing network error needs no reload ([`Loader::retry`]).
    pub fn retry(&self, path: &str) {
        self.0.lock().loader.retry(path);
        self.0.pump();
    }

    /// Every file of a start at beach id `beach` is ready.
    pub fn beach_ready(&self, beach: &str) -> bool {
        self.0.lock().loader.beach_ready(beach)
    }

    /// Leaving beach id `from` for `to`: evict `from`'s files that `to`
    /// does not need (shared and surfer files never go; a stash both lists
    /// hold, as ANTARCTI.ST2 is, stays).
    pub fn evict_for_switch(&self, from_beach: &str, to_beach: &str) {
        let drop: Vec<String> = {
            let g = self.0.lock();
            let Some(m) = g.loader.manifest() else { return };
            let keep: Vec<String> = m.beach_files(to_beach).unwrap_or_default();
            m.beach_files(from_beach)
                .unwrap_or_default()
                .into_iter()
                .filter(|f| !m.is_base(f) && !keep.iter().any(|k| k.eq_ignore_ascii_case(f)))
                .collect()
        };
        for f in &drop {
            self.evict(f);
        }
    }

    /// The files fetched so far, with the tables, as an install, leaving
    /// this one empty: nothing ready, no tables, the manifest kept (files
    /// asked for again are fetched again).
    pub fn take_install(&self) -> MemInstall {
        let mut g = self.0.lock();
        if let Some(m) = g.loader.manifest().cloned() {
            g.loader = Loader::new(m);
        }
        self.0.tables_held.store(false, Ordering::SeqCst);
        std::mem::take(&mut g.mem)
    }

    fn tables(&self) -> Option<&ExeTables> {
        self.0.tables_held.load(Ordering::SeqCst).then(|| self.0.tables.get()).flatten()
    }
}

impl Install for WebData {
    /// Every file of the pack once the manifest is in (the tables file
    /// aside: it is the install's tables), as a directory install lists the
    /// files on disk: the beach menu offers the stashes it finds here. Only
    /// the fetched ones read ([`GameData::ready`]). Before the manifest, the
    /// files fetched so far.
    fn files(&self) -> Vec<String> {
        let g = self.0.lock();
        match g.loader.manifest() {
            Some(m) => m.files().map(|e| e.path.clone()).filter(|p| !p.eq_ignore_ascii_case(TABLES)).collect(),
            None => g.mem.files(),
        }
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        self.0.lock().mem.read(path)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.tables().cloned()
    }
    fn pack_tables(&self) -> Option<&ExeTables> {
        self.tables()
    }
    fn id(&self) -> Option<u64> {
        self.0.lock().mem.id()
    }
}

impl GameData for WebData {
    /// A path whose fetch failed is fetched again ([`Loader::retry`]): a
    /// beach chosen again after its download failed tries again
    /// (`Preparation::new` asks for its files).
    fn request(&self, path: &str) {
        {
            let mut g = self.0.lock();
            if matches!(g.loader.state(path), FileState::Failed(_)) {
                g.loader.retry(path);
            } else {
                g.loader.want(path);
            }
        }
        self.0.pump();
    }
    /// `read()` has the bytes, as for `MemInstall` and `DirData`: the
    /// tables file is never ready as a file (it is the install's tables;
    /// [`WebData::state`] and [`WebData::beach_ready`] count it).
    fn ready(&self, path: &str) -> bool {
        self.0.lock().mem.read(path).is_some()
    }
    fn failed(&self, path: &str) -> bool {
        matches!(self.state(path), FileState::Failed(_))
    }
    fn progress(&self) -> (u64, u64) {
        self.0.lock().loader.progress()
    }
    /// Drop `path`'s bytes and return it to Missing. Shared and surfer files
    /// are never dropped.
    fn evict(&self, path: &str) {
        let mut g = self.0.lock();
        if !g.loader.evict(path) {
            return;
        }
        // MemInstall has no remove: rebuild it without the path (the bytes
        // are shared `Arc`s, so this copies no file).
        let old = std::mem::take(&mut g.mem);
        let mut mem = MemInstall::new();
        for f in old.files() {
            if !f.eq_ignore_ascii_case(&path.replace('\\', "/")) {
                if let Some(b) = old.read(&f) {
                    mem.insert(&f, b);
                }
            }
        }
        if let Some(t) = old.pack_tables() {
            mem.set_tables(t.clone());
        }
        g.mem = mem;
    }
    /// The files a load of `stash` needs beyond the shared files and the
    /// surfers (which are fetched at boot and never dropped): the manifest's
    /// list for the beach whose stash it is ([`Manifest::beach_of_stash`])
    /// less those, else just the stash. The tables are shared, so never in
    /// it: they are never `ready()` as a file and a preparation waiting on
    /// them would wait for ever.
    fn beach_files(&self, stash: &str) -> Vec<String> {
        let g = self.0.lock();
        g.loader
            .manifest()
            .and_then(|m| Some(m.beach_files(m.beach_of_stash(stash)?)?.into_iter().filter(|f| !m.is_base(f)).collect()))
            .unwrap_or_else(|| vec![stash.to_string()])
    }
}

/// Fetches with the page's `fetch`.
#[cfg(target_arch = "wasm32")]
pub struct BrowserFetch;

#[cfg(target_arch = "wasm32")]
impl Fetch for BrowserFetch {
    fn fetch(&self, url: String, done: Done) {
        wasm_bindgen_futures::spawn_local(async move {
            let asked = now_ms();
            let res = browser_fetch(&url).await;
            let body = now_ms();
            done(res);
            trace_load(&url, asked, body, now_ms());
        });
    }
}

/// `performance.now()`: ms from navigation.
#[cfg(target_arch = "wasm32")]
pub(crate) fn now_ms() -> f64 {
    use wasm_bindgen::JsCast;
    js_sys::Reflect::get(&js_sys::global(), &"performance".into())
        .ok()
        .and_then(|p| {
            let f = js_sys::Reflect::get(&p, &"now".into()).ok()?.dyn_into::<js_sys::Function>().ok()?;
            f.call0(&p).ok()?.as_f64()
        })
        .unwrap_or(0.0)
}

/// `performance.mark("ksps:<name>")`, for the start-up trace (the budget
/// check reads them; nothing else does).
#[cfg(target_arch = "wasm32")]
pub(crate) fn mark(name: &str) {
    use wasm_bindgen::JsCast;
    if let Ok(p) = js_sys::Reflect::get(&js_sys::global(), &"performance".into())
        && let Ok(f) = js_sys::Reflect::get(&p, &"mark".into())
        && let Ok(f) = f.dyn_into::<js_sys::Function>()
    {
        let _ = f.call1(&p, &format!("ksps:{name}").into());
    }
}

/// The loader trace: each pack file's fetch asked, its body in (decoded by
/// the browser, copied into the wasm), and its check and install done (ms
/// from navigation), in `window.__kspsLoad`.
#[cfg(target_arch = "wasm32")]
fn trace_load(url: &str, asked: f64, body: f64, done: f64) {
    use js_sys::{Array, Object, Reflect};
    use wasm_bindgen::JsCast;
    let g = js_sys::global();
    let list = match Reflect::get(&g, &"__kspsLoad".into()) {
        // (`Array::from` would copy it.)
        Ok(v) if Array::is_array(&v) => v.unchecked_into::<Array>(),
        _ => {
            let a = Array::new();
            let _ = Reflect::set(&g, &"__kspsLoad".into(), &a);
            a
        }
    };
    let o = Object::new();
    let url = url.rsplit('/').next().unwrap_or(url);
    let _ = Reflect::set(&o, &"url".into(), &url.into());
    for (k, v) in [("asked", asked), ("body", body), ("done", done)] {
        let _ = Reflect::set(&o, &k.into(), &v.round().into());
    }
    list.push(&o);
}

#[cfg(target_arch = "wasm32")]
async fn browser_fetch(url: &str) -> Result<Vec<u8>, FetchError> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let unreachable = |e: wasm_bindgen::JsValue| FetchError::Unreachable(format!("{e:?}"));
    let window = web_sys::window().ok_or_else(|| FetchError::Unreachable("no window".into()))?;
    let resp = JsFuture::from(window.fetch_with_str(url)).await.map_err(unreachable)?;
    let resp: web_sys::Response = resp.dyn_into().map_err(unreachable)?;
    if !resp.ok() {
        return Err(FetchError::Status(resp.status()));
    }
    let buf = JsFuture::from(resp.array_buffer().map_err(unreachable)?).await.map_err(unreachable)?;
    Ok(js_sys::Uint8Array::new(&buf).to_vec())
}

/// The pack's URL for this page ([`pack_url`] over [`WEB_TOML`] and the
/// page's query).
#[cfg(target_arch = "wasm32")]
pub fn page_pack_url() -> String {
    let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
    pack_url(WEB_TOML, &search)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::loader::tests::manifest_of;

    /// Reads `file://<dir>/...`, decoding a `.br` as the browser does for a
    /// `Content-Encoding: br` answer; a missing file is a 404.
    struct FileFetch;

    impl Fetch for FileFetch {
        fn fetch(&self, url: String, done: Done) {
            let path = PathBuf::from(url.strip_prefix("file://").expect("a file:// url"));
            let res = match std::fs::read(&path) {
                Err(_) => Err(FetchError::Status(404)),
                Ok(c) if path.extension().is_some_and(|x| x == "br") => {
                    let mut raw = Vec::new();
                    brotli::BrotliDecompress(&mut &c[..], &mut raw)
                        .map(|_| raw)
                        .map_err(|e| FetchError::Unreachable(e.to_string()))
                }
                Ok(c) => Ok(c),
            };
            done(res);
        }
    }

    /// Answers from a map of url suffix to body.
    struct MapFetch(Vec<(String, Vec<u8>)>);

    impl Fetch for MapFetch {
        fn fetch(&self, url: String, done: Done) {
            let hit = self.0.iter().find(|(k, _)| url.ends_with(k.as_str())).map(|(_, b)| b.clone());
            done(hit.ok_or(FetchError::Status(404)));
        }
    }

    /// Answers from a map of url suffix to body, or nothing while down.
    struct FlakyFetch(Vec<(String, Vec<u8>)>, std::sync::Mutex<bool>);

    impl Fetch for FlakyFetch {
        fn fetch(&self, url: String, done: Done) {
            if *self.1.lock().unwrap() {
                return done(Err(FetchError::Unreachable("offline".into())));
            }
            let hit = self.0.iter().find(|(k, _)| url.ends_with(k.as_str())).map(|(_, b)| b.clone());
            done(hit.ok_or(FetchError::Status(404)));
        }
    }

    /// A beach whose download failed is fetched again when it is chosen
    /// again (a new `Preparation` asks for its files), not failed at once.
    #[test]
    fn a_beach_chosen_again_after_a_failed_download_is_fetched_again() {
        use ksps_game::assets::LoadError;
        use ksps_game::beach_switch::{Preparation, Step};
        use std::time::Duration;
        let (a, b) = (b"aaaa".to_vec(), b"not a stash".to_vec());
        let m = manifest_of(&[("SYSTEM.ST2", &a), ("BEACHES/X.ST2", &b)], 1);
        let lh = |x: &[u8]| format!("f/{}.br", crate::loader::hash_of(x));
        let net = Arc::new(FlakyFetch(vec![("manifest.json".into(), m), (lh(&a), a), (lh(&b), b)], Default::default()));
        let wd = WebData::boot("mem://pack", net.clone());
        assert!(wd.manifest_ready());
        let data: Arc<dyn GameData> = Arc::new(wd.clone());
        *net.1.lock().unwrap() = true;
        let mut first = Preparation::new(data.clone(), "BEACHES/X.ST2");
        assert!(matches!(first.step(Duration::MAX), Step::Failed(LoadError::Missing(_))), "the download failed");
        assert!(data.failed("BEACHES/X.ST2"));
        // The network is back; the beach is chosen again.
        *net.1.lock().unwrap() = false;
        let mut again = Preparation::new(data.clone(), "BEACHES/X.ST2");
        assert!(data.ready("BEACHES/X.ST2"), "fetched again");
        // Past the download: it fails only as these bytes are no beach.
        assert!(matches!(again.step(Duration::MAX), Step::Failed(LoadError::NotABeach(_))));
        // A path not failed is not fetched again.
        *net.1.lock().unwrap() = true;
        data.request("BEACHES/X.ST2");
        assert!(data.ready("BEACHES/X.ST2"));
    }

    #[test]
    fn pack_url_from_toml_or_query() {
        assert_eq!(pack_url(WEB_TOML, ""), "https://kspsfiles.org/v1");
        assert_eq!(pack_url(WEB_TOML, "?x=1&pack=http%3A%2F%2F127.0.0.1%3A8787%2F"), "http://127.0.0.1:8787");
        assert_eq!(pack_url(WEB_TOML, "?pack=http://h/p"), "http://h/p");
        assert_eq!(pack_url(WEB_TOML, "?pack="), "https://kspsfiles.org/v1");
    }

    #[test]
    fn evict_drops_beach_files_not_shared() {
        let (a, b) = (b"aaaa".to_vec(), b"bbbbbb".to_vec());
        let m = manifest_of(&[("SYSTEM.ST2", &a), ("BEACHES/X.ST2", &b)], 1);
        let lh = |x: &[u8]| format!("f/{}.br", crate::loader::hash_of(x));
        let f = MapFetch(vec![("manifest.json".into(), m), (lh(&a), a.clone()), (lh(&b), b.clone())]);
        let wd = WebData::boot("mem://pack/", Arc::new(f));
        assert!(wd.manifest_ready());
        assert_eq!(wd.beach_files("beaches/x.st2"), vec!["BEACHES/X.ST2"]);
        assert_eq!(wd.beach_files("BEACHES/NONE.ST2"), vec!["BEACHES/NONE.ST2"]);
        assert!(wd.want_beach("B"));
        assert!(wd.beach_ready("B"));
        assert_eq!(wd.progress(), (10, 10));
        assert_eq!(&*wd.read("beaches/x.st2").unwrap(), &b[..]);
        wd.evict("SYSTEM.ST2");
        assert!(wd.ready("SYSTEM.ST2"));
        wd.evict("BEACHES/X.ST2");
        assert!(!wd.ready("BEACHES/X.ST2"));
        assert!(wd.read("BEACHES/X.ST2").is_none());
        assert!(wd.read("SYSTEM.ST2").is_some());
        // Asked again, it is fetched again.
        wd.request("BEACHES/X.ST2");
        assert!(wd.ready("BEACHES/X.ST2"));
        // No manifest: the one message.
        let wd2 = WebData::boot("mem://none", Arc::new(MapFetch(vec![])));
        assert_eq!(wd2.error().as_deref(), Some(crate::loader::UNREACHABLE));
    }

    #[test]
    fn switch_keeps_what_the_next_beach_needs() {
        use serde_json::json;
        use crate::loader::hash_of;
        let files: [(&str, &[u8]); 5] = [
            ("SYSTEM.ST2", b"sys"),
            ("SURFERS/KELLYSLA.ST2", b"kelly"),
            ("BEACHES/ANTARCTI.ST2", b"antarctica"),
            ("BEACHES/JAWS.ST2", b"jaws"),
            ("BEACHES/PIPELINE.ST2", b"pipe"),
        ];
        let mut f = serde_json::Map::new();
        let mut answers = Vec::new();
        for (p, b) in files {
            f.insert(p.into(), json!({ "hash": hash_of(b), "size": b.len(), "br": 1 }));
            answers.push((format!("f/{}.br", hash_of(b)), b.to_vec()));
        }
        let m = json!({
            "version": 1,
            "files": f,
            "shared": ["SYSTEM.ST2"],
            "beaches": {
                "JAWS": ["BEACHES/ANTARCTI.ST2", "BEACHES/JAWS.ST2", "SURFERS/KELLYSLA.ST2"],
                "PIPELINE": ["BEACHES/ANTARCTI.ST2", "BEACHES/PIPELINE.ST2", "SURFERS/KELLYSLA.ST2"],
            },
            "surfers": ["SURFERS/KELLYSLA.ST2"],
        });
        answers.push(("manifest.json".into(), serde_json::to_vec(&m).unwrap()));
        let wd = WebData::boot("mem://p", Arc::new(MapFetch(answers)));
        assert!(wd.want_beach("JAWS") && wd.beach_ready("JAWS"));
        wd.evict_for_switch("JAWS", "PIPELINE");
        assert!(!wd.ready("BEACHES/JAWS.ST2"));
        assert!(wd.ready("BEACHES/ANTARCTI.ST2"), "both beaches list it");
        assert!(wd.ready("SYSTEM.ST2") && wd.ready("SURFERS/KELLYSLA.ST2"));
        assert!(wd.want_beach("PIPELINE") && wd.beach_ready("PIPELINE"));
        assert_eq!(wd.progress(), (3 + 5 + 10 + 4, 3 + 5 + 10 + 4));
    }

    fn pack_dir() -> Option<PathBuf> {
        use ksps_formats::engine::testdata;
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pack");
        if out.join("manifest.json").exists() {
            return Some(out);
        }
        let Some(game) = testdata::game() else {
            testdata::skip("the game folder (to build target/pack)");
            return None;
        };
        let data = Some(game.join("Game").join("Data")).filter(|p| p.exists()).unwrap_or(game);
        ksps_pack::build_pack(&data, &out).expect("build pack");
        Some(out)
    }

    fn file_url(p: &Path) -> String {
        format!("file://{}", p.to_string_lossy().replace('\\', "/"))
    }

    /// The real pack's manifest, shared + SEBASTIAN fetched through the
    /// loader with file reads, and the beach loads from what arrived.
    #[test]
    fn sebastian_loads_from_the_fetched_pack() {
        let Some(dir) = pack_dir() else { return };
        let wd = WebData::boot(&file_url(&dir), Arc::new(FileFetch));
        assert!(wd.manifest_ready(), "{:?}", wd.error());
        assert!(wd.want_beach("SEBASTIAN"));
        assert!(wd.beach_ready("SEBASTIAN"), "{:?}", wd.error());
        assert_eq!(wd.error(), None);
        let (done, total) = wd.progress();
        assert!(done == total && total > 1_000_000, "{done}/{total}");
        assert!(wd.pack_tables().is_some_and(|t| t.texture_index().is_some()));
        assert!(wd.read(TABLES).is_none(), "the tables are not a file");
        let files = wd.beach_files("BEACHES/SEBASTIA.ST2");
        assert!(files.iter().any(|f| f.eq_ignore_ascii_case("BEACHES/SEBASTIA.ST2")), "{files:?}");
        assert!(!files.iter().any(|f| f.eq_ignore_ascii_case("SYSTEM.ST2")), "shared: {files:?}");
        assert!(!files.iter().any(|f| f.eq_ignore_ascii_case(TABLES)), "the tables: {files:?}");
        for f in &files {
            assert!(wd.ready(f), "{f}");
        }
        assert!(wd.ready("SYSTEM.ST2"));
        assert!(!wd.ready(TABLES), "ready means read() has bytes");
        assert_eq!(wd.state(TABLES), FileState::Ready);
        let mem = wd.take_install();
        assert!(mem.pack_tables().is_some());
        assert!(wd.pack_tables().is_none() && wd.exe_tables().is_none());
        assert!(!wd.ready("SYSTEM.ST2") && wd.read("SYSTEM.ST2").is_none());
        assert!(wd.files().iter().any(|f| f.eq_ignore_ascii_case("BEACHES/TRESTLES.ST2")), "the pack's files");
        assert_eq!(wd.state("SYSTEM.ST2"), FileState::Missing);
        ksps_game::assets::load_beach(Arc::new(mem), "BEACHES/SEBASTIA.ST2").expect("loads from the fetched files");
    }

    /// A beach not fetched at boot prepares over the pack one item a step
    /// (the browser's switch): nothing it waits for is never `ready()`, and
    /// the longest step of each stage is printed (natively; the page's
    /// `?measure=` gives the browser's).
    #[test]
    fn a_switch_prepares_over_the_pack() {
        use ksps_game::beach_switch::Preparation;
        let Some(dir) = pack_dir() else { return };
        let wd = WebData::boot(&file_url(&dir), Arc::new(FileFetch));
        assert!(wd.want_beach("SEBASTIAN") && wd.beach_ready("SEBASTIAN"), "{:?}", wd.error());
        let gd: Arc<dyn GameData> = Arc::new(wd.clone());
        let menu = ksps_game::beach_switch::beach_entries(&*gd);
        assert!(menu.len() > 10 && menu.iter().any(|e| e.id == "TRESTLES"), "the menu: {menu:?}");
        for beach in ["TRESTLES", "SEBASTIAN"] {
            let stash = ksps_game::beach_stash(&*gd, beach);
            let mut prep = Preparation::new(gd.clone(), &stash);
            let mut longest = crate::measure::Longest::default();
            let r = crate::measure::step_items(&mut prep, &*gd, &mut longest);
            assert_eq!(r, Some(Ok(())), "{beach}: {:?}", wd.error());
            eprintln!("{beach}: longest {:?}; each stage: {}", longest.worst(), longest.line());
            wd.evict_for_switch(beach, "SEBASTIAN");
        }
        assert!(!wd.ready("BEACHES/TRESTLES.ST2") && wd.ready("BEACHES/SEBASTIA.ST2"));
    }

    /// `?measure=` with a beach the pack does not have fails with a message
    /// rather than waiting for ever.
    #[test]
    fn measuring_a_beach_not_in_the_pack_fails() {
        use ksps_game::beach_switch::Preparation;
        let a = b"aaaa".to_vec();
        let m = manifest_of(&[("SYSTEM.ST2", &a)], 1);
        let f = MapFetch(vec![("manifest.json".into(), m), (format!("f/{}.br", crate::loader::hash_of(&a)), a.clone())]);
        let wd = WebData::boot("mem://pack", Arc::new(f));
        let gd: Arc<dyn GameData> = Arc::new(wd.clone());
        let stash = ksps_game::beach_stash(&*gd, "BOGUS");
        let mut prep = Preparation::new(gd.clone(), &stash);
        let r = crate::measure::step_items(&mut prep, &*gd, &mut crate::measure::Longest::default());
        assert!(matches!(&r, Some(Err(e)) if e.contains("BOGUS")), "{r:?}");
    }
}
