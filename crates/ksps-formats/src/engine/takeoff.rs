//! Paddling and the take-off: prone (`0x4`, `0x5`), paddling (`0x6`), the
//! duck dive (`0x7`), the stand-up (`0x2`), the late take-off (`0x56`) and
//! the F-release jump (`0xe`), as `tools/compare/TAKEOFF.md` and
//! `tools/compare/EXTRA.md` (sections 1 and 2) read them out of
//! `kspsOLD.exe`.
//!
//! These are more arms of the one frame `ride.rs` steps (`Sim`): the mode-4
//! handler `FUN_004cdd00` replaces the riding prologue while prone; the
//! stand-up and the jump are mode-2 handlers; the jump test runs in the
//! mode-2 prologue; the jump's board update `FUN_004b50e0` replaces the
//! general path while grounded with steer_mode 2.
//!
//! The hidden timer of states 4 and 2 is the rider node's animation
//! controller (TAKEOFF.md section 3): record N's `timers` region, carried
//! from step to step by [`crate::engine::step::step_with_timers`]. A clip
//! set here restarts it with its length from the shipped data
//! ([`load_clip_lengths`]: manifest 0 of `REPLAY8.RPL` names the clip, the
//! `.ANMX` header `+0x10` is its length).
//!
//! What the snapshot does not hold is read from record N+1 and marked
//! `ORACLE-FED` (counted, [`ORACLE_READS`]):
//! - `clip_finished` (limits.rs's): "the clip has ended" in states 4, 2 and
//!   `0xe` when there is no controller to read (no `timers` region and no
//!   clip set in view, TAKEOFF.md 3.6);
//!
//! The duck dive's wave call (EXTRA.md 1.4) asks for the wave restart; the
//! session's clock gate decides it ([`hold_restart_gate`], default open,
//! as in every recording), and [`take_wave_call`] tells the session that
//! the step respawned the rider for a restart.
//!
//! Not ported (counted as `unported:`): state `0x3` (no recording; `0xf`
//! is leftover.rs's);
//! the zone-9 stand clip;
//! in `0xe` the surface correction (step 6 of `FUN_004b50e0`), its query
//! variant `FUN_005c25d0` (the main query stands in), the collision test
//! `FUN_004ab790` and the marker-`0x15` exit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use super::limits::q::{SETTLE_CLOCK, SETTLE_TIME};
use super::limits::{Fallback, Track};
use super::ride::{
    BTN_F, BTN_G, BTN_J, Sim, V, add, dot, mul, normalize, note, p, rb, rf, rv, sub, wb, wf,
};
use super::step::{Family, Handler};
use crate::install::{DirInstall, Install};

/// The states this module adds to the step.
pub const STATES: [u32; 7] = [4, 5, 6, 7, 2, 0xe, 0x56];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
/// `4`, `5`, `6`, `7` are mode 4's: the prone handler runs them.
pub const FAMILY: Family = Family {
    name: "takeoff",
    states: &STATES,
    by_mode: &[4, 5, 6, 7],
    chain_only: &[],
    oracle_reads: ORACLE_READS,
    chain,
};

/// The chain handlers of [`STATES`].
fn chain(state: u32) -> Option<Handler> {
    let h: Handler = match state {
        2 => |s| s.standup(),
        0xe => |s| s.jump_state(),
        0x56 => |s| s.late_takeoff(),
        _ => return None,
    };
    Some(h)
}

