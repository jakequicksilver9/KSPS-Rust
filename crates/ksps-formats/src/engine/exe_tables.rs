//! The tables a session start reads: the executable's crash table, trick
//! rows and trick lists, and (version 2) what a session start would
//! otherwise scan the install's stashes for, so a browser that holds one
//! beach's files starts the same session as the full install.
//!
//! The byte form is a versioned list of tagged sections, so later work can
//! add sections (and an older reader keeps unknown ones):
//!
//! ```text
//! "KXT1"  u32 version (1 or 2)  u32 section count
//! per section: [u8; 4] tag, u32 length, length bytes   (all little-endian)
//! ```
//!
//! Sections in version 1: `CRSH` (the crash table, `CRASH_CODES * 0x4c`
//! bytes), `TROW` (each trick row's first `ROW_USED` bytes, `ROWS` rows) and
//! `TLST` (the trick lists, `LIST_BYTES` each, as many as the image has). A
//! section the image lacks is empty.
//!
//! Sections added in version 2 (from [`ExeTables::derive`], which scans an
//! install as a session start used to):
//!
//! * `CLIP`: the clip facts (`takeoff::read_clips`): `u32` count, then per
//!   clip `u16` id, `f32` root, `f32` end, `u8` flags (1 root is the
//!   identity, 2 pelvis stream, 4 root stream) and each present stream
//!   (pelvis, then root): `u8` channel, `u32` offset, `u32` key count, per
//!   key five `f32` (time, four components).
//! * `SYSF`: named files out of the stashes ([`STASH_FILES`]): `u32` count,
//!   then per file `u16` name length, the upper-case name, `u32` length and
//!   the bytes. Besides [`STASH_FILES`] it holds the board's entity and
//!   collide mesh (entity text and mesh text), which the level objects read
//!   from whichever stash has them.
//!
//! * `TIDX`: the viewer's texture index, built as a full install builds it
//!   (every stash in path order, first name wins), so a viewer holding a
//!   few stashes resolves names exactly as the full install does: `u32`
//!   count, then per entry `u16` key length, the key (`STEM.EXT`, upper
//!   case), `u16` stash path length, the path, `u64` payload offset and
//!   `u32` payload size. Filled by the pack tool, not by [`ExeTables::derive`]
//!   (the index's rules are the viewer's).
//! * `DEMO`: which shipped demo is recorded on which beach: `u32` count, then
//!   per pair `u16` length and the beach id, `u16` length and the demo's
//!   path. Also filled by the pack tool.
//!
//! An empty `CLIP`, `SYSF`, `TIDX` or `DEMO` means "not derived": the reader
//! scans. (A derived but empty `TIDX` or `DEMO` is a zero count, not an empty
//! section.) The two later sections came without a version change: a
//! version 2 reader keeps them as unknown sections.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::limits::{CRASH_CODES, CRASH_TABLE_VA};
use crate::install::Install;
use super::trick::{LIST_BYTES, LISTS_MAX, LIST_TABLE, ROW_TABLE, ROW_USED, exe_bytes};

const MAGIC: &[u8; 4] = b"KXT1";
/// The version written; version 1 (no derived sections) is still read.
const VERSION: u32 = 2;
const CRASH_LEN: usize = CRASH_CODES * 0x4c;
const TAG_CRASH: [u8; 4] = *b"CRSH";
const TAG_ROWS: [u8; 4] = *b"TROW";
const TAG_LISTS: [u8; 4] = *b"TLST";
const TAG_CLIPS: [u8; 4] = *b"CLIP";
const TAG_FILES: [u8; 4] = *b"SYSF";
const TAG_TEXTURES: [u8; 4] = *b"TIDX";
const TAG_DEMOS: [u8; 4] = *b"DEMO";

/// The small files a session start reads out of the install's stashes (all
/// in one system stash in the shipped data): the scoring constants, the
/// trick rows' text, the wave records and the level table.
pub const STASH_FILES: [&str; 4] = [SCORING, TRICKDATA, WAVEDATA, BEACHDATA];
const SCORING: &str = "SCORING.DAT";
const TRICKDATA: &str = "TRICKDATA.DAT";
const WAVEDATA: &str = "WAVEDATA.DAT";
const BEACHDATA: &str = "BEACHDATA.DAT";

