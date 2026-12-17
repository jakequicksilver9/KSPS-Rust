//! The switch driven frame by frame over the real install, behind a gate
//! that serves it as the browser's pack would: the derived tables laid over
//! it, a beach's files arriving when the test says (whole reads and ranged
//! reads alike), and which are held in memory.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::engine::session::SessionParts;
use ksps_formats::engine::testdata;
use ksps_formats::install::{Install, RecordingInstall};

use super::*;
use crate::data::DirData;
use crate::engine_res::EngineMode;
use crate::ride::GameSeed;
use crate::viewer_types::{Palette, Request, View};

/// The pack's derived tables for the install, built once.
fn tables(root: &std::path::Path) -> &'static ExeTables {
    static TABLES: OnceLock<ExeTables> = OnceLock::new();
    TABLES.get_or_init(|| crate::data::pack_tables_for(&DirData::new(root)).expect("derived tables"))
}

/// The install as a pack serves it: its files, the derived tables.
struct Packed {
    inner: DirData,
    tables: &'static ExeTables,
}

impl Install for Packed {
    fn files(&self) -> Vec<String> {
        self.inner.files()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        self.inner.read(path)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        Some(self.tables.clone())
    }
    fn pack_tables(&self) -> Option<&ExeTables> {
        Some(self.tables)
    }
}

