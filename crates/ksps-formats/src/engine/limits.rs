//! The limits: bogging (`0x53`), the zone-exit recovery (`0x24`), the duck
//! dive (`0x47`), the crash and its launch, the wipe-out (`0x54`: flight,
//! landing, wiped ride, the pelvis point) and the respawn into state 4, as
//! `tools/compare/LIMITS.md` reads them out of `kspsOLD.exe`.
//!
//! These are more arms of the one frame `ride.rs` steps (`Sim`): the mode-2
//! handlers chain from its state machine, the mode-3 handler `FUN_004d6ae0`
//! replaces it while wiped, and the wiped branch of the board update
//! (`0x4b2574`) runs the wipe timer, the respawn and the flight
//! `FUN_004b58f0` before the general path. `FUN_004d7500` then runs the
//! pelvis point `FUN_004d7f70`, which is the rider node's translation while
//! wiped.
//!
//! What the snapshot does not hold is read from record N+1 and marked
//! `ORACLE-FED` (counted, [`ORACLE_READS`]):
//! - `clip_finished`: "the clip has ended" (`FUN_004cd070`) in recordings
//!   without the `timers` region; with it, record N's controller decides;
//! - `pelvis_bone`: the `BIP01 PELVIS` bone (animation, not recorded): the
//!   pelvis point at the crash and the water-entry test that reads its height;
//! - `anim_offset`: `FUN_004d7430`, the pelvis height offset of animation
//!   channels 1..9 (only channel 0 is recorded);
//! - `pelvis_query`, `flight_query`: the two queries' outputs, only when the
//!   record has no `wave2` region (as `ride.rs` does for the main query).
//!
//! Out of scope: the tube (mode 7; its entry from `0x47` is ported, its
//! motion is not), `0x55` (no writer in this build; its handler is ported
//! and never entered), the paddle (mode 4) beyond the respawn frame itself.

use super::ride::{
    BTN_J, Sim, Source, V, W_FLIP, add, b, dot, mul, normalize, note, p, rb, read_record, rf, ru,
    rv, sub, wave_word, wb, wf, write_record, wu, wv,
};
use super::duck;
use super::step::{Family, Handler};
use super::surface::{self, Request, WarmStart};

thread_local! {
    /// The ratio the last `0x47` board update used (read back by
    /// [`take_duck_ratio`]).
    static LAST_RATIO: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Record N's body x, set by the duck arm (before the body RK4) for the
    /// board update's ratio: the render columns tick N+1 builds read it.
    static DUCK_BODY_X: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// Play (no record N+1): the break-segment table as the last duck step's
    /// draw left it, for ends past record N's count (DUCK.md 0, "in play").
    static PLAY_TABLE: std::cell::Cell<Option<duck::BreakTable>> = const { std::cell::Cell::new(None) };
}

/// Before each step a session passes the ratio [`take_duck_ratio`] last
/// gave it. Nothing is held any more (the ratio is computed from the
/// break-segment table, [`duck`]); `None` (a session that has not ducked
/// yet) drops the table a play step keeps, so it is per session.
pub fn hold_duck_ratio(r: Option<f32>) {
    if r.is_none() {
        PLAY_TABLE.with(|c| c.set(None));
    }
}

/// The `0x47` ratio the last step on this thread computed (`None` when
/// none since the last call), then reset.
pub fn take_duck_ratio() -> Option<f32> {
    LAST_RATIO.with(|c| c.take())
}

/// The states this module adds to the step. `0x55` is ported but has no
/// writer, so it is not listed (it is in [`FAMILY`]'s `chain_only`).
pub const STATES: [u32; 5] = [0x53, 0x54, 0x24, 0x47, 0x48];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
/// `0x54` is mode 3's: the wipe-out handler runs it.
pub const FAMILY: Family = Family {
    name: "limits",
    states: &STATES,
    by_mode: &[0x54],
    chain_only: &[0x55],
    oracle_reads: ORACLE_READS,
    chain,
};

/// The chain handlers of [`STATES`] and `0x55`.
fn chain(state: u32) -> Option<Handler> {
    let h: Handler = match state {
        0x53 => |s| s.bogged(),
        0x24 => |s| s.recovery(),
        0x47 | 0x48 => |s| s.duck(),
        0x55 => |s| s.respawned(),
        _ => return None,
    };
    Some(h)
}

/// Every field read from record N+1 instead of computed in this module.
/// Each read is marked with an `ORACLE-FED:` comment naming one of these.
pub const ORACLE_READS: &[&str] = &[
    "clip_finished",
    "pelvis_bone",
    "anim_offset",
    "pelvis_query",
    "flight_query",
];

/// Player-object offsets of the wipe-out words (FIELD_MAP.md, "The wipe-out
/// words") and the few others these arms touch.
pub(super) mod q {
    /// Byte: the stance (`s = -1` when set, LIMITS.md 3.1).
    pub const STANCE: usize = 0x1dc;
    /// `P+0x1d8`: 0.001 after a respawn.
    pub const P1D8: usize = 0x1d8;
    /// `P+0x208`: 0 after a respawn.
    pub const P208: usize = 0x208;
    /// i16: the clip playing on channel 0 (`FUN_004ccc70`).
    pub const CLIP: usize = 0x210;
    /// u16: the second channel's clip (`FUN_004ccdf0`).
    pub const CLIP2: usize = 0x216;
    /// `M+0xb4`/`M+0xb8`: lean set `0x10` (`0x47`).
    pub const SET10: usize = 0x420;
    /// `M+0xd4`/`M+0xd8`: lean set `0x14` (`0x24`).
    pub const SET14: usize = 0x440;
    /// Byte `P+0x45c`: the upside-down crash keeps the momentum unless set.
    pub const P45C: usize = 0x45c;
    /// Byte `M+0xf6`.
    pub const P462: usize = 0x462;
    /// Byte `M+0x98e`: the third query ok byte.
    pub const OK3: usize = 0xcfa;
    /// Byte `P+0x15b0`.
    pub const P15B0: usize = 0x15b0;
    /// `P+0x15e0`: the board node's world y as `FUN_004c8f40` last read it.
    pub const P15E0: usize = 0x15e0;
    /// `P+0x15e4`: its accumulated change, decaying (`FUN_004c8f40`).
    pub const P15E4: usize = 0x15e4;
    /// The pelvis query's record (a copy of `M+0x338` made at the crash).
    pub const RECORD_COPY: usize = 0x15f4;
    pub const RECORD_LEN: usize = 0x21c;
    /// Byte: the pelvis query is warm.
    pub const PELVIS_WARM: usize = 0x1810;
    pub const PELVIS_VELOCITY: usize = 0x1894;
    pub const PELVIS_POINT: usize = 0x18a0;
    pub const WIPE_WATER: usize = 0x18ac;
    pub const WIPE_NORMAL: usize = 0x18b8;
    pub const WIPE_ZONE: usize = 0x18c4;
    pub const WIPE_PHASE: usize = 0x18c8;
    pub const WIPE_CODE: usize = 0x18cc;
    pub const PELVIS_FLOOR: usize = 0x18d0;
    pub const P18D4: usize = 0x18d4;
    pub const P18D8: usize = 0x18d8;
    pub const WIPE_CLIPS: usize = 0x18e8;
    /// Bytes `0x1910..0x1912`; `0x1910` is `pelvis_in_air`.
    pub const PELVIS_IN_AIR: usize = 0x1910;
    pub const SETTLE_CLOCK: usize = 0x1960;
    pub const SETTLE_TIME: usize = 0x1964;
    /// `prop_hit_0..2`, `prop_hit_count`, `prop_hit_b_0..2`,
    /// `prop_hit_b_count`: `P+0x19d0..=0x19ec`, eight dwords, zeroed at the
    /// crash. `0x19f0` (the end) is the input object pointer.
    pub const P19D0: usize = 0x19d0;
    pub const P19F0: usize = 0x19f0;
    /// List A (`0x19d0..0x19d8`, count `0x19dc`) and list B (`0x19e0..
    /// 0x19e8`, count `0x19ec`), LEVEL_BRANCHES.md 6. The game stores scene
    /// object pointers; the port stores the entry's index in the level
    /// list plus 1 (0: none).
    pub const LIST_A: usize = 0x19d0;
    pub const LIST_B: usize = 0x19e0;
    /// The count's offset from its list, and the lists' room.
    pub const LIST_COUNT: usize = 0xc;
    pub const LIST_ROOM: u32 = 3;
}

/// The ids and count of the hit list at `base` ([`q::LIST_A`] or
/// [`q::LIST_B`]) of a player region; an empty list when the region is
/// short or the count is out of range (a recording's values).
pub(in crate::engine) fn prop_list(pl: &[u8], base: usize) -> Vec<u32> {
    if pl.len() < base + q::LIST_COUNT + 4 {
        return Vec::new();
    }
    let n = ru(pl, base + q::LIST_COUNT);
    if n > q::LIST_ROOM {
        return Vec::new();
    }
    (0..n as usize).map(|k| ru(pl, base + 4 * k)).collect()
}

/// `FUN_004cc580` (list A) and `FUN_004cc680` (list B) without the
/// notification: `id` is appended unless it is 0, equals the last id,
/// the list is full, or it is already listed. True when appended.
pub(in crate::engine) fn prop_list_add(pl: &mut [u8], base: usize, id: u32) -> bool {
    if id == 0 || pl.len() < base + q::LIST_COUNT + 4 {
        return false;
    }
    let n = ru(pl, base + q::LIST_COUNT);
    if n >= 1 && n <= q::LIST_ROOM && ru(pl, base + 4 * (n as usize - 1)) == id {
        return false;
    }
    if n >= q::LIST_ROOM {
        return false;
    }
    if (0..n as usize).any(|k| ru(pl, base + 4 * k) == id) {
        return false;
    }
    wu(pl, base + 4 * n as usize, id);
    wu(pl, base + q::LIST_COUNT, n + 1);
    true
}

/// A hit list's four dwords := 0 (`0x4ac0f7..0x4ac109`, `0x4ac139..
/// 0x4ac150`).
pub(in crate::engine) fn prop_list_clear(pl: &mut [u8], base: usize) {
    if let Some(s) = pl.get_mut(base..base + q::LIST_COUNT + 4) {
        s.fill(0);
    }
}

/// The `wavedata` entry of the `wave2` region (SNAPSHOT.md): the current
/// wave's `WAVEDATA.DAT` record.
const WAVE2_WAVEDATA: usize = 0x68dc;

/// Marker records (index, column, row) these arms read; the static
/// parameters as `wave2` records them (initialiser `0x5b9a00..`).
const M_DUCK: (usize, f32, f32) = (0x11, 6.0, 9.0);
const M_LIP28: (usize, f32, f32) = (0x28, 4.6, 9.0);
const M_FLOOR: (usize, f32, f32) = (0x30, 7.0, 2.2);
const M_RESPAWN: (usize, f32, f32) = (0x33, 9.2, 4.0);
/// The row parameters of marker records `0x31` and `0x32` (`0x95226c + 32 i`):
/// the pelvis query's row window. Static (initialiser `0x5b9a00..`); `wave2`
/// records `[1, 5.5]` on every beach that has it.
const ROW_WINDOW: (f32, f32) = (1.0, 5.5);

/// The marker records these arms read (index, column, row).
pub const LIMIT_MARKERS: [(usize, f32, f32); 4] = [M_DUCK, M_LIP28, M_FLOOR, M_RESPAWN];

/// The blend every limits clip call passes (`0x3e99999a`).
const CLIP_BLEND: f32 = 0.3;
/// `0x63390c`: cos 7.5 degrees, the settle's restart turn.
const SETTLE_TURN: f32 = 0.991_445;
/// `0x633128`: the crash's session-clock penalty (seconds).
const CRASH_PENALTY: f32 = 10.0;
/// `0x62e338`: the flight's gravity.
const FLIGHT_G: f32 = 15.0;
/// `0x62f8c8`: the pelvis gravity (phases 0 and 2).
const PELVIS_G: f32 = 30.0;
/// `0x66a010 * 0x62f8c8`: the phase-3 spring to the surface.
const PELVIS_SINK: f32 = 60.0;
/// `0x66a00c`: the phase-3..5 water drag.
const PELVIS_DRAG: f32 = 2.5;
/// `0x62fc18`: the launch's and the pelvis's least normal speed.
const LEAST_NORMAL: f32 = 0.3;
/// `0x62f8b0`: the bounce.
const BOUNCE: f32 = 1.5;
/// The byte `0x669f20` (1 in the image; .data, not recorded): with
/// `P+0x15b0` clear, `FUN_004c8f40` clears `P+0x15e4` first.
const WIPE_15E4_CLEAR: bool = true;
/// `0x633624`: the duck dive's stick threshold.
const DUCK_STICK: f32 = 0.85;
/// `P+0x1827`: a trick request is pending (FACETRICK.md 2).
const DUCK_TAP_PENDING: usize = 0x1827;
/// `P+0x181c`: the trick request (`0x15`: down, down).
const DUCK_TAP_REQUEST: usize = 0x181c;
const UP: V = [0.0, 1.0, 0.0];

// ---------------------------------------------------------------------------
// The crash table
// ---------------------------------------------------------------------------

/// `0x66fa38 + code * 0x4c`.
pub(crate) const CRASH_TABLE_VA: u32 = 0x0066_fa38;
pub(crate) const CRASH_CODES: usize = 0x15;
/// The build the table was read from.
const PE_TIMESTAMP: u32 = 0x3f40_da1b;

/// Read the crash table from the install's executable tables
/// (`Install::exe_tables`: `kspsOLD.exe`, else `ksps.exe`, of the expected
/// build).
pub fn load_crash_table(tables: Option<&super::exe_tables::ExeTables>) -> Option<Vec<[u32; 19]>> {
    crash_table_from_bytes(tables?.crash_bytes()?)
}

/// The crash table out of its `CRASH_CODES * 0x4c` bytes.
pub(crate) fn crash_table_from_bytes(b: &[u8]) -> Option<Vec<[u32; 19]>> {
    if b.len() != CRASH_CODES * 0x4c {
        return None;
    }
    let w = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    Some(
        (0..CRASH_CODES)
            .map(|c| {
                let mut row = [0u32; 19];
                for (i, x) in row.iter_mut().enumerate() {
                    *x = w(c * 0x4c + 4 * i);
                }
                row
            })
            .collect(),
    )
}

/// The crash table out of a PE image's file-backed sections.
pub fn crash_table_from_exe(d: &[u8]) -> Option<Vec<[u32; 19]>> {
    let u16_at = |o: usize| d.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |o: usize| {
        d.get(o..o + 4)
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    };
    let pe = u32_at(0x3c)? as usize;
    if u32_at(pe + 8)? != PE_TIMESTAMP {
        return None;
    }
    let nsec = u16_at(pe + 6)? as usize;
    let opt = u16_at(pe + 20)? as usize;
    let base = u32_at(pe + 24 + 28)?;
    let mut off = pe + 24 + opt;
    let want = CRASH_TABLE_VA;
    let len = (CRASH_CODES * 0x4c) as u32;
    for _ in 0..nsec {
        let va0 = u32_at(off + 12)?;
        let rsz = u32_at(off + 16)?;
        let raw = u32_at(off + 20)?;
        let start = base.wrapping_add(va0);
        if start <= want && want + len <= start.wrapping_add(rsz) {
            let at = (raw + (want - start)) as usize;
            let mut t = Vec::with_capacity(CRASH_CODES);
            for c in 0..CRASH_CODES {
                let mut row = [0u32; 19];
                for (i, w) in row.iter_mut().enumerate() {
                    *w = u32_at(at + c * 0x4c + 4 * i)?;
                }
                t.push(row);
            }
            return Some(t);
        }
        off += 40;
    }
    None
}

/// One row of the crash table (LIMITS.md section 3.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrashRow {
    pub clips: [i32; 9],
    pub flags1: u32,
    pub impulse: V,
    pub k1: f32,
    pub flags2: u32,
    pub launch: V,
    pub k2: f32,
}

impl CrashRow {
    pub fn from_words(w: &[u32; 19]) -> CrashRow {
        let f = |i: usize| f32::from_bits(w[i]);
        let mut clips = [0i32; 9];
        for (i, c) in clips.iter_mut().enumerate() {
            *c = w[i] as i32;
        }
        CrashRow {
            clips,
            flags1: w[9],
            impulse: [f(10), f(11), f(12)],
            k1: f(13),
            flags2: w[14],
            launch: [f(15), f(16), f(17)],
            k2: f(18),
        }
    }
}

// ---------------------------------------------------------------------------
// The animation controller
// ---------------------------------------------------------------------------

/// Channel 0 of the rider node's animation controller, as the `timers`
/// region holds it (SNAPSHOT.md; TAKEOFF.md section 3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    pub time: f32,
    pub step: f32,
    pub end: f32,
    pub speed: f32,
    pub blend: f32,
    pub elapsed: f32,
    pub flags: u32,
    pub laps: i16,
    /// `+0x6c`: what `FUN_004d7430` adds to the pelvis height.
    pub root: f32,
    /// The clips fading out while this one blends in (other channels of
    /// the controller, not recorded): set by a blended clip set in this
    /// port, carried in an engine-only tail of the `timers` bytes
    /// ([`FADE_TAIL`]). `prev[0]` is the clip directly under this one; while
    /// `prev[i]` itself blends in, `prev[i + 1]` is the one under it (the
    /// water entry's clip set during the crash's blend, WIPEBODY.md 2.3).
    /// `None` when it is not known.
    pub prev: [Option<Fading>; FADE_DEPTH],
}

/// How many fading levels [`Track::prev`] keeps.
pub const FADE_DEPTH: usize = 3;