/// The file name of the byte form in a pack.
pub const PACK_NAME: &str = "shared/TABLES.KXT";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExeTables {
    crash: Vec<u8>,
    rows: Vec<u8>,
    lists: Vec<u8>,
    /// `CLIP`, as stored; empty when not derived.
    clips: Arc<Vec<u8>>,
    /// `SYSF`: upper-case name to bytes.
    files: Arc<BTreeMap<String, Arc<[u8]>>>,
    /// `TIDX`, as stored; empty when not derived.
    textures: Arc<Vec<u8>>,
    /// `DEMO`, as stored; empty when not derived.
    demos: Arc<Vec<u8>>,
    /// Sections this reader does not know, kept so they survive a round trip.
    extra: BTreeMap<[u8; 4], Vec<u8>>,
}

impl ExeTables {
    /// The tables of a PE image of the expected build; `None` for any other.
    pub fn from_exe(exe: &[u8]) -> Option<ExeTables> {
        let crash = exe_bytes(exe, CRASH_TABLE_VA, CRASH_LEN).map(<[u8]>::to_vec);
        let (row0, stride, nrows) = ROW_TABLE;
        let mut rows = Vec::new();
        for r in 0..nrows {
            match exe_bytes(exe, row0 + r as u32 * stride, ROW_USED) {
                Some(b) => rows.extend_from_slice(b),
                None => {
                    rows.clear();
                    break;
                }
            }
        }
        let (list0, lstride) = LIST_TABLE;
        let mut lists = Vec::new();
        for s in 0..LISTS_MAX {
            let Some(b) = exe_bytes(exe, list0 + s as u32 * lstride, LIST_BYTES) else {
                break;
            };
            lists.extend_from_slice(b);
        }
        // Both tables must be there: an image with only one of them is not
        // the build, and the next executable is tried instead.
        if crash.is_none() || rows.is_empty() {
            return None;
        }
        Some(ExeTables {
            crash: crash.unwrap_or_default(),
            rows,
            lists,
            clips: Arc::default(),
            files: Arc::default(),
            textures: Arc::default(),
            demos: Arc::default(),
            extra: BTreeMap::new(),
        })
    }

    /// The tables of `inst` with the scan results of a session start: its
    /// executable's tables, the clip facts and [`STASH_FILES`]. `None` when
    /// the install has no executable tables. Reads every stash once.
    pub fn derive(inst: &dyn Install) -> Option<ExeTables> {
        let mut t = inst.exe_tables()?;
        let clips = super::takeoff::scan_clips(inst);
        t.clips = Arc::new(clips.as_ref().map(encode_clips).unwrap_or_default());
        let mut files = scan_stash_files(inst);
        files.extend(crate::levelobj::board_files(inst).into_iter());
        t.files = Arc::new(files);
        Some(t)
    }

    /// The clip facts, when derived.
    pub(crate) fn clips(&self) -> Option<BTreeMap<u16, super::takeoff::ClipInfo>> {
        decode_clips(&self.clips)
    }

    pub(crate) fn scoring(&self) -> Option<Arc<[u8]>> {
        self.stash_file(SCORING)
    }
    pub(crate) fn trickdata(&self) -> Option<Arc<[u8]>> {
        self.stash_file(TRICKDATA)
    }
    pub(crate) fn wavedata(&self) -> Option<Arc<[u8]>> {
        self.stash_file(WAVEDATA)
    }
    /// The level table's bytes, when derived.
    pub fn beachdata(&self) -> Option<Arc<[u8]>> {
        self.stash_file(BEACHDATA)
    }

    /// The texture index (`TIDX`), when derived, in stored order.
    pub fn texture_index(&self) -> Option<Vec<TextureEntry>> {
        decode_textures(&self.textures)
    }

    /// Store the texture index (`TIDX`).
    pub fn set_texture_index(&mut self, entries: &[TextureEntry]) {
        let mut out = (entries.len() as u32).to_le_bytes().to_vec();
        for e in entries {
            put_str(&mut out, &e.key);
            put_str(&mut out, &e.stash);
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(&e.size.to_le_bytes());
        }
        self.textures = Arc::new(out);
    }

    /// The demo map (`DEMO`): (beach id, demo path) pairs, when derived.
    pub fn demo_map(&self) -> Option<Vec<(String, String)>> {
        decode_demos(&self.demos)
    }

    /// Store the demo map (`DEMO`).
    pub fn set_demo_map(&mut self, pairs: &[(String, String)]) {
        let mut out = (pairs.len() as u32).to_le_bytes().to_vec();
        for (id, path) in pairs {
            put_str(&mut out, id);
            put_str(&mut out, path);
        }
        self.demos = Arc::new(out);
    }

