//! Recording and replaying a beach load: what the loader decodes and converts is kept by key
//! while a beach is prepared off the main thread, and answered from the record on the main thread.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;

use bevy::prelude::*;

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

    /// Take in what `other` holds; a key already held keeps its value.
    pub fn merge(&mut self, other: Record) {
        for (k, v) in other.images {
            self.images.entry(k).or_insert(v);
        }
        for (k, v) in other.meshes {
            self.meshes.entry(k).or_insert(v);
        }
        for (k, v) in other.values {
            self.values.entry(k).or_insert(v);
        }
    }

    /// Hold `value` as the answer to [`memo`] / [`memo_take`] for `key`.
    pub fn put<T: Send + 'static>(&mut self, key: &str, value: T) {
        self.values.insert(key.to_string(), Box::new(value));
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
    /// The keys a replay was asked for and did not hold (computed instead).
    static MISSES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn missed(kind: &str, key: &str) {
    MISSES.with(|m| m.borrow_mut().push(format!("{kind}:{key}")));
}

/// The keys this thread's replays missed since the last call, as
/// `image:<label>`, `mesh:<key>` or `value:<key>`. A miss costs time (the
/// loader computes it), never correctness.
pub fn take_misses() -> Vec<String> {
    MISSES.with(|m| std::mem::take(&mut *m.borrow_mut()))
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
        Mode::Replay(r) => {
            let hit = r.images.get(label).cloned();
            if hit.is_none() {
                missed("image", label);
            }
            hit
        }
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
        Mode::Replay(r) => {
            let hit = r.meshes.get(key).cloned();
            if hit.is_none() {
                missed("mesh", key);
            }
            hit
        }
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
    if !recording() {
        missed("value", key);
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
    if !recording() {
        missed("value", key);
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
/// The misses of an earlier replay are forgotten ([`take_misses`]).
pub fn with_replay<R>(record: Record, f: impl FnOnce() -> R) -> R {
    MISSES.with(|m| m.borrow_mut().clear());
    MODE.with(|m| *m.borrow_mut() = Mode::Replay(record));
    let out = f();
    MODE.with(|m| *m.borrow_mut() = Mode::Off);
    out
}

/// Run `f` with this thread recording; what it kept comes back.
pub fn with_record(f: impl FnOnce()) -> Record {
    MODE.with(|m| *m.borrow_mut() = Mode::Record(Record::default()));
    f();
    MODE.with(|m| match std::mem::replace(&mut *m.borrow_mut(), Mode::Off) {
        Mode::Record(r) => r,
        _ => Record::default(),
    })
}

