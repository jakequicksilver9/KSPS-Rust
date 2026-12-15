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
//! The steps, in order: wait for the beach's files to download
//! ([`GameData::beach_files`], [`GameData::ready`]; natively at once), read
//! the stash, build the texture index, read the session's parts (one wave
//! row a step, then the level objects and the clip names; [`SessionParts`]),
//! the demo and the wave oscillators (one a step, put in the record under
//! the loader's keys), then one stash entry per step (a texture, an `.IFL`
//! sequence's frames, or an `.XBMESH` file's sections and the textures its
//! materials name), then the rider's mesh and textures (the demo's surfer,
//! else the title character). Only the session itself, a non-send value, is
//! built on the main thread at the switch, from the parts
//! ([`crate::ride::start_from_parts`]), which reads nothing.
//!
//! The wave's surface (`surface/*`) and its warped mesh at rest
//! (`warped/*`, built in the prepared beach's own water palette, passed in
//! rather than read from the beach being played) are prepared among the
//! extras, and the foam sequence (`FomE`) and the board's per-rider textures
//! among the items.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use bevy::platform::time::Instant;
use ksps_formats::engine::session::SessionParts;
use ksps_formats::{st2, surferdata, xbmesh};

use crate::assets::LoadError;
use crate::ride::ClipNames;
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
    /// The session's parts, the demo and the oscillators.
    pub session: Duration,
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
    /// What the session starts from, read.
    pub parts: SessionParts,
    pub clip_names: ClipNames,
    pub timings: Timings,
}

impl Prepared {
    /// Bytes this preparation holds on the CPU, as far as it can tell: the
    /// record and the index's read payloads.
    pub fn bytes(&self) -> usize {
        self.record.bytes() + self.index.cached_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Fetch,
    Read,
    Index,
    Session,
    Extras,
    Items,
    Finished,
}

/// One thing to prepare.
#[derive(Clone)]
enum Item {
    /// A stash entry: its name, and where its payload lies in the stash.
    Entry(String, usize, usize),
    /// A rider's mesh and textures: the surfer id a demo names, or `None`
    /// for the title character.
    Rider(Option<usize>),
    /// A texture the loader decodes by name wherever the index finds it: a
    /// frame of `level::load_wave`'s `FomE` sequence, which on most beaches
    /// is not an entry of the beach's own stash. One frame a step.
    Texture(String),
}

/// A loader value read ahead, put in the record under its key.
enum Extra {
    /// The demo for a `.BEACH` entry (`demo::load_for`).
    Demo(String),
    /// The oscillators of a `WAVEDATA.DAT` record (`assets::load_oscillators`).
    Oscillators(String),
    /// The wave's surface (`level::load_wave`'s `surface/<file>/<scale>`):
    /// the `.WAVE` entry and the scale of the row the loader draws.
    Surface(String, f32),
    /// The wave's warped mesh at rest (`wave::spawn_warped`'s
    /// `warped/<label>/<scale>`): the `.WAVE` entry, the scale and the
    /// label (`<entry> <score>`) of the same row.
    Warped(String, f32, String),
}

/// A beach being prepared; see the module documentation.
pub struct Preparation {
    data: Arc<dyn GameData>,
    stash: String,
    beach: String,
    /// The stash and any other file the beach is read from.
    files: Vec<String>,
    stage: Stage,
    bytes: Option<Arc<[u8]>>,
    parts: Option<SessionParts>,
    clip_names: Option<ClipNames>,
    extras: Vec<Extra>,
    /// Surfer ids the demos name.
    surfers: Vec<usize>,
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
    /// `BEACHES/SEBASTIA.ST2`). Asks `data` for the beach's files at once.
    pub fn new(data: Arc<dyn GameData>, stash: &str) -> Preparation {
        let mut files = data.beach_files(stash);
        if !files.iter().any(|f| f.eq_ignore_ascii_case(stash)) {
            files.insert(0, stash.to_string());
        }
        for f in &files {
            data.request(f);
        }
        let stem = std::path::Path::new(stash)
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase());
        Preparation {
            data,
            stash: stash.to_string(),
            beach: stem,
            files,
            stage: Stage::Fetch,
            bytes: None,
            parts: None,
            clip_names: None,
            extras: Vec::new(),
            surfers: Vec::new(),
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

    /// The files it waits for: the stash and the others
    /// [`GameData::beach_files`] names.
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The first file not downloaded yet, if any.
    pub fn not_ready(&self) -> Option<&str> {
        self.files.iter().find(|f| !self.data.ready(f)).map(String::as_str)
    }

    /// The stage the next step works on (`Fetch`, `Read`, `Index`,
    /// `Session`, `Extras`, `Items`, `Finished`), for measuring.
    pub fn stage(&self) -> String {
        format!("{:?}", self.stage)
    }

    /// Whether it is waiting for a file to download (no work to do yet).
    pub fn waiting(&self) -> bool {
        matches!(self.stage, Stage::Fetch) && !self.files.iter().all(|f| self.data.ready(f))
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
            parts: self.parts.take()?,
            clip_names: self.clip_names.take()?,
            timings: self.timings,
        })
    }

