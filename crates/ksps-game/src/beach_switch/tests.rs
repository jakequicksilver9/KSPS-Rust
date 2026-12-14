//! The switch driven frame by frame over the real install, behind a gate
//! that says which stashes have "downloaded" (as the browser's install
//! would), and remembers which are held in memory.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::engine::testdata;
use ksps_formats::install::Install;

use super::*;
use crate::data::DirData;
use crate::engine_res::EngineMode;
use crate::ride::GameSeed;
use crate::viewer_types::{Palette, Request, View};

/// An install whose beach stashes arrive when the test says.
struct Gate {
    inner: DirData,
    /// Not downloaded yet.
    held: Mutex<HashSet<String>>,
    /// The download gave up.
    failed: Mutex<HashSet<String>>,
    /// Beach stashes in memory (asked for, not evicted).
    resident: Mutex<BTreeSet<String>>,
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
            inner: DirData::new(root),
            held: Mutex::default(),
            failed: Mutex::default(),
            resident: Mutex::default(),
        })
    }
    fn hold(&self, path: &str) {
        self.held.lock().unwrap().insert(key(path));
    }
    fn fail(&self, path: &str) {
        self.failed.lock().unwrap().insert(key(path));
    }
    fn arrived(&self, path: &str) -> bool {
        let k = key(path);
        !self.held.lock().unwrap().contains(&k) && !self.failed.lock().unwrap().contains(&k)
    }
    fn evict(&self, path: &str) {
        self.resident.lock().unwrap().remove(&key(path));
    }
    fn resident_beaches(&self) -> BTreeSet<String> {
        self.resident.lock().unwrap().clone()
    }
}

impl Install for Gate {
    fn files(&self) -> Vec<String> {
        self.inner.files()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        // Today's loader still reads every stash whole for its tables
        // (G3a), which the browser's pack will answer without a download;
        // only what is asked for (`request`) counts as downloaded here.
        if !self.arrived(path) {
            return None;
        }
        self.inner.read(path)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }
    fn id(&self) -> Option<u64> {
        self.inner.id()
    }
}

impl GameData for Gate {
    fn request(&self, path: &str) {
        if is_beach(path) && self.arrived(path) {
            self.resident.lock().unwrap().insert(key(path));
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
        // A stash's index and one payload: a ranged read, not a download.
        self.inner.read_range(path, offset, len)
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
    .insert_resource(Eviction(Arc::new({
        let gate = gate.clone();
        move |p: &str| gate.evict(p)
    })))
    .insert_resource(cfg)
    .init_resource::<View>()
    .init_resource::<Palette>()
    .init_resource::<ButtonInput<KeyCode>>()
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
    assert!(!gate.resident_beaches().contains(&key(&b)), "B never loaded");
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
    let (a, c) = (stash_of(&app, A), stash_of(&app, C));
    // The beach the app started on was downloaded first.
    gate.request(&a);
    assert_eq!(gate.resident_beaches(), BTreeSet::from([key(&a)]));
    for id in [B, C] {
        open_menu(&mut app);
        choose(&mut app, id);
        run_until_switched(&mut app, 50);
        assert_eq!(riding(&app).1, id);
    }
    // Resident: the shared files, the surfer (neither is a beach stash) and C.
    assert_eq!(gate.resident_beaches(), BTreeSet::from([key(&c)]));
    let size = |p: &str| gate.inner.read(p).map_or(0, |b| b.len());
    let held: usize = gate.resident_beaches().iter().map(|p| size(p)).sum();
    assert_eq!(held, size(&c));
}