thread_local! {
    static RESTART_GATE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static WAVE_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PENALTY: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Seconds the last step added to the session clock `0x71c07c` (single
/// player, `FUN_005778c0`): 5 on the duck dive's entry (`0x4ce63c`), 10 on
/// a crash (`0x4b06f5`), CARRIED.md 4. The session subtracts them from
/// [`super::timeline::Timeline::remaining`]. Reset by the call.
pub fn take_penalty() -> f32 {
    PENALTY.with(|c| c.replace(0.0))
}

pub(super) fn add_penalty(s: f32) {
    PENALTY.with(|c| c.set(c.get() + s));
}

/// The wave restart's gate for the duck dive's wave call (`FUN_005be040`,
/// `0x5be040..0x5be060`: infinite session time, or `[0x71c080] -
/// [0x71c07c] >= 0`; `Timeline::next_wave`'s `life_end`). Not in the
/// snapshot: replay takes it open (every recorded call restarted the
/// wave, EXTRA.md 1.4); a session holds its timeline's gate here before
/// each step. Held until changed.
pub fn hold_restart_gate(open: bool) {
    RESTART_GATE.with(|c| c.set(open));
}

/// Whether the last step's duck dive made the wave call with the gate open
/// and respawned the rider (EXTRA.md 1.4): the session then starts the next
/// wave and runs the frame again on it, as after a wipe-out's respawn.
/// Reset by the call.
pub fn take_wave_call() -> bool {
    WAVE_CALL.with(|c| c.replace(false))
}

/// `0x633150`: the duck dive's session-clock penalty (seconds).
const DUCK_PENALTY: f32 = 5.0;
/// `0x669f1c`: how long the duck holds clip `0xf8` before it comes up.
const DUCK_HOLD: f32 = 1.0;
/// `0x62e478`: the share of clip `0xf9` after which the wave is called.
const DUCK_CALL: f32 = 0.6;
/// `0x6682bc`, `0x6682b8`: the duck's swim push and its cap along
/// `forward_local` (ride.rs `forces`).
pub(super) const DUCK_PUSH: f32 = 4.0;
pub(super) const DUCK_CAP: f32 = 4.0;

/// Every field read from record N+1 instead of computed in this module.
/// Each read is marked with an `ORACLE-FED:` comment naming one of these.
pub const ORACLE_READS: &[&str] = &[];

/// Player-object offsets of the take-off words (FIELD_MAP.md).
pub(super) mod t {
    /// u32: `trunc(3 * ratio)` at the take-off (`takeoff_class`).
    pub const CLASS: usize = 0x168;
    /// Byte: `CLASS >= 5` (`takeoff_late`).
    pub const LATE: usize = 0x16c;
    /// Bytes `0x180`, `0x181`; f32 `0x17c`: reset on a mode change.
    pub const P17C: usize = 0x17c;
    pub const B180: usize = 0x180;
    pub const B181: usize = 0x181;
    /// Bytes set with the clip (`FUN_004ccc70`).
    pub const B214: usize = 0x214;
    /// u16: the clip of the second channel (`FUN_004ccdf0`).
    pub const CLIP2: usize = 0x216;
    pub const B218: usize = 0x218;
    /// The prone lean set (`M+0xd4`, `M+0xd8`).
    pub const PRONE_LEAN_MAX: usize = 0x440;
    pub const PRONE_TURN_SCALE: usize = 0x444;
    pub const B45F: usize = 0x45f;
    pub const B460: usize = 0x460;
    pub const B461: usize = 0x461;
    /// `M+0xa84`: the jump's speed.
    pub const JUMP_SPEED: usize = 0xdf0;
    pub const B1001: usize = 0x1001;
    pub const P1814: usize = 0x1814;
    pub const B1827: usize = 0x1827;
    pub const P184C: usize = 0x184c;
    pub const B1878: usize = 0x1878;
    /// The get-up clip and its second-channel clip (set by the wipe-out).
    pub const PRONE_CLIP: usize = 0x18d4;
    pub const PRONE_CLIP2: usize = 0x18d8;
    pub const P18DC: usize = 0x18dc;
    pub const B18E4: usize = 0x18e4;
    pub const CLIP_ALT: usize = 0x190c;
    /// `FUN_004cd4a0`'s writes.
    pub const JUMP_WATER: usize = 0x1914;
    pub const JUMP_CLIP: usize = 0x1924;
    pub const JUMP_CLIP2: usize = 0x1928;
    pub const JUMP_TIME: usize = 0x1930;
    pub const JUMP_AXIS: usize = 0x1934;
    pub const JUMP_SIDE: usize = 0x1940;
    pub const P194C: usize = 0x194c;
    pub const JUMP_STICK: usize = 0x1954;
    pub const JUMP_HOLD: usize = 0x1958;
    /// f32: the duck dive's hold timer (`prone_g_timer`).
    pub const PRONE_G_TIMER: usize = 0x195c;
    pub const STAND_INDEX: usize = 0x19cc;
    /// `P+0x54..0x68`: the stand clips.
    pub const STAND_CLIPS: usize = 0x54;
    pub const STAND_CLIPS_ZONE: usize = 0x60;
    pub const STAND_CLIP_Z9: usize = 0x68;
}

/// The marker records the take-off reads (index, column, row), the static
/// parameters as `wave2` records them: `0xd`, `0xe` (`FUN_004cd410`),
/// `0x11` (the take-off ratio), `0x14`, `0x17`, `0x1c` (the window
/// `FUN_004b2250`), `0x15` (the jump's end), `0x2b` (the prone `bl`).
pub const TAKEOFF_MARKERS: [(usize, f32, f32); 8] = [
    (0xd, 4.0, 10.0),
    (0xe, 3.0, 10.0),
    (0x11, 6.0, 9.0),
    (0x14, 8.5, 9.0),
    (0x15, 9.0, 9.0),
    (0x17, 11.0, 9.0),
    (0x1c, 12.0, 9.0),
    (0x2b, 11.0, 1.75),
];

/// Byte `0x15b0`.
const B15B0: usize = 0x15b0;
/// `0x669fa4`: the board node's up `y` below which the prone rider is
/// upside down.
const UPSIDE: f32 = 0.34;
/// `0x669fa0`: the take-off class from which the take-off is late.
const LATE_CLASS: i32 = 5;
/// The level whose take-off ratio scales `v` (TAKEOFF.md 2.1).
const LEVEL6_V_LEVEL: u32 = 6;
/// The scale (2.0 in both executables; TAKEOFF.md 2.1).
const LEVEL6_V_SCALE: f32 = 2.0;
/// `0x633658`: the prone G branch's and the jump clip's cosine.
const COS45: f32 = 0.707;
/// `0x669f44`: the share of the water velocity the jump leaves out.
const JUMP_WATER_SHARE: f32 = 0.28;
/// `0x6682c0 * 0x6682c4`: the jump's speed loss per second.
const JUMP_DECAY: f32 = 0.6 * 0.5;
/// `0x63367c`: the jump's speed cap.
const JUMP_CAP: f32 = 7.0;
/// `0x633684`: `FUN_004b5ed0`'s speed factor.
const JUMP_SPEED_K: f32 = 2.5;
/// `0x6338fc`: how long the stick is held in `0xe` before it leaves.
const JUMP_STICK_TIME: f32 = 0.15;
/// `0x62e2cc`: a clip set with a blend at most this is not blended.
const NO_BLEND: f32 = 0.01;

/// The `timers` region (SNAPSHOT.md): `node_ptr`, `track_ptr`, the rider
/// controller, then the same for the board.
pub const TIMERS_LEN: usize = 0x190;
/// The board controller's offset in the region.
const BOARD_TRACK: usize = 0xd0;

// ---------------------------------------------------------------------------
// The clip lengths
// ---------------------------------------------------------------------------

/// Clip id to clip length, from the install (TAKEOFF.md 3.2): the id names
/// an animation in manifest 0 of `DEMOS/REPLAY8.RPL`; the animation is
/// `<name>.ANMX` in the `.ST2` stashes; the controller's `end` is that
/// file's header word at `+0x10` (`FUN_0040b280`, `0x40b2cf`). Loaded once
/// per install. `None` when the install has no `REPLAY8.RPL`.
pub fn load_clip_lengths(game_dir: &Path) -> Option<Arc<BTreeMap<u16, f32>>> {
    load_clip_lengths_in(&DirInstall::new(game_dir))
}

/// [`load_clip_lengths`] over any install.
pub fn load_clip_lengths_in(inst: &dyn Install) -> Option<Arc<BTreeMap<u16, f32>>> {
    load_clips_in(inst).map(|h| clip_lengths_of(&h))
}

/// The lengths out of already-loaded clip facts.
pub(super) fn clip_lengths_of(h: &BTreeMap<u16, ClipInfo>) -> Arc<BTreeMap<u16, f32>> {
    Arc::new(h.iter().map(|(k, v)| (*k, v.end)).collect())
}

/// Clip id to the `.ANMX` header word at `+0xc`: the loader `FUN_0040b280`
/// copies it into the controller's `+0x6c` (`0x40b4e8`), the root height
/// `FUN_004d7430` adds to the pelvis point (LIMITS.md 3.5).
pub fn load_clip_roots(game_dir: &Path) -> Option<Arc<BTreeMap<u16, f32>>> {
    load_clip_roots_in(&DirInstall::new(game_dir))
}

/// [`load_clip_roots`] over any install.
pub fn load_clip_roots_in(inst: &dyn Install) -> Option<Arc<BTreeMap<u16, f32>>> {
    load_clips_in(inst).map(|h| clip_roots_of(&h))
}

/// The roots out of already-loaded clip facts.
pub(super) fn clip_roots_of(h: &BTreeMap<u16, ClipInfo>) -> Arc<BTreeMap<u16, f32>> {
    Arc::new(h.iter().map(|(k, v)| (*k, v.root)).collect())
}

/// Clips whose root node translates but whose pelvis bone is measured to
/// pose without that translation (WIPEBODY.md 2.2: clip `0x15a`, look error
/// 0.000 deg with the root dropped). The other four root-moving clips
/// (`0x14b`, `0x14e`, `0x161`, `0x162`) are not measured and stay out.
pub const ROOT_DROPPED: [u16; 1] = [0x15a];

/// What the wipe-out poses from one clip (WIPEBODY.md 2, 3.2).
#[derive(Debug, Clone)]
pub struct ClipPose {
    /// The pelvis node's position stream, local to the rider node (the
    /// root's translation dropped). `None` when the clip has none, or its
    /// root translates and the rule is not measured on it.
    pub pelvis: Option<ClipStream>,
    /// Node 0's (the root's) position stream when the root is not the
    /// identity: its y is what `FUN_004d7430` adds to `+0x6c`.
    pub root: Option<ClipStream>,
}

type ClipStream = crate::anmx::Stream;

impl ClipPose {
    fn position(s: Option<&ClipStream>, t: f32) -> Option<[f32; 3]> {
        match s?.sample(t)? {
            crate::anmx::Value::Position(p) => Some(p),
            _ => None,
        }
    }

    /// The pelvis node's position at pose time `t`.
    pub fn pelvis_at(&self, t: f32) -> Option<[f32; 3]> {
        ClipPose::position(self.pelvis.as_ref(), t)
    }

    /// The root node's y at pose time `t`; `None` for a root at the
    /// identity.
    pub fn root_y_at(&self, t: f32) -> Option<f32> {
        ClipPose::position(self.root.as_ref(), t).map(|p| p[1])
    }
}

/// Clip id to its [`ClipPose`]: the pelvis bone that the wipe-out reads
/// (`0x4d8211`, LIMITS.md 3.5; WIPEBODY.md 2.2) is the pelvis stream alone
/// (no clip's root rotates; its translation is dropped) for clips whose
/// root is the identity and for [`ROOT_DROPPED`].
pub fn load_clip_pelvis(game_dir: &Path) -> Option<Arc<BTreeMap<u16, ClipPose>>> {
    load_clip_pelvis_in(&DirInstall::new(game_dir))
}

/// [`load_clip_pelvis`] over any install.
pub fn load_clip_pelvis_in(inst: &dyn Install) -> Option<Arc<BTreeMap<u16, ClipPose>>> {
    load_clips_in(inst).map(|h| clip_pelvis_of(&h))
}

/// The poses out of already-loaded clip facts.
pub(super) fn clip_pelvis_of(h: &BTreeMap<u16, ClipInfo>) -> Arc<BTreeMap<u16, ClipPose>> {
    Arc::new(
        h.iter()
            .map(|(k, v)| {
                let pose = v.root_identity || ROOT_DROPPED.contains(k);
                let pelvis = if pose { v.pelvis.clone() } else { None };
                let root = if v.root_identity { None } else { v.root_pos.clone() };
                (*k, ClipPose { pelvis, root })
            })
            .collect(),
    )
}

/// What the shipped data says about one clip.
#[derive(Debug, Clone)]
pub(crate) struct ClipInfo {
    /// Header `+0xc`.
    pub root: f32,
    /// Header `+0x10`.
    pub end: f32,
    pub pelvis: Option<crate::anmx::Stream>,
    /// The root node is posed at the identity over the whole clip.
    pub root_identity: bool,
    /// The root node's position stream.
    pub root_pos: Option<ClipStream>,
}

/// Clip id to its `.ANMX` facts, once per install.
#[cfg(test)]
pub(super) fn load_clips(game_dir: &Path) -> Option<Arc<BTreeMap<u16, ClipInfo>>> {
    load_clips_in(&DirInstall::new(game_dir))
}

/// [`load_clips`] over any install; cached by the install's id when it gives one.
pub(super) fn load_clips_in(inst: &dyn Install) -> Option<Arc<BTreeMap<u16, ClipInfo>>> {
    type Cache = Mutex<BTreeMap<u64, Option<Arc<BTreeMap<u16, ClipInfo>>>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let Some(key) = inst.id() else {
        return clips_of(inst).map(Arc::new);
    };
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Some(v) = cache.lock().ok()?.get(&key) {
        return v.clone();
    }
    let v = clips_of(inst).map(Arc::new);
    cache.lock().ok()?.insert(key, v.clone());
    v
}

/// The clip facts: out of the install's derived tables when it has them
/// (a browser holds one beach's stashes, not all of them), else by
/// scanning every stash as the engine always did.
fn clips_of(inst: &dyn Install) -> Option<BTreeMap<u16, ClipInfo>> {
    inst.pack_tables()
        .and_then(|t| t.clips())
        .or_else(|| scan_clips(inst))
}

/// The scan: every stash of the install in sorted order, the first stem
/// wins (see [`crate::engine::exe_tables::ExeTables::derive`]).
pub(super) fn scan_clips(inst: &dyn Install) -> Option<BTreeMap<u16, ClipInfo>> {
    let mut stashes: Vec<PathBuf> = Vec::new();
    let mut rpl = None;
    for f in inst.files() {
        let name = f.rsplit('/').next().unwrap_or(&f).to_ascii_uppercase();
        if name.ends_with(".ST2") {
            stashes.push(PathBuf::from(f));
        } else if name == "REPLAY8.RPL" && rpl.is_none() {
            rpl = Some(f);
        }
    }
    let bytes = inst.read(&rpl?)?;
    let replay = crate::replay::parse(&bytes).ok()?;
    let wanted: std::collections::BTreeSet<String> = (0..0x400u16)
        .filter_map(|id| replay.clip_name(id).map(str::to_ascii_uppercase))
        .collect();
    stashes.sort();
    let mut infos: BTreeMap<String, ClipInfo> = BTreeMap::new();
    for path in &stashes {
        let Some(data) = inst.read(&path.to_string_lossy()) else {
            continue;
        };
        let Ok(stash) = crate::st2::Stash::parse(&data) else {
            continue;
        };
        for e in &stash.entries {
            let Ok(name) = e.name() else { continue };
            let name = name.to_ascii_uppercase();
            let Some(stem) = name.strip_suffix(".ANMX") else {
                continue;
            };
            if infos.contains_key(stem) {
                continue;
            }
            let Ok(body) = stash.payload(e) else { continue };
            if body.len() < 0x14 {
                continue;
            }
            let (mut pelvis, mut root_identity, mut root_pos) = (None, false, None);
            if wanted.contains(stem) {
                if let Ok(a) = crate::anmx::Animation::parse(body) {
                    let pos = |n: Option<&crate::anmx::Node>| {
                        n.and_then(|n| n.track.as_ref())
                            .and_then(|t| t.stream(crate::anmx::Channel::Position))
                            .cloned()
                    };
                    pelvis = pos(a.find("PELVIS"));
                    root_identity = root_is_identity(&a);
                    root_pos = pos(a.nodes.first());
                }
            }
            infos.insert(
                stem.to_string(),
                ClipInfo {
                    root: rf(body, 0xc),
                    end: rf(body, 0x10),
                    pelvis,
                    root_identity,
                    root_pos,
                },
            );
        }
    }
    let mut out = BTreeMap::new();
    for id in 0..0x400u16 {
        if let Some(name) = replay.clip_name(id) {
            if let Some(info) = infos.get(&name.to_ascii_uppercase()) {
                out.insert(id, info.clone());
            }
        }
    }
    Some(out)
}

/// Node 0's keys are all zero translation and identity rotation.
fn root_is_identity(a: &crate::anmx::Animation) -> bool {
    use crate::anmx::{Channel, Value};
    let Some(t) = a.nodes.first().and_then(|n| n.track.as_ref()) else {
        return true;
    };
    let ok = |s: Option<&crate::anmx::Stream>, f: &dyn Fn(Value) -> bool| {
        s.is_none_or(|s| (0..s.count).all(|i| s.key(i).is_none_or(|(_, v)| f(v))))
    };
    ok(
        t.stream(Channel::Position),
        &|v| matches!(v, Value::Position(p) if p.iter().all(|c| c.abs() < 1e-6)),
    ) && ok(t.stream(Channel::Rotation), &|v| {
        matches!(v, Value::Rotation(q) if (q[0].abs() - 1.0).abs() < 1e-6
            || (q[3].abs() - 1.0).abs() < 1e-6)
    })
}

/// The controller of a respawn record, built by rule when the recording has
/// no `timers` region (TAKEOFF.md 3.5 and 3.6, "From a respawn"): the
/// get-up clip, `0x144` when the last wiped record's `wipe_clip_5`
/// (`0x18fc`) is `0x142`, else `0x147`, started at the respawn (blend 0,
/// flags `0x1211`, laps -1) and advanced once by `h`, so `t = elapsed = h`.
/// The last wiped record's own `0x18d4` is the previous wipe-out's: the
/// respawn frame writes it (`wipe_clip_5` ended). `None` when the clip's
/// length is not in the data.
pub fn respawn_timers(
    setup: &super::surface::WaveSetup,
    last_wiped: &super::state::RiderState,
    h: f32,
) -> Option<Vec<u8>> {
    let c5 = super::ride::ru(&last_wiped.raw_player, super::limits::q::WIPE_CLIPS + 20);
    let id: u16 = if c5 == 0x142 { 0x144 } else { 0x147 };
    let end = *setup.clip_lengths.as_ref()?.get(&id)?;
    let mut tr = Track::empty();
    tr.end = end;
    tr.flags = 0x1211;
    tr.laps = -1;
    tr.blend = 0.0;
    if let Some(r) = setup.clip_roots.as_ref().and_then(|m| m.get(&id)) {
        tr.root = *r;
    }
    tr.advance(h);
    let mut out = Vec::new();
    tr.write(&mut out);
    Some(out)
}

/// The controller of the first wiped record after the crash frame, built by
/// rule when the recording has no `timers` region (TAKEOFF.md 3.6, "From
/// any record after a clip set"): the crash frame's mode-3 entry started
/// wipe clip 0 (clip 4 in phase 4) with blend 0.3, not looped
/// (`0x4d6b79`), then the world update advanced it once by `h`. `None`
/// when the record's label is not that clip or its length is not in the
/// data.
pub fn wipe_timers(
    setup: &super::surface::WaveSetup,
    wiped: &super::state::RiderState,
    h: f32,
) -> Option<Vec<u8>> {
    use super::limits::q;
    let pl = &wiped.raw_player;
    let label = pl
        .get(q::CLIP..q::CLIP + 2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]))?;
    let phase = super::ride::ru(pl, q::WIPE_PHASE);
    let entry = super::ride::ru(pl, q::WIPE_CLIPS + if phase == 4 { 16 } else { 0 });
    if i64::from(label) != i64::from(entry as i32) {
        return None;
    }
    let id = u16::try_from(label).ok()?;
    let end = *setup.clip_lengths.as_ref()?.get(&id)?;
    let mut tr = Track::empty();
    tr.end = end;
    tr.blend = 0.3;
    tr.flags = 0x1a11;
    tr.laps = -1;
    if let Some(r) = setup.clip_roots.as_ref().and_then(|m| m.get(&id)) {
        tr.root = *r;
    }
    tr.advance(h);
    let mut out = Vec::new();
    tr.write(&mut out);
    Some(out)
}

