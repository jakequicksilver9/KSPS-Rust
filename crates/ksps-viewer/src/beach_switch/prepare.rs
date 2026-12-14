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

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bevy::platform::time::Instant;

use bevy::asset::AssetPlugin;
use bevy::ecs::system::RunSystemOnce;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;

use crate::engine_mode::Engine;
use crate::textures::TextureIndex;

/// What the record holds: decoded images by label, converted section meshes
/// by [`mesh_key`].
#[derive(Default)]
pub struct Record {
    pub images: HashMap<String, Image>,
    pub meshes: HashMap<String, Mesh>,
    /// Other loader results by key ([`memo`], [`memo_take`]).
    pub values: HashMap<String, Box<dyn Any + Send>>,
}

impl Record {
    /// Bytes of CPU data the record holds.
    pub fn bytes(&self) -> usize {
        let img: usize = self
            .images
            .values()
            .map(|i| i.data.as_ref().map_or(0, Vec::len))
            .sum();
        let mesh: usize = self
            .meshes
            .values()
            .map(|m| {
                m.attributes().map(|(_, v)| v.get_bytes().len()).sum::<usize>()
                    + m.indices().map_or(0, |i| i.len() * 4)
            })
            .sum();
        img + mesh
    }
}

enum Mode {
    Off,
    Record(Record),
    Replay(Record),
}

thread_local! {
    /// This thread's record or replay. Thread-local, so a worker recording
    /// one beach never answers the main thread's calls, or the reverse.
    static MODE: RefCell<Mode> = const { RefCell::new(Mode::Off) };
}

/// Whether this thread is recording a beach for later: the loader's global
/// side effects (the water palette) are skipped then.
pub fn recording() -> bool {
    MODE.with(|m| matches!(*m.borrow(), Mode::Record(_)))
}

/// The replayed image for `label`, if this thread is replaying a record that
/// holds it.
pub fn replayed_image(label: &str) -> Option<Image> {
    MODE.with(|m| match &*m.borrow() {
        Mode::Replay(r) => r.images.get(label).cloned(),
        _ => None,
    })
}

/// Keep a decoded image, when this thread is recording.
pub fn record_image(label: &str, image: &Image) {
    MODE.with(|m| {
        if let Mode::Record(r) = &mut *m.borrow_mut() {
            r.images
                .entry(label.to_string())
                .or_insert_with(|| image.clone());
        }
    });
}

/// The key a section mesh is recorded under: the mesh's own name, the
/// section's place in it, and its vertex and index ranges.
pub fn mesh_key(
    mesh: &ksps_formats::xbmesh::Mesh,
    section: &ksps_formats::xbmesh::Section,
) -> String {
    let at = mesh
        .sections
        .iter()
        .position(|s| std::ptr::eq(s, section))
        .unwrap_or(usize::MAX);
    format!("{}#{at}#{:?}", mesh.name, section)
}

/// The replayed section mesh for `key`, if any.
pub fn replayed_mesh(key: &str) -> Option<Mesh> {
    MODE.with(|m| match &*m.borrow() {
        Mode::Replay(r) => r.meshes.get(key).cloned(),
        _ => None,
    })
}

/// Keep a converted section mesh, when this thread is recording.
pub fn record_mesh(key: &str, mesh: &Mesh) {
    MODE.with(|m| {
        if let Mode::Record(r) = &mut *m.borrow_mut() {
            r.meshes
                .entry(key.to_string())
                .or_insert_with(|| mesh.clone());
        }
    });
}

/// `f()`, answered from the replayed record when it holds `key` (cloned,
/// so a key asked twice answers twice), and kept when recording.
pub fn memo<T: Clone + Send + 'static>(key: &str, f: impl FnOnce() -> T) -> T {
    if !active() {
        return f();
    }
    let hit = MODE.with(|m| match &*m.borrow() {
        Mode::Replay(r) => r.values.get(key).and_then(|v| v.downcast_ref::<T>()).cloned(),
        _ => None,
    });
    if let Some(v) = hit {
        return v;
    }
    let v = f();
    MODE.with(|m| {
        if let Mode::Record(r) = &mut *m.borrow_mut() {
            r.values.insert(key.to_string(), Box::new(v.clone()));
        }
    });
    v
}

/// [`memo`] for a value that cannot be cloned: the record gives it up on
/// the first replayed ask, and recording keeps the result of a second run
/// of `f` (so `f` runs twice while recording).
pub fn memo_take<T: Send + 'static>(key: &str, f: impl Fn() -> T) -> T {
    if !active() {
        return f();
    }
    let hit = MODE.with(|m| match &mut *m.borrow_mut() {
        Mode::Replay(r) => r
            .values
            .remove(key)
            .and_then(|v| v.downcast::<T>().ok())
            .map(|b| *b),
        _ => None,
    });
    if let Some(v) = hit {
        return v;
    }
    if recording() {
        let kept = f();
        MODE.with(|m| {
            if let Mode::Record(r) = &mut *m.borrow_mut() {
                r.values.insert(key.to_string(), Box::new(kept));
            }
        });
    }
    f()
}

/// Whether any recording or replay is active on this thread (for the
/// call sites' fast path).
pub fn active() -> bool {
    MODE.with(|m| !matches!(*m.borrow(), Mode::Off))
}

/// Run `f` with this thread replaying `record`; the record is dropped after.
pub fn with_replay<R>(record: Record, f: impl FnOnce() -> R) -> R {
    MODE.with(|m| *m.borrow_mut() = Mode::Replay(record));
    let out = f();
    MODE.with(|m| *m.borrow_mut() = Mode::Off);
    out
}

fn with_record(f: impl FnOnce()) -> Record {
    MODE.with(|m| *m.borrow_mut() = Mode::Record(Record::default()));
    f();
    MODE.with(|m| match std::mem::replace(&mut *m.borrow_mut(), Mode::Off) {
        Mode::Record(r) => r,
        _ => Record::default(),
    })
}

/// A value moved to another thread once. The session is not `Send` only
/// because its timeline's roll source may hold a non-`Send` closure
/// (`timeline::Rolls::Fed`, used by the checkers); a session the viewer
/// starts (`Session::new` / `with_seed`) rolls with `Rolls::Lcg` and holds no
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

/// The index `load_mesh` takes instead of building its own (the prepared
/// beach's), when present.
#[derive(Resource, Default)]
pub struct ProvidedIndex(pub Option<TextureIndex>);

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
    let t = Instant::now();
    let index = TextureIndex::build(root, stash);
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
    app.init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_asset::<AudioSource>()
        .init_asset_loader::<bevy::audio::AudioLoader>();
    app.insert_resource(crate::Request {
        stash: stash.to_path_buf(),
        mesh: None,
        clip: None,
    })
    .insert_resource(ProvidedIndex(Some(index)))
    .init_resource::<crate::View>()
    .init_resource::<crate::Palette>();
    let record = with_record(|| {
        if let Err(e) = app.world_mut().run_system_once(crate::load_mesh) {
            warn!("preparing {}: {e}", stash.display());
        }
    });
    let index = app
        .world_mut()
        .remove_resource::<crate::AssetIndex>()
        .map(|i| i.0)
        .or_else(|| {
            app.world_mut()
                .remove_resource::<ProvidedIndex>()
                .and_then(|p| p.0)
        })
        .unwrap_or_default();
    drop(app);
    timings.record = t.elapsed();
    Some(Prepared {
        stash: stash.to_path_buf(),
        index,
        record,
        engine,
        timings,
    })
}
