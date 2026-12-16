//! The deferred start (`DeferredStart`, the browser's: the app runs while
//! the data downloads) headless over the real install: before the data is
//! in, only the warm-up's stand-ins are drawn, and they cover every
//! pipeline variant the ride then draws; once in, the game starts and rides
//! as a start with the data at hand does.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::engine::testdata;
use ksps_formats::install::{DirInstall, Install};
use ksps_game::data::GameData;
use ksps_game::ride::{GameSeed, TickRecord};
use ksps_game::warm_up::{self, VariantKey, WarmUp};
use ksps_game::{DeferredStart, GamePlugin, engine_res};

/// The install folder, its file list read once.
struct Dir {
    inner: DirInstall,
    files: Vec<String>,
}

impl Install for Dir {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn read(&self, path: &str) -> Option<Arc<[u8]>> {
        self.inner.read(path)
    }
    fn exe_tables(&self) -> Option<ExeTables> {
        self.inner.exe_tables()
    }
    fn id(&self) -> Option<u64> {
        self.inner.id()
    }
}

impl GameData for Dir {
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

fn root() -> Option<std::path::PathBuf> {
    let game = testdata::game()?;
    let root = game.join("Game/Data");
    root.join("BEACHES/SEBASTIA.ST2").is_file().then_some(root)
}

/// A headless game with a warm-up at SEBASTIAN, seed 1; deferred until
/// `gate` is set when given.
fn app(root: &std::path::Path, gate: Option<Arc<AtomicBool>>) -> App {
    let inner = DirInstall::new(root);
    let files = inner.files();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::input::InputPlugin,
    ));
    app.init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_asset::<bevy::shader::Shader>();
    app.insert_resource(GameSeed { seed: 1, fixed: true });
    app.insert_resource(WarmUp::default());
    if let Some(g) = gate {
        app.insert_resource(DeferredStart {
            ready: Box::new(move || g.load(Ordering::SeqCst)),
        });
    }
    app.add_plugins(GamePlugin {
        data: Arc::new(Dir { inner, files }),
        beach: "SEBASTIAN".into(),
        surfer: "SURFERS/KELLYSLA.ST2".into(),
        seed: 1,
    });
    let step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step));
    app
}

/// Frames until the warm-up is over (and one more, the game's first), with
/// the variants drawn on each.
fn through_the_warm_up(app: &mut App, seen: &mut BTreeMap<VariantKey, String>) {
    for _ in 0..600 {
        app.update();
        seen.extend(warm_up::variants_in(app.world_mut()));
        let other = warm_up::other_materials(app.world_mut());
        assert!(other.is_empty(), "meshes drawn with a material the stand-ins cannot key: {other:?}");
        if app.world().resource::<WarmUp>().done {
            app.update();
            return;
        }
    }
    panic!("the warm-up did not end");
}

fn rows(app: &mut App, n: usize) -> Vec<String> {
    (0..n)
        .map(|_| {
            app.update();
            let t = app.world().resource::<TickRecord>();
            format!("{} {:?} {:?}", t.tick, t.state, t.pos)
        })
        .collect()
}

#[test]
fn stand_ins_cover_the_ride() {
    let Some(root) = root() else {
        return testdata::skip("the game folder with BEACHES/SEBASTIA.ST2");
    };
    let gate = Arc::new(AtomicBool::new(false));
    let mut app = app(&root, Some(gate.clone()));
    // The data is not in: the stand-ins draw, nothing of the ride runs and
    // the clock stands at 0.
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().get_non_send::<engine_res::Engine>().is_none());
    assert!(!app.world().contains_resource::<engine_res::EngineMode>());
    assert_eq!(app.world().resource::<Time<Virtual>>().elapsed_secs(), 0.0);
    // (What the game spawns before its start, the shadow quad, draws too.)
    let early: BTreeMap<VariantKey, String> = warm_up::variants_in(app.world_mut())
        .into_iter()
        .filter(|(_, n)| n.starts_with("stand-in"))
        .collect();
    assert_eq!(early.len(), warm_up::STAND_INS.len(), "one stand-in per variant: {early:#?}");
    // In: the game starts, loads, warms up, rides.
    gate.store(true, Ordering::SeqCst);
    let mut seen = BTreeMap::new();
    through_the_warm_up(&mut app, &mut seen);
    assert!(app.world().get_non_send::<engine_res::Engine>().is_some(), "no session");
    let left = app.world_mut().query_filtered::<(), With<warm_up::EarlyStandIn>>().iter(app.world()).count();
    assert_eq!(left, 0, "stand-ins left after the start");
    let missing: Vec<String> = seen
        .iter()
        .filter(|(k, n)| !n.starts_with("stand-in") && !early.contains_key(k))
        .map(|(k, n)| format!("{n}: {:?} {} {:#x} {} {}", k.attributes.iter().map(|a| &a.1).collect::<Vec<_>>(), k.water, k.material, k.alpha, k.topology))
        .collect();
    assert!(
        missing.is_empty(),
        "variants the ride draws that no stand-in covers (add them to warm_up::STAND_INS):\n{}",
        missing.join("\n")
    );
}

/// The deferred start rides as the start with the data at hand: the same
/// ticks, states and positions.
#[test]
fn a_deferred_start_rides_as_an_immediate_one() {
    let Some(root) = root() else {
        return testdata::skip("the game folder with BEACHES/SEBASTIA.ST2");
    };
    let mut now = app(&root, None);
    let mut seen = BTreeMap::new();
    through_the_warm_up(&mut now, &mut seen);
    let gate = Arc::new(AtomicBool::new(false));
    let mut later = app(&root, Some(gate.clone()));
    for _ in 0..5 {
        later.update();
    }
    gate.store(true, Ordering::SeqCst);
    through_the_warm_up(&mut later, &mut seen);
    assert_eq!(rows(&mut now, 120), rows(&mut later, 120));
}