    /// A stash file's bytes, when derived (`name` in any case).
    pub(crate) fn stash_file(&self, name: &str) -> Option<Arc<[u8]>> {
        self.files.get(&name.to_ascii_uppercase()).cloned()
    }

    /// The crash table's bytes, if the image had it.
    pub(crate) fn crash_bytes(&self) -> Option<&[u8]> {
        (!self.crash.is_empty()).then_some(&self.crash[..])
    }

    /// Trick row `r`'s first `ROW_USED` bytes.
    pub(crate) fn trick_row(&self, r: usize) -> Option<&[u8]> {
        self.rows.get(r * ROW_USED..(r + 1) * ROW_USED)
    }

    /// Trick list `s`.
    pub(crate) fn trick_list(&self, s: usize) -> Option<&[u8]> {
        self.lists.get(s * LIST_BYTES..(s + 1) * LIST_BYTES)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let files_bytes = encode_files(&self.files);
        let mut secs: Vec<([u8; 4], &[u8])> = vec![
            (TAG_CRASH, &self.crash),
            (TAG_ROWS, &self.rows),
            (TAG_LISTS, &self.lists),
            (TAG_CLIPS, &self.clips),
            (TAG_FILES, &files_bytes),
            (TAG_TEXTURES, &self.textures),
            (TAG_DEMOS, &self.demos),
        ];
        secs.extend(self.extra.iter().map(|(t, d)| (*t, &d[..])));
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(secs.len() as u32).to_le_bytes());
        for (tag, data) in secs {
            out.extend_from_slice(&tag);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    /// `None` for a wrong magic or version, a truncated or malformed
    /// section, or a known section of a wrong size (the crash and trick-row
    /// sections must be there in full: `from_exe` never writes them empty).
    pub fn from_bytes(b: &[u8]) -> Option<ExeTables> {
        let u32_at = |o: usize| {
            b.get(o..o.checked_add(4)?)
                .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        };
        if b.get(0..4)? != MAGIC || !matches!(u32_at(4)?, 1 | VERSION) {
            return None;
        }
        let n = u32_at(8)? as usize;
        let mut at: usize = 12;
        let mut t = ExeTables::default();
        for _ in 0..n {
            let tag: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
            let len = u32_at(at + 4)? as usize;
            let end = at.checked_add(8)?.checked_add(len)?;
            let data = b.get(at + 8..end)?.to_vec();
            at = end;
            match tag {
                TAG_CRASH if len == CRASH_LEN => t.crash = data,
                TAG_ROWS if len == ROW_TABLE.2 * ROW_USED => t.rows = data,
                TAG_LISTS if len % LIST_BYTES == 0 && len <= LISTS_MAX * LIST_BYTES => {
                    t.lists = data
                }
                TAG_CLIPS => {
                    if !data.is_empty() && decode_clips(&data).is_none() {
                        return None;
                    }
                    t.clips = Arc::new(data);
                }
                TAG_FILES => t.files = Arc::new(decode_files(&data)?),
                TAG_TEXTURES => {
                    if !data.is_empty() && decode_textures(&data).is_none() {
                        return None;
                    }
                    t.textures = Arc::new(data);
                }
                TAG_DEMOS => {
                    if !data.is_empty() && decode_demos(&data).is_none() {
                        return None;
                    }
                    t.demos = Arc::new(data);
                }
                TAG_CRASH | TAG_ROWS | TAG_LISTS => return None,
                _ => {
                    t.extra.insert(tag, data);
                }
            }
        }
        (at == b.len()).then_some(t)
    }
}

/// The install's derived tables, once per install that has an id: its own
/// when it carries them (a pack), else scanned.
fn derived_of(inst: &dyn Install) -> Option<ExeTables> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<BTreeMap<u64, Option<ExeTables>>>> = OnceLock::new();
    if let Some(t) = inst.pack_tables() {
        return Some(t.clone());
    }
    let Some(key) = inst.id() else {
        return ExeTables::derive(inst);
    };
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Some(v) = cache.lock().ok()?.get(&key) {
        return v.clone();
    }
    let v = ExeTables::derive(inst);
    cache.lock().ok()?.insert(key, v.clone());
    v
}

