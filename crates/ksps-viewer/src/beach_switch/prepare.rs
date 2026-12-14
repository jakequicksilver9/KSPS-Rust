//! Preparing a beach off the main thread, and handing the result to the
//! main thread's loader.
//!
//! The loader (`crate::load_mesh` and everything under it) spawns straight
//! into the world, so it cannot run on a worker as it is. Instead the worker
//! runs the same loader against a throw-away headless world in **record**
//! mode: every texture it decodes and every section mesh it converts is kept,
//! along with the texture index and its read payloads. The main thread then
//! runs the loader for real in **replay** mode, where those calls are answered
//! from the record: no disk reads, no decoding, no mesh conversion. What is
//! left on the main thread is parsing the scene's small text files, making
//! materials and spawning the entities.
//!
//! The session (`engine_mode::load`: the wave setups, the timeline, the clip
//! table) is built on the worker too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bevy::platform::time::Instant;

use bevy::asset::AssetPlugin;
use bevy::ecs::system::RunSystemOnce;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;

pub use ksps_game::assets::ProvidedIndex;
pub use ksps_game::prepare::*;

use crate::engine_mode::Engine;
use crate::textures::TextureIndex;

/// A value moved to another thread once. The session is not `Send` only
/// because its timeline's roll source may hold a non-`Send` closure
/// (`timeline::Rolls::Fed`, used by the checkers); a session the viewer
/// starts (`engine_mode::load`: `Session::new` unseeded, `Session::from_install`
/// with `KSPS_SEED`) rolls with `Rolls::Lcg` and holds no
/// thread-bound state (its level list is lent to a thread only for the length
/// of a step, `objects::Play::install`).
pub struct SendCell<T>(T);

// SAFETY: see the type's documentation: the wrapped `Engine` is built by
// `engine_mode::load`, which never installs `Rolls::Fed`; it is moved from
// the worker to the main thread exactly once and never shared.
unsafe impl<T> Send for SendCell<T> {}

impl<T> SendCell<T> {
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Per-step wall-clock times of one preparation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timings {
    pub session: Duration,
    pub index: Duration,
    /// The recording run: reads, decode, mesh build, and the throw-away
    /// spawns.
    pub record: Duration,
}

/// A beach made ready on a worker.
pub struct Prepared {
    pub stash: PathBuf,
    pub index: TextureIndex,
    pub record: Record,
    pub engine: Option<SendCell<Engine>>,
    pub timings: Timings,
}

impl Prepared {
    /// Bytes this preparation holds on the CPU, as far as it can tell: the
    /// record and the index's read payloads (the session is not counted).
    pub fn bytes(&self) -> usize {
        self.record.bytes() + self.index.cached_bytes()
    }
}

/// Prepare `stash` (an absolute path to a beach's `.ST2`). Returns `None`
/// when `cancel` was raised between steps.
pub fn prepare(root: &Path, stash: &Path, cancel: &Arc<AtomicBool>) -> Option<Prepared> {
    let mut timings = Timings::default();
    let t = Instant::now();
    let engine = crate::engine_mode::load(root, stash).map(SendCell);
    timings.session = t.elapsed();
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let data: Arc<dyn ksps_game::data::GameData> = Arc::new(ksps_game::data::DirData::new(root));
    let rel = crate::install_path(root, stash)?;
    let t = Instant::now();
    let index = TextureIndex::build(&data, &rel);
    timings.index = t.elapsed();
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let t = Instant::now();
    let mut app = App::new();
    app.add_plugins((
        bevy::app::TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: root.to_string_lossy().into_owned(),
            ..default()
        },
    ));
    app.init_asset::<AudioSource>()
        .init_asset_loader::<bevy::audio::AudioLoader>();
    let loaded = match ksps_game::assets::load_beach_in(&mut app, data, &rel, Some(crate::ride_hooks()), index) {
        Ok(l) => l,
        Err(e) => {
            warn!("preparing {}: {e}", stash.display());
            return None;
        }
    };
    drop(app);
    timings.record = t.elapsed();
    Some(Prepared {
        stash: stash.to_path_buf(),
        index: loaded.index,
        record: loaded.record,
        engine,
        timings,
    })
}
