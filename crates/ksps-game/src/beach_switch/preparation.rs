//! Preparing a beach in small steps, so the browser (one thread, no
//! blocking) can do it a few milliseconds per frame, and a native build can
//! run the same steps to completion on a worker.
//!
//! The loader ([`crate::assets::load_mesh`]) spawns straight into the world,
//! so it runs on the main thread. What makes it slow is decoding textures
//! and converting meshes; a [`Preparation`] does that work ahead, one item a
//! step, through the loader's own calls ([`crate::textures::decode`],
//! [`crate::assets::section_mesh`]) while this thread records
//! ([`crate::prepare::with_record`]), so every result is kept under the key
//! the loader asks for. The switch then runs the loader in replay
//! ([`crate::prepare::with_replay`]): what was prepared is answered from the
//! record, anything not prepared is computed as usual, so a missed item
//! costs time, never correctness.
//!
//! The steps, in order: wait for the stash to download ([`GameData::ready`];
//! natively at once), read it, build the texture index, then one stash
//! entry per step (a texture, an `.IFL` sequence's frames, or an `.XBMESH`
//! file's sections and the textures its materials name), then the default
//! rider's mesh and textures, one per step. The session ([`crate::ride`]) is
//! not built here: it is a non-send value, started on the main thread at
//! the switch.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use bevy::platform::time::Instant;
use ksps_formats::{st2, surferdata, xbmesh};

use crate::assets::LoadError;
use crate::data::GameData;
use crate::prepare::{self, Record};
use crate::textures::{self, TextureIndex};

/// What [`Preparation::step`] reports.
pub enum Step {
    /// More to do (or the stash is still downloading): call again.
    Working,
    /// Ready to swap in.
    Done(Prepared),
    /// It cannot be prepared: the download failed, or the stash is not a
    /// beach.
    Failed(LoadError),
}

/// Per-stage wall-clock time of one preparation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timings {
    /// Waiting for the stash to download.
    pub fetch: Duration,
    /// Reading the stash.
    pub read: Duration,
    /// The texture index.
    pub index: Duration,
    /// The stash's entries and the rider: decoding and converting.
    pub items: Duration,
    /// How many steps (calls to [`Preparation::step`]) it took.
    pub steps: u32,
}

/// A beach made ready to swap in.
pub struct Prepared {
    /// The stash's install path.
    pub stash: String,
    /// The beach's `.BEACH` id (what the session starts with).
    pub beach: String,
    pub index: TextureIndex,
    pub record: Record,
    pub timings: Timings,
}

impl Prepared {
    /// Bytes this preparation holds on the CPU, as far as it can tell: the
    /// record and the index's read payloads.
    pub fn bytes(&self) -> usize {
        self.record.bytes() + self.index.cached_bytes()
    }
}

enum Stage {
    Fetch,
    Read,
    Index,
    Items,
    Finished,
}

/// One thing to prepare.
enum Item {
    /// A stash entry: its name, and where its payload lies in the stash.
    Entry(String, usize, usize),
    /// The default rider's mesh, by its file name.
    RiderMesh,
}

/// A beach being prepared; see the module documentation.
pub struct Preparation {
    data: Arc<dyn GameData>,
    stash: String,
    beach: String,
    stage: Stage,
    bytes: Option<Arc<[u8]>>,
    index: Option<TextureIndex>,
    items: Vec<Item>,
    next: usize,
    /// Texture labels already decoded.
    done: HashSet<String>,
    record: Record,
    timings: Timings,
    started: Instant,
}