/// The beaches that can start: the rows of the level table whose
/// beach stash is in the install, by id (the name a session
/// starts with), in table order.
pub fn beach_ids(inst: &dyn Install) -> Vec<String> {
    let Some(text) = derived_of(inst).and_then(|t| t.beachdata()) else {
        return Vec::new();
    };
    let Ok(rows) = crate::beachdata::parse(&text) else {
        return Vec::new();
    };
    let files = inst.files();
    rows.iter()
        .filter(|b| {
            let want = format!("BEACHES/{}.ST2", b.stash()).to_ascii_uppercase();
            files.iter().any(|f| f.to_ascii_uppercase().ends_with(&want))
        })
        .map(|b| b.id().to_string())
        .collect()
}

/// An install with the derived tables laid over another's files.
struct Overlay<'a> {
    inner: &'a dyn Install,
    tables: ExeTables,
}

impl Install for Overlay<'_> {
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
        Some(&self.tables)
    }
}

/// The files a session start at `beach` needs when the derived tables stand
/// in for every scan: the beach's own stash and whatever else its wave setups
/// and level objects pull in, as paths of `inst.files()`, sorted. Defined by
/// running the same loads the start runs, not by a list, so it cannot drift
/// from the engine. A level-object load that finds no script (a beach with
/// none) reads every stash for nothing and fails the same way on a subset, so
/// its reads are not needed and not listed.
pub fn beach_files(inst: &dyn Install, beach: &str) -> Vec<String> {
    use crate::install::RecordingInstall;
    let Some(tables) = derived_of(inst) else {
        return Vec::new();
    };
    let rec = RecordingInstall::new(Overlay { inner: inst, tables });
    // As `Session::start`: the first wave's setup, then one per further row.
    if let Ok(first) = super::surface::WaveSetup::load_in(&rec, beach, 0) {
        for w in 1..first.beach_rows {
            let _ = super::surface::WaveSetup::load_in(&rec, beach, w);
        }
    }
    let mut files = rec.opened();
    let lrec = RecordingInstall::new(Overlay { inner: &rec, tables: rec.pack_tables().cloned().unwrap_or_default() });
    if crate::levelobj::LevelData::load_in(&lrec, beach).is_ok() {
        files.extend(lrec.opened());
    }
    files.sort();
    files.dedup();
    files
}

/// The shared files: what a session start opens at every beach (the
/// intersection of [`beach_files`] over [`beach_ids`]). The derived tables
/// replace every scan, so for the shipped data this is empty: the tables
/// file, the beach's stash and the surfer's stash are all a session needs.
/// (A viewer needs more than the engine does, such as textures; that is the
/// pack tool's list, not the engine's.)
pub fn shared_files(inst: &dyn Install) -> Vec<String> {
    let mut common: Option<Vec<String>> = None;
    for id in beach_ids(inst) {
        let f = beach_files(inst, &id);
        if f.is_empty() {
            continue;
        }
        common = Some(match common {
            None => f,
            Some(c) => c.into_iter().filter(|p| f.contains(p)).collect(),
        });
    }
    common.unwrap_or_default()
}

/// The first copy of each of [`STASH_FILES`] in the install's stashes, in
/// `files()` order; the scoring text only out of the system stash (as
/// `scoring::read_tuning_in` reads it).
fn scan_stash_files(inst: &dyn Install) -> BTreeMap<String, Arc<[u8]>> {
    let mut out: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
    for path in crate::install::st2_paths(inst) {
        if out.len() == STASH_FILES.len() {
            break;
        }
        let Some(bytes) = inst.read(&path) else {
            continue;
        };
        let Ok(stash) = crate::st2::Stash::parse(&bytes) else {
            continue;
        };
        let is_system = crate::scoring::is_system_stash(&path);
        for e in &stash.entries {
            let Ok(name) = e.name() else { continue };
            let upper = name.to_ascii_uppercase();
            let base = upper.rsplit(['\\', '/']).next().unwrap_or(&upper);
            if !STASH_FILES.contains(&base) || out.contains_key(base) {
                continue;
            }
            if base == SCORING && !is_system {
                continue;
            }
            if let Ok(p) = stash.payload(e) {
                out.insert(base.to_string(), p.into());
            }
        }
    }
    out
}

/// One entry of the texture index: where the payload of `key` lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureEntry {
    /// `STEM.EXT`, upper case.
    pub key: String,
    /// The stash's path in the install.
    pub stash: String,
    pub offset: u64,
    pub size: u32,
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn get_str(r: &mut Reader) -> Option<String> {
    let n = r.u16()? as usize;
    String::from_utf8(r.take(n)?.to_vec()).ok()
}

