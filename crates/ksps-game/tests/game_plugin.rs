//! `GamePlugin` alone, headless over the real install. An integration test,
//! so it runs in its own process: the look's per-beach globals (the water
//! palette, the wave view) are not shared with the unit tests that compare
//! two loads of one beach.
use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use ksps_formats::engine::exe_tables::ExeTables;
use ksps_formats::engine::testdata;
use ksps_formats::install::{DirInstall, Install};
use ksps_game::data::GameData;
use ksps_game::ride::GameSeed;
use ksps_game::viewer_types::Request;
use ksps_game::{GamePlugin, engine_res, ride, wave};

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

/// A session starts on SEBASTIAN and ticks, the beach loads, and no system
/// is registered twice in any schedule.
#[test]
fn game_plugin_alone_starts_a_session() {
    let Some(game) = testdata::game() else {
        return testdata::skip("the game folder");
    };
    let root = game.join("Game/Data");
    if !root.join("BEACHES/SEBASTIA.ST2").is_file() {
        return testdata::skip("BEACHES/SEBASTIA.ST2");
    }
    let inner = DirInstall::new(&root);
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
    app.add_plugins(GamePlugin {
        data: Arc::new(Dir { inner, files }),
        beach: "SEBASTIAN".into(),
        surfer: "SURFERS/KELLYSLA.ST2".into(),
        seed: 1,
    });
    assert_eq!(app.world().resource::<Request>().stash, "BEACHES/SEBASTIA.ST2");
    assert!(app.world().contains_resource::<engine_res::EngineMode>(), "no session");
    assert_eq!(app.world().get_non_send::<engine_res::Engine>().unwrap().beach, "SEBASTIAN");
    // A fixed step per frame, so every frame ticks the engine.
    let step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step));
    for _ in 0..5 {
        app.update();
    }
    assert!(app.world().resource::<ride::TickRecord>().tick > 0, "the session did not tick");
    assert!(app.world().contains_resource::<wave::WarpState>(), "the beach did not load");
    let schedules = app.world().resource::<Schedules>();
    let mut twice = Vec::new();
    for (label, schedule) in schedules.iter() {
        let Ok(systems) = schedule.systems() else { continue };
        // By the system's type (one per function or closure); names need
        // Bevy's debug feature. The sync points Bevy puts between chained
        // systems with commands are all one type.
        let sync = std::any::TypeId::of::<bevy::ecs::schedule::ApplyDeferred>();
        let mut seen: BTreeMap<std::any::TypeId, (String, usize)> = BTreeMap::new();
        for (_, s) in systems.filter(|(_, s)| s.system_type() != sync) {
            let e = seen.entry(s.system_type()).or_insert_with(|| (format!("{}", s.name()), 0));
            e.1 += 1;
        }
        twice.extend(
            seen.into_values()
                .filter(|(_, n)| *n > 1)
                .map(|(name, n)| format!("{label:?}: {name} x{n}")),
        );
    }
    assert!(twice.is_empty(), "registered more than once: {twice:#?}");
}