impl GameData for Packed {
    fn request(&self, _path: &str) {}
    fn ready(&self, path: &str) -> bool {
        self.inner.ready(path)
    }
    fn failed(&self, _path: &str) -> bool {
        false
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
    fn read_range(&self, path: &str, offset: u64, len: usize) -> Option<Vec<u8>> {
        self.inner.read_range(path, offset, len)
    }
}

fn packed(root: &std::path::Path) -> Arc<Packed> {
    Arc::new(Packed {
        inner: DirData::new(root),
        tables: tables(root),
    })
}

/// The beach stashes a beach's load and session open (as the pack tool
/// lists a beach's files): its own and any other its textures come from.
fn opened_beach_stashes(root: &std::path::Path, stash: &str) -> Vec<String> {
    let rec = Arc::new(RecordingInstall::new(Packed {
        inner: DirData::new(root),
        tables: tables(root),
    }));
    let data: Arc<dyn GameData> = rec.clone();
    let mut app = App::new();
    app.add_plugins((bevy::app::TaskPoolPlugin::default(), bevy::asset::AssetPlugin::default()));
    let index = crate::textures::TextureIndex::build(&data, stash);
    crate::assets::load_beach_in(&mut app, data.clone(), stash, Some(crate::assets::RideHooks::game()), index)
        .expect("a beach");
    let stem = std::path::Path::new(stash).file_stem().unwrap().to_string_lossy().to_ascii_uppercase();
    let (beach, _) = crate::ride::beach_id(&*data, &stem);
    SessionParts::load_in(&*data, &beach).expect("session parts");
    crate::demo::load_for(&*data, &beach);
    let mut v: Vec<String> = rec.opened().into_iter().filter(|f| is_beach(f)).collect();
    v.sort_by_key(|f| key(f));
    v.dedup_by(|a, b| key(a) == key(b));
    // The stash itself first.
    v.sort_by_key(|f| key(f) != key(stash));
    v
}

/// An install whose beach stashes arrive when the test says.
struct Gate {
    root: std::path::PathBuf,
    inner: Arc<Packed>,
    /// Not downloaded yet.
    held: Mutex<HashSet<String>>,
    /// The download gave up.
    failed: Mutex<HashSet<String>>,
    /// Beach files asked for and not evicted (in memory once arrived).
    requested: Mutex<BTreeSet<String>>,
    /// Every file read, beach or not (the shared files and the surfers are
    /// in memory once read, and never evicted).
    read: Mutex<BTreeSet<String>>,
    /// Every file evicted.
    evicted: Mutex<BTreeSet<String>>,
    /// Beach files read without being asked for.
    unasked: Mutex<BTreeSet<String>>,
}

/// [`GameData::beach_files`] as the gate answers it, worked out once per
/// stash for every test (a beach's load is a second's work).
fn beach_set(root: &std::path::Path, stash: &str) -> Vec<String> {
    static SETS: Mutex<BTreeMap<String, Vec<String>>> = Mutex::new(BTreeMap::new());
    let mut sets = SETS.lock().unwrap_or_else(|e| e.into_inner());
    sets.entry(key(stash)).or_insert_with(|| opened_beach_stashes(root, stash)).clone()
}

fn key(path: &str) -> String {
    path.replace('\\', "/").to_ascii_uppercase()
}

fn is_beach(path: &str) -> bool {
    key(path).starts_with("BEACHES/")
}

impl Gate {
    fn new(root: &std::path::Path) -> Arc<Gate> {
        Arc::new(Gate {
            root: root.to_path_buf(),
            inner: packed(root),
            held: Mutex::default(),
            failed: Mutex::default(),
            requested: Mutex::default(),
            read: Mutex::default(),
            evicted: Mutex::default(),
            unasked: Mutex::default(),
        })
    }
    fn hold(&self, path: &str) {
        self.held.lock().unwrap().insert(key(path));
    }
    fn release(&self, path: &str) {
        self.held.lock().unwrap().remove(&key(path));
    }
    fn fail(&self, path: &str) {
        self.failed.lock().unwrap().insert(key(path));
    }
    fn arrived(&self, path: &str) -> bool {
        let k = key(path);
        !self.held.lock().unwrap().contains(&k) && !self.failed.lock().unwrap().contains(&k)
    }
    /// Whether a read of `path` is answered: a beach file once asked for and
    /// arrived; anything else (shared, surfers) always.
    fn readable(&self, path: &str) -> bool {
        if !is_beach(path) {
            self.read.lock().unwrap().insert(key(path));
            return true;
        }
        if !self.arrived(path) {
            return false;
        }
        if !self.requested.lock().unwrap().contains(&key(path)) {
            self.unasked.lock().unwrap().insert(key(path));
        }
        self.read.lock().unwrap().insert(key(path));
        true
    }
    /// What is held in memory: the non-beach files read, and the beach
    /// files asked for and not evicted.
    fn resident(&self) -> BTreeSet<String> {
        let read = self.read.lock().unwrap();
        let asked = self.requested.lock().unwrap();
        read.iter().filter(|f| !is_beach(f)).cloned().chain(asked.iter().cloned()).collect()
    }
    fn resident_beaches(&self) -> BTreeSet<String> {
        self.requested.lock().unwrap().clone()
    }
}

impl Install for Gate {
    fn files(&self) -> Vec<String> {
        self.inner.files()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        if !self.readable(path) {
            return None;
        }
        self.inner.read(path)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }
    fn pack_tables(&self) -> Option<&ExeTables> {
        self.inner.pack_tables()
    }
}

impl GameData for Gate {
    fn request(&self, path: &str) {
        if is_beach(path) {
            self.requested.lock().unwrap().insert(key(path));
        }
    }
    fn ready(&self, path: &str) -> bool {
        self.arrived(path) && self.inner.ready(path)
    }
    fn failed(&self, path: &str) -> bool {
        self.failed.lock().unwrap().contains(&key(path))
    }
    fn progress(&self) -> (u64, u64) {
        (0, 0)
    }
    fn read_range(&self, path: &str, offset: u64, len: usize) -> Option<Vec<u8>> {
        // A stash's index and one payload, ranged: still only once arrived.
        if !self.readable(path) {
            return None;
        }
        self.inner.read_range(path, offset, len)
    }
    fn evict(&self, path: &str) {
        self.requested.lock().unwrap().remove(&key(path));
        self.evicted.lock().unwrap().insert(key(path));
    }
    fn beach_files(&self, stash: &str) -> Vec<String> {
        beach_set(&self.root, stash)
    }
}

const A: &str = "SEBASTIAN";
const B: &str = "TRESTLES";
const C: &str = "INDOOR";

fn data_root() -> Option<std::path::PathBuf> {
    match testdata::game() {
        Some(g) => Some(g.join("Game/Data")),
        None => {
            testdata::skip("the game folder");
            None
        }
    }
}

/// A headless app riding `A`, with the switch.
fn app(gate: &Arc<Gate>, cfg: SwitchConfig) -> App {
    let data: Arc<dyn GameData> = gate.clone();
    let entries = beach_entries(&*data);
    let stash = |id: &str| {
        entries
            .iter()
            .find(|e| e.id.eq_ignore_ascii_case(id))
            .map(|e| e.stash.to_string_lossy().into_owned())
            .unwrap_or_else(|| panic!("{id} is not in the menu"))
    };
    // The beach the app starts on was downloaded first.
    for f in data.beach_files(&stash(A)) {
        data.request(&f);
    }
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
    app.init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>();
    let engine = crate::ride::start(&*data, A, GameSeed { seed: 1, fixed: true }).expect("a session on A");
    app.insert_resource(Request {
        stash: stash(A),
        mesh: None,
        clip: None,
    })
    .insert_resource(Data(data))
    .insert_resource(crate::assets::RideHooks::game())
    .insert_resource(cfg)
    .init_resource::<View>()
    .init_resource::<Palette>()
    .init_resource::<crate::input::PlayerInput>()
    .init_resource::<EngineMode>()
    .insert_non_send(engine)
    .add_plugins(BeachSwitchPlugin);
    first_load(app.world_mut());
    app.update();
    app
}

fn web() -> SwitchConfig {
    SwitchConfig {
        make_session: crate::ride::fixed_session,
        seed: || GameSeed { seed: 1, fixed: true },
        budget: Some(WEB_BUDGET),
        prefetch_prepares: false,
        window_title: None,
    }
}

fn row(app: &App, id: &str) -> usize {
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    sw.menu
        .entries
        .iter()
        .position(|e| e.id.eq_ignore_ascii_case(id))
        .unwrap()
}

fn stash_of(app: &App, id: &str) -> String {
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    sw.menu.entries[row(app, id)].stash.to_string_lossy().into_owned()
}

fn open_menu(app: &mut App) {
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    app.update();
    assert!(app.world().get_non_send::<BeachSwitch>().unwrap().open);
}

fn choose(app: &mut App, id: &str) {
    let r = row(app, id);
    let mut sw = app.world_mut().get_non_send_mut::<BeachSwitch>().unwrap();
    sw.menu.cursor = r;
    sw.choose(r);
}

fn paused(app: &App) -> bool {
    app.world().resource::<Time<Virtual>>().is_paused()
}

/// Frames until the switch resumes the clock, at most `max`.
fn run_until_switched(app: &mut App, max: u32) -> u32 {
    for n in 1..=max {
        app.update();
        if !paused(app) {
            return n;
        }
    }
    panic!("no switch within {max} frames");
}

fn riding(app: &App) -> (String, String) {
    (
        app.world().resource::<Request>().stash.to_ascii_uppercase(),
        app.world().get_non_send::<Engine>().unwrap().beach.clone(),
    )
}

fn texts(app: &mut App) -> Vec<String> {
    let mut q = app.world_mut().query::<&Text>();
    q.iter(app.world()).map(|t| t.0.clone()).collect()
}

#[test]
fn menu_lists_only_beach_map_rows() {
    let Some(root) = data_root() else { return };
    let data = DirData::new(&root);
    let table = crate::data::beachdata_in(&data).expect("BEACHDATA.DAT");
    let shown: Vec<usize> = (0..=16).chain([18, 19, 21, 22, 23]).collect();
    let want: Vec<String> = shown.iter().map(|&i| table[i].id().to_string()).collect();
    let got: Vec<String> = beach_entries(&data).into_iter().map(|e| e.id).collect();
    assert_eq!(got, want);
    // The rule itself: row 24 never, whatever its column 43 says.
    for (i, b) in table.iter().enumerate() {
        assert_eq!(on_beach_map(i, b), shown.contains(&i), "row {i} {}", b.id());
    }
}

#[test]
fn rows_say_beta_and_couldnt_load() {
    assert_eq!(ui::row_text("> ", "Sebastian Inlet", "SEBASTIAN", true, false), "> Sebastian Inlet  (here)");
    assert_eq!(ui::row_text("  ", "Nowhere", "NOWHERE", false, true), "  Nowhere beta  couldn't load");
}

#[test]
fn second_choice_while_downloading_wins() {
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let mut app = app(&gate, web());
    let (b, c) = (stash_of(&app, B), stash_of(&app, C));
    gate.hold(&b);
    open_menu(&mut app);
    choose(&mut app, B);
    for _ in 0..5 {
        app.update();
    }
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    assert_eq!(sw.running_rows(), vec![row(&app, B)], "B waits for its download");
    assert!(paused(&app));
    choose(&mut app, C);
    app.update();
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    assert_eq!(sw.held_rows(), vec![row(&app, C)], "B's preparation is dropped");
    run_until_switched(&mut app, 2000);
    assert_eq!(riding(&app), (c.to_ascii_uppercase(), C.to_string()));
    assert!(!gate.read.lock().unwrap().contains(&key(&b)), "B was never read");
}

#[test]
fn spinner_animates_during_prepare() {
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let mut app = app(&gate, web());
    open_menu(&mut app);
    choose(&mut app, B);
    let mut turns = Vec::new();
    let mut frames = 0;
    while paused(&app) {
        app.update();
        frames += 1;
        assert!(frames < 2000, "no switch");
        let mut q = app.world_mut().query_filtered::<&UiTransform, With<ui::Wheel>>();
        if paused(&app) {
            turns.push(q.single(app.world()).unwrap().rotation);
        }
    }
    assert!(frames > 10, "a full prepare at 4 ms a frame spans many frames, took {frames}");
    for w in turns.windows(2) {
        assert_ne!(w[0], w[1], "the wheel turns every frame");
    }
    assert_eq!(riding(&app).1, B);
}

#[test]
fn failed_switch_keeps_current_beach() {
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let mut app = app(&gate, web());
    let (a, b) = (stash_of(&app, A), stash_of(&app, B));
    gate.fail(&b);
    let owned_before = app
        .world_mut()
        .query_filtered::<Entity, With<BeachOwned>>()
        .iter(app.world())
        .count();
    open_menu(&mut app);
    choose(&mut app, B);
    for _ in 0..5 {
        app.update();
    }
    assert!(paused(&app), "the menu stays open");
    assert_eq!(riding(&app), (a.to_ascii_uppercase(), A.to_string()));
    let owned = app
        .world_mut()
        .query_filtered::<Entity, With<BeachOwned>>()
        .iter(app.world())
        .count();
    assert_eq!(owned, owned_before, "the current beach is still spawned");
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    assert!(sw.failed.contains(&row(&app, B)) && sw.chosen.is_none());
    let name = sw.menu.entries[row(&app, B)].name.clone();
    assert!(
        texts(&mut app).iter().any(|t| t.contains(&name) && t.contains("couldn't load")),
        "the row says so"
    );
    // It stays selectable: once the file is there, choosing it again works.
    gate.failed.lock().unwrap().clear();
    choose(&mut app, B);
    run_until_switched(&mut app, 2000);
    assert_eq!(riding(&app).1, B);
}

#[test]
fn switch_evicts_previous_beach() {
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let cfg = SwitchConfig {
        budget: Some(Duration::from_secs(60)),
        ..web()
    };
    let mut app = app(&gate, cfg);
    let (a, b, c) = (stash_of(&app, A), stash_of(&app, B), stash_of(&app, C));
    let set = |s: &str| -> BTreeSet<String> { gate.beach_files(s).iter().map(|f| key(f)).collect() };
    assert_eq!(gate.resident_beaches(), set(&a));
    for id in [B, C] {
        open_menu(&mut app);
        choose(&mut app, id);
        run_until_switched(&mut app, 50);
        assert_eq!(riding(&app).1, id);
    }
    // Resident: the shared files and the surfer (never evicted) and C's
    // files, which may include another beach's stash; nothing of A or B
    // that C does not read.
    let shared_and_surfer: BTreeSet<String> = gate.resident().into_iter().filter(|f| !is_beach(f)).collect();
    assert!(shared_and_surfer.iter().any(|f| f.starts_with("SURFERS/")), "{shared_and_surfer:?}");
    let want: BTreeSet<String> = shared_and_surfer.iter().cloned().chain(set(&c)).collect();
    assert_eq!(gate.resident(), want);
    for f in set(&a).union(&set(&b)).filter(|f| !set(&c).contains(*f)) {
        assert!(gate.evicted.lock().unwrap().contains(f), "{f} still held");
    }
    assert!(gate.evicted.lock().unwrap().iter().all(|f| is_beach(f)), "a shared file or surfer was evicted");
    assert!(gate.unasked.lock().unwrap().is_empty(), "read without a request: {:?}", gate.unasked.lock().unwrap());
    let size = |p: &str| gate.inner.read(p).map_or(0, |b| b.len());
    let held: usize = gate.resident().iter().map(|p| size(p)).sum();
    let expect: usize = shared_and_surfer.iter().map(|p| size(p)).sum::<usize>() + set(&c).iter().map(|p| size(p)).sum::<usize>();
    assert_eq!(held, expect);
}

/// A beach whose textures come from another beach's stash waits for that
/// stash too: it does not load untextured while the other is downloading.
#[test]
fn beach_waits_for_every_file_it_reads() {
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let mut app = app(&gate, web());
    // The first menu beach that reads another beach's stash.
    let entries = app.world().get_non_send::<BeachSwitch>().unwrap().menu.entries.clone();
    let (id, files) = entries
        .iter()
        .filter(|e| !e.id.eq_ignore_ascii_case(A))
        .map(|e| (e.id.clone(), gate.beach_files(&e.stash.to_string_lossy())))
        .find(|(_, f)| f.len() > 1)
        .expect("a beach reading another's stash");
    let other = files[1].clone();
    gate.hold(&other);
    open_menu(&mut app);
    choose(&mut app, &id);
    for _ in 0..30 {
        app.update();
    }
    assert!(paused(&app), "{id} switched in while {other} was downloading");
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    assert_eq!(sw.running_rows(), vec![row(&app, &id)], "{id} waits");
    assert_eq!(riding(&app).1, A);
    gate.release(&other);
    run_until_switched(&mut app, 2000);
    assert_eq!(riding(&app).1, id);
}

/// An app the loader runs in, as `assets::load_beach_in` sets it up, with
/// the rider.
fn loader_app(data: &Arc<dyn GameData>, stash: &str) -> App {
    let mut app = App::new();
    app.add_plugins((bevy::app::TaskPoolPlugin::default(), bevy::asset::AssetPlugin::default()));
    app.init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>();
    app.insert_resource(Request {
        stash: stash.to_string(),
        mesh: None,
        clip: None,
    })
    .insert_resource(Data(data.clone()))
    .insert_resource(crate::assets::RideHooks::game())
    .init_resource::<View>()
    .init_resource::<Palette>();
    app
}

type ImageKey = (String, Option<Vec<u8>>);
type MeshKey = (Vec<u8>, Option<Vec<usize>>);

/// The images and meshes an app holds, as sorted multisets of their bytes.
fn contents(app: &App) -> (Vec<ImageKey>, Vec<MeshKey>) {
    let mut images: Vec<ImageKey> = app
        .world()
        .resource::<Assets<Image>>()
        .iter()
        .map(|(_, i)| (format!("{:?}", i.texture_descriptor), i.data.clone()))
        .collect();
    let mut meshes: Vec<MeshKey> = app
        .world()
        .resource::<Assets<Mesh>>()
        .iter()
        .map(|(_, m)| (m.create_packed_vertex_buffer_data(), m.indices().map(|i| i.iter().collect())))
        .collect();
    images.sort();
    meshes.sort();
    (images, meshes)
}

/// On every menu beach, preparing and then replaying puts the same images
/// and meshes in the world as a plain load (so no record key answers for
/// the wrong item: no mesh-key collision), with the demo, the oscillators,
/// the wave's surface and its warped mesh answered from the record (the
/// warped mesh in the prepared beach's palette while another beach's is
/// current). Reports the misses (items
/// computed at the swap) and what a preparation holds.
#[test]
fn prepared_replay_matches_plain_load_on_every_beach() {
    use bevy::ecs::system::RunSystemOnce;
    let Some(root) = data_root() else { return };
    let data: Arc<dyn GameData> = packed(&root);
    let entries = beach_entries(&*data);
    assert_eq!(entries.len(), 22);
    let mut worst = 0usize;
    for e in &entries {
        let stash = e.stash.to_string_lossy().replace('\\', "/");
        let mut plain = loader_app(&data, &stash);
        plain.world_mut().run_system_once(crate::assets::load_mesh).expect("plain load");
        // The beach on screen is another one (the default palette): what the
        // preparation builds must not take its colours.
        crate::look::water::set_beach("");
        let prepared = Preparation::new(data.clone(), &stash).run().expect("prepares");
        let bytes = prepared.bytes();
        worst = worst.max(bytes);
        let mut replayed = loader_app(&data, &stash);
        crate::assets::spawn_beach(
            replayed.world_mut(),
            crate::assets::LoadedBeach {
                stash: stash.clone(),
                index: prepared.index,
                record: prepared.record,
            },
        );
        let misses = crate::prepare::take_misses();
        let count = |kind: &str| misses.iter().filter(|m| m.starts_with(kind)).count();
        eprintln!(
            "{}: holds {:.1} MB; misses: {} images, {} meshes, {} values {:?}",
            e.id,
            bytes as f64 / 1048576.0,
            count("image:"),
            count("mesh:"),
            count("value:"),
            misses.iter().filter(|m| m.starts_with("value:")).collect::<Vec<_>>()
        );
        let images: Vec<_> = misses.iter().filter(|m| m.starts_with("image:")).collect();
        eprintln!("  image misses: {images:?}");
        // The foam sequence and the board's per-rider textures are prepared
        // (they were 56 of TEAHUPOO's 58 items computed at the swap).
        assert!(
            !images.iter().any(|m| m.starts_with("image:FOME") || m.contains("_BRD") || m.contains("_FN")),
            "{}: {images:?}",
            e.id
        );
        // The wave's surface is answered from the record. TEAEVE alone loads
        // its grid by the level-name fallback (`TEA EVE.WAVE`), which the
        // preparation does not follow: a miss, computed at the swap.
        let surface: Vec<_> = misses.iter().filter(|m| m.starts_with("value:surface/")).collect();
        assert!(surface.is_empty() || e.id == "TEAEVE", "{}: {surface:?}", e.id);
        // So is the warped mesh at rest, in the prepared beach's palette.
        let warped: Vec<_> = misses.iter().filter(|m| m.starts_with("value:warped/")).collect();
        assert!(warped.is_empty() || e.id == "TEAEVE", "{}: {warped:?}", e.id);
        assert!(
            !misses.iter().any(|m| m.starts_with("value:demo/") || m.starts_with("value:oscillators/")),
            "{}: {misses:?}",
            e.id
        );
        assert_eq!(count("mesh:"), 0, "{}: {misses:?}", e.id);
        let (pi, pm) = contents(&plain);
        let (ri, rm) = contents(&replayed);
        assert!(pi.len() > 10 && pm.len() > 10, "{}: a beach", e.id);
        assert!(pi == ri, "{}: images differ ({} vs {})", e.id, pi.len(), ri.len());
        assert!(pm == rm, "{}: meshes differ ({} vs {})", e.id, pm.len(), rm.len());
    }
    eprintln!("largest preparation {:.1} MB", worst as f64 / 1048576.0);
}

/// The cleanup takes the look's per-row resources away with the beach, so a
/// load that inserts neither (the no-scene path) does not keep the previous
/// beach's row or lens flare.
#[test]
fn the_cleanup_forgets_the_row_and_the_flare() {
    let mut world = World::new();
    world.insert_resource(crate::viewer_types::BeachRow { index: Some(11), row: None });
    world.insert_resource(crate::look::flare::FlareSource(None));
    forget_beach_resources(&mut world);
    assert!(!world.contains_resource::<crate::viewer_types::BeachRow>());
    assert!(!world.contains_resource::<crate::look::flare::FlareSource>());
}

#[test]
fn extras_follow_touch_mode_and_fullscreen() {
    use crate::menu::Extra;
    // No Fullscreen API (iPhone Safari, native): never Exit fullscreen.
    assert_eq!(extras(false, None), Vec::<Extra>::new());
    assert_eq!(extras(true, None), vec![Extra::Resume, Extra::Controls]);
    // Windowed: no Exit either.
    assert_eq!(extras(true, Some(false)), vec![Extra::Resume, Extra::Controls]);
    assert_eq!(extras(false, Some(false)), Vec::<Extra>::new());
    assert_eq!(extras(false, Some(true)), vec![Extra::ExitFullscreen]);
    assert_eq!(extras(true, Some(true)), vec![Extra::Resume, Extra::Controls, Extra::ExitFullscreen]);
}

#[test]
fn the_touch_list_scrolls_inside_its_content() {
    // 30 rows of 46 px in a 200 px view: 0 to 1180.
    let content = 30.0 * ui::ROW_STEP - 2.0;
    assert_eq!(ui::clamp_scroll(-40.0, content, 200.0), 0.0);
    assert_eq!(ui::clamp_scroll(5000.0, content, 200.0), content - 200.0);
    assert_eq!(ui::clamp_scroll(300.0, content, 200.0), 300.0);
    // Content shorter than the view: no scroll at all.
    assert_eq!(ui::clamp_scroll(50.0, 150.0, 200.0), 0.0);
    // The current beach mid-view, or as near as the ends allow.
    assert_eq!(ui::scroll_to(0, content, 200.0), 0.0);
    assert_eq!(ui::scroll_to(10, content, 200.0), 10.0 * ui::ROW_STEP - (200.0 - ui::TOUCH_ROW) / 2.0);
    assert_eq!(ui::scroll_to(29, content, 200.0), content - 200.0);
}

#[test]
fn a_portrait_pause_opens_no_menu() {
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let mut app = app(&gate, web());
    // The panel's pause: the clock stops, the menu stays shut.
    app.world_mut().insert_resource(crate::touch::PortraitHold(true));
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    for _ in 0..3 {
        app.update();
    }
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    assert!(!sw.open, "the portrait pause opened the menu");
    assert!(sw.held_rows().is_empty(), "the portrait pause fetched beaches");
    // Turned back, the player pauses: the menu opens.
    app.world_mut().insert_resource(crate::touch::PortraitHold(false));
    app.update();
    assert!(app.world().get_non_send::<BeachSwitch>().unwrap().open);
}

#[test]
fn the_controls_row_shows_the_controls_and_a_tap_goes_back() {
    use crate::menu::Extra;
    let Some(root) = data_root() else { return };
    let gate = Gate::new(&root);
    let mut app = app(&gate, web());
    app.world_mut().resource_mut::<crate::touch::TouchMode>().on = true;
    open_menu(&mut app);
    *app.world_mut().resource_mut::<MenuTap>() = MenuTap::Extra(Extra::Controls);
    app.update();
    assert!(app.world().get_non_send::<BeachSwitch>().unwrap().controls);
    // A beach tap behind the view does nothing while it shows.
    *app.world_mut().resource_mut::<MenuTap>() = MenuTap::Beach(row(&app, B));
    app.update();
    let sw = app.world().get_non_send::<BeachSwitch>().unwrap();
    assert!(sw.controls && sw.chosen.is_none());
    *app.world_mut().resource_mut::<MenuTap>() = MenuTap::CloseControls;
    app.update();
    assert!(!app.world().get_non_send::<BeachSwitch>().unwrap().controls);
    // Closing the menu closes the view too.
    *app.world_mut().resource_mut::<MenuTap>() = MenuTap::Extra(Extra::Controls);
    app.update();
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    app.update();
    assert!(!app.world().get_non_send::<BeachSwitch>().unwrap().controls);
}