/// A clip that keeps playing while the next one blends in over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fading {
    pub id: u16,
    pub time: f32,
    pub end: f32,
    pub looped: bool,
    /// Its own blend in over the next level (`blend` 0: none), and the
    /// time since it started.
    pub blend: f32,
    pub elapsed: f32,
}

/// The engine-only tail of a `timers` byte vector that carries
/// [`Track::prev`]: the magic `FADE`, the level count (u32), then per level
/// the clip id (u16), looped (u16), time, end, blend, elapsed. This is its
/// longest. Recorded regions are [`crate::engine::takeoff::TIMERS_LEN`] long
/// and have none.
pub const FADE_TAIL: usize = 8 + FADE_LEVEL * FADE_DEPTH;
const FADE_LEVEL: usize = 20;
const FADE_MAGIC: u32 = 0x4544_4146;

impl Track {
    /// The rider track of a `timers` region; `None` when its pointer is 0
    /// (no controller).
    pub fn read(timers: &[u8]) -> Option<Track> {
        if ru(timers, 4) == 0 {
            return None;
        }
        let t = |o: usize| rf(timers, 8 + o);
        let laps = timers
            .get(8 + 0x64..8 + 0x66)
            .map_or(0, |s| i16::from_le_bytes([s[0], s[1]]));
        Some(Track {
            time: t(0x48),
            step: t(0x4c),
            end: t(0x50),
            speed: t(0x54),
            blend: t(0x58),
            elapsed: t(0x5c),
            flags: ru(timers, 8 + 0x60),
            laps,
            root: t(0x6c),
            prev: Fading::read(timers),
        })
    }

    /// `FUN_004d7430`'s test that the clip plays (`0x4d7462..0x4d7490`):
    /// looped with laps left, else time < end (time > 0 reversed). Unlike
    /// [`Track::finished`], a blend in progress does not count
    /// (WIPEBODY.md 3.2).
    pub fn playing(&self) -> bool {
        if self.flags & 4 != 0 && (self.laps == -1 || self.laps > 0) {
            return true;
        }
        if self.flags & 2 != 0 {
            return self.time > 0.0;
        }
        self.time < self.end
    }

    /// The fading levels a blended clip set leaves under the new clip:
    /// this track (clip `id`) on top, and its own fading levels under it
    /// while it is itself still blending in (WIPEBODY.md 2.3).
    pub(super) fn fade_out(&self, id: u16) -> [Option<Fading>; FADE_DEPTH] {
        let blending = self.flags & 0x800 != 0 && self.blend > 0.0 && self.elapsed < self.blend;
        let mut out = [None; FADE_DEPTH];
        out[0] = Some(Fading {
            id,
            time: self.time,
            end: self.end,
            looped: self.flags & 4 != 0,
            blend: if blending { self.blend } else { 0.0 },
            elapsed: self.elapsed,
        });
        if blending {
            out[1..].copy_from_slice(&self.prev[..FADE_DEPTH - 1]);
        }
        out
    }

    /// `FUN_004cd070` on this track: the clip has ended.
    pub fn finished(&self) -> bool {
        if self.flags & 4 != 0 && (self.laps == -1 || self.laps > 0) {
            return false;
        }
        if self.flags & 2 != 0 {
            return self.time <= 0.0;
        }
        if self.time < self.end {
            return false;
        }
        !(self.flags & 0x800 != 0 && self.elapsed < self.blend)
    }

    /// `0x40bd20(h)`: the world update's advance, after the player update
    /// (TAKEOFF.md section 3.3; the node's time scale taken as 1).
    pub fn advance(&mut self, h: f32) {
        self.step = h;
        self.elapsed += h;
        for f in self.prev.iter_mut().flatten() {
            f.time += h;
            f.elapsed += h;
            if f.looped && f.end > 0.01 {
                while f.time > f.end {
                    f.time -= f.end;
                }
            }
        }
        self.flags &= !0x400;
        if self.flags & 0x40 != 0 || self.end <= 0.01 {
            return;
        }
        if self.flags & 2 == 0 {
            self.time += h * self.speed;
            if self.flags & 4 != 0 && self.time > self.end && (self.laps == -1 || self.laps > 0) {
                while self.time > self.end {
                    self.time -= self.end;
                }
                self.flags |= 0x400;
                if self.laps > 0 {
                    self.laps -= 1;
                }
            }
        } else {
            self.time -= h * self.speed;
        }
    }
}

impl Fading {
    fn read(timers: &[u8]) -> [Option<Fading>; FADE_DEPTH] {
        let mut out = [None; FADE_DEPTH];
        let o = super::takeoff::TIMERS_LEN;
        if timers.len() < o + 8 || ru(timers, o) != FADE_MAGIC {
            return out;
        }
        let n = (ru(timers, o + 4) as usize).min(FADE_DEPTH);
        for (i, slot) in out.iter_mut().enumerate().take(n) {
            let b = o + 8 + i * FADE_LEVEL;
            if timers.len() < b + FADE_LEVEL {
                break;
            }
            let w = ru(timers, b);
            *slot = Some(Fading {
                id: (w & 0xffff) as u16,
                looped: w >> 16 != 0,
                time: rf(timers, b + 4),
                end: rf(timers, b + 8),
                blend: rf(timers, b + 12),
                elapsed: rf(timers, b + 16),
            });
        }
        out
    }

    /// Write `prev` (or clear the tail) into a `timers` vector that is
    /// already [`super::takeoff::TIMERS_LEN`] long. Levels after the first
    /// `None` are not written.
    pub(super) fn write(prev: &[Option<Fading>; FADE_DEPTH], timers: &mut Vec<u8>) {
        let o = super::takeoff::TIMERS_LEN;
        let n = prev.iter().take_while(|f| f.is_some()).count();
        if n == 0 {
            timers.truncate(o);
            return;
        }
        timers.resize(o + 8 + n * FADE_LEVEL, 0);
        wu(timers, o, FADE_MAGIC);
        wu(timers, o + 4, n as u32);
        for (i, f) in prev.iter().flatten().take(n).enumerate() {
            let b = o + 8 + i * FADE_LEVEL;
            wu(timers, b, u32::from(f.id) | (u32::from(f.looped) << 16));
            wf(timers, b + 4, f.time);
            wf(timers, b + 8, f.end);
            wf(timers, b + 12, f.blend);
            wf(timers, b + 16, f.elapsed);
        }
    }

    /// The pose time of this clip.
    fn pose_time(&self) -> f32 {
        pose_time(self.time, self.end, self.looped)
    }
}

/// The pelvis bone's world position (WIPEBODY.md 2) from a rider
/// and its controller as a [`crate::engine::session::Session`] holds them
/// after a tick (the rider node, record N's clip `P+0x210`, the `timers`
/// region after the world update's advance): what the wipe-out camera
/// WIPEOUT_CAM_2 looks at (`0x4e3c9e`). `None` when it cannot be posed (no
/// controller, the clip not in the data, or a blend whose fading clip is
/// not known).
pub fn pelvis_bone_of(
    setup: &surface::WaveSetup,
    rider: &super::state::RiderState,
    timers: &[u8],
) -> Option<V> {
    let tr = Track::read(timers)?;
    let poses = setup.clip_pelvis.as_ref()?;
    let pl = &rider.raw_player;
    let id = pl.get(q::CLIP..q::CLIP + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))?;
    let wipe01 = [ru(pl, q::WIPE_CLIPS) as i32, ru(pl, q::WIPE_CLIPS + 4) as i32];
    pose_bone(poses, rider.pos, rider.rot, id, &tr, wipe01)
}

/// `node + R · p`, `p` the pelvis node's position local to the rider node (the
/// root's translation dropped, no root rotates; WIPEBODY.md 2.2) of clip
/// `id` at `tr`'s time, lerped from the fading pose by `elapsed / blend`
/// while a blend runs; the fading pose may itself be a blend (2.3). The
/// fading clip under a blend must be known: carried from the clip set
/// ([`Track::prev`]), or wipe clip 0 held at its end under wipe clip 1.
fn pose_bone(
    poses: &std::collections::BTreeMap<u16, super::takeoff::ClipPose>,
    node: V,
    rot: [V; 3],
    id: u16,
    tr: &Track,
    wipe01: [i32; 2],
) -> Option<V> {
    let at = |id: u16, t: f32| poses.get(&id)?.pelvis_at(t);
    let lerp = |a: V, b: V, w: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * w);
    // A fading level's pose; a deeper level that cannot be posed leaves
    // the level unblended.
    fn faded(levels: &[Option<Fading>], at: &dyn Fn(u16, f32) -> Option<V>) -> Option<V> {
        let f = levels.first()?.as_ref()?;
        let p = at(f.id, f.pose_time())?;
        if f.blend > 0.0 && f.elapsed < f.blend {
            if let Some(u) = faded(&levels[1..], at) {
                let w = f.elapsed / f.blend;
                return Some([0, 1, 2].map(|k| u[k] + (p[k] - u[k]) * w));
            }
        }
        Some(p)
    }
    let mut local = at(id, pose_time(tr.time, tr.end, tr.flags & 4 != 0))?;
    if tr.flags & 0x800 != 0 && tr.blend > 0.0 && tr.elapsed < tr.blend {
        let fading = match tr.prev[0] {
            Some(_) => faded(&tr.prev, &at),
            None if i32::from(id as i16) == wipe01[1] => at(u16::try_from(wipe01[0]).ok()?, f32::MAX),
            None => None,
        }?;
        local = lerp(fading, local, tr.elapsed / tr.blend);
    }
    let mut out = node;
    for (k, o) in out.iter_mut().enumerate() {
        *o += local[0] * rot[0][k] + local[1] * rot[1][k] + local[2] * rot[2][k];
    }
    Some(out)
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `FUN_0059b0d0` then `FUN_0049ece0` (CARRIED.md 1.1): the rows scaled by
/// `1 / |row 0|` (`|row 0|` = 0 scales by 1), then the quaternion
/// `(w, x, y, z)`, trace branch first, every operation in f32 in the
/// binary's order (as `checks/carried/carried_model.py` `quat_game`).
pub(super) fn rows_quat(m: [V; 3]) -> [f32; 4] {
    let l = ((m[0][0] * m[0][0] + m[0][1] * m[0][1]) + m[0][2] * m[0][2]).sqrt();
    let inv = if l == 0.0 { 1.0 } else { 1.0 / l };
    let m = m.map(|r| r.map(|c| c * inv));
    let tr = (m[1][1] + m[0][0]) + m[2][2];
    if tr > 0.0 {
        let s = (tr + 1.0).sqrt();
        let w = s * 0.5;
        let s = 0.5 / s;
        return [
            w,
            (m[2][1] - m[1][2]) * s,
            (m[0][2] - m[2][0]) * s,
            (m[1][0] - m[0][1]) * s,
        ];
    }
    // The largest diagonal `u`, and the two after it `(i6, i4)`.
    let (mut u, mut i6, mut i4) = (0, 1, 2);
    if m[0][0] < m[1][1] {
        (u, i6, i4) = (1, 2, 0);
    }
    if m[u][u] < m[2][2] {
        (u, i6, i4) = (2, 0, 1);
    }
    let mut s = (((m[u][u] - m[i6][i6]) - m[i4][i4]) + 1.0).sqrt();
    let mut c = [0.0f32; 3];
    c[u] = s * 0.5;
    if s != 0.0 {
        s = 0.5 / s;
    }
    c[i6] = (m[i6][u] + m[u][i6]) * s;
    c[i4] = (m[i4][u] + m[u][i4]) * s;
    [(m[i4][i6] - m[i6][i4]) * s, c[0], c[1], c[2]]
}

/// `FUN_0049ee20`: the rows of quaternion `q` (`(w, x, y, z)`), f32, with
/// `x2 = x + x` (and `y2`, `z2`), as `carried_model.py` `rows_game`.
pub(super) fn quat_rows(q: [f32; 4]) -> [V; 3] {
    let [w, x, y, z] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (wx2, xx2) = (x2 * w, x2 * x);
    [
        [1.0 - (z2 * z + y2 * y), y2 * x - z2 * w, z2 * x + y2 * w],
        [y2 * x + z2 * w, 1.0 - (z2 * z + xx2), z2 * y - wx2],
        [z2 * x - y2 * w, z2 * y + wx2, 1.0 - (y2 * y + xx2)],
    ]
}

/// `0x632f84` (0x3f7fffef): above this dot the slerp returns its start.
const SLERP_DEAD: f32 = 0.999_999;
/// `0x632f80`: below this angle the slerp returns its start.
const SLERP_MIN_ANGLE: f32 = 1e-7;
/// `0x62e2d0`: the table index's scale (`__ftol((d + 1) * -8192)`).
const SLERP_INDEX: f32 = -8192.0;
/// `0x633004`: the table's step (1/8192).
const ACOS_STEP: f32 = 1.0 / 8192.0;

/// The table `0x6d21c8` as `FUN_004a35a0` (`0x4a35b4..0x4a35db`) builds
/// it: `x = (i - 0x2000) * [0x633004]` for `i = 0..=0x4000` (FILD, FMUL),
/// then the CRT `acos` `FUN_006087f0` -> `FUN_0060880d`, stored as f32
/// (`0x4a35cd`). The CRT keeps the caller's precision bits
/// (`FUN_0060d9d5`), so with the FPU at 24 bits `(1 + x)(1 - x)` and
/// `FSQRT` round to f32 before `FPATAN` gives `atan2(sqrt, x)` (LEFTOVER.md
/// 5): 1237 of the 16385 entries are one ulp off `f32(acos(x))`.
pub(in crate::engine) fn acos_table() -> &'static [f32] {
    static TABLE: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| (0..=0x4000i32).map(acos_entry).collect())
}

/// Entry `i` of [`acos_table`] (LEFTOVER.md 5, `leftover_model.acos_entry`).
fn acos_entry(i: i32) -> f32 {
    let x = (i - 0x2000) as f32 * ACOS_STEP;
    let s = ((1.0 + x) * (1.0 - x)).sqrt();
    f64::from(s).atan2(f64::from(x)) as f32
}

/// `FUN_0049ef10(out, a, b, u)` (`0x49efb2..0x49f1fd`), the game's slerp,
/// no normalisation (CARRIED.md 1.1):
/// 1. `d = ((a0 b0 + b3 a3) + b2 a2) + b1 a1`; above 0.999999 the start,
///    before any sign flip;
/// 2. `d < 0`: `d := min(-d, 1)`, `b := -b`;
/// 3. the angle `table[-__ftol((d + 1) * -8192)]`;
/// 4. below 1e-7 the start;
/// 5. `out = b k1 + k0 a`, `k0 = sin((1 - u) th) / sin th`,
///    `k1 = sin(th u) / sin th` (`fsin` as f64 `sin` rounded, *inference*).
pub(super) fn slerp_raw(a: [f32; 4], b: [f32; 4], u: f32) -> [f32; 4] {
    let mut d = ((a[0] * b[0] + b[3] * a[3]) + b[2] * a[2]) + b[1] * a[1];
    if d > SLERP_DEAD {
        return a;
    }
    let mut b = b;
    // 0x49efe5..0x49eff4: the flip is skipped only when `d >= 0`.
    if !(d >= 0.0) {
        d = -d;
        if d > 1.0 {
            d = 1.0;
        }
        b = b.map(|c| -c);
    }
    // `__ftol` truncates toward zero; the table is read backwards from
    // `0x6d21c8`, so the entry is `-i`.
    let i = ((d + 1.0) * SLERP_INDEX) as i32;
    let table = acos_table();
    let th = table[(-i).clamp(0, table.len() as i32 - 1) as usize];
    if th.abs() < SLERP_MIN_ANGLE {
        return a;
    }
    let sin = crate::math::sinf;
    let inv = 1.0 / sin(th);
    let k0 = sin((1.0 - u) * th) * inv;
    let k1 = sin(th * u) * inv;
    [0, 1, 2, 3].map(|j| b[j] * k1 + k0 * a[j])
}

/// `FUN_004d6000` (`0x4d6000..0x4d6027`): `s = ((q0 q0 + q1 q1) + q2 q2) +
/// q3 q3`; when `s > 9.9999994e-11`, `q *= 1 / sqrt(s)`.
pub(super) fn norm_quat(q: [f32; 4]) -> [f32; 4] {
    let s = ((q[0] * q[0] + q[1] * q[1]) + q[2] * q[2]) + q[3] * q[3];
    if s > 9.999_999_4e-11 {
        let k = 1.0 / s.sqrt();
        return q.map(|c| k * c);
    }
    q
}

/// The settle's slerp: `FUN_0049ef10` then `FUN_004d6000`, which
/// `FUN_004d5bc0` calls (`0x4d5f63`) on whatever the slerp returned, its
/// two early returns included (`carried_model.py` `slerp_game`).
pub(super) fn slerp(a: [f32; 4], b: [f32; 4], u: f32) -> [f32; 4] {
    norm_quat(slerp_raw(a, b, u))
}

/// A controller time as the pose samples it: wrapped for a looped clip
/// (the advance already wraps it), held at the end otherwise.
fn pose_time(t: f32, end: f32, looped: bool) -> f32 {
    if looped || t <= end { t.max(0.0) } else { end }
}