impl Preparation {
    /// Start preparing the beach whose stash is `stash` (an install path,
    /// `BEACHES/SEBASTIA.ST2`). Asks `data` for the stash at once.
    pub fn new(data: Arc<dyn GameData>, stash: &str) -> Preparation {
        data.request(stash);
        let stem = std::path::Path::new(stash)
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase());
        Preparation {
            data,
            stash: stash.to_string(),
            beach: stem,
            stage: Stage::Fetch,
            bytes: None,
            index: None,
            items: Vec::new(),
            next: 0,
            done: HashSet::new(),
            record: Record::default(),
            timings: Timings::default(),
            started: Instant::now(),
        }
    }

    /// The stash being prepared.
    pub fn stash(&self) -> &str {
        &self.stash
    }

    /// Whether it is waiting for the stash to download (no work to do yet).
    pub fn waiting(&self) -> bool {
        matches!(self.stage, Stage::Fetch) && !self.data.ready(&self.stash)
    }

    /// Do work until `budget` has passed (at least one item when there is
    /// one to do), then say where it stands.
    pub fn step(&mut self, budget: Duration) -> Step {
        let t = Instant::now();
        self.timings.steps += 1;
        loop {
            match self.one() {
                Ok(true) => {}
                Ok(false) => return Step::Working,
                Err(e) => {
                    self.stage = Stage::Finished;
                    return Step::Failed(e);
                }
            }
            if matches!(self.stage, Stage::Finished) {
                return match self.finish() {
                    Some(p) => Step::Done(p),
                    None => Step::Failed(LoadError::NotABeach(self.stash.clone())),
                };
            }
            if t.elapsed() >= budget {
                return Step::Working;
            }
        }
    }

    /// Run every step at once (a native worker, a test).
    pub fn run(mut self) -> Result<Prepared, LoadError> {
        loop {
            match self.step(Duration::MAX) {
                Step::Working if self.waiting() => {
                    return Err(LoadError::Missing(self.stash.clone()));
                }
                Step::Working => {}
                Step::Done(p) => return Ok(p),
                Step::Failed(e) => return Err(e),
            }
        }
    }

    fn finish(&mut self) -> Option<Prepared> {
        Some(Prepared {
            stash: self.stash.clone(),
            beach: std::mem::take(&mut self.beach),
            index: self.index.take()?,
            record: std::mem::take(&mut self.record),
            timings: self.timings,
        })
    }

    /// One item of work. `Ok(true)`: something was done, go on; `Ok(false)`:
    /// nothing can be done this frame (downloading).
    fn one(&mut self) -> Result<bool, LoadError> {
        let t = Instant::now();
        match self.stage {
            Stage::Fetch => {
                if self.data.failed(&self.stash) {
                    return Err(LoadError::Missing(self.stash.clone()));
                }
                if !self.data.ready(&self.stash) {
                    return Ok(false);
                }
                self.timings.fetch = self.started.elapsed();
                self.stage = Stage::Read;
            }
            Stage::Read => {
                let bytes = self
                    .data
                    .read(&self.stash)
                    .ok_or_else(|| LoadError::Missing(self.stash.clone()))?;
                let stash = st2::Stash::parse(&bytes)
                    .map_err(|_| LoadError::NotABeach(self.stash.clone()))?;
                let (id, is_beach) = crate::ride::beach_id(&*self.data, &self.beach);
                let has_scene = stash
                    .entries
                    .iter()
                    .any(|e| e.name().is_ok_and(|n| n.ends_with(".SCN")));
                if !is_beach || !has_scene {
                    return Err(LoadError::NotABeach(self.stash.clone()));
                }
                self.beach = id;
                for e in &stash.entries {
                    let Ok(name) = e.name() else { continue };
                    let (offset, size) = e.payload_range(&stash.header);
                    if name.ends_with(".XBMESH")
                        || name.ends_with(".DDS")
                        || name.ends_with(".TGA")
                        || name.ends_with(".IFL")
                    {
                        self.items.push(Item::Entry(name, offset as usize, size));
                    }
                }
                self.items.push(Item::RiderMesh);
                // The loader's first ask (`load_mesh`'s "stash").
                self.record.put("stash", Some(bytes.clone()));
                self.bytes = Some(bytes);
                self.timings.read = t.elapsed();
                self.stage = Stage::Index;
            }
            Stage::Index => {
                self.index = Some(TextureIndex::build(&self.data, &self.stash));
                self.timings.index = t.elapsed();
                self.stage = Stage::Items;
            }
            Stage::Items => {
                if let Some(item) = self.items.get(self.next) {
                    let item = match item {
                        Item::Entry(n, o, s) => Item::Entry(n.clone(), *o, *s),
                        Item::RiderMesh => Item::RiderMesh,
                    };
                    self.next += 1;
                    let kept = prepare::with_record(|| self.prepare_item(&item));
                    self.record.merge(kept);
                    self.timings.items += t.elapsed();
                } else {
                    self.bytes = None;
                    self.stage = Stage::Finished;
                }
            }
            Stage::Finished => {}
        }
        Ok(true)
    }

    /// Decode or convert one item, with this thread recording.
    fn prepare_item(&mut self, item: &Item) {
        let Some(index) = self.index.as_mut() else { return };
        match item {
            Item::Entry(name, offset, size) => {
                // Keyed as the index keys it (`STEM.EXT`, the whole name).
                let (stem, ext) = name.rsplit_once('.').unwrap_or((name.as_str(), ""));
                match ext {
                    "DDS" | "TGA" => decode_once(index, &mut self.done, stem),
                    "IFL" => {
                        for v in index.variants(stem) {
                            decode_once(index, &mut self.done, &v);
                        }
                    }
                    "XBMESH" => {
                        let Some(bytes) = self.bytes.as_ref() else { return };
                        let Some(payload) = bytes.get(*offset..offset + size) else { return };
                        convert(payload, index, &mut self.done);
                    }
                    _ => {}
                }
            }
            Item::RiderMesh => {
                // The title character, who rides unless a demo names another
                // (`rider::spawn_rider`'s default).
                let roster = index
                    .exact("SURFERDATA.DAT")
                    .and_then(|b| surferdata::parse(&b).ok())
                    .unwrap_or_default();
                let name = surferdata::find(&roster, "KellySlater")
                    .map_or_else(|| "KELLYSLATER.XBMESH".to_string(), |s| s.mesh_file());
                if let Some(bytes) = index.exact(&name) {
                    convert(&bytes, index, &mut self.done);
                }
                if let Some(bytes) = index.exact("BOARD.XBMESH") {
                    convert_meshes_only(&bytes);
                }
            }
        }
    }
}

/// Resolve `stem` through the index and decode it, unless its label was
/// decoded already.
fn decode_once(index: &mut TextureIndex, done: &mut HashSet<String>, stem: &str) {
    let Some((bytes, label)) = index.resolve(stem) else { return };
    if done.insert(label.clone()) {
        let _ = textures::decode(&bytes, &label);
    }
}

/// Convert every section of a mesh file, and decode the texture each
/// section's material names (as `level` and `rider` resolve it).
fn convert(payload: &[u8], index: &mut TextureIndex, done: &mut HashSet<String>) {
    let Ok(file) = xbmesh::MeshFile::parse(payload) else { return };
    for mesh in &file.meshes {
        for section in &mesh.sections {
            let _ = crate::assets::section_mesh(&file, mesh, section);
            let texture = file
                .material(section)
                .ok()
                .and_then(|m| m.used().next().map(|t| t.name.clone()))
                .unwrap_or_default();
            if !texture.is_empty() {
                decode_once(index, done, &texture);
            }
        }
    }
}

fn convert_meshes_only(payload: &[u8]) {
    let Ok(file) = xbmesh::MeshFile::parse(payload) else { return };
    for mesh in &file.meshes {
        for section in &mesh.sections {
            let _ = crate::assets::section_mesh(&file, mesh, section);
        }
    }
}