// ---------------------------------------------------------------------------
// The controller
// ---------------------------------------------------------------------------

impl Track {
    /// A controller with nothing in it but the "present" marks: what
    /// [`Sim::set_clip`] starts from when the step has no `timers` region
    /// (TAKEOFF.md 3.6: the controller is built by rule at a clip set).
    pub(super) fn empty() -> Track {
        Track {
            time: 0.0,
            step: 0.0,
            end: 0.0,
            speed: 1.0,
            blend: 0.0,
            elapsed: 0.0,
            flags: 0,
            laps: -1,
            root: 0.0,
            prev: [None; super::limits::FADE_DEPTH],
        }
    }

    /// Write this controller into a `timers` region (grown to
    /// [`TIMERS_LEN`] when shorter). A region built from nothing gets
    /// nonzero pointer words (1) so that readers see a controller.
    pub fn write(&self, timers: &mut Vec<u8>) {
        if timers.len() < TIMERS_LEN {
            timers.resize(TIMERS_LEN, 0);
        }
        for o in [0usize, 4] {
            if super::ride::ru(timers, o) == 0 {
                super::ride::wu(timers, o, 1);
            }
        }
        // FUN_00422af0's "present" bit.
        timers[8 + 4] |= 0x10;
        let c = 8;
        wf(timers, c + 0x48, self.time);
        wf(timers, c + 0x4c, self.step);
        wf(timers, c + 0x50, self.end);
        wf(timers, c + 0x54, self.speed);
        wf(timers, c + 0x58, self.blend);
        wf(timers, c + 0x5c, self.elapsed);
        super::ride::wu(timers, c + 0x60, self.flags);
        timers[c + 0x64..c + 0x66].copy_from_slice(&self.laps.to_le_bytes());
        wf(timers, c + 0x6c, self.root);
        super::limits::Fading::write(&self.prev, timers);
    }
}