/// The solved point a query record holds: `(x, Y(t), Z(t))`, the y and z
/// sections (16 cubic segments on integer knots each) evaluated at the
/// record's `t` (as `checks/limits_model.py`'s `solved_flight`).
pub(super) fn record_point(pl: &[u8], base: usize) -> V {
    let t = rf(pl, base + 4);
    let (mut lo, mut hi) = (0usize, 16usize);
    while hi > lo + 1 {
        let mid = (lo + hi) / 2;
        if t > mid as f32 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let u = t - lo as f32;
    let sec = |sb: usize| {
        let c = |j: usize| rf(pl, sb + (j * 16 + lo) * 4);
        ((c(0) * u + c(1)) * u + c(2)) * u + c(3)
    };
    [rf(pl, base), sec(base + 0x1c), sec(base + 0x11c)]
}

/// How a clip-timed exit is decided without the `timers` region.
#[derive(Clone, Copy)]
pub(super) enum Fallback {
    /// Not at all: the exit never comes from the recording.
    None,
    /// Record N+1 plays another clip.
    ClipChanged,
    /// Record N+1 left this state.
    StateLeft(u32),
    /// Record N+1 is in this state.
    Became(u32),
}

// ---------------------------------------------------------------------------
// The arms
// ---------------------------------------------------------------------------

impl Sim<'_> {
    fn oracle(&self) -> Option<&super::state::RiderState> {
        self.world.oracle
    }

    fn setup(&self) -> &surface::WaveSetup {
        self.world.setup.expect("ride_step needs a setup")
    }

    /// `surface::solve`'s gate: the point is strictly inside the grid box.
    fn on_grid(&self, at: V) -> bool {
        let s = self.setup();
        let inside = |v: f32, lo: f32, hi: f32| v < hi && v > lo;
        inside(at[0], s.xlo, s.xhi) && inside(at[2], s.zlo, s.zhi)
    }

    fn flip(&self) -> bool {
        wave_word(&self.world.wave.raw, W_FLIP) & 0xff != 0
    }

    /// A marker record's point: record N+1's `wave2` when it is there (the
    /// wave ticks before the rider), else rebuilt from the shipped grid.
    pub(super) fn marker(&self, (idx, col, row): (usize, f32, f32)) -> V {
        if let Some(e) = self.world.wave.extra.as_deref() {
            let o = surface::wave2::MARKERS + 32 * idx;
            if e.len() >= o + 20 {
                return rv(e, o + 8);
            }
        }
        self.setup().marker_point(col, row, self.flip())
    }

    /// A word of the wave's `WAVEDATA.DAT` record (record N+1's `wave2`).
    fn wavedata(&self, off: usize) -> Option<f32> {
        let e = self.world.wave.extra.as_deref()?;
        let o = WAVE2_WAVEDATA + off;
        (e.len() >= o + 4).then(|| rf(e, o))
    }

    pub(super) fn clip(&self) -> i32 {
        self.pl
            .get(q::CLIP..q::CLIP + 2)
            .map_or(0, |s| i32::from(i16::from_le_bytes([s[0], s[1]])))
    }

    /// `FUN_004ccc70(id, blend, looped, 0, 0)` on channel 0, with each
    /// call site's own blend and looping (LIMITS.md 3.4, "The clip calls"):
    /// the controller restarted as [`Sim::set_clip`] builds it.
    fn play(&mut self, id: i32, blend: f32, looped: bool) {
        match u16::try_from(id) {
            Ok(c) => self.set_clip(c, blend, looped),
            Err(_) => note("unported:clip -1 played"),
        }
    }

    /// `FUN_004cd070`: the clip on channel 0 has ended. Record N's
    /// controller (the `timers` region holds it after the world update's
    /// advance, which is what this frame's player update reads), as the
    /// step carries it (`Sim::track`).
    pub(super) fn clip_finished(&self, fallback: Fallback) -> bool {
        if self.clip_set {
            return false;
        }
        if self.world.timers.is_some() || self.track.is_some() {
            return self.track.is_none_or(|tr| tr.finished());
        }
        let Some(o) = self.oracle() else {
            // No controller and no recording: the clip never ends.
            if !matches!(fallback, Fallback::None) {
                note("unported:clip end (no controller)");
            }
            return false;
        };
        let o_clip = o
            .raw_player
            .get(q::CLIP..q::CLIP + 2)
            .map_or(0, |s| i32::from(i16::from_le_bytes([s[0], s[1]])));
        match fallback {
            Fallback::None => false,
            Fallback::ClipChanged => {
                note("oracle:clip_finished");
                o_clip != self.clip() // ORACLE-FED: clip_finished
            }
            Fallback::StateLeft(st) => {
                note("oracle:clip_finished");
                o.state != st // ORACLE-FED: clip_finished
            }
            Fallback::Became(st) => {
                note("oracle:clip_finished");
                o.state == st // ORACLE-FED: clip_finished
            }
        }
    }

    /// The crash table row of `code`, from the setup's executable.
    fn crash_row(&self, code: u32) -> Option<CrashRow> {
        let t = self.setup().crash_table.as_ref()?;
        t.get(code as usize).map(CrashRow::from_words)
    }

    // -----------------------------------------------------------------------
    // Mode-2 handlers
    // -----------------------------------------------------------------------

    /// State `0x53` (`0x4d45a5`): bogged. No turn; the crash test decides
    /// (LIMITS.md 2.1).
    pub(super) fn bogged(&mut self) {
        if self.u(p::BASE_STATE) != 0x53 {
            self.play(6, CLIP_BLEND, true);
        }
        self.set_u(p::BASE_STATE, 0x53);
        // Clip 6's end crashes with code 9; the timer always comes first.
        if self.clip() == 6 && self.clip_finished(Fallback::None) {
            self.crash(9);
            return;
        }
        self.done = true;
    }

    /// The steer cache `FUN_004cd8a0`.
    fn steer_cache(&mut self) {
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        self.set_f(p::STEER_ABS, st.abs());
    }

    /// A lean set: maneuver, `lean_max_deg`, `turn_scale`.
    fn lean_set(&mut self, maneuver: u32, at: usize) {
        self.set_u(p::MANEUVER, maneuver);
        let (a, c) = (self.f(at), self.f(at + 4));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
    }

    /// The turn by the cached stick's sign.
    fn cached_turn(&mut self) {
        let dir = if self.f(p::STEER_CACHED) > 0.0 { 4 } else { 5 };
        let amount = self.f(p::STEER_ABS);
        self.turn(dir, amount, 4.5);
    }

    /// State `0x24` (`0x4d03e0`): the zone-exit recovery (LIMITS.md 2.2).
    pub(super) fn recovery(&mut self) {
        if self.u(p::BASE_STATE) != 0x24 {
            self.play(0x166, CLIP_BLEND, false);
        }
        wb(&mut self.pl, p::ZONE_EXIT, 0);
        self.set_u(p::BASE_STATE, 0x24);
        self.steer_cache();
        self.lean_set(0x14, q::SET14);
        self.cached_turn();
        if self.clip_finished(Fallback::StateLeft(0x24)) {
            self.set_u(p::STATE, 0x4a);
            self.set_u(p::BASE_STATE, 0x4a);
            self.set_u(p::MODE, 2);
            wb(&mut self.pl, q::P15B0, 1);
            // FUN_004db360 picks the riding clip (`0x4d04bb`).
            let c = self.stand_clip();
            self.set_clip(c, CLIP_BLEND, true);
        }
        self.done = true;
    }

    /// `0x4cfb0a..0x4cfb3d`, the mode-2 prologue after `FUN_004cf440`: the
    /// down, down tap (request `0x15`) turns a duck into `0x48` (DUCK.md
    /// 2.3; asm-only, no recording has a `0x48` record).
    pub(super) fn duck_tap(&mut self) {
        if rb(&self.pl, p::B15D8) == 0
            && rb(&self.pl, DUCK_TAP_PENDING) != 0
            && self.u(DUCK_TAP_REQUEST) == 0x15
            && self.state() == 0x47
        {
            self.c8ec0(0x15);
            wb(&mut self.pl, DUCK_TAP_PENDING, 0);
            self.set_u(p::STATE, 0x48);
        }
    }

    /// States `0x47` (`0x4d0d7c`): the duck dive (LIMITS.md 2.3, DUCK.md
    /// 2.2), and `0x48` (`0x4d0d10`, DUCK.md 2.3, asm-only): its entry
    /// clip, the score call, then the whole `0x47` arm.
    pub(super) fn duck(&mut self) {
        // Record N's body x (the body RK4 has not run): the render columns
        // the board update's ratio reads are built from it.
        DUCK_BODY_X.with(|c| c.set(Some(self.pos()[0])));
        if self.state() == 0x48 {
            if self.u(p::BASE_STATE) != 0x48 {
                // FUN_004ccc70(0xfd, 0.3, 1, 0, 0); the second channel's
                // 0x57 and the sound 0x2e are not modelled.
                self.play(0xfd, CLIP_BLEND, true);
            }
            // FUN_004f4570(3, h, 0) on the score object (the score lane's).
            self.score_hold();
        }
        // The tube test `0x4d0d83..0x4d0e4d`, shared with `0x48`, and
        // FUN_004da400 (tube.rs): done stays clear, the tube pass runs next.
        if self.tube_entry() {
            return;
        }
        self.lean_set(0x10, q::SET10);
        let me = self.state();
        if self.u(p::BASE_STATE) != me && me == 0x47 {
            self.play(0xfb, CLIP_BLEND, true);
        }
        self.set_u(p::BASE_STATE, me);
        if !(self.sy > DUCK_STICK) {
            self.set_u(p::STATE, 0x4a);
            self.done = true;
            return;
        }
        if self.sx != 0.0 {
            self.steer_cache();
            self.lean_set(0, p::M34);
            self.cached_turn();
        }
        self.done = true;
    }

    /// State `0x55` (`0x4d408d`). No instruction enters it in this build
    /// (LIMITS.md 2.4); ported for completeness.
    pub(super) fn respawned(&mut self) {
        if self.sx != 0.0 {
            self.steer_cache();
            self.lean_set(0, p::M34);
            self.cached_turn();
        }
        if self.u(p::BASE_STATE) != 0x55 {
            self.play(0xe, CLIP_BLEND, true);
        }
        self.set_u(p::BASE_STATE, 0x55);
        self.done = true;
    }

    // -----------------------------------------------------------------------
    // The crash
    // -----------------------------------------------------------------------

    /// `FUN_004b1830`: the crash code from the board's flat heading.
    pub(super) fn b1830_code(&self) -> u32 {
        let mut fz = self.node_rows[2];
        fz[1] = 0.0;
        let fz = normalize(fz);
        let a = dot(fz, rv(&self.pl, p::AXIS_A));
        let bz = -fz[2];
        let stance = rb(&self.pl, q::STANCE) != 0;
        let flag = self.beach.breaks_right;
        let (one, other) = if stance { (0xe, 0xd) } else { (0xd, 0xe) };
        if a >= 0.707 {
            if flag { one } else { other }
        } else if a <= -0.707 {
            if flag { other } else { one }
        } else if bz >= 0.707 {
            0xf
        } else {
            0x10
        }
    }

    /// `0x19d0..=0x19ec` := 0, eight dwords: `FUN_004b14e0` and the inline
    /// stores (`FUN_004b0520` ends at `[+0x19ec]`, `0x4b05ed`; the trick
    /// request's at `0x4d5574`, `0x4d5779`).
    pub(in crate::engine) fn zero_prop_hits(&mut self) {
        if let Some(s) = self.pl.get_mut(q::P19D0..q::P19F0) {
            s.fill(0);
        }
    }

    /// The board update's `0x4b2d95..0x4b2dd9` (LEVEL_BRANCHES.md 6.1):
    /// when not wiped and airborne, `FUN_004ac180` asks the level list
    /// which object the model's world translation (record N's: the node
    /// mirror runs later; [`super::ride::model_t`] of the rider node) is
    /// over, and `FUN_004cc580` notes it: the entry's `+0x19`
    /// set (unless it is list A's last id), then appended to list A. On a
    /// pier piece the game also starts sound `0x34` (not modelled). With
    /// no list lent (the record step) nothing is asked.
    pub(super) fn prop_over(&mut self) {
        if self.wiped() || !self.airborne() {
            return;
        }
        let at = super::ride::model_t(self.now_node, &self.now_rot);
        let Some((i, pier)) = super::objects::over_lent(at, super::objects::OVER_RADIUS) else {
            return;
        };
        let id = i as u32 + 1;
        let n = ru(&self.pl, q::LIST_A + q::LIST_COUNT);
        if n >= 1 && n <= q::LIST_ROOM && ru(&self.pl, q::LIST_A + 4 * (n as usize - 1)) == id {
            return;
        }
        super::objects::mark_hit_lent(i);
        if prop_list_add(&mut self.pl, q::LIST_A, id) && pier {
            note("unmodelled:pier sound 0x34");
        }
    }

    /// `FUN_004b0520(code)`: the crash. True when it launched (steer_mode
    /// 8): only then does the board update stop at the crash test.
    pub(super) fn crash(&mut self, code: u32) -> bool {
        self.crashed_now = true;
        self.set_u(p::CRASH_CODE, code);
        wb(&mut self.pl, p::WIPED, 1);
        self.set_f(p::WIPE_LIMIT, 50.0);
        // 0x4b06e6..0x4b0705 (single player): the session clock's
        // ten-second penalty, after the `0x20` test and the launch but on
        // both branches (CARRIED.md 4); nothing between reads the clock.
        super::takeoff::add_penalty(CRASH_PENALTY);
        // FUN_004c8f10 (TRICK.md 4.2): the trick request words.
        self.trick_clear();
        // The main query's record becomes the pelvis query's.
        let (a, n) = (p::RECORD, q::RECORD_LEN);
        if self.pl.len() >= q::RECORD_COPY + n && self.pl.len() >= a + n {
            let rec = self.pl[a..a + n].to_vec();
            self.pl[q::RECORD_COPY..q::RECORD_COPY + n].copy_from_slice(&rec);
        }
        self.zero_prop_hits();
        let Some(row) = self.crash_row(code) else {
            note("unported:crash table (no executable in the install)");
            self.set_u(p::STATE, 0x54);
            self.set_u(p::MODE, 3);
            return false;
        };
        self.pelvis_setup(code, &row);
        if row.flags1 & 0x20 != 0 {
            return false;
        }
        self.launch(&row)
    }

    /// `FUN_004d8db0`: the pelvis setup (LIMITS.md 3.1).
    fn pelvis_setup(&mut self, code: u32, row: &CrashRow) {
        wu(&mut self.pl, q::WIPE_CODE, code);
        let n = rv(&self.pl, p::NORMAL);
        wv(&mut self.pl, q::WIPE_NORMAL, n);
        // The pelvis bone's world position: see `pelvis` (`pelvis_bone`).
        let s = if rb(&self.pl, q::STANCE) != 0 {
            -1.0
        } else {
            1.0
        };
        let (x, z) = (self.node_rows[0], self.node_rows[2]);
        let f1 = row.flags1;
        let mut imp = [0.0f32; 3];
        if f1 & 1 != 0 {
            imp = row.impulse;
            if self.u(p::MODE_COPY) == 6 && rb(&self.pl, q::P45C) == 0 {
                imp[2] = 0.0;
                let mo = mul(self.momentum(), 0.4);
                wv(&mut self.bd, b::MOMENTUM, mo);
            }
        }
        let sz = mul(z, s);
        let term = if f1 & 2 != 0 && f1 & 4 != 0 {
            Some(normalize(add(sz, x)))
        } else if f1 & 0x40 != 0 && f1 & 4 != 0 {
            Some(normalize(sub(sz, x)))
        } else if f1 & 2 != 0 {
            Some(x)
        } else if f1 & 4 != 0 {
            Some(sz)
        } else {
            None
        };
        if let Some(t) = term {
            imp = add(imp, mul(t, row.k1));
        }
        if f1 & 8 != 0 {
            imp = add(imp, mul(normalize(self.momentum()), row.k1));
        }
        let mut pv = if f1 & 0x10 != 0 {
            add(self.momentum(), imp)
        } else {
            imp
        };
        pv[1] = imp[1];
        let d = dot(pv, n);
        if d <= LEAST_NORMAL {
            pv = add(sub(pv, mul(n, d)), mul(n, LEAST_NORMAL));
        }
        wv(&mut self.pl, q::PELVIS_VELOCITY, pv);
        self.set_u(p::STATE, 0x54);
        self.set_u(p::MODE, 3);
        for (i, c) in row.clips.iter().enumerate() {
            wu(&mut self.pl, q::WIPE_CLIPS + 4 * i, *c as u32);
        }
        wf(&mut self.pl, q::SETTLE_TIME, 0.3);
        wf(&mut self.pl, q::SETTLE_CLOCK, 0.0);
        wu(
            &mut self.pl,
            q::WIPE_PHASE,
            if f1 & 0x20 != 0 { 1 } else { 0 },
        );
        let zone = self.zone();
        wu(&mut self.pl, q::WIPE_ZONE, zone);
        wb(&mut self.pl, q::PELVIS_IN_AIR, 1);
        wb(&mut self.pl, q::PELVIS_WARM, 0);
        let w = rv(&self.pl, p::WATER_VELOCITY);
        wv(&mut self.pl, q::WIPE_WATER, w);
        // The pelvis point: the bone (`0x4d6c55`).
        let tp = self.bone_point();
        wv(&mut self.pl, q::PELVIS_POINT, tp);
    }

    /// The pelvis bone's world position for the crash (`0x4d6c55`) and the
    /// phase-1 capture (`0x4d6bd2`): posed, else record N+1's pelvis point.
    fn bone_point(&mut self) -> V {
        match (self.pelvis_bone(), self.oracle()) {
            (Some(bone), _) => bone,
            (None, Some(o)) => {
                note("oracle:pelvis_bone");
                // A crash in the board update does not run the pelvis this
                // frame, so record N+1 holds the bone position itself; after
                // a prologue crash (or the phase-1 capture, in the mode-3
                // handler) it holds it moved by one step. `pelvis` takes the
                // step back off when it runs.
                let otp = rv(&o.raw_player, q::PELVIS_POINT); // ORACLE-FED: pelvis_bone
                self.bone_oracle = true;
                otp
            }
            (None, None) => {
                note("unported:pelvis bone (no pose; the rider node stands in)");
                self.now_node
            }
        }
    }

    /// `FUN_004b07c0`: the launch (LIMITS.md 3.1). False, with nothing
    /// changed, for the rows whose `wipe_clip_7` is -1.
    fn launch(&mut self, row: &CrashRow) -> bool {
        if row.clips[7] == -1 {
            return false;
        }
        let m = self.mass();
        let f2 = row.flags2;
        let mut v = if f2 & 1 != 0 { row.launch } else { [0.0; 3] };
        if f2 & 2 != 0 {
            v = add(v, mul(self.node_rows[2], row.k2));
        } else if f2 & 4 != 0 {
            v = add(v, mul(self.node_rows[0], row.k2));
        } else if f2 & 8 != 0 {
            v = add(v, mul(normalize(self.momentum()), row.k2));
        }
        let mut mo = if f2 & 0x10 != 0 {
            add(self.momentum(), mul(v, m))
        } else {
            mul(v, m)
        };
        if mo[1] < 0.0 {
            mo[1] = v[1] * m;
        }
        let n = rv(&self.pl, p::NORMAL);
        let d = dot(n, mo);
        if d <= LEAST_NORMAL * m {
            mo = add(sub(mo, mul(n, d)), mul(n, LEAST_NORMAL * m));
        }
        wv(&mut self.bd, b::MOMENTUM, mo);
        wb(&mut self.pl, p::AIRBORNE, 1);
        self.set_u(p::STEER_MODE, 8);
        true
    }

    // -----------------------------------------------------------------------
    // Mode 3
    // -----------------------------------------------------------------------

    /// `FUN_004b04f0`: the wipe-out's end.
    fn wipe_done(&mut self) {
        self.set_f(p::WIPE_LIMIT, 0.0);
        self.set_u(p::STEER_MODE, 0);
    }

    fn wipe_clip(&self, i: usize) -> i32 {
        ru(&self.pl, q::WIPE_CLIPS + 4 * i) as i32
    }

    /// `FUN_004d6ae0`: the mode-3 handler, the clip chain (LIMITS.md 3.4).
    pub(super) fn wiped_handler(&mut self) {
        self.set_f(p::SM_CLOCK, 0.0);
        wb(&mut self.pl, q::P15B0, 0);
        self.set_u(p::STATE, 0x54);
        let mode = self.mode();
        self.set_u(p::MODE_COPY, mode);
        wb(&mut self.pl, p::SM_DONE, 1);
        let phase = self.u(q::WIPE_PHASE);
        if self.u(p::BASE_STATE) != 0x54 {
            let c = if phase == 4 {
                self.wipe_clip(4)
            } else {
                self.wipe_clip(0)
            };
            self.play(c, CLIP_BLEND, false);
        }
        self.set_u(p::BASE_STATE, 0x54);
        self.done = true;
        if !self.clip_finished(Fallback::ClipChanged) {
            return;
        }
        let clip = self.clip();
        let tp_y = self.f(q::PELVIS_POINT + 4);
        if clip == self.wipe_clip(0) {
            if phase == 1 {
                // The phase-1 capture (`0x4d6bb0..0x4d6c8f`, code 0xb
                // only): the wipe zone, water velocity and normal from the
                // main query's outputs, the pelvis point from the bone,
                // then the launch FUN_004b07c0. The pelvis velocity is the
                // crash's (FUN_004d8db0).
                let zone = self.zone();
                wu(&mut self.pl, q::WIPE_ZONE, zone);
                let w = rv(&self.pl, p::WATER_VELOCITY);
                wv(&mut self.pl, q::WIPE_WATER, w);
                let n = rv(&self.pl, p::NORMAL);
                wv(&mut self.pl, q::WIPE_NORMAL, n);
                let tp = self.bone_point();
                wv(&mut self.pl, q::PELVIS_POINT, tp);
                let code = self.u(q::WIPE_CODE);
                match self.crash_row(code) {
                    Some(row) => {
                        self.launch(&row);
                    }
                    None => note("unported:crash table (no executable in the install)"),
                }
            }
            let c = self.wipe_clip(1);
            self.play(c, CLIP_BLEND, true);
            self.set_u(q::WIPE_PHASE, 2);
        } else if clip == self.wipe_clip(2) {
            self.set_f(q::PELVIS_FLOOR, tp_y);
            if self.wipe_clip(3) != -1 {
                let c = self.wipe_clip(3);
                self.play(c, CLIP_BLEND, false);
            } else {
                let c = self.wipe_clip(4);
                self.play(c, CLIP_BLEND, false);
                self.set_u(q::WIPE_PHASE, 4);
            }
        } else if clip == self.wipe_clip(3) {
            self.set_f(q::PELVIS_FLOOR, tp_y);
            let c = self.wipe_clip(4);
            self.play(c, CLIP_BLEND, false);
            self.set_u(q::WIPE_PHASE, 4);
        } else if clip == self.wipe_clip(4) {
            let c = self.wipe_clip(5);
            self.play(c, CLIP_BLEND, false);
            self.set_u(q::WIPE_PHASE, 5);
        } else if clip == self.wipe_clip(5) {
            self.wipe_done();
            let next = if self.wipe_clip(5) == 0x142 {
                wu(&mut self.pl, q::P18D4, 0x144);
                wu(&mut self.pl, q::P18D8, 0x60);
                0x143
            } else {
                wu(&mut self.pl, q::P18D4, 0x147);
                wu(&mut self.pl, q::P18D8, 0x5f);
                0x146
            };
            self.play(next, CLIP_BLEND, true);
        }
    }

    // -----------------------------------------------------------------------
    // The board update's limits arms
    // -----------------------------------------------------------------------

    /// `0x4b3cdc..0x4b3f93`: the `0x47` (and `0x48`) momentum, replacing
    /// the force integration (LIMITS.md 2.3). `local` is this frame's
    /// placement point.
    pub(super) fn duck_momentum(&mut self, local: V) -> V {
        let h = self.h;
        let m = self.mass();
        let v = mul(self.momentum(), 1.0 / m);
        let mut vx = v[0];
        let zx = self.node_rows[2][0];
        if zx > 0.25 {
            vx -= 12.0 * h;
        } else if zx < -0.25 {
            vx += 12.0 * h;
        }
        let cap = if self.state() == 0x48 { 30.0 } else { 10.0 };
        vx = vx.clamp(-cap, cap);
        // WAVEDATA `+0x1d0`, `+0x1dc`: static, the shipped record's slots
        // 0x74 and 0x77 (equal to `wave2 +0x68dc` in every record, DUCK.md 0).
        let shipped = |slot: usize| self.setup().wavedata.as_ref().and_then(|w| w.float(slot));
        let words = (
            shipped(0x74).or_else(|| self.wavedata(0x1d0)),
            shipped(0x77).or_else(|| self.wavedata(0x1dc)),
        );
        let (Some(a), Some(c)) = words else {
            note("unported:0x47 momentum without WAVEDATA");
            return self.momentum();
        };
        let [xlo, xhi, _, _] = self.box_;
        let fr = (local[0] - xlo) / (xhi - xlo);
        let dz = ((1.0 - fr) * a + fr * c - local[2]).min(1.9);
        let x = self.node_t[0];
        let m11 = self.marker(M_DUCK)[0];
        let flag = self.beach.breaks_right;
        let vz = if (x < m11 && flag) || (x > m11 && !flag) {
            let r = self.duck_ratio(x);
            3.0 * dz * (1.0 - r)
        } else {
            6.0 * dz
        };
        mul([vx, v[1], vz], m)
    }

    /// `clamp(FUN_004d9ad0(0, 0, 1e6), 0, 0.8)` at the board x `x` (record
    /// N's node), from the break-segment table (DUCK.md 0, [`duck`]): the
    /// ends the draw after record N wrote, the counts tick N+1 computed
    /// (this step's wave). No record N+1 read.
    fn duck_ratio(&self, x: f32) -> f32 {
        let setup = self.setup();
        let prev = self.world.prev_wave.unwrap_or(self.world.wave);
        if self.world.prev_wave.is_none() {
            note("unported:0x47 table without record N's wave");
        }
        let body_x = DUCK_BODY_X.with(|c| c.take()).unwrap_or_else(|| {
            note("unported:0x47 body x after the RK4");
            self.pos()[0]
        });
        // Play keeps the table across frames; a recording rebuilds it from
        // record N alone.
        let play = self.oracle().is_none();
        let carried = if play { PLAY_TABLE.with(|c| c.get()) } else { None };
        let (t, late) = duck::step_table(setup, prev, self.world.wave, body_x, carried.as_ref());
        if late {
            // No `wave2` in record N: tick N+1's columns stand in for record
            // N's (one tick late, DUCK.md 0).
            note("duck:columns one tick late");
        }
        let (r, missing) = t.ratio(x, duck::ratio_span(setup));
        if missing {
            note("unported:0x47 break-segment end never drawn");
        }
        if t.lists.iter().any(|l| l.overflow) {
            note("unported:break segments past two");
        }
        if play {
            let d = duck::drawn_after(setup, &t, self.world.wave, body_x, prev);
            PLAY_TABLE.with(|c| c.set(Some(d)));
        }
        LAST_RATIO.with(|c| c.set(Some(r)));
        r
    }

    /// `FUN_004b58f0`: the wipe-out flight, steer_mode 8 (LIMITS.md 3.2).
    pub(super) fn flight(&mut self) {
        let h = self.h;
        let m = self.mass();
        let pos = self.pos();
        let air = self.airborne();
        let ok = rb(&self.pl, p::OK) != 0;
        let (solved, vn, zone) = match self.src {
            Source::Port(setup, g) => {
                let req = Request {
                    point: pos,
                    warm: !air && ok,
                    on_water: !air,
                    verify: !air && ok,
                    // `[0x684554]`, `[0x684558]`.
                    d1: 1.0,
                    d2: 2.0,
                    prev: Some(WarmStart::from_record(
                        setup,
                        &read_record(&self.pl, p::RECORD),
                    )),
                    iter_cap: self.iter_cap(),
                };
                let s = surface::solve(setup, &g, &req);
                note("query:port");
                wb(&mut self.pl, p::OK, u8::from(s.ok));
                wv(&mut self.pl, p::WATER_VELOCITY, s.hit.water_velocity);
                self.set_u(p::ZONE, s.hit.zone);
                if s.on_grid {
                    write_record(&mut self.pl, p::RECORD, &s);
                }
                (s.point, Some(s.hit.normal), s.hit.zone)
            }
            Source::Oracle(o) => {
                note("oracle:flight_query");
                let op = &o.raw_player;
                let solved = record_point(op, p::RECORD); // ORACLE-FED: flight_query
                let zone = ru(op, p::ZONE); // ORACLE-FED: flight_query
                let w = rv(op, p::WATER_VELOCITY); // ORACLE-FED: flight_query
                let okb = rb(op, p::OK); // ORACLE-FED: flight_query
                wb(&mut self.pl, p::OK, okb);
                wv(&mut self.pl, p::WATER_VELOCITY, w);
                self.set_u(p::ZONE, zone);
                let n = p::RECORD;
                if let (Some(src), true) = (op.get(n..n + 0x21c), self.pl.len() >= n + 0x21c) {
                    let src = src.to_vec();
                    self.pl[n..n + 0x21c].copy_from_slice(&src);
                }
                (solved, None, zone)
            }
        };
        wb(&mut self.pl, p::OK2, 0);
        let mut mo = self.momentum();
        mo[1] -= h * FLIGHT_G * m;
        let mut hgt = pos[1] - solved[1];
        if matches!(zone, 1 | 8) {
            wb(&mut self.pl, p::OK, 0);
            hgt = 2.0;
        }
        let m30 = self.marker(M_FLOOR);
        let dd = pos[1] - m30[1];
        let mut new_pos = pos;
        if mo[1] <= 0.0 {
            // The normal tests need the query's normal; without it (oracle
            // mode) they are taken to pass, as the checks do.
            let normal_ok = vn.is_none_or(|n| n[1] > 0.0 && dot(n, mo) < 0.0);
            let on_water = hgt < 0.0 && normal_ok && zone != 1;
            if on_water || dd < 0.0 {
                let bounce = dd > 0.0 && zone == 7 && dot(mo, mo) > 0.5;
                match (bounce, vn) {
                    (true, Some(n)) => {
                        note("check:flight bounce");
                        mo = sub(mo, mul(n, BOUNCE * dot(n, mo)));
                        new_pos = solved;
                    }
                    (true, None) => note("unported:flight bounce (normal not recorded)"),
                    _ => {
                        self.set_u(p::STEER_MODE, 0);
                        wb(&mut self.pl, p::AIRBORNE, 0);
                        new_pos = solved;
                        if hgt > 0.0 {
                            new_pos[1] = m30[1];
                        }
                    }
                }
            }
        }
        wv(&mut self.bd, b::MOMENTUM, mo);
        wv(&mut self.bd, b::POSITION, new_pos);
        // The lean relaxes; the board node takes the body rows turned by it
        // and the body position.
        let lean = self.f(p::LEAN);
        let lean = (-lean * self.f(p::LEAN_RATE)) * h + lean;
        self.set_f(p::LEAN, lean);
        // 0x4b5cfe: the node takes the rows before the settle (0x4b5d27,
        // CARRIED.md 1.3).
        self.node_from_body();
        self.node_t = new_pos;
        self.flight_settle(false);
    }

    /// `FUN_004d5bc0(up, h, which)`: the orientation settle (LIMITS.md 3.6).
    /// The settle clock `0x1960` runs up to `0x1964` (restarted at `h` when
    /// the target normal turned more than 7.5 degrees from `0x1838`); the
    /// rows turn from `r` toward the basis `[t x f', t, f']`, where `t` is
    /// the world up (`up`) or the main query's normal `0xd60`, and `f'` is
    /// `r`'s third row with its part along `t` removed, by the quaternion
    /// slerp at `clock / 0x1964`.
    pub(super) fn settle(&mut self, up: bool, r: [V; 3]) -> [V; 3] {
        let h = self.h;
        let mut clock = self.f(q::SETTLE_CLOCK) + h;
        let time = self.f(q::SETTLE_TIME);
        if clock >= time {
            clock = time;
        }
        let t = if up {
            UP
        } else {
            normalize(rv(&self.pl, p::NORMAL))
        };
        // `0x4d5d4c..`: the binary's sum orders.
        let f = r[2];
        let d = (f[0] * t[0] + t[1] * f[1]) + t[2] * f[2];
        let fp = normalize(sub(f, mul(t, d)));
        if !up {
            let c = rv(&self.pl, p::SOLVED_COPY_PREV);
            let d = (t[0] * c[0] + t[1] * c[1]) + t[2] * c[2];
            if d < SETTLE_TURN {
                clock = h;
            }
        }
        self.set_f(q::SETTLE_CLOCK, clock);
        let target = [cross(t, fp), t, fp];
        let u = if time > 0.0 { clock / time } else { 1.0 };
        quat_rows(slerp(rows_quat(r), rows_quat(target), u))
    }

    /// `FUN_004d5bc0(up, h, [0x669f48])` (`which` = 1): the settle on the
    /// body rows, written back to the body. Its callers: the wipe-out
    /// flight `0x4b5d27` (`up` = 0), the duck dive `0x4ce7cf`, mode 6
    /// `0x4d56eb` (`up` = 1), and state `0x57`'s arm `0x4d0ce0` (`up` = 1,
    /// `which` = 5: [`Sim::settle_into_node`]). CARRIED.md 1.
    pub(super) fn flight_settle(&mut self, up: bool) {
        let rows = self.settle(up, self.rows());
        self.set_rows(rows);
    }

    /// `FUN_004d5bc0(1, h, 1 | 4)` (`0x4d0ce0`, state `0x57`): the settle
    /// toward world up on the body rows, then bit 4's copy of the body
    /// matrix into the board node `[P+0xe18]` (`FUN_0048f4b0`, `0x4d5fd9`).
    /// The board update after it reads the node's up row (LEFTOVER.md 3.2
    /// item 4: without the copy the `0x57` speed p95 is 1e-2, not 4e-7).
    pub(super) fn settle_into_node(&mut self) {
        self.flight_settle(true);
        self.node_rows = self.rows();
    }

    /// `FUN_004b0110` and `FUN_004cbf80`: the respawn (LIMITS.md 4.1).
    pub(super) fn respawn(&mut self) {
        self.set_u(p::ZONE, 4);
        let m = self.marker(M_RESPAWN);
        let setup = self.setup();
        let (f10, f14) = match (self.wavedata(0x10), self.wavedata(0x14)) {
            (Some(a), Some(c)) => (a, c),
            _ => (setup.speeds[0], setup.speeds[1]),
        };
        let (xlo, xhi, zlo, zhi) = (setup.xlo, setup.xhi, setup.zlo, setup.zhi);
        let flag = self.beach.breaks_right;
        let mut at = add(m, [-3.5 * (if flag { f10 } else { -f10 }), 0.0, 3.5 * f14]);
        at[0] += if flag { -5.0 } else { 5.0 };
        at[0] = at[0].max(xlo + 5.0).min(xhi - 5.0);
        at[2] = at[2].max(zlo + 5.0).min(zhi - 5.0);
        wv(&mut self.bd, b::POSITION, at);
        wv(&mut self.bd, b::MOMENTUM, [0.0; 3]);
        // The body's velocity and step length read 0 in every respawn
        // record (146 of 146 in the query and takeoff files), though
        // FUN_004b0110 writes neither: the body step of `FUN_004cbf80`'s
        // h = 0 player update does, from the zeroed momentum (TAKEOFF.md
        // 3.5).
        wv(&mut self.bd, b::VELOCITY, [0.0; 3]);
        wf(&mut self.bd, b::STEP, 0.0);
        // `Ry(pi)` applied to the matrix at `0x6e6668` (.bss, not read;
        // taken as the identity), unless base_state is 7: `0x4b01e4` jumps
        // past the block, so the duck dive's wave call keeps the body's
        // rows (CARRIED.md 3).
        let r = if self.u(p::BASE_STATE) == 7 {
            self.rows()
        } else {
            [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]
        };
        self.set_rows(r);
        // FUN_004cbf10.
        self.set_u(p::BASE_STATE, 0);
        if !matches!(self.state(), 4 | 5) {
            self.set_u(p::MODE, 4);
            self.set_u(p::MODE_COPY, 0);
            self.set_u(p::STATE, if self.wiped() { 4 } else { 5 });
        }
        // The node from the body, no offset.
        self.node_rows = r;
        self.node_t = at;
        for o in [p::BACKWARD_TIMER, p::WIPE_TIMER, p::RESPAWN_CLOCK] {
            self.set_f(o, 0.0);
        }
        self.set_f(p::LEAN_INTEGRAL, 1.0);
        for o in [
            p::ZONE_EXIT,
            p::TUBE_REFUSED,
            p::AIRBORNE,
            p::AIRBORNE_PREV,
            p::OK2,
            p::OK,
            q::OK3,
            p::BREAK_ACTIVE,
            q::P462,
            p::WIPED,
        ] {
            wb(&mut self.pl, o, 0);
        }
        self.set_u(p::FALLBACK, u32::MAX);
        self.set_f(p::STEER_AMOUNT, 0.0);
        self.set_u(p::STEER_MODE, 0);
        self.set_f(p::LEAN, 0.0);
        self.set_f(p::LEAN_RATE, 0.0);
        // FUN_004cbf80.
        wv(&mut self.pl, p::SOLVED_COPY, UP);
        wv(&mut self.pl, p::SOLVED_COPY_PREV, UP);
        for o in q::PELVIS_IN_AIR..q::PELVIS_IN_AIR + 3 {
            wb(&mut self.pl, o, 1);
        }
        if self.u(q::P18D4) == 0 {
            wu(&mut self.pl, q::P18D4, 0x144);
            wu(&mut self.pl, q::P18D8, 0x60);
        }
        // The label, always, before the h = 0 update (`0x4cc0a4`,
        // `0x4cc0cd`; SESSION_START.md section 1): the state entry below
        // overwrites it (state 5: clip `0xff`), or sets the same clip
        // (state 4: `0x18d4`, `0x144`).
        if let Some(s) = self.pl.get_mut(q::CLIP..q::CLIP + 2) {
            s.copy_from_slice(&0x144u16.to_le_bytes());
        }
        if let Some(s) = self.pl.get_mut(q::CLIP2..q::CLIP2 + 2) {
            s.copy_from_slice(&0x60u16.to_le_bytes());
        }
        // Its player update with h = 0 (`0x4cc12b`) runs the state machine:
        // the state-4 entry starts the get-up clip held in `0x18d4` (blend
        // 0) and sets `0x30 := 4` (TAKEOFF.md 3.5). Its body step and board
        // update with h = 0 leave nothing that the frame's own board update
        // does not redo. The wave restart `FUN_005bdfd0(1)` runs
        // `FUN_004b0110` and `FUN_004cbf80` again: the same point, the same
        // entry.
        if self.mode() == 4 {
            let (h, done) = (self.h, self.done);
            self.h = 0.0;
            self.prone();
            self.h = h;
            self.done = done;
        }
        // 0x4cc1c8, the tail of FUN_004cbf80 (TRICK.md 4.1, 4.2): the
        // trick matcher's flush and FUN_004c8f10.
        self.trick_flush();
        self.trick_clear();
        self.set_u(q::WIPE_PHASE, 0);
        self.set_f(q::P1D8, 0.001);
        self.set_f(p::SM_CLOCK, 0.0);
        self.set_f(q::P208, 0.0);
        // FUN_005bdfd0(1) restarts the wave: record N+1's wave globals and
        // setup already show the new one.
    }

    /// The `BIP01 PELVIS` bone's world position as this frame reads it
    /// (`FUN_0056f750`, the node's world matrix `+0x30`, `0x4d8216`): the
    /// skeleton the world update posed after frame N, at record N's rider
    /// node, with record N's clip at record N's controller time (LIMITS.md
    /// 3.5, "The pelvis bone"; WIPEBODY.md 2). See [`pelvis_bone_of`].
    pub(super) fn pelvis_bone(&self) -> Option<V> {
        let tr = self.track_start?;
        let poses = self.world.setup?.clip_pelvis.as_ref()?;
        let wipe01 = [self.wipe_clip(0), self.wipe_clip(1)];
        pose_bone(poses, self.now_node, self.now_rot, self.clip_start, &tr, wipe01)
    }

    /// `FUN_004d7430`: the pelvis height offset, from the first animation
    /// channel (9 down to 0) that plays (time < end, or looped with laps
    /// left; a blend's hold does not count) and has a positive `+0x6c`:
    /// `+0x6c` plus the clip's root node y at the controller's time
    /// (`FUN_0040c910`, `0x4d74e7`; WIPEBODY.md 3.2), else 0. Only channel 0
    /// is recorded. Without a controller it is read from record N+1 as its
    /// pelvis height over `solved_y`, this step's solved height (`None`:
    /// 0).
    fn anim_offset(&self, solved_y: Option<f32>) -> f32 {
        // The controller this step carries: record N's, or the one a clip
        // set in this step built.
        if let Some(t) = self.track {
            if !(t.playing() && t.root > 0.0) {
                return 0.0;
            }
            let id = self.clip() as u16;
            return t.root + self.clip_root_y(id, pose_time(t.time, t.end, t.flags & 4 != 0));
        }
        if let Some(o) = self.oracle() {
            note("oracle:anim_offset");
            let op = &o.raw_player;
            // The solved height, not record N+1's copy of the query
            // record: off the grid the query leaves the record alone.
            let Some(y) = solved_y else {
                return 0.0;
            };
            // ORACLE-FED: anim_offset (no `timers` region)
            return rf(op, q::PELVIS_POINT + 4) - y;
        }
        0.0
    }

    /// Clip `id`'s root node y at pose time `t`: 0 for a root at the
    /// identity, or when the clip is not in the data.
    fn clip_root_y(&self, id: u16, t: f32) -> f32 {
        let s = self.world.setup.and_then(|s| s.clip_pelvis.as_ref());
        s.and_then(|m| m.get(&id)?.root_y_at(t)).unwrap_or(0.0)
    }

    /// `FUN_004c8f40` (wipe phase 1, `0x4d85dc`; also the riding frames'
    /// `FUN_004d7500`): the rider node from the board node. The board node's
    /// world y goes to `P+0x15e0`; its change accumulates in `P+0x15e4`,
    /// which decays by `h/2` (`0x62e3b4`), drops to 0 under 0.01
    /// (`0x62e2cc`) and is clamped to 0.1 (`0x669f64`); it is cleared first
    /// when `P+0x15b0` is 0 and the byte `0x669f20` is set (1 in the image;
    /// the mode-3 handler clears `0x15b0` every frame). Then the rider node
    /// := the matrix `0x6e6668` with translation `(0, FUN_004d7430(), 0)`,
    /// times the board node's world matrix (`FUN_00599f50`, `0x4c90be`):
    /// rows `[-z, y, x]` of the board and translation `board + lift * y`.
    /// That is the riding node of `ride.rs` (its FITTED `RIDER_NODE_UP` is
    /// the riding clips' `+0x6c`), with the lift computed.
    ///
    /// Returns the node as the snapshot records it (with
    /// [`Sim::root_motion`]), or `None` without a controller (no `timers`
    /// region and no clip set in this step: the lift is not known).
    pub(super) fn board_to_rider_node(&mut self) -> Option<(V, [V; 3])> {
        let h = self.h;
        if rb(&self.pl, q::P15B0) == 0 && WIPE_15E4_CLEAR {
            self.set_f(q::P15E4, 0.0);
        }
        self.node_from_body();
        let y = self.node_t[1];
        let mut e = y - self.f(q::P15E0) + self.f(q::P15E4);
        self.set_f(q::P15E0, y);
        if e.abs() < 0.01 {
            e = 0.0;
        } else if e > 0.0 {
            e -= h * 0.5;
        } else {
            e += h * 0.5;
        }
        self.set_f(q::P15E4, e.clamp(-0.1, 0.1));
        self.track?;
        let lift = self.anim_offset(None);
        let r = self.node_rows;
        let rows = [mul(r[2], -1.0), r[1], r[0]];
        let t = add(self.node_t, mul(r[1], lift));
        Some((add(t, self.root_motion(rows)), rows))
    }

    /// The root motion the recorded rider node carries: for a clip whose
    /// root node translates, the node holds `R (root(t1) - root(t0))`
    /// beyond what the player update set, with `t0`, `t1` the channel-0
    /// pose times before and after the world update's advance and `R` the
    /// node's rows. Measured: clip `0x15a`'s water entry (plan8_camera_seb,
    /// 4 wipe-outs, 2 frames each: `-0.31 r1` to 1e-4) and clip `0x161` in
    /// wipe phase 1 (takeoff_sebastian_1). The pose blend does not scale
    /// it. Zero for a root at the identity, or without a controller.
    pub(super) fn root_motion(&self, rows: [V; 3]) -> V {
        let Some(t0) = self.track else {
            return [0.0; 3];
        };
        let mut t1 = t0;
        t1.advance(self.h);
        let id = self.clip() as u16;
        let s = self.world.setup.and_then(|s| s.clip_pelvis.as_ref());
        let Some(pose) = s.and_then(|m| m.get(&id)) else {
            return [0.0; 3];
        };
        let at = |t: &Track| pose.root_y_at(pose_time(t.time, t.end, t.flags & 4 != 0));
        let (Some(a), Some(b)) = (at(&t0), at(&t1)) else {
            return [0.0; 3];
        };
        // The root's y only: `ClipPose` exposes no other component (x and
        // z are taken as still). Measured enough: the node to 2e-6 on the
        // recorded root-moving clips (LIMITS.md 3.5).
        mul(rows[1], b - a)
    }

    /// `FUN_004d7f70`: the pelvis point, the rider node's translation while
    /// wiped (LIMITS.md 3.5).
    pub(super) fn pelvis(&mut self) {
        let h = self.h;
        let phase = self.u(q::WIPE_PHASE);
        let ph02 = matches!(phase, 0 | 2);
        let mut tv = rv(&self.pl, q::PELVIS_VELOCITY);
        let mut tp = rv(&self.pl, q::PELVIS_POINT);
        match phase {
            0 | 2 => {
                tv = sub(tv, mul(UP, h * PELVIS_G));
                if self.bone_oracle {
                    // Record N+1's point less this frame's step.
                    tp = sub(tp, mul(tv, h));
                }
                tp = add(tp, mul(tv, h));
            }
            1 => {
                // Without a controller the lift is unknown: record N's node.
                self.rider_node = self.board_to_rider_node();
                self.node_kept = self.rider_node.is_none();
                return;
            }
            3 => {
                let n = rv(&self.pl, q::WIPE_NORMAL);
                let w = rv(&self.pl, q::WIPE_WATER);
                let a = dot(UP, n);
                let sink = mul(sub(UP, mul(n, a)), -PELVIS_SINK);
                let pull = mul(sub(w, tv), PELVIS_DRAG);
                tv = add(tv, mul(add(pull, sink), h));
                tv = sub(tv, mul(n, dot(tv, n)));
                tp = add(tp, mul(tv, h));
            }
            4 | 5 => {
                let mut w = rv(&self.pl, q::WIPE_WATER);
                w[1] = 0.0;
                wv(&mut self.pl, q::WIPE_WATER, w);
                tv = add(tv, mul(mul(mul(sub(w, tv), PELVIS_DRAG), 3.0), h));
                tp = add(tp, mul(tv, h));
            }
            _ => {}
        }
        self.pelvis_ran = true;
        wv(&mut self.pl, q::PELVIS_VELOCITY, tv);
        wv(&mut self.pl, q::PELVIS_POINT, tp);
        let wn = rv(&self.pl, q::WIPE_NORMAL);
        wv(&mut self.pl, p::SOLVED_COPY_PREV, wn);

        // The query at the pelvis point, on its own record.
        let warm = rb(&self.pl, q::PELVIS_WARM) != 0;
        let (d1, d2) = if warm {
            let last = record_point(&self.pl, q::RECORD_COPY);
            let d = sub(tp, last);
            let l = (d[2] * d[2] + d[1] * d[1] + d[0] * d[0]).sqrt() + 1.0;
            (l, l)
        } else {
            (1.0, 0.0)
        };
        let wzone = self.u(q::WIPE_ZONE);
        // Arg 5: the row window between markers 0x31 and 0x32.
        let window = (ph02 && matches!(wzone, 9 | 1)).then_some(ROW_WINDOW);
        let (solved, normal, zone, water) = match self.src {
            Source::Port(setup, g) => {
                let req = Request {
                    point: tp,
                    warm,
                    on_water: false,
                    verify: !ph02,
                    d1,
                    d2,
                    prev: Some(WarmStart::from_record(
                        setup,
                        &read_record(&self.pl, q::RECORD_COPY),
                    )),
                    iter_cap: self.iter_cap(),
                };
                let s = surface::solve_in(setup, &g, &req, window);
                if s.on_grid {
                    write_record(&mut self.pl, q::RECORD_COPY, &s);
                }
                (s.point, s.hit.normal, s.hit.zone, s.hit.water_velocity)
            }
            Source::Oracle(o) if !self.on_grid(tp) => {
                // The solve's gate (`surface::solve`): off the grid the
                // query writes no record, so record N+1's copy is stale;
                // the point is `(x, 0, z)`. Only the solved point is taken
                // from the gate: the normal, zone and water velocity the
                // query writes into the player are still record N+1's.
                note("oracle:pelvis_query");
                let op = &o.raw_player;
                let n = rv(op, q::WIPE_NORMAL); // ORACLE-FED: pelvis_query
                let z = ru(op, q::WIPE_ZONE); // ORACLE-FED: pelvis_query
                let w = rv(op, q::WIPE_WATER); // ORACLE-FED: pelvis_query
                ([tp[0], 0.0, tp[2]], n, z, w)
            }
            Source::Oracle(o) => {
                note("oracle:pelvis_query");
                let op = &o.raw_player;
                let solved = record_point(op, q::RECORD_COPY); // ORACLE-FED: pelvis_query
                let n = rv(op, q::WIPE_NORMAL); // ORACLE-FED: pelvis_query
                let z = ru(op, q::WIPE_ZONE); // ORACLE-FED: pelvis_query
                let w = rv(op, q::WIPE_WATER); // ORACLE-FED: pelvis_query
                let rc = q::RECORD_COPY;
                if let (Some(src), true) = (op.get(rc..rc + 0x21c), self.pl.len() >= rc + 0x21c) {
                    let src = src.to_vec();
                    self.pl[rc..rc + 0x21c].copy_from_slice(&src);
                }
                (solved, n, z, w)
            }
        };
        wv(&mut self.pl, q::WIPE_NORMAL, normal);
        wu(&mut self.pl, q::WIPE_ZONE, zone);
        wv(&mut self.pl, q::WIPE_WATER, water);
        wb(&mut self.pl, q::PELVIS_WARM, 1);
        let mut block = solved;
        // The pelvis bone's height (`0x4d822a`), posed as at frame N.
        let bone = self.pelvis_bone();
        let bone_y = bone.map_or(self.now_node[1], |b| b[1]);
        let mut hgt = -(solved[1] - bone_y);
        let m30 = self.marker(M_FLOOR);
        let dd = bone_y - m30[1];
        if matches!(zone, 1 | 8) || (self.u(q::WIPE_CODE) == 0xd && zone == 7) {
            hgt = 2.0;
            wb(&mut self.pl, q::PELVIS_WARM, 0);
        }
        if rb(&self.pl, q::PELVIS_IN_AIR) != 0 && tv[1] < 0.0 {
            let n = normal;
            let computed = (hgt < 0.0 && n[1] > 0.0 && dot(n, tv) < 0.0 && zone != 1) || dd < 0.0;
            let bounce_test = dd > 0.0 && zone == 7 && dot(tv, tv) > 0.5;
            // With the bone unknown, record N+1 shows which branch the test
            // took: the entry clears `pelvis_in_air`; the bounce (zone 7,
            // the bone above marker 0x30) keeps it and reflects the
            // velocity, which otherwise comes out of this step unchanged
            // (to 9e-7).
            let mut bounce = bounce_test;
            let enter = match (bone, self.oracle()) {
                (Some(_), o) => {
                    // Scored against record N+1 (not read by the step).
                    if let Some(o) = o {
                        let real = rb(&o.raw_player, q::PELVIS_IN_AIR) == 0;
                        note(match (computed, real) {
                            (true, true) => "check:water entry on the frame",
                            (false, false) => "check:no water entry, as recorded",
                            (true, false) => "check:water entry early",
                            (false, true) => "check:water entry late",
                        });
                    }
                    computed
                }
                (None, Some(o)) => {
                    note("oracle:pelvis_bone");
                    let in_air = rb(&o.raw_player, q::PELVIS_IN_AIR) != 0; // ORACLE-FED: pelvis_bone
                    let otv = rv(&o.raw_player, q::PELVIS_VELOCITY); // ORACLE-FED: pelvis_bone
                    let d = sub(otv, tv);
                    bounce = in_air && dot(d, d) > 1e-6;
                    !in_air || bounce
                }
                (None, None) => {
                    note("unported:pelvis bone (no pose; the rider node stands in)");
                    computed
                }
            };
            if enter {
                if bounce {
                    // The bounce.
                    note("check:pelvis bounce");
                    tv = sub(tv, mul(n, BOUNCE * dot(n, tv)));
                    tp = block;
                    wv(&mut self.pl, q::PELVIS_VELOCITY, tv);
                } else {
                    if self.wipe_clip(2) == -1 {
                        self.set_f(q::PELVIS_FLOOR, tp[1]);
                        let c = self.wipe_clip(4);
                        self.play(c, CLIP_BLEND, false);
                        self.set_u(q::WIPE_PHASE, 4);
                    } else {
                        let c = self.wipe_clip(2);
                        self.play(c, CLIP_BLEND, false);
                        self.set_u(q::WIPE_PHASE, 3);
                    }
                    wb(&mut self.pl, q::PELVIS_IN_AIR, 0);
                    // FUN_004d7ca0 (`0x4d891a`): the entry's sounds. For
                    // codes 0xd..0x12 it draws once from the rider
                    // generator `*(0x6ed9b8)` (`0x4d7dc7`) to pick one; the
                    // draw moves the word the tube's balance kick reads.
                    if (0xd..=0x12).contains(&self.u(q::WIPE_CODE)) {
                        if let Some(x) = super::tube::take_generator() {
                            let x = x.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
                            super::tube::hold_generator(Some(x));
                        }
                    }
                    // `0x4d8925`: above the water, the point goes to marker
                    // 0x30's height. `hgt` is the bone's height over the
                    // solved point; with the bone unknown the rider node
                    // stood in for it, which is not the bone's side of the
                    // water (plan8_camera_seb: the node is above, the
                    // diving pelvis below, on all 4 entries of clip 0x158).
                    let above = match (bone, self.oracle()) {
                        (None, Some(o)) if self.track.is_some() => {
                            // The side record N+1's point shows, less the
                            // lift this step computes for the new clip.
                            let lift = self.anim_offset(None);
                            let oy = rf(&o.raw_player, q::PELVIS_POINT + 4) - lift; // ORACLE-FED: pelvis_bone
                            (oy - m30[1]).abs() < (oy - block[1]).abs()
                        }
                        // Without a controller the lift is read from record
                        // N+1 against the solved point (`anim_offset`),
                        // which takes in the marker's height too.
                        (None, Some(_)) => false,
                        _ => hgt > 0.0,
                    };
                    if above {
                        block[1] = m30[1];
                    }
                }
            }
        }
        let phase = self.u(q::WIPE_PHASE);
        let ph45 = matches!(phase, 4 | 5);
        if phase == 3 {
            tp = block;
        } else if ph45 {
            tp[1] = block[1];
        }
        if phase == 3 || ph45 {
            tp[1] += self.anim_offset(Some(block[1]));
        }
        // `0x4d8a28`: the rider node's rows settle, toward the world up in
        // phases 4 and 5 (or with `P+0x462` set), else toward the normal.
        let up = ph45 || rb(&self.pl, q::P462) != 0;
        let rows = self.settle(up, self.now_rot);
        self.rider_rot = Some(rows);
        if ph45 {
            let floor = self.f(q::PELVIS_FLOOR);
            if tp[1] > floor {
                tp[1] = floor;
            } else if tp[1] < floor {
                self.set_f(q::PELVIS_FLOOR, tp[1]);
            }
            // J skips the rest of the wipe-out.
            if self.held(BTN_J) && self.pressed(BTN_J) {
                self.wipe_done();
                wu(&mut self.pl, q::P18D4, 0x144);
                wu(&mut self.pl, q::P18D8, 0x60);
            }
        }
        wv(&mut self.pl, q::PELVIS_POINT, tp);
        // `FUN_004b4d60` (`0x4d8ad1`): the rider node at the point; the
        // world update then adds the clip's root motion.
        self.rider_node = Some((add(tp, self.root_motion(rows)), rows));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::engine::score::{
        RESPAWN_ROW, Table, consecutive, respawn_pair, score_respawn, score_step,
    };
    use crate::engine::state::Frame;
    use crate::engine::step::{World, step};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn install() -> Option<PathBuf> {
        crate::engine::testdata::game()
    }

    /// The rider frames of a recording, in order, with the beach.
    fn frames(name: &str) -> Option<(String, Vec<Frame>)> {
        let snap = crate::engine::testdata::snap_dir()
            .join(name);
        // One recording at a time: `open` reads the whole file (the query
        // recordings are over 500 MB), and with every test thread doing it at
        // once the read fails on a loaded machine ("no query_sebastian_1.snap"
        // in the full suite, fine alone). A failure on a file that exists is
        // an error, not a missing recording.
        static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (header, records) = match crate::snapshot::open(&snap) {
            Ok(x) => x,
            Err(_) if !snap.exists() => return None,
            Err(e) => panic!("{}: {e:?}", snap.display()),
        };
        let beach = header.beach.to_ascii_uppercase();
        let v = records
            .into_iter()
            .filter_map(|r| crate::engine::frame_from(&header, &r))
            .collect();
        Some((beach, v))
    }

    /// The wave setups a recording rides, keyed by the wave index.
    struct Setups {
        dir: PathBuf,
        beach: String,
        map: BTreeMap<u32, surface::WaveSetup>,
    }

    impl Setups {
        fn get(&mut self, f: &Frame) -> &surface::WaveSetup {
            let rw = u32::from_le_bytes(f.wave.raw[32..36].try_into().unwrap());
            self.map
                .entry(rw)
                .or_insert_with(|| surface::WaveSetup::load(&self.dir, &self.beach, rw).unwrap())
        }
    }

    fn load(name: &str) -> Option<(Setups, Vec<Frame>)> {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return None;
        };
        let Some((beach, v)) = frames(name) else {
            crate::engine::testdata::skip(&format!("no {name}"));
            return None;
        };
        let s = Setups {
            dir,
            beach,
            map: BTreeMap::new(),
        };
        Some((s, v))
    }

    /// Step record N to N+1 the way the scoreboard does (record N+1's
    /// inputs, step length and wave; record N's timers).
    fn predict(setup: &surface::WaveSetup, a: &Frame, b: &Frame, oracle: bool) -> RiderState {
        let w = World {
            setup: Some(setup),
            wave: &b.wave,
            oracle: oracle.then_some(&b.rider),
            prev_buttons: a.inputs.buttons,
            prev_wave: Some(&a.wave),
            timers: a.timers.as_deref(),
        };
        let h = if b.h > 0.0 { b.h } else { a.h };
        step(&a.rider, &b.inputs, h, &w)
    }

    use super::super::state::RiderState;

    fn close(a: V, b: V, tol: f32) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= tol * b[i].abs().max(1.0))
    }

    fn dist(a: V, b: V) -> f32 {
        let d = sub(a, b);
        dot(d, d).sqrt()
    }

    /// LIMITS.md section 6's worked examples (query_sebastian_1), each one
    /// step from record N against the values the section lists for N+1.
    #[test]
    fn worked_examples_limits() {
        let Some((mut setups, v)) = load("query_sebastian_1.snap") else {
            return;
        };
        let at = |frame: u32| v.iter().position(|f| f.frame == frame).unwrap();
        enum Want {
            Body { pos: V, momentum: V },
            Momentum(V),
            PelvisPoint(V),
            PelvisVelocity(V),
            RespawnXz(f32, f32),
        }
        let examples: [(u32, u32, Want); 9] = [
            // Example 1: 0x53 -> 0x53.
            (
                35792,
                0x53,
                Want::Body {
                    pos: [35.792244, -0.5709555, 1.285117],
                    momentum: [1.8417999, 0.4671858, -12.419178],
                },
            ),
            // Example 2: 0x24 -> 0x24.
            (
                33880,
                0x24,
                Want::Body {
                    pos: [36.9797134, -0.4048561, 3.4504426],
                    momentum: [4.5364618, 0.4170697, 1.5237657],
                },
            ),
            // Example 4: the flight.
            (
                33933,
                0x54,
                Want::Body {
                    pos: [39.7958755, 0.8522673, 2.3570869],
                    momentum: [-1.0148519, 5.1906471, -0.1355817],
                },
            ),
            // Example 5: the wiped ride.
            (
                33182,
                0x54,
                Want::Body {
                    pos: [25.5053997, -0.362951, -0.8303065],
                    momentum: [3.2844853, -0.2836853, 7.3408246],
                },
            ),
            // Example 6: the duck dive.
            (
                32891,
                0x47,
                Want::Momentum([-2.4713526, 0.0832784, 0.827135]),
            ),
            // Example 7: the pelvis point, phases 0, 3 and 4.
            (
                34994,
                0x54,
                Want::PelvisPoint([5.0092034, 0.1867299, 2.9623888]),
            ),
            (
                35015,
                0x54,
                Want::PelvisVelocity([-2.7579138, 0.0089072, -1.2273355]),
            ),
            (
                35033,
                0x54,
                Want::PelvisVelocity([3.0642862, -0.004386, 3.1994522]),
            ),
            // Example 8: the respawn (record 33357 is the first state-4 one).
            (33356, 4, Want::RespawnXz(7.097946, -8.549957)),
        ];
        for (frame, state, want) in &examples {
            let i = at(*frame);
            let (a, b) = (&v[i], &v[i + 1]);
            let setup = setups.get(b);
            let n = predict(setup, a, b, true);
            assert_eq!(n.state, *state, "{frame}: state {:#x}", n.state);
            match want {
                Want::Body { pos, momentum } => {
                    assert!(
                        close(n.body_pos, *pos, 1e-5),
                        "{frame}: pos {:?}",
                        n.body_pos
                    );
                    assert!(
                        close(n.momentum, *momentum, 1e-5),
                        "{frame}: momentum {:?}",
                        n.momentum
                    );
                }
                Want::Momentum(m) => {
                    assert!(
                        close(n.momentum, *m, 1e-5),
                        "{frame}: momentum {:?}",
                        n.momentum
                    )
                }
                Want::PelvisPoint(t) => {
                    let got = rv(&n.raw_player, q::PELVIS_POINT);
                    assert!(close(got, *t, 1e-5), "{frame}: tp {got:?}");
                    assert!(close(n.pos, *t, 1e-5), "{frame}: node {:?}", n.pos);
                }
                Want::PelvisVelocity(t) => {
                    let got = rv(&n.raw_player, q::PELVIS_VELOCITY);
                    assert!(close(got, *t, 1e-5), "{frame}: tv {got:?}");
                }
                Want::RespawnXz(x, z) => {
                    assert!(
                        (n.body_pos[0] - x).abs() < 1e-5,
                        "{frame}: x {}",
                        n.body_pos[0]
                    );
                    assert!(
                        (n.body_pos[2] - z).abs() < 1e-5,
                        "{frame}: z {}",
                        n.body_pos[2]
                    );
                    assert!(close(n.body_pos, b.rider.body_pos, 1e-5));
                }
            }
        }
    }

    /// While wiped with `mode_copy` 3 the rider node is the pelvis point,
    /// which leaves the body (up to tens of units), and the step follows it.
    #[test]
    fn wipeout_node_follows_its_own_path() {
        let Some((mut setups, v)) = load("query_sebastian_1.snap") else {
            return;
        };
        let (mut n, mut good, mut far) = (0usize, 0usize, 0usize);
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let pl = &a.rider.raw_player;
            if a.rider.state != 0x54 || !consecutive(a, b) || ru(pl, p::MODE_COPY) != 3 {
                continue;
            }
            if ru(&b.rider.raw_player, p::MODE_COPY) != 3 || b.rider.state != 0x54 {
                continue;
            }
            let setup = setups.get(b);
            let next = predict(setup, a, b, true);
            if ru(pl, q::WIPE_PHASE) == 1 {
                continue;
            }
            n += 1;
            assert_eq!(next.pos, rv(&next.raw_player, q::PELVIS_POINT));
            if dist(next.pos, b.rider.pos) < 0.02 {
                good += 1;
            }
            if dist(b.rider.pos, b.rider.body_pos) > 5.0 {
                far += 1;
            }
        }
        assert!(n > 1000, "{n} wiped frames");
        assert!(far > 0, "the node never left the body");
        assert!(good as f64 >= 0.99 * n as f64, "{good} of {n} within 0.02");
    }

    /// The `0x54 -> 4` pairs teleport the body; they are scored in the
    /// respawn row, not skipped, and the step puts the rider where the game
    /// does.
    #[test]
    fn respawn_is_scored_not_skipped() {
        let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
            return;
        };
        let mut t = Table::default();
        let mut n = 0;
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if !(a.rider.state == 0x54 && b.rider.state == 4 && b.frame == a.frame + 1) {
                continue;
            }
            assert!(!consecutive(a, b), "{}: no teleport", b.frame);
            assert!(respawn_pair(a, b), "{}: not a respawn pair", b.frame);
            let setup = setups.get(b);
            let s = score_respawn(a, b, Some(setup), step);
            assert_eq!(s.state, RESPAWN_ROW);
            assert!(s.next_state_ok, "{}: state", b.frame);
            assert!(s.pos_err < 1e-3, "{}: pos {}", b.frame, s.pos_err);
            assert!(
                s.speed_err_rel < 0.05,
                "{}: speed {}",
                b.frame,
                s.speed_err_rel
            );
            t.add(s);
            n += 1;
        }
        assert!(n > 10, "{n} respawns");
        assert!(t.render().contains("| respawn |"));
        // An ordinary pair is still scored as its own state.
        let w = v
            .windows(2)
            .find(|w| w[0].rider.state == 0x54 && consecutive(&w[0], &w[1]))
            .unwrap();
        let setup = setups.get(&w[1]);
        assert_eq!(score_step(&w[0], &w[1], Some(setup), step).state, 0x54);
    }

    fn phase(f: &Frame) -> u32 {
        ru(&f.rider.raw_player, q::WIPE_PHASE)
    }

    /// LIMITS.md 3.5 phase 1 and 3.4 the capture (takeoff_sebastian_1, the
    /// one code-0xb wipe-out recorded with a `timers` region), one step from
    /// record N: `FUN_004c8f40`'s rider node with the root motion and `P+0x15e0`/`0x15e4`; the capture frame's
    /// pelvis point and launch.
    #[test]
    fn wipe_phase1_node_and_capture() {
        let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
            return;
        };
        let (mut n1, mut caps) = (0, 0);
        for i in 1..v.len() {
            let (a, b) = (&v[i - 1], &v[i]);
            if a.rider.state != 0x54 || phase(a) != 1 || !consecutive(a, b) {
                continue;
            }
            let setup = setups.get(b).clone();
            let pred = predict(&setup, a, b, true);
            let node = (pred.pos, pred.rot);
            assert!(dist(node.0, b.rider.pos) < 1e-4, "record {i}: {node:?} vs {:?}", b.rider.pos);
            for r in 0..3 {
                assert!(dist(node.1[r], b.rider.rot[r]) < 1e-4, "record {i} row {r}");
            }
            if phase(b) == 1 {
                n1 += 1;
                for o in [q::P15E0, q::P15E4] {
                    let (x, y) = (rf(&pred.raw_player, o), rf(&b.rider.raw_player, o));
                    assert!((x - y).abs() < 1e-5, "record {i} {o:#x}: {x} vs {y}");
                }
            } else {
                // The capture: phase 2, the launch.
                caps += 1;
                assert_eq!(phase(b), 2);
                let pp = rv(&pred.raw_player, q::PELVIS_POINT);
                assert!(dist(pp, rv(&b.rider.raw_player, q::PELVIS_POINT)) < 1e-4, "record {i}");
                assert_eq!(ru(&pred.raw_player, p::STEER_MODE), 8);
                assert!(close(pred.momentum, b.rider.momentum, 1e-3), "record {i}");
            }
        }
        assert!(n1 >= 30 && caps == 1, "{n1} phase-1 steps, {caps} captures");
    }

    /// LIMITS.md 3.5, the root motion and the water entry with the bone
    /// unknown (takeoff_trestles_1: entries of clip 0x15a, the crash blend
    /// over a riding clip a single step does not have): every `0x54` step
    /// gives the recorded rider node to 1e-3. (plan8_camera_seb, outside
    /// `snap/`, gives the same on its 1223 steps, 8 with root motion.)
    #[test]
    fn wipe_node_with_root_motion() {
        let Some((mut setups, v)) = load("takeoff_trestles_1.snap") else {
            return;
        };
        let (mut n, mut moved) = (0, 0);
        for i in 1..v.len() {
            let (a, b) = (&v[i - 1], &v[i]);
            if a.rider.state != 0x54 || b.rider.state != 0x54 || !consecutive(a, b) {
                continue;
            }
            let setup = setups.get(b).clone();
            let pred = predict(&setup, a, b, true);
            let node = pred.pos;
            assert!(dist(node, b.rider.pos) < 1e-3, "record {i}: {node:?} vs {:?}", b.rider.pos);
            n += 1;
            if dist(b.rider.pos, rv(&b.rider.raw_player, q::PELVIS_POINT)) > 0.1 {
                moved += 1;
            }
        }
        assert!(n > 500 && moved >= 2, "{n} steps, {moved} with root motion");
    }

    /// LIMITS.md 3.5, the query off the grid and the bounce, with record
    /// N+1 standing in for the query (no `wave2`) or the bone: the pelvis
    /// point of every `0x54` step of coverage_sebastian_2 (its trials leave
    /// the point outside the grid box) but one, and the one recorded
    /// bounce (query_wavehouse_2 record 751).
    #[test]
    fn wipe_off_grid_and_bounce() {
        let Some((mut setups, v)) = load("coverage_sebastian_2.snap") else {
            return;
        };
        let (mut n, mut off) = (0, 0);
        for i in 1..v.len() {
            let (a, b) = (&v[i - 1], &v[i]);
            if a.rider.state != 0x54 || b.rider.state != 0x54 || !consecutive(a, b) {
                continue;
            }
            let setup = setups.get(b).clone();
            let pred = predict(&setup, a, b, true);
            n += 1;
            if dist(pred.pos, b.rider.pos) > 0.02 {
                off += 1;
            }
        }
        // The 5 entries at 0.05 read marker 0x30 rebuilt from the setup (no
        // `wave2`), 0.05 below the game's; one point at the grid's edge
        // is not explained (LIMITS.md 3.5).
        assert!(n > 5000 && off <= 6, "{off} of {n} off");
        let Some((mut setups, v)) = load("query_wavehouse_2.snap") else {
            return;
        };
        let (a, b) = (&v[750], &v[751]);
        assert_eq!((a.rider.state, phase(a), rb(&b.rider.raw_player, q::PELVIS_IN_AIR)), (0x54, 0, 1));
        let setup = setups.get(b).clone();
        let pred = predict(&setup, a, b, true);
        let (tv, real) = (rv(&pred.raw_player, q::PELVIS_VELOCITY), rv(&b.rider.raw_player, q::PELVIS_VELOCITY));
        assert!(real[1] > 0.0 && dist(tv, real) < 1e-4, "{tv:?} vs {real:?}");
        assert!(dist(pred.pos, b.rider.pos) < 1e-4);
    }

    /// LIMITS.md 3.5, the row window: every windowed pelvis query (zone 9
    /// or 1 before the call, phase 0 or 2) of query_trestles_1 and
    /// query_wavehouse_1 gives record N+1's record point, including the 3
    /// (records 4048, 6380; 3999) the whole interval misses.
    #[test]
    fn wipe_query_row_window() {
        for (file, need) in [("query_trestles_1.snap", [4048usize, 6380]), ("query_wavehouse_1.snap", [3999, 3999])] {
            let Some((mut setups, v)) = load(file) else {
                return;
            };
            let (mut n, mut all) = (0, 0);
            for i in 1..v.len() {
                let (a, b) = (&v[i - 1], &v[i]);
                let zone = ru(&a.rider.raw_player, q::WIPE_ZONE);
                if a.rider.state != 0x54
                    || b.rider.state != 0x54
                    || !matches!(phase(a), 0 | 2)
                    || !matches!(zone, 9 | 1)
                    || b.wave.extra.is_none()
                    || !consecutive(a, b)
                {
                    continue;
                }
                let setup = setups.get(b).clone();
                let pred = predict(&setup, a, b, true);
                let (x, y) = (
                    record_point(&pred.raw_player, q::RECORD_COPY),
                    record_point(&b.rider.raw_player, q::RECORD_COPY),
                );
                if need.contains(&i) {
                    assert!(dist(x, y) < 3e-4, "{file} record {i}: {x:?} vs {y:?}");
                }
                all += 1;
                if dist(x, y) < 3e-4 {
                    n += 1;
                }
            }
            assert!(n == all && n > 50, "{file}: {n} of {all} windowed queries match");
        }
    }

    /// Play (no record N+1) from the code-0xb crash of takeoff_sebastian_1:
    /// phase 1 runs `FUN_004c8f40` on the session's own controller, the
    /// capture launches on the recorded frame, and the node follows the
    /// session's own board.
    #[test]
    fn wipe_phase1_free_run() {
        let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
            return;
        };
        let i = (1..v.len())
            .find(|&i| v[i].rider.state == 0x54 && v[i - 1].rider.state != 0x54 && phase(&v[i]) == 1)
            .expect("the code-0xb wipe-out");
        let setup = setups.get(&v[i]).clone();
        let mut timers = v[i].timers.clone();
        let mut pred = v[i].rider.clone();
        let (mut cap, mut real_cap, mut out, mut real_out) = (None, None, None, None);
        let mut worst = 0.0f32;
        for j in i + 1..v.len().min(i + 600) {
            let (a, b) = (&v[j - 1], &v[j]);
            if !(consecutive(a, b) || respawn_pair(a, b)) {
                break;
            }
            let w = World {
                setup: Some(&setup),
                wave: &b.wave,
                oracle: None,
                prev_buttons: a.inputs.buttons,
                prev_wave: Some(&a.wave),
                timers: timers.as_deref(),
            };
            let h = if b.h > 0.0 { b.h } else { a.h };
            let was1 = phase_of(&pred) == 1;
            let (next, t) = crate::engine::step::step_with_timers(&pred, &b.inputs, h, &w);
            if was1 && phase(b) == 1 {
                // The node follows the session's own board: the chained
                // wiped ride drifts from the recorded body (0.38 after 34
                // frames; single steps are exact), the node with it.
                let off = dist(next.pos, b.rider.pos) - dist(next.body_pos, b.rider.body_pos);
                worst = worst.max(off.abs());
            }
            pred = next;
            timers = t;
            if cap.is_none() && was1 && phase_of(&pred) == 2 {
                cap = Some(j);
            }
            if real_cap.is_none() && phase(a) == 1 && phase(b) == 2 {
                real_cap = Some(j);
            }
            if out.is_none() && pred.state == 4 {
                out = Some(j as i64);
            }
            if real_out.is_none() && b.rider.state == 4 {
                real_out = Some(j as i64);
            }
            if out.is_some() && real_out.is_some() {
                break;
            }
        }
        assert!(cap.is_some() && cap == real_cap, "{cap:?} vs {real_cap:?}");
        assert!(worst < 0.005, "phase-1 node {worst}");
        // The file keeps only the last 30 records of each wipe-out past a
        // gap, so the run ends before the respawn; when both are reached
        // they agree within 5 frames.
        if let (Some(m), Some(r)) = (out, real_out) {
            assert!((0..=5).contains(&(m - r)), "{m} vs {r}");
        }
    }

    fn phase_of(r: &RiderState) -> u32 {
        ru(&r.raw_player, q::WIPE_PHASE)
    }

    /// With the `timers` region and no record N+1 at all, the step leaves
    /// the wipe-out on the frame the game does: every `0x54` pair of a
    /// takeoff file predicts state 4 exactly when the game respawns.
    #[test]
    fn respawn_exit_frame_matches() {
        let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
            return;
        };
        let (mut pairs, mut exits) = (0, 0);
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if a.rider.state != 0x54 || b.frame != a.frame + 1 || a.timers.is_none() {
                continue;
            }
            if !(consecutive(a, b) || respawn_pair(a, b)) {
                continue;
            }
            let setup = setups.get(b);
            let next = predict(setup, a, b, false);
            assert_eq!(
                next.state == 4,
                b.rider.state == 4,
                "{}: predicted {:#x}, recorded {:#x}",
                b.frame,
                next.state,
                b.rider.state
            );
            pairs += 1;
            exits += usize::from(b.rider.state == 4);
        }
        assert!(exits > 10, "{exits} exits in {pairs} pairs");
    }

    /// The pelvis bone is posed from the pelvis stream alone, the root's
    /// translation dropped (WIPEBODY.md 2.2): the clips whose root is the
    /// identity and the measured root-moving clip `0x15a` get a stream; the
    /// five root-moving clips carry their root stream for `FUN_004d7430`.
    #[test]
    fn clip_pelvis_streams_have_an_identity_root() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let clips = super::super::takeoff::load_clips(&dir).expect("clips");
        let poses = super::super::takeoff::load_clip_pelvis(&dir).expect("streams");
        let (mut with, mut other) = (0, Vec::new());
        for (id, c) in clips.iter() {
            if c.pelvis.is_some() {
                with += 1;
                if !c.root_identity {
                    other.push(*id);
                }
            }
            let pose = &poses[id];
            assert_eq!(
                pose.pelvis.is_some(),
                c.pelvis.is_some() && (c.root_identity || *id == 0x15a)
            );
            assert_eq!(pose.root.is_some(), !c.root_identity && c.root_pos.is_some());
        }
        assert!(with > 100, "{with} clips with a pelvis");
        assert_eq!(other, [0x14b, 0x14e, 0x15a, 0x161, 0x162]);
        // `0x15a`'s root goes to y = -0.62 (WIPEBODY.md 2.2).
        let y = poses[&0x15a].root_y_at(1.0).expect("0x15a root y");
        assert!((y + 0.62).abs() < 0.01, "{y}");
    }

    /// The fading levels survive the `timers` tail, nested.
    #[test]
    fn fade_tail_round_trips_nested_levels() {
        let mut tr = Track::empty();
        let f = |id: u16, blend: f32| Fading { id, time: 0.25, end: 1.0, looped: id == 1, blend, elapsed: 0.1 };
        tr.prev = [Some(f(0x158, 0.3)), Some(f(1, 0.0)), None];
        let mut v = Vec::new();
        tr.write(&mut v);
        assert_eq!(Track::read(&v).expect("track").prev, tr.prev);
        let mut b = tr;
        b.flags |= 0x800;
        b.blend = 0.3;
        b.elapsed = 0.1;
        let out = b.fade_out(0x15a);
        assert_eq!(out[0].map(|f| f.id), Some(0x15a));
        assert_eq!(out[1], tr.prev[0]);
        assert_eq!(out[2], tr.prev[1]);
        tr.prev = [None; FADE_DEPTH];
        tr.write(&mut v);
        assert_eq!(v.len(), super::super::takeoff::TIMERS_LEN);
    }

    /// The respawn seed built by rule (TAKEOFF.md 3.5) is the recorded
    /// controller of every respawn record.
    #[test]
    fn respawn_seed_matches_recorded_controller() {
        let Some((mut setups, v)) = load("takeoff_sebastian_1.snap") else {
            return;
        };
        let mut n = 0;
        for w in v.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if !respawn_pair(a, b) {
                continue;
            }
            let Some(rec) = b.timers.as_deref().and_then(Track::read) else {
                continue;
            };
            let setup = setups.get(b);
            let built = super::super::takeoff::respawn_timers(setup, &a.rider, a.h)
                .and_then(|t| Track::read(&t))
                .expect("seed");
            assert_eq!(
                (built.end, built.time, built.flags, built.blend),
                (rec.end, rec.time, rec.flags, rec.blend),
                "{}",
                b.frame
            );
            n += 1;
        }
        assert!(n > 10, "{n} respawns");
    }

    /// A free run from each crash with no recorded controller (the seed
    /// built by rule, every clip call building its own) leaves `0x54` on
    /// or just after the real respawn frame: the clip chain's blends and
    /// loop flags, the computed water entry and the track lengths together.
    /// Measured on query_sebastian_1: 9 of 16 on the frame, the rest 1-5
    /// frames late (late water entries, PROBES.md "Free run, plan 3").
    #[test]
    fn wipe_free_run_respawns_near_the_frame() {
        let Some((mut setups, v)) = load("query_sebastian_1.snap") else {
            return;
        };
        let mut offsets = Vec::new();
        for i in 1..v.len() {
            let (p, s) = (&v[i - 1], &v[i]);
            if s.rider.state != 0x54 || p.rider.state == 0x54 || !consecutive(p, s) {
                continue;
            }
            let setup = setups.get(s).clone();
            // `None` on the crash record itself: its mode-3 entry has not
            // run yet, so the first step sets wipe clip 0.
            let mut timers = super::super::takeoff::wipe_timers(&setup, &s.rider, s.h);
            let mut pred = s.rider.clone();
            let (mut mine, mut real) = (None, None);
            for j in i + 1..v.len().min(i + 600) {
                let (a, b) = (&v[j - 1], &v[j]);
                if !(consecutive(a, b) || respawn_pair(a, b)) {
                    break;
                }
                let w = World {
                    setup: Some(&setup),
                    wave: &b.wave,
                    oracle: None,
                    prev_buttons: a.inputs.buttons,
                    prev_wave: Some(&a.wave),
                    timers: timers.as_deref(),
                };
                let h = if b.h > 0.0 { b.h } else { a.h };
                let (next, t) = crate::engine::step::step_with_timers(&pred, &b.inputs, h, &w);
                pred = next;
                timers = t;
                if mine.is_none() && pred.state == 4 {
                    mine = Some(j as i64);
                }
                if real.is_none() && b.rider.state == 4 {
                    real = Some(j as i64);
                }
                if mine.is_some() && real.is_some() {
                    break;
                }
            }
            if let (Some(m), Some(r)) = (mine, real) {
                offsets.push(m - r);
            }
        }
        let exact = offsets.iter().filter(|&&d| d == 0).count();
        assert!(offsets.len() > 10, "{offsets:?}");
        assert!(exact * 2 > offsets.len(), "{offsets:?}");
        assert!(offsets.iter().all(|d| (0..=5).contains(d)), "{offsets:?}");
    }

    /// CARRIED.md 1: the settle's quaternion chain (`FUN_0059b0d0`,
    /// `FUN_0049ef10`, `FUN_004d6000`, `FUN_0049ee20`) is
    /// `checks/carried/carried_model.py`'s to the bit, and the flight settle
    /// (`0x4b5d27`, no oracle read) gives record N+1's body rows.
    #[test]
    fn settle_matches_account() {
        // The expected quats and rows are carried_model.py's (quat_game,
        // slerp_game, rows_game): `tools/compare/checks/carried/
        // emit_settle_cases.py` prints these lines from the (R, T, u)
        // inputs, which 5612f94 committed without naming their records.
        // Case 0's slerp and rows follow the acos table as the game builds
        // it at 24-bit precision (LEFTOVER.md 5; carried_model.py takes
        // f32(acos)): its angle entry is one ulp off, lane 2 of the slerp
        // and three row words move by one ulp.
        let cases: [([V; 3], [V; 3], f32, [f32; 4], [f32; 4], [V; 3]); 7] = [
            ([[f32::from_bits(0x3f7490ef), f32::from_bits(0x3d707abd), f32::from_bits(0xbe944a51)], [f32::from_bits(0x00000000), f32::from_bits(0x3f7ae5a5), f32::from_bits(0x3e4b6ff9)], [f32::from_bits(0x3e974e6d), f32::from_bits(0xbe4259e6), f32::from_bits(0x3f6fb0ed)]], [[f32::from_bits(0x3f7490ef), f32::from_bits(0x00000000), f32::from_bits(0xbe974e6d)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0x3e974e6d), f32::from_bits(0x00000000), f32::from_bits(0x3f7490ef)]], f32::from_bits(0x3f000000), [f32::from_bits(0x3f7bdc5f), f32::from_bits(0xbdca29ba), f32::from_bits(0xbe18429b), f32::from_bits(0xbc746e7d)], [f32::from_bits(0x3f7ccf1e), f32::from_bits(0xbd4a6a7d), f32::from_bits(0xbe18d55c), f32::from_bits(0xbbf4bccb)], [[f32::from_bits(0x3f7490ee), f32::from_bits(0x3cf1afda), f32::from_bits(0xbe968cec)], [f32::from_bits(0x31000000), f32::from_bits(0x3f7eb898), f32::from_bits(0x3dcc7578)], [f32::from_bits(0x3e974e6e), f32::from_bits(0xbdc353b6), f32::from_bits(0x3f735826)]]),
            ([[f32::from_bits(0xbf79b463), f32::from_bits(0xbb8aa7ed), f32::from_bits(0xbe61a6e6)], [f32::from_bits(0xbdbc51ad), f32::from_bits(0x3f6a9d17), f32::from_bits(0x3ec761d7)], [f32::from_bits(0x3e4d1d10), f32::from_bits(0x3eccda91), f32::from_bits(0xbf64f19c)]], [[f32::from_bits(0xbf7890b7), f32::from_bits(0x00000000), f32::from_bits(0xbe74fdc7)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0x3e74fdc7), f32::from_bits(0x00000000), f32::from_bits(0xbf7890b7)]], f32::from_bits(0x3d088880), [f32::from_bits(0xbddd6186), f32::from_bits(0xbcca788d), f32::from_bits(0x3f791055), f32::from_bits(0x3e4fbf2d)], [f32::from_bits(0xbdde62d0), f32::from_bits(0xbcc3d014), f32::from_bits(0x3f7967b3), f32::from_bits(0x3e48ea49)], [[f32::from_bits(0xbf79aba4), f32::from_bits(0xbb81dfe8), f32::from_bits(0xbe62430e)], [f32::from_bits(0xbdb6a6b6), f32::from_bits(0x3f6bff40), f32::from_bits(0x3ec114dc)], [f32::from_bits(0x3e4f0d56), f32::from_bits(0x3ec665ac), f32::from_bits(0xbf6640ac)]]),
            ([[f32::from_bits(0x3e81420e), f32::from_bits(0x3e8516cc), f32::from_bits(0x3f6e9a1d)], [f32::from_bits(0xbf37a4a6), f32::from_bits(0x3f325b5f), f32::from_bits(0x00000000)], [f32::from_bits(0xbf263c51), f32::from_bits(0xbf2b29a0), f32::from_bits(0x3eb986f5)]], [[f32::from_bits(0x3eb986f5), f32::from_bits(0x00000000), f32::from_bits(0x3f6e9a1d)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0xbf6e9a1d), f32::from_bits(0x00000000), f32::from_bits(0x3eb986f5)]], f32::from_bits(0x3f800000), [f32::from_bits(0x3f429b73), f32::from_bits(0xbe6128c8), f32::from_bits(0x3f052351), f32::from_bits(0xbea48ea6)], [f32::from_bits(0x3f534932), f32::from_bits(0x00000000), f32::from_bits(0x3f108c69), f32::from_bits(0x00000000)], [[f32::from_bits(0x3eb986f4), f32::from_bits(0x00000000), f32::from_bits(0x3f6e9a1e)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0xbf6e9a1e), f32::from_bits(0x00000000), f32::from_bits(0x3eb986f4)]]),
            ([[f32::from_bits(0x3f7ffcb9), f32::from_bits(0x36a7c4f4), f32::from_bits(0xbc23d656)], [f32::from_bits(0x00000000), f32::from_bits(0x3f7ffffe), f32::from_bits(0x3a03126e)], [f32::from_bits(0x3c23d657), f32::from_bits(0xba0310c0), f32::from_bits(0x3f7ffcb7)]], [[f32::from_bits(0x3f7ffcb9), f32::from_bits(0x00000000), f32::from_bits(0xbc23d657)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0x3c23d657), f32::from_bits(0x00000000), f32::from_bits(0x3f7ffcb9)]], f32::from_bits(0x3ecccccd), [f32::from_bits(0x3f7fff2e), f32::from_bits(0xb9831203), f32::from_bits(0xbba3d6dc), f32::from_bits(0xb5a7c57e)], [f32::from_bits(0x3f7fff2e), f32::from_bits(0xb9831203), f32::from_bits(0xbba3d6dc), f32::from_bits(0xb5a7c57e)], [[f32::from_bits(0x3f7ffcb9), f32::from_bits(0x36a7c4f4), f32::from_bits(0xbc23d655)], [f32::from_bits(0xaa800000), f32::from_bits(0x3f7ffffe), f32::from_bits(0x3a03126e)], [f32::from_bits(0x3c23d657), f32::from_bits(0xba0310c0), f32::from_bits(0x3f7ffcb7)]]),
            ([[f32::from_bits(0x3f43ccb3), f32::from_bits(0x00000000), f32::from_bits(0xbf24eb73)], [f32::from_bits(0x3ec56654), f32::from_bits(0xbf4d17bf), f32::from_bits(0x3eea5c78)], [f32::from_bits(0xbf041fd7), f32::from_bits(0xbf193578), f32::from_bits(0xbf1cdd15)]], [[f32::from_bits(0x3f43ccb3), f32::from_bits(0x00000000), f32::from_bits(0xbf24eb73)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0x3f24eb73), f32::from_bits(0x00000000), f32::from_bits(0x3f43ccb3)]], f32::from_bits(0x3e800000), [f32::from_bits(0xbe97a835), f32::from_bits(0x3f643616), f32::from_bits(0x3ddd6fc5), f32::from_bits(0xbea69b72)], [f32::from_bits(0xbf0e512e), f32::from_bits(0x3f41d886), f32::from_bits(0x3e4fcc97), f32::from_bits(0xbe8d84b8)], [[f32::from_bits(0x3f43ccb4), f32::from_bits(0x33800000), f32::from_bits(0xbf24eb72)], [f32::from_bits(0x3f1d58fe), f32::from_bits(0xbe995c3c), f32::from_bits(0x3f3acf4a)], [f32::from_bits(0xbe459842), f32::from_bits(0xbf743f00), f32::from_bits(0xbe6a97c8)]]),
            ([[f32::from_bits(0xbf08eee4), f32::from_bits(0x3e1081c3), f32::from_bits(0x3f5542c3)], [f32::from_bits(0xbd9c27a1), f32::from_bits(0xbf7d7026), f32::from_bits(0x3df3325a)], [f32::from_bits(0x3f576aa4), f32::from_bits(0x00000000), f32::from_bits(0x3f0a5140)]], [[f32::from_bits(0xbed51133), f32::from_bits(0x00000000), f32::from_bits(0x3f68c7b7)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0xbf68c7b7), f32::from_bits(0x00000000), f32::from_bits(0xbed51133)]], f32::from_bits(0x3f19999a), [f32::from_bits(0xbd7e4538), f32::from_bits(0x3ef4d9db), f32::from_bits(0x3d0ae896), f32::from_bits(0x3f60192f)], [f32::from_bits(0xbef1f21d), f32::from_bits(0x3e8f86b1), f32::from_bits(0xbf28ce9a), f32::from_bits(0x3f035c85)], [[f32::from_bits(0xbecade88), f32::from_bits(0x3dec10e4), f32::from_bits(0x3f692ff0)], [f32::from_bits(0xbf5aca8e), f32::from_bits(0x3ea1e8fa), f32::from_bits(0xbed2d562)], [f32::from_bits(0xbeabc8b3), f32::from_bits(0xbf71103b), f32::from_bits(0xbcdb7040)]]),
            ([[f32::from_bits(0x3f7fffde), f32::from_bits(0x368637b2), f32::from_bits(0xbb031258)], [f32::from_bits(0x00000000), f32::from_bits(0x3f7fffde), f32::from_bits(0x3b031269)], [f32::from_bits(0x3b031269), f32::from_bits(0xbb031258), f32::from_bits(0x3f7fffbc)]], [[f32::from_bits(0x3f800000), f32::from_bits(0x00000000), f32::from_bits(0x80000000)], [f32::from_bits(0x00000000), f32::from_bits(0x3f800000), f32::from_bits(0x00000000)], [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x3f800000)]], f32::from_bits(0x3f000000), [f32::from_bits(0x3f7ffff0), f32::from_bits(0xba83126a), f32::from_bits(0xba83126a), f32::from_bits(0xb58637bb)], [f32::from_bits(0x3f7ffff0), f32::from_bits(0xba83126a), f32::from_bits(0xba83126a), f32::from_bits(0xb58637bb)], [[f32::from_bits(0x3f7fffde), f32::from_bits(0x368637b4), f32::from_bits(0xbb031259)], [f32::from_bits(0x2a800000), f32::from_bits(0x3f7fffde), f32::from_bits(0x3b03126b)], [f32::from_bits(0x3b03126b), f32::from_bits(0xbb031259), f32::from_bits(0x3f7fffbd)]]),
        ];
        for (i, (r, t, u, qa, q, out)) in cases.iter().enumerate() {
            assert_eq!(rows_quat(*r).map(f32::to_bits), qa.map(f32::to_bits), "case {i} quat");
            let got = slerp(rows_quat(*r), rows_quat(*t), *u);
            assert_eq!(got.map(f32::to_bits), q.map(f32::to_bits), "case {i} slerp");
            let rows = quat_rows(got);
            assert_eq!(rows.map(|v| v.map(f32::to_bits)), out.map(|v| v.map(f32::to_bits)), "case {i} rows");
        }
        // The table: FUN_004a35a0's ends and middle.
        let table = acos_table();
        assert_eq!(table.len(), 0x4001);
        assert_eq!(table[0x2000], std::f32::consts::FRAC_PI_2);
        assert_eq!(table[0x4000], 0.0);
        assert_eq!(table[0], std::f32::consts::PI);
        // The flight (steer_mode 8) on two recordings: record N's rows and
        // clock, N+1's `h`; nothing of N+1's rider is read for the rows.
        let (mut n, mut good, mut worst) = (0usize, 0usize, 0f32);
        for name in ["query_sebastian_1.snap", "takeoff_sebastian_1.snap"] {
            let Some((mut setups, v)) = load(name) else {
                return;
            };
            for w in v.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                let (pa, pb) = (&a.rider.raw_player, &b.rider.raw_player);
                if !consecutive(a, b)
                    || ru(pa, p::MODE_COPY) != 3
                    || ru(pa, p::STEER_MODE) != 8
                    || ru(pb, p::STEER_MODE) != 8
                {
                    continue;
                }
                let setup = setups.get(b);
                let next = predict(setup, a, b, false);
                let e = (0..3)
                    .flat_map(|r| {
                        let (x, y) = (
                            rv(&next.raw_body, b::ORIENTATION + 16 * r),
                            rv(&b.rider.raw_body, b::ORIENTATION + 16 * r),
                        );
                        (0..3).map(move |c| (x[c] - y[c]).abs())
                    })
                    .fold(0f32, f32::max);
                n += 1;
                worst = worst.max(e);
                if e <= 1e-6 {
                    good += 1;
                }
            }
        }
        assert!(n > 600, "{n} flight pairs");
        assert_eq!(good, n, "{good} of {n} within 1e-6, worst {worst}");
    }

    /// CARRIED.md 2: the driver clears the bytes `0x1824` and `0x1828`
    /// every frame, so a raised trick event lasts one frame.
    #[test]
    fn per_frame_clears_matches_account() {
        let (mut n, mut n28) = (0usize, 0usize);
        for name in ["plan5_spin_sebastian_1.snap", "takeoff_sebastian_1.snap"] {
            let Some((mut setups, v)) = load(name) else {
                return;
            };
            for w in v.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                if !consecutive(a, b) || !crate::engine::step::ported(a.rider.state) {
                    continue;
                }
                let setup = setups.get(b);
                let mut now = a.clone();
                // 0x1828 has no ported writer: raised in N, it must clear.
                let raised = rb(&now.rider.raw_player, p::B1828) == 0 && n28 < 200;
                if raised {
                    now.rider.raw_player[p::B1828] = 1;
                    n28 += 1;
                }
                let next = predict(setup, &now, b, true);
                if raised {
                    assert_eq!(rb(&next.raw_player, p::B1828), 0, "{}: 0x1828", b.frame);
                }
                if rb(&a.rider.raw_player, p::TRICK_EVENT) == 1
                    && rb(&b.rider.raw_player, p::TRICK_EVENT) == 0
                {
                    n += 1;
                    assert_eq!(rb(&next.raw_player, p::TRICK_EVENT), 0, "{}: 0x1824", b.frame);
                }
            }
        }
        assert!(n > 0 && n28 > 0, "{n} raised 0x1824, {n28} raised 0x1828");
    }

    /// CARRIED.md 3: the duck dive's wave call (plan5_duck_sebastian_1,
    /// 1647306 -> 1647307) respawns with the body's rows kept, not
    /// `Ry(pi)`; the account's fixed engine leaves 4.95e-4 in the rows and
    /// 5.4e-3 in the momentum (the nested h = 0 update is not on the
    /// duck's path).
    #[test]
    fn duck_respawn_rows_matches_account() {
        let Some((mut setups, v)) = load("plan5_duck_sebastian_1.snap") else {
            return;
        };
        let i = v.iter().position(|f| f.frame == 1647306).unwrap();
        let (a, b) = (&v[i], &v[i + 1]);
        assert_eq!(b.frame, 1647307);
        let setup = setups.get(b);
        let next = predict(setup, a, b, true);
        assert_eq!(next.state, 5);
        let rows = |r: &[u8]| [0, 1, 2].map(|k| rv(r, b::ORIENTATION + 16 * k));
        let (got, want) = (rows(&next.raw_body), rows(&b.rider.raw_body));
        let e = (0..3).map(|k| dist(got[k], want[k])).fold(0f32, f32::max);
        assert!(e < 1e-3, "rows {e}");
        let e = dist(rv(&next.raw_body, b::MOMENTUM), rv(&b.rider.raw_body, b::MOMENTUM));
        assert!(e < 1e-2, "momentum {e}");
    }

    /// CARRIED.md 5: the picks `0x30`/`0x31` set the clip and clip2 of the
    /// state they choose (`0x29`/`0x2a` once, `0x2b`/`0x2c` looped).
    #[test]
    fn pick_clips_matches_account() {
        use crate::engine::takeoff::t::CLIP2;
        let u16_at = |r: &[u8], o: usize| u16::from_le_bytes([r[o], r[o + 1]]);
        let mut n = 0;
        for name in [
            "plan5_spin_sebastian_1.snap",
            "takeoff_sebastian_1.snap",
            "takeoff_sebastian_2.snap",
            "takeoff_wavehouse_1.snap",
            "takeoff_trestles_1.snap",
        ] {
            let Some((mut setups, v)) = load(name) else {
                return;
            };
            for w in v.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                let into = |s: u32| (0x29..=0x2c).contains(&s);
                if !consecutive(a, b) || into(a.rider.state) || !into(b.rider.state) {
                    continue;
                }
                let setup = setups.get(b);
                let next = predict(setup, a, b, true);
                if next.state != b.rider.state {
                    continue;
                }
                n += 1;
                let (g, r) = (&next.raw_player, &b.rider.raw_player);
                assert_eq!(u16_at(g, q::CLIP), u16_at(r, q::CLIP), "{}: clip", b.frame);
                assert_eq!(u16_at(g, CLIP2), u16_at(r, CLIP2), "{}: clip2", b.frame);
            }
        }
        assert!(n >= 20, "{n} entries");
    }

    /// DUCK.md 0 and 5: the `0x47` momentum with the ratio from the
    /// break-segment table (ends from record N, counts from the step's own
    /// wave), no record N+1 read, over the recordings with `wave2` and
    /// grounded `0x47 -> 0x47` pairs. The account's 1220 pairs are all
    /// within 1e-4; the step agrees in speed and the ratio is not the
    /// clamp alone.
    #[test]
    fn duck_ratio_from_segment_table() {
        let files = [
            "query_sebastian_1.snap",
            "query_trestles_1.snap",
            "query_wavehouse_1.snap",
            "query_wavehouse_2.snap",
            "plan5_bog30_sebastian_1.snap",
            "plan5_bog30_sebastian_2.snap",
        ];
        let (mut pairs, mut inner, mut errs) = (0usize, 0usize, Vec::new());
        for name in files {
            let Some((mut setups, v)) = load(name) else {
                return;
            };
            for i in 1..v.len() {
                let (a, b) = (&v[i - 1], &v[i]);
                let grounded = |f: &Frame| rb(&f.rider.raw_player, p::AIRBORNE) == 0;
                if a.rider.state != 0x47
                    || b.rider.state != 0x47
                    || !consecutive(a, b)
                    || !grounded(a)
                    || !grounded(b)
                    || a.wave.extra.is_none()
                    || b.wave.extra.is_none()
                {
                    continue;
                }
                let setup = setups.get(b).clone();
                let _ = super::super::ride::take_counts();
                let _ = take_duck_ratio();
                let next = predict(&setup, a, b, false);
                let notes = super::super::ride::take_counts();
                assert!(
                    !notes.keys().any(|k| k.starts_with("oracle:") || k.contains("0x47")),
                    "{name} {}: {notes:?}",
                    b.frame
                );
                let r = take_duck_ratio().expect("the ratio ran");
                inner += usize::from(r > 0.0 && r < duck::RATIO_CLAMP);
                let (sp, so) = (dot(next.momentum, next.momentum).sqrt(), dot(b.rider.momentum, b.rider.momentum).sqrt());
                errs.push((sp - so).abs() / so.max(1e-6));
                pairs += 1;
            }
        }
        errs.sort_by(f32::total_cmp);
        let p95 = errs[errs.len() * 95 / 100];
        eprintln!("duck ratio: {pairs} pairs, {inner} with 0 < r < 0.8, speed p95 {p95:e}, max {:e}", errs[errs.len() - 1]);
        assert!(pairs >= 1000, "{pairs} pairs");
        assert!(inner >= 300, "{inner} of {pairs} pairs with 0 < r < 0.8");
        assert!(p95 < 1e-3, "speed p95 {p95} over {pairs} pairs");
    }

    /// The duck dive in play (DUCK.md 0, "in play"): a `Session` started on
    /// the first record of each recorded `0x47` run (with `wave2`), driven
    /// by the recorded inputs, keeps the table across frames, never reads
    /// record N+1 and never holds a ratio, stays in the duck while the
    /// recording does and keeps the recorded speed.
    #[test]
    fn duck_free_run_from_recorded_start() {
        let Some(game) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let files = [
            "query_sebastian_1.snap",
            "query_trestles_1.snap",
            "query_wavehouse_1.snap",
            "query_wavehouse_2.snap",
        ];
        let (mut runs, mut ticks, mut held) = (0usize, 0usize, 0usize);
        let mut errs = Vec::new();
        for name in files {
            let Some((beach, v)) = frames(name) else {
                crate::engine::testdata::skip(&format!("no {name}"));
                return;
            };
            for i in 1..v.len() {
                let s0 = &v[i];
                if s0.rider.state != 0x47 || v[i - 1].rider.state == 0x47 || s0.wave.extra.is_none() {
                    continue;
                }
                let mut s = crate::engine::Session::from_frame(&game, &beach, s0, s0.timers.clone(), 1).unwrap();
                runs += 1;
                for j in i + 1..v.len() {
                    let (a, b) = (&v[j - 1], &v[j]);
                    if b.rider.state != 0x47 || !consecutive(a, b) {
                        break;
                    }
                    s.tick(b.inputs.clone());
                    ticks += 1;
                    let bad: Vec<_> = s
                        .notes()
                        .iter()
                        .filter(|n| n.starts_with("oracle:") || n.contains("0x47"))
                        .cloned()
                        .collect();
                    assert!(bad.is_empty(), "{name} {}: {bad:?}", b.frame);
                    if s.rider().state != 0x47 {
                        break;
                    }
                    held += 1;
                    let (p, o) = (s.rider().momentum, b.rider.momentum);
                    errs.push((dot(p, p).sqrt() - dot(o, o).sqrt()).abs() / dot(o, o).sqrt().max(1e-6));
                }
            }
        }
        errs.sort_by(f32::total_cmp);
        let (p50, p95) = (errs[errs.len() / 2], errs[errs.len() * 95 / 100]);
        eprintln!("duck free run: {runs} runs, {ticks} ticks, {held} in 0x47, speed p50 {p50:e} p95 {p95:e}");
        assert!(runs >= 8, "{runs} runs");
        assert!(held * 10 >= ticks * 9, "{held} of {ticks} ticks stayed in 0x47");
        // The 0.8 hold's speed p95 was 1.8e-1 (DUCK.md 5).
        assert!(p95 < 0.02, "free-run speed p95 {p95}");
    }

    #[test]
    fn oracle_fed_reads_are_listed() {
        let src = include_str!("limits.rs");
        let tag = concat!("ORACLE", "-FED: ");
        let mut seen = Vec::new();
        for line in src.lines() {
            if let Some(i) = line.find(tag) {
                let name: String = line[i + tag.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                assert!(
                    ORACLE_READS.contains(&name.as_str()),
                    "{name} is read ORACLE-FED but not listed"
                );
                seen.push(name);
            }
        }
        for name in ORACLE_READS {
            assert!(
                seen.iter().any(|s| s == name),
                "{name} listed but never read"
            );
        }
        let all = crate::engine::step::oracle_reads();
        assert!(ORACLE_READS.iter().all(|r| all.contains(r)));
    }
}