    /// One item of work. `Ok(true)`: something was done, go on; `Ok(false)`:
    /// nothing can be done this frame (downloading).
    fn one(&mut self) -> Result<bool, LoadError> {
        let t = Instant::now();
        match self.stage {
            Stage::Fetch => {
                if let Some(f) = self.files.iter().find(|f| self.data.failed(f)) {
                    return Err(LoadError::Missing(f.clone()));
                }
                if !self.files.iter().all(|f| self.data.ready(f)) {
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
                    if name.ends_with(".BEACH") {
                        self.extras.push(Extra::Demo(name.clone()));
                        // Every row's record: which one the loader draws is
                        // its choice; a value not asked for costs a little.
                        let rows = stash
                            .payload(e)
                            .ok()
                            .and_then(|p| ksps_formats::wave::parse_beach(p).ok())
                            .unwrap_or_default();
                        // The row the loader draws (nearest scale 1), when
                        // its grid is in this stash under its own name.
                        if let Some(r) = rows.iter().min_by(|a, b| (a.scale - 1.0).abs().total_cmp(&(b.scale - 1.0).abs()))
                            && stash.find(&format!("{}.WAVE", r.wave)).is_some()
                        {
                            let wave = format!("{}.WAVE", r.wave);
                            self.extras.push(Extra::Warped(wave.clone(), r.scale, format!("{wave} {}", r.score)));
                            self.extras.push(Extra::Surface(wave, r.scale));
                        }
                        for r in rows {
                            if !self.extras.iter().any(|x| matches!(x, Extra::Oscillators(w) if *w == r.wavedata)) {
                                self.extras.push(Extra::Oscillators(r.wavedata));
                            }
                        }
                    }
                    let (offset, size) = e.payload_range(&stash.header);
                    if name.ends_with(".XBMESH")
                        || name.ends_with(".DDS")
                        || name.ends_with(".TGA")
                        || name.ends_with(".IFL")
                    {
                        self.items.push(Item::Entry(name, offset as usize, size));
                    }
                }
                // The loader's first ask (`load_mesh`'s "stash").
                self.record.put("stash", Some(bytes.clone()));
                self.bytes = Some(bytes);
                self.timings.read = t.elapsed();
                self.stage = Stage::Index;
            }
            Stage::Index => {
                self.index = Some(TextureIndex::build(&self.data, &self.stash));
                self.timings.index = t.elapsed();
                self.stage = Stage::Session;
            }
            Stage::Session => {
                let no_session = |e: ksps_formats::Error| LoadError::NoSession(self.beach.clone(), e.to_string());
                match self.parts.as_mut() {
                    None => {
                        let parts = SessionParts::begin(&*self.data, &self.beach).map_err(no_session)?;
                        self.parts = Some(parts);
                    }
                    Some(p) if p.rows_left() > 0 => p.load_row(&*self.data).map_err(no_session)?,
                    Some(p) if !p.complete() => p.load_level(&*self.data),
                    Some(_) => {
                        self.clip_names = Some(crate::ride::clip_names(&*self.data));
                        self.stage = Stage::Extras;
                    }
                }
                self.timings.session += t.elapsed();
            }
            Stage::Extras => {
                match self.extras.pop() {
                    Some(Extra::Demo(beach)) => {
                        let demo = crate::demo::load_for(&*self.data, &beach);
                        if let Some(d) = &demo
                            && !self.surfers.contains(&(d.replay.surfer as usize))
                        {
                            self.surfers.push(d.replay.surfer as usize);
                        }
                        self.record.put(&crate::assets::demo_key(&beach), demo);
                    }
                    Some(Extra::Surface(wanted, scale)) => {
                        let surface = self.grid(&wanted).map(|grid| ksps_formats::wavemode::Surface::build(&grid, scale));
                        if let Some(surface) = surface {
                            self.record.put(&format!("surface/{wanted}/{scale}"), surface);
                        }
                    }
                    Some(Extra::Warped(wanted, scale, label)) => {
                        if let Some(grid) = self.grid(&wanted) {
                            let mesh = crate::wave::standing_warped(&grid, scale, &label);
                            self.record.put(&crate::wave::warped_key(&label, scale), mesh);
                        }
                    }
                    Some(Extra::Oscillators(wavedata)) => {
                        let o = crate::assets::load_oscillators(&*self.data, &wavedata);
                        self.record.put(&crate::assets::oscillators_key(&wavedata), o);
                    }
                    None => {
                        // Who rides: the demo's surfer, else the title character.
                        if self.surfers.is_empty() {
                            self.items.push(Item::Rider(None));
                        }
                        if let Some(index) = self.index.as_mut() {
                            for v in index.variants("FomE") {
                                self.items.push(Item::Texture(v));
                            }
                        }
                        for s in &self.surfers {
                            self.items.push(Item::Rider(Some(*s)));
                        }
                        self.stage = Stage::Items;
                    }
                }
                self.timings.session += t.elapsed();
            }
            Stage::Items => {
                if let Some(item) = self.items.get(self.next).cloned() {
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

    /// The stash's `.WAVE` grid `name`, parsed.
    fn grid(&self, name: &str) -> Option<ksps_formats::wave::Wave> {
        let stash = st2::Stash::parse(self.bytes.as_ref()?).ok()?;
        let e = stash.find(name)?;
        ksps_formats::wave::Wave::parse(stash.payload(e).ok()?).ok()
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
            Item::Rider(id) => {
                // As `rider::spawn_rider` picks: the id's surfer, else the
                // title character.
                let roster = index
                    .exact("SURFERDATA.DAT")
                    .and_then(|b| surferdata::parse(&b).ok())
                    .unwrap_or_default();
                let who = id
                    .and_then(|id| surferdata::by_id(&roster, id))
                    .or_else(|| surferdata::find(&roster, "KellySlater"));
                let name = who.map_or_else(|| "KELLYSLATER.XBMESH".to_string(), |s| s.mesh_file());
                let initials = who.map(|s| s.initials().to_ascii_uppercase()).unwrap_or_default();
                if let Some(bytes) = index.exact(&name) {
                    convert(&bytes, index, &mut self.done);
                }
                if let Some(bytes) = index.exact("BOARD.XBMESH") {
                    convert_board(&bytes, &initials, index, &mut self.done);
                }
            }
            Item::Texture(stem) => decode_once(index, &mut self.done, stem),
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

/// The board's sections, and their textures as `rider::spawn_board_mesh`
/// resolves them: the surfer's `initials` prefixed first, the bare stem
/// second.
fn convert_board(payload: &[u8], initials: &str, index: &mut TextureIndex, done: &mut HashSet<String>) {
    let Ok(file) = xbmesh::MeshFile::parse(payload) else { return };
    let Some(mesh) = file.meshes.first() else { return };
    for section in &mesh.sections {
        let _ = crate::assets::section_mesh(&file, mesh, section);
        let texture = file
            .material(section)
            .ok()
            .and_then(|m| m.used().next().map(|t| t.name.clone()))
            .unwrap_or_default();
        let prefixed = format!("{initials}_{texture}");
        let Some((bytes, label)) = index.resolve(&prefixed).or_else(|| index.resolve(&texture)) else {
            continue;
        };
        if done.insert(label.clone()) {
            let _ = textures::decode(&bytes, &label);
        }
    }
}