// ---------------------------------------------------------------------------
// The arms
// ---------------------------------------------------------------------------

impl Sim<'_> {
    /// A marker record's point: record N+1's `wave2` (the wave ticks
    /// before the rider), else rebuilt from the shipped grid with the
    /// record's static column and row (`wave2` records them; the
    /// initialiser `0x5b9a00..`).
    fn marker_rec(&self, idx: usize) -> V {
        let at = TAKEOFF_MARKERS
            .iter()
            .find(|m| m.0 == idx)
            .copied()
            .expect("a take-off marker");
        self.marker(at)
    }

    /// `FUN_004ccc70(id, blend, looped, 0, 0)`: the clip id, and channel 0's
    /// controller restarted (`FUN_00422850`): time and elapsed 0, the
    /// length from the data, speed 1, the blend, flags `0x1211` (`| 4`
    /// looped, `| 0x800` blended), laps -1 (all measured after every set,
    /// TAKEOFF.md 3.2).
    pub(super) fn set_clip(&mut self, id: u16, blend: f32, looped: bool) {
        let before = self.clip_id();
        if let Some(s) = self.pl.get_mut(p_clip()..p_clip() + 2) {
            s.copy_from_slice(&id.to_le_bytes());
        }
        wb(&mut self.pl, t::B214, 1);
        if blend <= NO_BLEND {
            wb(&mut self.pl, 0x215, 1);
        }
        self.clip_set = true;
        let old = self.track;
        let mut tr = self.track.unwrap_or_else(Track::empty);
        // A blended set leaves the clip that played fading out under it
        // (with whatever it was itself blending in over).
        tr.prev = match old {
            Some(o) if blend > NO_BLEND => o.fade_out(before),
            _ => [None; super::limits::FADE_DEPTH],
        };
        tr.time = 0.0;
        tr.elapsed = 0.0;
        tr.step = 0.0;
        tr.speed = 1.0;
        tr.blend = blend;
        tr.flags = 0x1211 | if looped { 4 } else { 0 } | if blend > 0.0 { 0x800 } else { 0 };
        tr.laps = -1;
        match self.clip_length(id) {
            Some(len) => tr.end = len,
            None => note(&format!("unported:clip {id:#x} length (not in the data)")),
        }
        // `+0x6c`, the root height: the `.ANMX` header `+0xc` (`0x40b4e8`).
        if let Some(r) = self.clip_root(id) {
            tr.root = r;
        }
        self.track = Some(tr);
    }

    /// The root height of clip `id` from the shipped data.
    pub(super) fn clip_root(&self, id: u16) -> Option<f32> {
        let roots = self.world.setup?.clip_roots.as_ref()?;
        roots.get(&id).copied()
    }

    /// The length of clip `id` from the shipped data.
    pub(super) fn clip_length(&self, id: u16) -> Option<f32> {
        let lengths = self.world.setup?.clip_lengths.as_ref()?;
        lengths.get(&id).copied()
    }

    /// `FUN_004ccdf0`: the second channel's clip (nothing here reads it back).
    pub(super) fn set_clip2(&mut self, id: u16) {
        if let Some(s) = self.pl.get_mut(t::CLIP2..t::CLIP2 + 2) {
            s.copy_from_slice(&id.to_le_bytes());
        }
    }

    fn clip_id(&self) -> u16 {
        self.pl
            .get(p_clip()..p_clip() + 2)
            .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
    }

    /// The prone lean set (`M+0xdc := M+0xd4`, `M+0xe0 := M+0xd8`) and
    /// maneuver `0x14`.
    fn prone_lean_set(&mut self) {
        self.set_u(p::MANEUVER, 0x14);
        let (a, c) = (self.f(t::PRONE_LEAN_MAX), self.f(t::PRONE_TURN_SCALE));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
    }

    // -----------------------------------------------------------------------
    // Mode 4
    // -----------------------------------------------------------------------

    /// `FUN_004cdd00`: the mode-4 handler (TAKEOFF.md section 2).
    pub(super) fn prone(&mut self) {
        let mode = self.mode();
        if self.u(p::MODE_COPY) != mode {
            wb(&mut self.pl, t::B18E4, 1);
            wb(&mut self.pl, t::B1878, 0);
            self.set_u(t::P184C, 0);
        }
        self.set_u(p::MODE_COPY, mode);
        wb(&mut self.pl, t::B45F, 0);
        wb(&mut self.pl, t::B461, 0);
        let upside = self.node_rows[1][1] < UPSIDE;
        self.prone_lean_set();
        if rb(&self.pl, t::B1001) != 0 {
            wb(&mut self.pl, t::B18E4, 0);
            self.set_u(t::P18DC, 0);
        }
        self.set_f(p::SM_CLOCK, 0.0);
        let st = self.state();
        let entry = st != self.u(p::BASE_STATE);
        match st {
            4 => {
                if entry {
                    let c = self.u(t::PRONE_CLIP) as u16;
                    self.set_clip(c, 0.0, false);
                    let c2 = self.u(t::PRONE_CLIP2) as u16;
                    self.set_clip2(c2);
                    wb(&mut self.pl, B15B0, 0);
                }
                self.set_u(p::BASE_STATE, 4);
                if self.clip_finished(Fallback::StateLeft(4)) {
                    // State 5 runs in this frame (no done).
                    self.set_u(p::STATE, 5);
                    return;
                }
                self.done = true;
            }
            5 | 6 => self.paddle(st, entry, upside),
            7 => self.duck_dive(entry),
            other => {
                note(&format!("unported:prone state {other:#x}"));
                self.done = true;
            }
        }
    }

    /// States 5 (`0x4cde20`) and 6 (`0x4ce1ff`).
    fn paddle(&mut self, st: u32, entry: bool, upside: bool) {
        if entry {
            if st == 5 {
                wb(&mut self.pl, B15B0, 0);
                self.set_clip(0xff, 0.0, true);
                self.set_clip2(0x59);
                // The board node's controller `+0x58 := 0`.
                if let Some(tm) = self.timers_out.as_mut() {
                    if tm.len() >= BOARD_TRACK + 0x5c {
                        wf(tm, BOARD_TRACK + 0x58, 0.0);
                    }
                }
            } else if self.sy.clamp(-1.0, 1.0) < 0.0 {
                self.set_clip(0x100, 0.3, true);
                self.set_clip2(0x5a);
            } else {
                self.set_clip(0x101, 0.3, true);
                self.set_clip2(0x5b);
            }
        }
        self.set_u(p::BASE_STATE, st);
        // The board's flat forward.
        let r2 = self.node_rows[2];
        let mut fwd = [r2[0], 0.0, r2[2]];
        let l2 = fwd[0] * fwd[0] + fwd[2] * fwd[2];
        if l2 > 1e-10 {
            let k = 1.0 / l2.sqrt();
            fwd = [fwd[0] * k, 0.0, fwd[2] * k];
        }
        let bl = self.marker_rec(0x2b)[2] < self.pos()[2];
        if self.held(BTN_F) {
            self.to_standup();
            if st == 6 {
                self.set_f(p::THRUST, 0.0);
            }
        } else if bl && self.held(BTN_G) && fwd[2] > COS45 {
            // Single player: the session gate holds (EXTRA.md 1.2 item 4,
            // *inference*). The state-7 arm first runs next frame.
            self.set_u(p::STATE, 7);
        } else {
            if self.sx != 0.0 {
                // FUN_004cd8a0.
                let stc = self.clamp_stick();
                self.set_f(p::STEER_CACHED, stc);
                self.set_f(p::STEER_ABS, stc.abs());
                self.prone_lean_set();
                if st == 5 {
                    let cur = self.clip_id();
                    let alt = self.u(t::CLIP_ALT) != 0;
                    let (first, other, c2a, c2b) = if stc > 0.0 {
                        (0x103, 0x102, 0x5d, 0x5c)
                    } else {
                        (0x102, 0x103, 0x5c, 0x5d)
                    };
                    if cur != first {
                        self.set_clip(if alt { other } else { first }, 0.3, true);
                        self.set_clip2(if alt { c2b } else { c2a });
                    }
                }
                let dir = if stc > 0.0 { 4 } else { 5 };
                self.turn(dir, stc.abs(), 4.5);
            } else {
                if st == 5 && self.clip_id() != 0xff {
                    self.set_clip(0xff, 0.3, true);
                }
                self.turn(4, 0.0, 4.5);
            }
            if st == 5 {
                if self.sy != 0.0 {
                    // State 6 runs next frame.
                    self.set_u(p::STATE, 6);
                }
            } else if self.sy != 0.0 {
                let y = self.sy.clamp(-1.0, 1.0);
                self.set_f(p::STEER_CACHED, y);
                let k = if y < 0.0 { 0.25 } else { -0.25 };
                let push = k * self.f(p::M4);
                self.set_f(p::THRUST, push);
            } else {
                let push = -0.25 * self.f(p::M4);
                self.set_f(p::THRUST, push);
                self.set_clip(0xff, 0.3, true);
                self.set_clip2(0x59);
                wb(&mut self.pl, B15B0, 0);
                self.set_u(p::STATE, 5);
                self.set_u(p::BASE_STATE, 5);
            }
        }
        // The tail (`0x4ce169`; state 6's `[0x6ecfdc]` is 0 in the image).
        if upside {
            self.crash(0xa);
        } else if matches!(self.zone(), 5 | 0xc) {
            self.crash(0xb);
        }
        self.done = true;
    }

    /// `FUN_004cdc10`: the take-off ratio (TAKEOFF.md 2.1). On level 6
    /// (the level word, the setup's `level`) `v` is doubled (the account's
    /// level-6 branch). None of the recorded beaches is level 6. Without a
    /// setup the level is unknown and `v` is not scaled.
    fn takeoff_ratio(&self) -> f32 {
        let sz = self.f(p::SURFACE_POINT + 8);
        let mut v = sz - self.marker_rec(0x11)[2];
        if self.world.setup.and_then(|s| s.level) == Some(LEVEL6_V_LEVEL) {
            v *= LEVEL6_V_SCALE;
        }
        let mut d = sz - self.node_t[2];
        if d < 0.0 {
            d = 0.0;
        }
        d / v
    }

    /// State 7 (`0x4ce5c7`): the duck dive (EXTRA.md 1.3, 1.4). No turn,
    /// no push, no crash test; the settle on the body ends every pass.
    fn duck_dive(&mut self, entry: bool) {
        if entry {
            self.set_f(t::PRONE_G_TIMER, 0.0);
            self.set_clip(0xf7, 0.3, false);
            self.set_clip2(0x51);
            // The camera `P+0x1a44` (vtable `+0x310` clears its wave-call
            // byte `+0x2a0`) is not in the snapshot.
            wb(&mut self.pl, super::limits::q::PELVIS_IN_AIR, 0);
            self.set_f(SETTLE_TIME, 0.5);
            self.set_f(SETTLE_CLOCK, 0.0);
            // 0x4ce63c..0x4ce64c (single player): the session clock's
            // five-second penalty (`[0x633150]`). The clock's freeze in
            // state 7 is the session's (`Timeline::session_clock`).
            add_penalty(DUCK_PENALTY);
        }
        wb(&mut self.pl, p::B15D8, 0);
        self.set_u(p::BASE_STATE, 7);
        self.done = true;
        let clip = self.clip_id();
        if self.clip_finished(Fallback::ClipChanged) {
            if clip == 0xf7 {
                self.set_clip(0xf8, 0.3, true);
                self.set_clip2(0x52);
            } else if clip == 0xf9 {
                // The clip-end exit (`0x4ce6c3..0x4ce709`): state 5 runs in
                // this frame without its entry.
                self.set_u(p::STATE, 5);
                self.set_u(p::BASE_STATE, 5);
                self.set_clip(0xff, 0.3, false);
                self.set_clip2(0x59);
                self.done = false;
            }
        } else {
            let timer = self.f(t::PRONE_G_TIMER);
            if timer >= DUCK_HOLD && clip == 0xf8 {
                self.set_clip(0xf9, 0.3, false);
                self.set_clip2(0x53);
            } else if clip == 0xf8 {
                self.set_f(t::PRONE_G_TIMER, timer + self.h);
            } else if clip == 0xf9 && self.clip_fraction() > DUCK_CALL {
                // The wave call (`0x4ce77a`). Its camera byte `+0x2a0` is
                // not in the snapshot: a call with the gate shut changes
                // nothing (the restart does nothing, and the session clock
                // does not move in state 7), so calling again on later
                // passes is the same as the byte's once (*inference*).
                // Player 2 of a split screen (`FUN_004db4b0`) is not ported.
                if RESTART_GATE.with(|c| c.get()) {
                    // FUN_005bdfd0(1) -> FUN_005be040: the next wave, whose
                    // start hook respawns the rider (FUN_004b0110,
                    // FUN_004cbf80, the h = 0 update: state 5's entry).
                    // `world.wave` is record N+1's, the restarted wave's;
                    // in play the session starts it and runs the frame
                    // again ([`take_wave_call`]).
                    WAVE_CALL.with(|c| c.set(true));
                    self.respawn();
                    self.done = true;
                }
            }
        }
        // FUN_004d5bc0(1, h, 1): the settle on the body (EXTRA.md 1.6,
        // CARRIED.md 6), the same routine as the flight's and the jump's.
        self.flight_settle(true);
    }

    /// `FUN_004cd020`: channel 0's `t / dur`; 1 when `dur` is 0 or there is
    /// no controller.
    fn clip_fraction(&self) -> f32 {
        match self.track {
            Some(tr) if tr.end != 0.0 => tr.time / tr.end,
            _ => 1.0,
        }
    }

    /// The take-off (`0x4cde9f..`, `0x4ce25f..`; TAKEOFF.md 2.1), with the
    /// score call `FUN_004cd2a0(0)` when not late (points.rs).
    fn to_standup(&mut self) {
        self.set_u(p::STATE, 2);
        self.set_u(p::MODE, 2);
        let ratio = self.takeoff_ratio();
        let q = (ratio * 3.0) as i32;
        self.set_u(t::CLASS, q as u32);
        wb(&mut self.pl, t::LATE, u8::from(q >= LATE_CLASS));
        if q < LATE_CLASS {
            self.carve_score(false, ratio);
        }
    }

    // -----------------------------------------------------------------------
    // Mode 2
    // -----------------------------------------------------------------------

    /// The riding prologue's part from `0x4cf5c2` to the jump test
    /// (TAKEOFF.md 5.1, 5.3): the resets on a mode change, then on every
    /// pass `0x15b0 := 1`, the bytes `0x45f..0x461` and the jump test.
    /// `FUN_004f1c80(P+0x120c)` is not read.
    pub(super) fn prologue_takeoff(&mut self) {
        if self.u(p::MODE_COPY) != self.mode() {
            if self.u(p::BASE_STATE) != 0x11 {
                // 0x4cf5e3: FUN_004f10a0(P+0xe2c), the trick matcher's flush.
                self.trick_flush();
                wb(&mut self.pl, p::B15D8, 0);
                wb(&mut self.pl, t::B1827, 0);
            }
            wb(&mut self.pl, t::B180, 1);
            wb(&mut self.pl, t::B181, 1);
            self.set_f(t::P17C, 1.0);
            self.set_f(p::SM_PASS_TIMER, 10.0);
            if !matches!(self.state(), 0xe | 0xd) {
                self.set_u(p::STEER_MODE, 0);
            }
            self.set_u(t::P18DC, 0);
            wb(&mut self.pl, t::B18E4, 0);
            wb(&mut self.pl, t::B218, 0);
        }
        let mode = self.mode();
        self.set_u(p::MODE_COPY, mode);
        wb(&mut self.pl, B15B0, 1);
        for o in [t::B45F, t::B460, t::B461] {
            wb(&mut self.pl, o, 0);
        }
        self.jump_test();
    }

    /// `FUN_004b2250`: the node between the take-off window's markers.
    fn in_window(&self) -> bool {
        let m17 = self.marker_rec(0x17);
        let m1c = self.marker_rec(0x1c);
        let m14 = self.marker_rec(0x14);
        // `[0x668304]` is 1.0.
        let at = add(m17, mul(sub(m1c, m17), 1.0));
        let a = rv(&self.pl, p::AXIS_A);
        let node = self.node_t;
        dot(sub(node, at), a) < 0.0 && dot(sub(node, m14), a) > 0.0
    }

    /// `0x4cf6bd..0x4cfab6`: the F-release jump test (TAKEOFF.md 5.3).
    fn jump_test(&mut self) {
        let j = self.held(BTN_J);
        let f = self.held(BTN_F);
        let g = self.held(BTN_G);
        let fc = self.pressed(BTN_F);
        let cl = self.in_window();
        let v = mul(self.momentum(), 1.0 / self.mass());
        let e = rv(&self.pl, 0xe0c);
        let bl = dot(v, e) > -1.1;
        let st = self.state();
        let mut b1b = false;
        if fc && !f {
            let u = self.node_rows[1];
            let n = normalize(sub(e, mul(u, dot(u, e))));
            let sp = rv(&self.pl, p::SURFACE_POINT);
            b1b =
                dot(sub(self.node_t, sp), n) > -2.5 && matches!(self.zone(), 0 | 3 | 5 | 0xb | 0xc);
        }
        if st == 0xe && !cl {
            // State 0xf and its impulse `-2 (0,0,1) mass` (FUN_0040f010).
            // The prologue goes on (the gate included) into the switch: 0xf's
            // first pass, or 0x57's if the gate fires, runs in this frame
            // (`0x4cf957`, LEFTOVER.md 2.2; leftover.rs).
            self.set_u(p::STATE, 0xf);
            self.impulse(-2.0);
            self.set_u(p::STEER_MODE, 0);
            self.set_u(t::JUMP_CLIP, u32::MAX);
            return;
        }
        if bl
            && b1b
            && cl
            && !f
            && !g
            && !j
            && rb(&self.pl, p::B15D8) == 0
            && fc
            && !matches!(st, 2 | 0x57)
        {
            self.set_u(p::STATE, 0xe);
            if self.u(p::STEER_MODE) != 2 {
                self.set_u(t::JUMP_CLIP, u32::MAX);
                self.jump_entry();
                // 0x4cfa94: FUN_004f10a0(P+0xe2c).
                self.trick_flush();
                self.jump_speed();
                self.set_u(t::P194C, 0);
            }
            self.set_u(p::STEER_MODE, 2);
            return;
        }
        let hold = if !matches!(st, 0x35 | 0x14) && b1b && cl && !f && !g && !j {
            self.f(t::JUMP_HOLD) + self.h
        } else {
            0.0
        };
        self.set_f(t::JUMP_HOLD, hold);
    }

    /// `FUN_004cd4a0(P, (1,0,0))`: the jump's entry (TAKEOFF.md 5.4).
    fn jump_entry(&mut self) {
        let v = mul(self.momentum(), 1.0 / self.mass());
        let w = rv(&self.pl, p::WATER_VELOCITY);
        super::ride::wv(&mut self.pl, t::JUMP_WATER, w);
        let d = sub(v, mul(w, JUMP_WATER_SHARE));
        // `0x6e6814` (.bss), read live as (1, 0, 0).
        let x: V = [1.0, 0.0, 0.0];
        let a = if dot(d, x) >= 0.0 { x } else { mul(x, -1.0) };
        super::ride::wv(&mut self.pl, t::JUMP_AXIS, a);
        // `0x6e91e0` (read live: (0,0,1)) through the matrix of
        // `*(P+0xd24)+0x4c`. *Inference*: that is the board node, as in the
        // prone states' forward.
        let r2 = self.node_rows[2];
        let mut fwd = [r2[0], 0.0, r2[2]];
        let l2 = fwd[0] * fwd[0] + fwd[2] * fwd[2];
        if l2 > 1e-10 {
            let k = 1.0 / l2.sqrt();
            fwd = [fwd[0] * k, 0.0, fwd[2] * k];
        }
        // B = normalise(up x A), up = (0,1,0) (`0x6e7030`, read live).
        let bside = normalize(super::ride::cross([0.0, 1.0, 0.0], a));
        super::ride::wv(&mut self.pl, t::JUMP_SIDE, bside);
        self.c8ec0(0x40);
        self.set_u(t::P1814, 0x40);
        if self.u(t::JUMP_CLIP) == u32::MAX {
            let (fa, fb) = (dot(fwd, a), dot(fwd, bside));
            let stance = rb(&self.pl, 0x1dc) != 0;
            let (c1, c2) = if fa > COS45 {
                (0x43, 0xa3)
            } else if fa < -COS45 {
                (0x44, 0xa2)
            } else if fb > COS45 {
                (0x41, if stance { 0xa4 } else { 0xa5 })
            } else {
                (0x42, if stance { 0xa5 } else { 0xa4 })
            };
            self.set_u(t::JUMP_CLIP, c1);
            self.set_u(t::JUMP_CLIP2, c2);
        }
        let dl = dot(d, d).sqrt();
        self.set_f(t::JUMP_TIME, (0.2 * dl + 0.5).min(2.0));
        self.set_u(p::STATE, 0xe);
        self.set_u(p::MODE, 2);
        self.set_u(p::STEER_MODE, 2);
        wb(&mut self.pl, t::B1827, 0);
        wb(&mut self.pl, p::B15D8, 0);
        self.set_clip(0xe0, 0.3, false);
        self.set_clip2(0x3a);
        self.set_f(t::JUMP_STICK, 0.0);
        self.set_f(SETTLE_CLOCK, 0.0);
        self.set_f(SETTLE_TIME, 1.0);
        wb(&mut self.pl, B15B0, 1);
    }

    /// `FUN_004b5ed0(M, 0)`: the jump's speed from the momentum less 0.28 of
    /// the water velocity, in the horizontal plane.
    fn jump_speed(&mut self) {
        let m = self.momentum();
        let w = rv(&self.pl, p::WATER_VELOCITY);
        let (x, z) = (
            m[0] - JUMP_WATER_SHARE * w[0],
            m[2] - JUMP_WATER_SHARE * w[2],
        );
        self.set_f(t::JUMP_SPEED, JUMP_SPEED_K * (x * x + z * z).sqrt());
    }

    /// State `0x2` (`0x4cfe88`): the stand-up (TAKEOFF.md 5.2).
    pub(super) fn standup(&mut self) {
        if self.u(p::BASE_STATE) != 2 {
            let q = self.u(t::CLASS) as i32;
            let (clip, c2) = if q >= 3 {
                (0x106, 0x62)
            } else if q == 2 {
                (0x107, 0x63)
            } else if self.node_rows[2][2] >= 0.0 {
                (0x109, 0x65)
            } else {
                (0x108, 0x64)
            };
            self.set_clip(clip, 0.3, false);
            self.set_clip2(c2);
        }
        self.set_u(p::BASE_STATE, 2);
        self.turn(4, 0.0, 4.5);
        let push = 0.05 * self.f(p::M4);
        self.set_f(p::THRUST, push);
        self.done = true;
        if !self.clip_finished(Fallback::Became(0x4a)) {
            return;
        }
        if rb(&self.pl, t::LATE) != 0 && (self.takeoff_ratio() * 3.0) as i32 >= LATE_CLASS {
            // `0x4cffe5`, then done := 0 (`0x4cffec`): the mode-2 handler
            // runs again in this frame, now in `0x56` (EXTRA.md 2.1).
            self.set_u(p::STATE, 0x56);
            self.done = false;
            return;
        }
        // `0x4d0006`: a late take-off's FUN_004cd2a0(1) (points.rs).
        if rb(&self.pl, t::LATE) != 0 {
            self.carve_score(true, 0.0);
        }
        // 0x4d0011: FUN_004f10a0(P+0xe2c).
        self.trick_flush();
        self.set_u(p::STATE, 0x4a);
        self.set_u(p::MODE, 2);
        wb(&mut self.pl, B15B0, 1);
        let c = self.stand_clip();
        self.set_clip(c, 0.3, true);
        self.set_clip2(0);
    }

    /// State `0x56` (`0x4d0059`): the late take-off (EXTRA.md 2.2). No
    /// turn, no push, no input read; clip `0x151`'s end crashes with code
    /// `0xc` and the wipe-out runs in this frame.
    pub(super) fn late_takeoff(&mut self) {
        if self.u(p::BASE_STATE) != 0x56 {
            self.set_clip(0x151, 0.3, false);
            self.set_clip2(0x84);
            self.set_u(p::BASE_STATE, 0x56);
        }
        self.done = true;
        if self.clip_finished(Fallback::StateLeft(0x56)) {
            // FUN_004b0520(0xc, 0); the sound `0xa` has no effect on the
            // rider. done := 0 (`0x4d14e4`): the chain goes on in mode 3.
            // Row 0xc launches (clips[7] = 134): steer_mode 8, and the board
            // update returns before the node mirror, as for the other callers.
            if self.crash(0xc) {
                self.node_kept = true;
            }
            self.done = false;
        }
    }

    /// `FUN_004db360`: the stand clip after the take-off.
    pub(super) fn stand_clip(&mut self) -> u16 {
        let mut i = self.u(t::STAND_INDEX) + 1;
        if i > 2 {
            i = 0;
        }
        self.set_u(t::STAND_INDEX, i);
        let z = self.zone();
        if z == 9 && self.marker28_below() {
            // `0x4db395..0x4db3e6`: the level table's `+0x84` set: `0x6d`
            // when the break flag and the stance agree, else `0x74`;
            // clear: `P+0x68`.
            return match self.tube_table() {
                Some(true) => {
                    let stance = rb(&self.pl, 0x1dc) != 0;
                    if self.beach.breaks_right == stance { 0x6d } else { 0x74 }
                }
                Some(false) => self.u(t::STAND_CLIP_Z9) as u16,
                None => {
                    note("unported:stand clip zone 9 (no BEACHDATA column 40)");
                    self.u(t::STAND_CLIP_Z9) as u16
                }
            };
        }
        let base = if matches!(z, 5 | 0xc | 0xb | 3 | 0) {
            t::STAND_CLIPS_ZONE
        } else {
            t::STAND_CLIPS
        };
        self.u(base + 4 * i as usize) as u16
    }

    /// State `0xe` (`0x4d04e3`, read with capstone): the jump's handler.
    /// `FUN_004c8f00` is not read (it does not write the rider's motion).
    pub(super) fn jump_state(&mut self) {
        self.set_u(p::BASE_STATE, 0xe);
        // `0x4d054a`: FUN_004f4570(3, h, 0), the hold (SCORE.md 5).
        self.score_hold();
        let sxn = self.sx != 0.0;
        let f_held = !self.pressed(BTN_F) && self.held(BTN_F);
        // The jump clip ends: its second clip, looped.
        if self.clip_finished(Fallback::ClipChanged) && self.clip_id() == 0xe0 {
            let c = self.u(t::JUMP_CLIP2) as u16;
            self.set_clip(c, 0.3, true);
            self.set_clip2(0);
        }
        if self.held(BTN_J) {
            // Chains into mode 5 (no done): 0x23, the jturn family's.
            self.set_u(p::STATE, 0x23);
            self.set_u(p::MODE, 5);
            return;
        }
        let held = self.f(t::JUMP_STICK);
        if held > JUMP_STICK_TIME && sxn {
            // The stick held past 0.15 s: the impulse `-4 (0,0,1) mass`
            // (`0x6e91e0`, read live as (0,0,1); FUN_0040f010 adds it).
            self.impulse(-4.0);
            if f_held {
                self.set_u(p::CLASS, 4);
                self.set_u(p::STATE, 0x30);
                return;
            }
            self.set_u(p::STATE, 0x32);
        } else if held <= JUMP_STICK_TIME && sxn {
            self.set_f(t::JUMP_STICK, held + self.h);
        } else {
            self.set_f(t::JUMP_STICK, 0.0);
        }
        // `0x4d0745`: the jump's end.
        let a = rv(&self.pl, p::AXIS_A);
        let v = mul(self.momentum(), 1.0 / self.mass());
        let away = (v[0] * a[0] + v[2] * a[2]) + v[1] * a[1] < 0.0;
        let d = sub(self.marker_rec(0x15), self.pos());
        let near = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 25.0;
        let broke = rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5);
        let floor = if broke { -5.5 } else { 0.0 };
        self.done = true;
        if self.in_window() && (floor <= self.f(t::JUMP_TIME) || (near && away)) {
            let left = self.f(t::JUMP_TIME) - self.h;
            self.set_f(t::JUMP_TIME, left);
            if !self.past_marker_d() {
                return;
            }
        }
        // State 0xf and the impulse `-2 (0,0,1) mass`. Done is set: 0xf's
        // first pass runs next frame (LEFTOVER.md 2.2; leftover.rs).
        self.set_u(p::STATE, 0xf);
        self.impulse(-2.0);
        self.set_u(p::STEER_MODE, 0);
    }

    /// The jump's range test (`0x4b525c..0x4b52b0`) at the query's `x`, on
    /// the break-segment table this step reads (`duck::step_table`, as the
    /// duck dive and the tube build it). Without the level index or record
    /// N's wave: false (the query point, as before).
    fn jump_range_hit(&self, x: f32) -> bool {
        let (Some(setup), Some(prev)) = (self.world.setup, self.world.prev_wave) else {
            return false;
        };
        let Some(level) = setup.level else {
            note("unported:jump range list (no level index)");
            return false;
        };
        let (t, _) = super::duck::step_table(setup, prev, self.world.wave, self.pos()[0], None);
        let l = &t.lists[if level == 6 { 0 } else { 2 }];
        let mut hit = level == 6;
        for i in 0..l.n.min(super::duck::MAX_SEGMENTS) {
            if let (Some(a), Some(b)) = (l.a[i], l.b[i]) {
                if x > a && x < b {
                    hit = level != 6;
                }
            }
        }
        hit
    }

    /// `FUN_0040f010` on the body's momentum: `+= (k (0,0,1)) mass`.
    fn impulse(&mut self, k: f32) {
        let m = self.mass();
        let mut mo = self.momentum();
        mo[0] += (0.0 * k) * m;
        mo[1] += (0.0 * k) * m;
        mo[2] += (1.0 * k) * m;
        super::ride::wv(&mut self.bd, super::ride::b::MOMENTUM, mo);
    }

    /// `FUN_004cd410`: the body is past marker `0xd` along the direction
    /// from marker `0xd` to `0xe`.
    fn past_marker_d(&self) -> bool {
        let (md, me) = (self.marker_rec(0xd), self.marker_rec(0xe));
        let a = sub(me, md);
        let d = sub(self.pos(), md);
        (a[2] * d[2] + a[1] * d[1]) + a[0] * d[0] > 0.0
    }

    /// `FUN_004b50e0(h)`: the jump's board update, grounded with steer_mode
    /// 2 (`0x4b50e0..0x4b58e3`, read with capstone; TAKEOFF.md 5.4).
    pub(super) fn jump_board(&mut self) {
        use super::ride::{Source, b, read_record, turn_by, write_record, wv};
        let h = self.h;
        let r = self.rows();
        // 1. The heading `M+0xc := R M+0xf8`.
        let c = turn_by(rv(&self.pl, p::FORWARD_LOCAL), &r);
        wv(&mut self.pl, p::HEADING, c);
        // 2. The query `FUN_005c25d0(request, ok, 1, ok, 0, -1, -1)` at the
        // body position (no request offset), grounded (`M+0xe8` clear).
        let pos = self.pos();
        let warm = rb(&self.pl, p::OK) != 0;
        let d1 = if warm {
            let d = sub(pos, rv(&self.pl, p::QUERY_POINT));
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() + 1.0
        } else {
            1.0
        };
        let d2 = if warm { d1 } else { 0.0 };
        let qp = match self.src {
            Source::Port(setup, g) => {
                note("query:port");
                let req = super::surface::Request {
                    point: pos,
                    warm,
                    on_water: true,
                    verify: warm,
                    d1,
                    d2,
                    prev: Some(super::surface::WarmStart::from_record(
                        setup,
                        &read_record(&self.pl, p::RECORD),
                    )),
                    iter_cap: self.iter_cap(),
                };
                let s = super::surface::solve(setup, &g, &req);
                wb(&mut self.pl, p::OK, u8::from(s.ok));
                wv(&mut self.pl, p::QUERY_POINT, s.point);
                wv(&mut self.pl, p::NORMAL, s.hit.normal);
                wv(&mut self.pl, p::WATER_VELOCITY, s.hit.water_velocity);
                self.set_u(p::ZONE, s.hit.zone);
                if s.on_grid {
                    write_record(&mut self.pl, p::RECORD, &s);
                }
                // FUN_005c22b0: the surface point to `M+0xa88`.
                wv(&mut self.pl, p::SURFACE_POINT, s.hit.surface_point);
                s.point
            }
            // Record N+1's outputs (ORACLE-FED, as the main query reads them).
            Source::Oracle(_) => self.main_query(pos, warm, d1, d2, pos),
        };
        // The range list (`0x4b525c..0x4b52fb`): the segments of list `k`
        // of the break-segment table (DUCK.md 3; `0x90cd38 + 0x80 k` is
        // segment 0's `b`, `-0xc` its `a`, the count at `+0x24`), `k` = 0
        // when the level word `[*0x71bff4 + 0x268]` is 6, else 2. The flag
        // starts as `k == 0` and becomes `level != 6` for a query x strictly
        // inside a segment; when set, the surface point FUN_005c22b0 gives
        // (`M+0xa88`) replaces `p` and `M+0x990..0x998`.
        let at = if self.jump_range_hit(qp[0]) {
            note("jump:surface point (range list)");
            let sp = rv(&self.pl, p::SURFACE_POINT);
            wv(&mut self.pl, p::QUERY_POINT, sp);
            sp
        } else {
            qp
        };
        let rec: Vec<u8> = self.pl[p::RECORD..p::RECORD + 0x21c].to_vec();
        self.pl[p::RECORD2..p::RECORD2 + 0x21c].copy_from_slice(&rec);
        let ok = rb(&self.pl, p::OK);
        wb(&mut self.pl, p::OK2, ok);
        // 3..5. The axis, the speed and the momentum.
        let a = rv(&self.pl, t::JUMP_AXIS);
        let mut speed = self.f(t::JUMP_SPEED) - JUMP_DECAY * h;
        if speed > JUMP_CAP {
            speed = JUMP_CAP;
        }
        self.set_f(t::JUMP_SPEED, speed);
        let m = self.mass();
        let mut mo = [a[0] * speed * m, a[1] * speed * m, a[2] * speed * m];
        // 6. The pull towards the surface point: `e = M+0xa88 - p` less its
        // part along the axis, times `2 * 3` (`0x66834c`), `h` and 30
        // (`0x62f8c8`), plus the .bss vector `0x6e9768`, the zero vector
        // (measured: AIRFIX.md, its one writer is the static initialiser
        // storing 0; RIDER_STEP.md 4's fixed vectors), so nothing; its
        // part *across* the normal `M+0x9f4` is added to the momentum.
        let e = sub(rv(&self.pl, p::SURFACE_POINT), at);
        let d = (e[0] * a[0] + e[2] * a[2]) + e[1] * a[1];
        let k6 = 3.0f32 + 3.0;
        let mut u = [
            (e[0] - a[0] * d) * k6,
            (e[1] - a[1] * d) * k6,
            (e[2] - a[2] * d) * k6,
        ];
        u = [u[0] * h, u[1] * h, u[2] * h];
        u = [u[0] * 30.0, u[1] * 30.0, u[2] * 30.0];
        let n = rv(&self.pl, p::NORMAL);
        let kn = (u[2] * n[2] + u[1] * n[1]) + u[0] * n[0];
        for i in 0..3 {
            mo[i] += u[i] - kn * n[i];
        }
        wv(&mut self.bd, b::MOMENTUM, mo);
        // 7. The orientation settle FUN_004d5bc0(1, h, [0x669f48]): `which`
        // = 1 (`[0x669f48]`) is the bit for the body's rows (`P+0x374`);
        // the clock and time are `0x1960`/`0x1964` for every `which` (the
        // jump's entry sets them to 0 and 1), so the wipe-out's settle
        // (`Sim::settle`, `which` = 2, the rider node) is the same routine.
        // The `which & 4` copy (`FUN_0048f4b0`) writes the body's own rows.
        // With the game's slerp: 483/483 `0xe` pairs within 1e-6 of record
        // N+1 (CARRIED.md 1.4, row 1d), so no oracle read.
        self.flight_settle(true);
        // The body and the board node go to `p` (`0x4b5653..`), no offset.
        wv(&mut self.bd, b::POSITION, at);
        self.jump_node = true;
        // 8. The lean decays: `(-lean * rate) * h + lean`.
        let lean = self.f(p::LEAN);
        let lean = -lean * self.f(p::LEAN_RATE) * h + lean;
        self.set_f(p::LEAN, lean);
        // 9.
        self.set_f(p::TURN_RATE, 0.0);
        self.set_u(p::ZONE, 5);
        // 10. FUN_005c2760(.., 1, 1): outside the grid box inset by 1, both
        // ok bytes clear.
        let [xlo, xhi, zlo, zhi] = self.box_;
        if at[0] < xlo + 1.0 || at[0] > xhi - 1.0 || at[2] < zlo + 1.0 || at[2] > zhi - 1.0 {
            wb(&mut self.pl, p::OK2, 0);
            wb(&mut self.pl, p::OK, 0);
        }
        // 11. The collision test FUN_004ab790 (objects.rs), unconditionally;
        // a hit crashes with code 0xc (`0x4b58d4`).
        if let Some(code) = super::objects::test(self) {
            self.crash(code);
        }
    }
}

/// `P+0x210`, the clip id.
fn p_clip() -> usize {
    super::limits::q::CLIP
}

#[cfg(test)]
mod tests;