fn decode_textures(b: &[u8]) -> Option<Vec<TextureEntry>> {
    if b.is_empty() {
        return None;
    }
    let mut r = Reader { b, at: 0 };
    let n = r.u32()? as usize;
    let mut out = Vec::with_capacity(n.min(1 << 16));
    for _ in 0..n {
        let key = get_str(&mut r)?;
        let stash = get_str(&mut r)?;
        let offset = u64::from(r.u32()?) | u64::from(r.u32()?) << 32;
        let size = r.u32()?;
        out.push(TextureEntry { key, stash, offset, size });
    }
    r.done().then_some(out)
}

fn decode_demos(b: &[u8]) -> Option<Vec<(String, String)>> {
    if b.is_empty() {
        return None;
    }
    let mut r = Reader { b, at: 0 };
    let n = r.u32()? as usize;
    let mut out = Vec::with_capacity(n.min(1 << 10));
    for _ in 0..n {
        out.push((get_str(&mut r)?, get_str(&mut r)?));
    }
    r.done().then_some(out)
}

fn encode_files(files: &BTreeMap<String, Arc<[u8]>>) -> Vec<u8> {
    if files.is_empty() {
        return Vec::new();
    }
    let mut out = (files.len() as u32).to_le_bytes().to_vec();
    for (name, data) in files {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

fn decode_files(b: &[u8]) -> Option<BTreeMap<String, Arc<[u8]>>> {
    let mut out = BTreeMap::new();
    if b.is_empty() {
        return Some(out);
    }
    let mut r = Reader { b, at: 0 };
    for _ in 0..r.u32()? {
        let n = r.u16()? as usize;
        let name = String::from_utf8(r.take(n)?.to_vec()).ok()?;
        let len = r.u32()? as usize;
        out.insert(name, Arc::from(r.take(len)?));
    }
    r.done().then_some(out)
}

fn encode_stream(out: &mut Vec<u8>, s: &crate::anmx::Stream) {
    out.push(s.channel as u8);
    out.extend_from_slice(&(s.offset as u32).to_le_bytes());
    out.extend_from_slice(&(s.raw_keys().len() as u32).to_le_bytes());
    for (t, v) in s.raw_keys() {
        for f in std::iter::once(t).chain(v.iter()) {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
}

fn encode_clips(clips: &BTreeMap<u16, super::takeoff::ClipInfo>) -> Vec<u8> {
    let mut out = (clips.len() as u32).to_le_bytes().to_vec();
    for (id, c) in clips {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&c.root.to_le_bytes());
        out.extend_from_slice(&c.end.to_le_bytes());
        out.push(
            u8::from(c.root_identity)
                | u8::from(c.pelvis.is_some()) << 1
                | u8::from(c.root_pos.is_some()) << 2,
        );
        for s in [&c.pelvis, &c.root_pos].into_iter().flatten() {
            encode_stream(&mut out, s);
        }
    }
    out
}

fn decode_stream(r: &mut Reader) -> Option<crate::anmx::Stream> {
    use crate::anmx::Channel;
    let channel = *Channel::ALL.get(r.u8()? as usize)?;
    let offset = r.u32()? as usize;
    let n = r.u32()? as usize;
    let mut keys = Vec::with_capacity(n.min(1 << 16));
    for _ in 0..n {
        let t = r.f32()?;
        keys.push((t, [r.f32()?, r.f32()?, r.f32()?, r.f32()?]));
    }
    Some(crate::anmx::Stream::from_parts(channel, offset, keys))
}

fn decode_clips(b: &[u8]) -> Option<BTreeMap<u16, super::takeoff::ClipInfo>> {
    if b.is_empty() {
        return None;
    }
    let mut r = Reader { b, at: 0 };
    let mut out = BTreeMap::new();
    for _ in 0..r.u32()? {
        let id = r.u16()?;
        let (root, end, flags) = (r.f32()?, r.f32()?, r.u8()?);
        let pelvis = if flags & 2 != 0 { Some(decode_stream(&mut r)?) } else { None };
        let root_pos = if flags & 4 != 0 { Some(decode_stream(&mut r)?) } else { None };
        out.insert(
            id,
            super::takeoff::ClipInfo { root, end, pelvis, root_identity: flags & 1 != 0, root_pos },
        );
    }
    r.done().then_some(out)
}

/// A bounds-checked little-endian cursor.
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
    fn done(&self) -> bool {
        self.at == self.b.len()
    }
}

#[cfg(test)]
mod tests;
