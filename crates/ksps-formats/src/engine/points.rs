//! The score-object family: the score object `P+0x1008` (S), its calls and
//! the special meter `P+0x1568` (M), as `tools/compare/SCORE.md` reads them
//! out of `kspsOLD.exe`. Named `points` because `engine::score` is the
//! scoreboard.
//!
//! The family adds no rider state: the score is driven from the other
//! families' handlers (the call sites in `face.rs`, `air/flip.rs`,
//! `air/flight.rs`, `air/landing.rs`) through [`with`], and from the end of
//! the player update through [`frame_end`] (the meter update `FUN_004f6ae0`
//! and the score update `FUN_004f3ca0`, `0x4cc531..0x4cc567`, which run after
//! the board update).
//!
//! **Where the combo lives.** The game keeps the combo (its chains and
//! entries) on the heap; the snapshot holds only S's fixed part and M
//! (SCORE.md 2). The engine keeps the combo in the player region's tail
//! past the object's end (`0x1a54..0x2000`, heap neighbours in a recording,
//! SNAPSHOT.md "Regions"), behind a tag and a checksum; a region without a
//! valid tag (every recorded record) holds an unknown combo, which the
//! engine starts empty.
//!
//! **Constants.** Every tuned value comes from the install's scoring table
//! at run time ([`install`]; SCORE.md 3); the defaults below are the
//! image's, which the table overwrites (the image's own values are wrong
//! for play: SCORE.md 0). The image-only values (the flag-1 repetition
//! table, the band edges, the window table, the event table) are the
//! binary's. Every operation is f32, in the game's order (SCORE.md 4): an
//! f64 port drops a point on long holds.
//!
//! **Mode.** The recordings run with the mode word `[*0x71bff4 + 0xa0]` = 1
//! (free surf; SCORE.md 7 "The total"): the repetition factor is 1 and a
//! bank assigns the total rather than adding to it. The port takes mode 1.
//!
//! The other families call in through the `Sim` helpers at the end of this
//! file: the holds, the carve family `FUN_004cd2a0`, the tube's adds, the
//! depth events `FUN_004d9790` and the mouth band.
//!
//! Not ported: the sequence patterns `0x66f930` (read only in outline), the
//! cash-in (action `0xc1` is not in `Inputs`), the bank's per-kind
//! sub-totals `FUN_004f5100` and best-hold words, the voice lines; the
//! mode-2 prologue's events `0x4cfc5f`/`0x4cfc85` (no account reads their
//! condition), the matcher's rows `0x5a`/`0x5d`, the level objects' events
//! (OBJECTS.md 8 does not read their tests), `FUN_004b2480`'s `0x46 + k`. The surface change of the face prologue
//! (`0x4cf5bd`) runs at the prologue's call of `face.rs`'s `cf440`
//! (`0x4cfb05`); the crash `FUN_004b0520`'s meter reset and bail
//! (`limits.rs`) run in [`frame_end`], at the frame's end.
//!
//! Reads from record N+1: none. `oracle_reads` is empty.

use super::ride::{Sim, rb, rf, ru, wb, wf, wu};
use super::state::RiderState;
use super::step::{Family, Handler};
use super::surface::WaveSetup;
use super::trick::TrickRow;
use std::path::Path;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The states this module adds to the step (none: the score has no state).
pub const STATES: [u32; 0] = [];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "points",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &[],
    chain,
};

/// The chain handlers of [`STATES`]: none.
fn chain(_state: u32) -> Option<Handler> {
    None
}

// ---------------------------------------------------------------------------
// Offsets
// ---------------------------------------------------------------------------

/// Player words (SCORE.md 2.1, 2.2).
pub(super) mod o {
    pub const STATE: usize = 0x2c;
    pub const MODE: usize = 0x34;
    /// `P+0xfc`: the surface (0 face, 1 air, 2 tube); `P+0x100` the last.
    pub const SURFACE: usize = 0xfc;
    pub const SURFACE_LAST: usize = 0x100;
    pub const CURRENT: usize = 0x1814;
    pub const TUBE_TRICK: usize = 0x1974;
    pub const TUBE_TRICK2: usize = 0x1990;
    /// S (`P+0x1008`).
    pub const TOTAL: usize = 0x100c;
    pub const COUNTS: usize = 0x101c;
    pub const BEST: usize = 0x11ac;
    pub const CHAIN_COUNT: usize = 0x11cc;
    pub const LAND2: usize = 0x11dc;
    pub const LAND3: usize = 0x11e0;
    pub const SURFACE_SEEN: usize = 0x11e4;
    pub const MOUTH: usize = 0x11ec;
    pub const S1E8: usize = 0x11f0;
    pub const LAST: usize = 0x11f4;
    pub const LAST_SUB: usize = 0x11f8;
    pub const LAST_ENTRIES: usize = 0x1204;
    pub const KINDS: usize = 0x1208;
    /// M (`P+0x1568`).
    pub const VALUE: usize = 0x1570;
    pub const FULL: usize = 0x1574;
    pub const CLOCK: usize = 0x1578;
    pub const M_SURFACE: usize = 0x157c;
    pub const BUSY: usize = 0x1580;
    pub const EVENTS: usize = 0x1584;
    pub const WINDOW: usize = 0x1588;
    pub const TIME_FULL: usize = 0x158c;
    pub const PERFECT: usize = 0x1590;
    /// The combo store: past the object's end (`0x1a54`).
    pub const STORE: usize = 0x1a54;
    pub const STORE_END: usize = 0x2000;
}

/// Trick rows in the session-count table `S+0x14` (95).
const ROWS: usize = 95;
/// `0x4f3fdf`: entries per chain.
const MAX_ENTRIES: usize = 0x40;
/// `0x4f3ee3`: chains per combo.
const MAX_CHAINS: usize = 0x20;
/// The repetition factor's input when the mode word is 1 (`0x4f5ab1`).
const MODE_WORD: u32 = 1;

// ---------------------------------------------------------------------------
// The constants
// ---------------------------------------------------------------------------

/// The score's constants: the image's, with the install's table over them
/// (`FUN_004f5f00`, SCORE.md 3).
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// `T[k]`, `0x66c818 + 4k`: `spin_180`.. `spin_1440` are `T[1..8]`.
    pub count: [f32; 17],
    /// Repetition by prior count 0..4+ (`0x66c874`; `rep_1`..`rep_n`).
    pub repeat: [f32; 5],
    /// The same for flag-1 rows (`0x66c888`, image only).
    pub repeat1: [f32; 5],
    /// Wave letter A, B, C (`wave_a`..`wave_c`).
    pub wave: [f32; 3],
    /// `mouth_near`, `mouth_far` (the band distances).
    pub mouth_dist: [f32; 2],
    /// `mouth_high`, `_med`, `_low`.
    pub mouth: [f32; 3],
    /// `face_lip_high`, `_med`, `_low`.
    pub lip: [f32; 3],
    /// `land_perfect`, `_regular`, `_sloppy`, `_junk`.
    pub land: [f32; 4],
    /// `meter_fill_rate`, `meter_fill_rate_face` (read with `%f`, truncated).
    pub div: i32,
    pub div_face: i32,
    /// `meter_drop_rate`, `meter_drop_rate_special`,
    /// `meter_drop_rate_special_face`.
    pub drain: f32,
    pub drain_full: f32,
    pub drain_special: f32,
    /// `meter_penalty_sloppy`, `meter_penalty_junk`.
    pub pen_sloppy: f32,
    pub pen_junk: f32,
    /// `meter_perfect_bonus`.
    pub grace: f32,
    /// `flag_series_from_floater`, `flag_series_to_fakey`.
    pub floater: f32,
    pub fakie: f32,
    /// `face_at_mouth`.
    pub face_at_mouth: f32,
    /// `cap_link` (the multiplier knee), `cap_cool` (the repetition cap).
    pub cap_link: i32,
    pub cap_cool: i32,
    /// How many of the table's keys were read.
    pub keys_read: usize,
}

/// Band edges `0x62f0fc` (1/3) and `0x63751c` (2/3), image only.
fn third() -> f32 {
    f32::from_bits(0x3eaa_aa9f)
}
fn two_thirds() -> f32 {
    f32::from_bits(0x3f2a_aaaa)
}
/// `0x66c8c4`: below it the full flag clears (image only).
const FULL_CLEAR: f32 = 0.5;
/// `0x62e3b4`: row 3's flat meter share (image only).
const ROW3_SHARE: f32 = 0.5;
/// `0x62e2cc`: the window is open above it (`FUN_004f6e10`).
const WINDOW_OPEN: f32 = 0.01;
/// `FUN_004f6c50`'s immediates (`0x4f6c78..0x4f6ccf`): the window by count.
const WINDOWS: [f32; 6] = [1.0, 0.75, 0.5, 0.25, 0.1, 0.05];
const WINDOW_REST: f32 = 0.01;
/// `0x6330e4`, `0x6682d0`: pi and the landing's half-turn tolerance
/// (`FUN_004aeed0`, `0x4aef26..0x4aef41`).
const PI: f32 = std::f32::consts::PI;
const HALF_TURN_TOL: f32 = 0.35;
/// `[0x669f84]`, `[0x669f80]`: the carve family's lip factor on the take-off
/// ratio, with and without the level table's `+0x84` word.
const CARVE_LIP_K40: f32 = 0.5;
const CARVE_LIP_K: f32 = 0.55;
/// `[0x66a018]`, `[0x66a01c]`: `FUN_004d9790`'s shares of the marker line.
const DEPTH_NEAR: f32 = 0.15;
const DEPTH_FAR: f32 = 0.35;
/// Bytes `0x19a2`, `0x19a3`: the two depth events given.
const BONUS1: usize = 0x19a2;
const BONUS2: usize = 0x19a3;

/// The event table `0x633300` (173 ints, SCORE.md 3).
fn event_points(id: i32) -> i32 {
    match id {
        0..=0x31 => {
            if id % 2 == 0 {
                200
            } else {
                300
            }
        }
        0x32..=0x3c => 1000,
        0x3d..=0x43 => 500,
        0x44 => 1000,
        0x45 => 500,
        0x46..=0x77 => 750,
        0x78..=0x90 => 500,
        0x91..=0xa9 => 750,
        0xaa | 0xab => 1000,
        _ => 0,
    }
}

impl Tuning {
    /// The image's values, before the table (SCORE.md 3).
    pub fn image() -> Tuning {
        let mut count = [0.0f32; 17];
        for (k, c) in count.iter_mut().enumerate() {
            *c = (k + 1) as f32;
        }
        Tuning {
            count,
            repeat: [1.0, 0.9, 0.7, 0.5, 0.3],
            repeat1: [1.0, 0.95, 0.85, 0.75, 0.65],
            wave: [1.2, 1.0, 0.8],
            mouth_dist: [20.0, 40.0],
            mouth: [1.2, 1.0, 0.8],
            lip: [1.2, 1.0, 0.8],
            land: [2.0, 1.0, 0.5, 0.2],
            div: 7500,
            div_face: 3500,
            drain: 0.01,
            drain_full: 0.01,
            drain_special: 0.02,
            pen_sloppy: 0.5,
            pen_junk: 0.9,
            grace: 5.0,
            floater: 2.0,
            fakie: 2.0,
            face_at_mouth: 1.2,
            cap_link: 7,
            cap_cool: 4,
            keys_read: 0,
        }
    }

    /// The image's values with the table's `key value` pairs over them
    /// (`0x4f601c..0x4f6a10`; the integer keys are read with `%f` and
    /// truncated).
    pub fn with_table(table: &std::collections::BTreeMap<String, f32>) -> Tuning {
        let mut t = Tuning::image();
        for (key, &v) in table {
            let i = v as i32;
            let hit = match key.as_str() {
                "spin_180" => Some(t.count[1] = v),
                "spin_360" => Some(t.count[2] = v),
                "spin_540" => Some(t.count[3] = v),
                "spin_720" => Some(t.count[4] = v),
                "spin_900" => Some(t.count[5] = v),
                "spin_1080" => Some(t.count[6] = v),
                "spin_1260" => Some(t.count[7] = v),
                "spin_1440" => Some(t.count[8] = v),
                "rep_1" => Some(t.repeat[1] = v),
                "rep_2" => Some(t.repeat[2] = v),
                "rep_3" => Some(t.repeat[3] = v),
                "rep_n" => Some(t.repeat[4] = v),
                "wave_a" => Some(t.wave[0] = v),
                "wave_b" => Some(t.wave[1] = v),
                "wave_c" => Some(t.wave[2] = v),
                "mouth_near" => Some(t.mouth_dist[0] = v),
                "mouth_far" => Some(t.mouth_dist[1] = v),
                "mouth_high" => Some(t.mouth[0] = v),
                "mouth_med" => Some(t.mouth[1] = v),
                "mouth_low" => Some(t.mouth[2] = v),
                "face_lip_high" => Some(t.lip[0] = v),
                "face_lip_med" => Some(t.lip[1] = v),
                "face_lip_low" => Some(t.lip[2] = v),
                "land_perfect" => Some(t.land[0] = v),
                "land_regular" => Some(t.land[1] = v),
                "land_sloppy" => Some(t.land[2] = v),
                "land_junk" => Some(t.land[3] = v),
                "meter_fill_rate" => Some(t.div = i),
                "meter_fill_rate_face" => Some(t.div_face = i),
                "meter_drop_rate" => Some(t.drain = v),
                "meter_drop_rate_special" => Some(t.drain_full = v),
                "meter_drop_rate_special_face" => Some(t.drain_special = v),
                "meter_penalty_sloppy" => Some(t.pen_sloppy = v),
                "meter_penalty_junk" => Some(t.pen_junk = v),
                "meter_perfect_bonus" => Some(t.grace = v),
                "flag_series_from_floater" => Some(t.floater = v),
                "flag_series_to_fakey" => Some(t.fakie = v),
                "face_at_mouth" => Some(t.face_at_mouth = v),
                "cap_link" => Some(t.cap_link = i),
                "cap_cool" => Some(t.cap_cool = i),
                _ => None,
            };
            t.keys_read += usize::from(hit.is_some());
        }
        t
    }

    /// `T[min(n, 16)]`.
    fn t(&self, n: i32) -> f32 {
        self.count[n.clamp(0, 16) as usize]
    }
}

static SPECIALS_UNLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The unlock test `FUN_00561e60` (SCORE.md 8) for the matcher's flag-0x80
/// rows. The game looks the row up in a save (the career's or the session
/// table `0x7119e0`); a clean-room port has none, so this is a port option:
/// the specials are unlocked unless [`set_specials_unlocked`] says not. The
/// matcher requires the meter's full byte either way.
pub fn specials_unlocked() -> bool {
    SPECIALS_UNLOCKED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Set the port option [`specials_unlocked`].
pub fn set_specials_unlocked(on: bool) {
    SPECIALS_UNLOCKED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The install's scoring constants (the start-up's `FUN_004f5f00`), by the
/// install's id. They are read per install and carried by each
/// [`WaveSetup`] (`WaveSetup::tuning`), so two sessions on different
/// installs each score with their own; there is no process-wide slot.
static TUNINGS: Mutex<BTreeMap<u64, Option<Arc<Tuning>>>> = Mutex::new(BTreeMap::new());

/// The install's scoring constants; `None` when it has no scoring table
/// (the score then does not run: a recording's step keeps the record's
/// score words). Cached by the install's id when it has one.
pub fn tuning_of(inst: &dyn crate::install::Install) -> Option<Arc<Tuning>> {
    let id = inst.id();
    if let Some(id) = id {
        if let Some(t) = TUNINGS.lock().ok().and_then(|m| m.get(&id).cloned()) {
            return t;
        }
    }
    let t = crate::scoring::read_tuning_in(inst)
        .ok()
        .map(|table| Arc::new(Tuning::with_table(&table)));
    if let (Some(id), Ok(mut m)) = (id, TUNINGS.lock()) {
        m.insert(id, t.clone());
    }
    t
}

/// True when the install at `game_dir` has a scoring table.
pub fn install(game_dir: &Path) -> bool {
    tuning_of(&crate::install::DirInstall::new(game_dir)).is_some()
}

// ---------------------------------------------------------------------------
// The combo (C = S+0x1b4)
// ---------------------------------------------------------------------------

/// An entry (`FUN_004f5990`'s defaults; SCORE.md 2.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    /// `E+0`: 0 trick row, 1 event.
    pub kind: u8,
    /// `E+4`: the row or the event id.
    pub id: i32,
    /// `E+8`: 1 facing the mouth, 2 over the repetition cap.
    pub eflags: u32,
    /// `E+0xc`: hold.
    pub hold: f32,
    /// `E+0x10`: the entry's half-turns.
    pub n: i32,
    /// `E+0x14`: the mouth band when added.
    pub mouth: f32,
    /// `E+0x18`: the lip (0.5 when added).
    pub lip: f32,
    /// `E+0x1c`: the row's session count before this entry.
    pub prior: i32,
}

impl Entry {
    fn new(kind: u8, id: i32, mouth: f32, prior: i32, eflags: u32) -> Entry {
        Entry { kind, id, eflags, hold: 0.0, n: 0, mouth, lip: 0.5, prior }
    }
}

/// A chain (`FUN_004f5540`'s defaults).
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    /// `K+0x10`: half-turns.
    pub n: i32,
    /// `K+0x14`: landing class (0 perfect, 1 regular, 2 sloppy, 3 junk).
    pub land: i32,
    /// `K+0x18`: 1 from a floater, 2 landed fakie, 4 an air with no trick.
    pub flags: u32,
    pub entries: Vec<Entry>,
}

impl Default for Chain {
    fn default() -> Chain {
        Chain { n: 0, land: 1, flags: 0, entries: Vec::new() }
    }
}

/// The live combo: at least one chain (the bank leaves one empty chain).
#[derive(Debug, Clone, PartialEq)]
pub struct Combo {
    pub chains: Vec<Chain>,
}

impl Default for Combo {
    fn default() -> Combo {
        Combo { chains: vec![Chain::default()] }
    }
}

const TAG: u32 = 0x3142_4d43;
const ENTRY_BYTES: usize = 20;
const CHAIN_BYTES: usize = 8;

fn checksum(b: &[u8]) -> u32 {
    b.iter().fold(0x811c_9dc5u32, |h, &x| (h ^ u32::from(x)).wrapping_mul(0x0100_0193))
}

impl Combo {
    /// The combo the player region's tail holds; `None` when it holds none
    /// (a recording's heap bytes).
    pub fn read(pl: &[u8]) -> Option<Combo> {
        let s = pl.get(o::STORE..o::STORE_END)?;
        if ru(s, 0) != TAG {
            return None;
        }
        let len = ru(s, 4) as usize;
        let body = s.get(12..12 + len)?;
        if ru(s, 8) != checksum(body) {
            return None;
        }
        let mut chains = Vec::new();
        let mut at = 0usize;
        let nc = *body.first()? as usize;
        at += 1;
        for _ in 0..nc {
            let c = body.get(at..at + CHAIN_BYTES)?;
            let n = i32::from(i16::from_le_bytes([c[0], c[1]]));
            let land = i32::from(c[2]);
            let flags = u32::from(c[3]);
            let ne = c[4] as usize;
            at += CHAIN_BYTES;
            let mut entries = Vec::with_capacity(ne);
            for _ in 0..ne {
                let e = body.get(at..at + ENTRY_BYTES)?;
                entries.push(Entry {
                    kind: e[0],
                    id: i32::from(e[1]),
                    eflags: u32::from(e[2]),
                    n: i32::from(i16::from_le_bytes([e[4], e[5]])),
                    prior: i32::from(i16::from_le_bytes([e[6], e[7]])),
                    hold: rf(e, 8),
                    mouth: rf(e, 12),
                    lip: rf(e, 16),
                });
                at += ENTRY_BYTES;
            }
            chains.push(Chain { n, land, flags, entries });
        }
        if chains.is_empty() {
            return None;
        }
        Some(Combo { chains })
    }

    /// Store the combo in the player region's tail. A combo past the
    /// store's room keeps its newest chains (the store holds 70 entries;
    /// the game's limit is 32 chains of 64).
    pub fn write(&self, pl: &mut [u8]) {
        let room = o::STORE_END - o::STORE - 12;
        let mut first = 0;
        while first + 1 < self.chains.len() && self.size_from(first) > room {
            first += 1;
        }
        if self.size_from(first) > room {
            super::ride::note("unported:combo past the engine's store");
        }
        let mut body = vec![(self.chains.len() - first) as u8];
        for c in &self.chains[first..] {
            let ne = c.entries.len().min(255);
            body.extend_from_slice(&(c.n.clamp(-32768, 32767) as i16).to_le_bytes());
            body.push(c.land as u8);
            body.push(c.flags as u8);
            body.push(ne as u8);
            body.extend_from_slice(&[0, 0, 0]);
            for e in c.entries.iter().take(ne) {
                body.push(e.kind);
                body.push(e.id as u8);
                body.push(e.eflags as u8);
                body.push(0);
                body.extend_from_slice(&(e.n.clamp(-32768, 32767) as i16).to_le_bytes());
                body.extend_from_slice(&(e.prior.clamp(-32768, 32767) as i16).to_le_bytes());
                body.extend_from_slice(&e.hold.to_le_bytes());
                body.extend_from_slice(&e.mouth.to_le_bytes());
                body.extend_from_slice(&e.lip.to_le_bytes());
            }
        }
        body.truncate(room);
        if pl.len() < o::STORE_END {
            return;
        }
        wu(pl, o::STORE, TAG);
        wu(pl, o::STORE + 4, body.len() as u32);
        wu(pl, o::STORE + 8, checksum(&body));
        pl[o::STORE + 12..o::STORE + 12 + body.len()].copy_from_slice(&body);
    }

    fn size_from(&self, first: usize) -> usize {
        1 + self.chains[first..]
            .iter()
            .map(|c| CHAIN_BYTES + ENTRY_BYTES * c.entries.len())
            .sum::<usize>()
    }

    /// `FUN_004f5390`: any entry.
    pub fn any(&self) -> bool {
        self.chains.iter().any(|c| !c.entries.is_empty())
    }

    /// `FUN_004f53c0(row)`: trick entries of `row`.
    fn count_of(&self, row: i32) -> i32 {
        self.chains
            .iter()
            .flat_map(|c| &c.entries)
            .filter(|e| e.kind == 0 && e.id == row)
            .count() as i32
    }

    fn tail(&mut self) -> &mut Chain {
        if self.chains.is_empty() {
            self.chains.push(Chain::default());
        }
        self.chains.last_mut().expect("a chain")
    }
}

// ---------------------------------------------------------------------------
// Values (SCORE.md 4)
// ---------------------------------------------------------------------------

/// What the values read: the constants, the trick rows and the wave letter.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub t: &'a Tuning,
    pub rows: &'a [TrickRow],
    /// `FUN_004f5510`: the wave letter's factor.
    pub wave: f32,
}

impl Ctx<'_> {
    fn flags(&self, row: i32) -> u32 {
        usize::try_from(row).ok().and_then(|r| self.rows.get(r)).map_or(0, |r| r.flags)
    }

    /// `FUN_004f59c0`: an entry's points (`0x4f5ba6..0x4f5bbc`, f32 at each
    /// product, then `ftol`).
    pub fn entry_points(&self, e: &Entry) -> i32 {
        let t = self.t;
        if e.eflags & 2 != 0 {
            return 0;
        }
        if e.kind != 0 {
            return event_points(e.id);
        }
        let Some(r) = usize::try_from(e.id).ok().and_then(|i| self.rows.get(i)) else {
            return 0;
        };
        let f = r.flags;
        let band = |x: f32, tab: &[f32; 3]| {
            if x < third() {
                tab[0]
            } else if x <= two_thirds() {
                tab[1]
            } else {
                tab[2]
            }
        };
        let mo = if f & 4 != 0 { 1.0 } else { band(e.mouth, &t.mouth) };
        let hd = if f & 0x12 != 0 { e.hold } else { 1.0 };
        let n = if e.n < 1 { 1.0 } else { t.t(e.n) };
        let rep = if MODE_WORD == 1 {
            1.0
        } else {
            let tab = if f & 1 != 0 { &t.repeat1 } else { &t.repeat };
            tab[e.prior.clamp(0, 4) as usize]
        };
        let fm = if e.eflags & 1 != 0 && f & 1 != 0 { t.face_at_mouth } else { 1.0 };
        let l = if f & 1 != 0 { band(e.lip, &t.lip) } else { 1.0 };
        let mut v: f32 = l * fm;
        v *= rep;
        v *= n;
        v *= hd;
        v *= mo;
        v *= r.points as f32;
        v as i32
    }

    /// `FUN_004f5bf0`: an entry's share of the meter.
    fn entry_share(&self, e: &Entry) -> f32 {
        let p = self.entry_points(e) as f32;
        if e.kind == 0 {
            if e.id == 3 {
                return ROW3_SHARE;
            }
            if self.flags(e.id) & 1 != 0 {
                return p / self.t.div_face as f32;
            }
        }
        p / self.t.div as f32
    }

    /// `FUN_004f5930`: a chain's multiplier (`0x4f5970..0x4f5980`).
    fn chain_mult(&self, c: &Chain) -> f32 {
        let t = self.t;
        let land = t.land[c.land.clamp(0, 3) as usize];
        let fk = if c.flags & 2 != 0 { t.fakie } else { 1.0 };
        let fl = if c.flags & 1 != 0 { t.floater } else { 1.0 };
        let v: f32 = land * t.t(c.n);
        (v * fk) * fl
    }

    /// `FUN_004f50f0` / `FUN_004f51b0`: the combo's meter value; a chain
    /// landed perfect counts twice (`FUN_004f55f0`, `0x4f5636`).
    pub fn meter_value(&self, c: &Combo) -> f32 {
        let mut tot = 0.0f32;
        for ch in &c.chains {
            let mut s = 0.0f32;
            for e in &ch.entries {
                s = self.entry_share(e) + s;
            }
            let v = self.chain_mult(ch) * s;
            tot = (if ch.land == 0 { v + v } else { v }) + tot;
        }
        self.wave * tot
    }

    /// `FUN_004f50c0`: the combo's points when banked.
    pub fn combo_points(&self, c: &Combo) -> i32 {
        let mut base = 0.0f32;
        for ch in &c.chains {
            let mut s = 0.0f32;
            for e in &ch.entries {
                s += self.entry_points(e) as f32;
            }
            base += ((self.chain_mult(ch) * s) as i32) as f32;
        }
        let b = (self.wave * base) as i32;
        // FUN_004f52b0: the multiplier X, plus C+4 (always 0).
        let knee = self.t.cap_link as f32;
        let mut x = 0.0f32;
        for e in c.chains.iter().flat_map(|ch| &ch.entries) {
            let counted = (e.kind == 0 && self.flags(e.id) & 0x20000 == 0 && e.eflags & 2 == 0)
                || (e.kind == 1 && e.id == 0x40);
            if counted {
                x += if x < knee { 1.0 } else { 0.5 };
            }
        }
        if x <= 1.0 {
            x = 1.0;
        }
        ((b as f32) * x) as i32
    }
}

/// `FUN_004f5510`: the factor of the wave's letter (A, B, C; other -> B).
pub fn letter_factor(t: &Tuning, setup: &WaveSetup) -> f32 {
    match setup.row.score.trim() {
        "A" | "a" => t.wave[0],
        "C" | "c" => t.wave[2],
        _ => t.wave[1],
    }
}

// ---------------------------------------------------------------------------
// The score object and the meter on a player region
// ---------------------------------------------------------------------------

/// S and M on a player region, with the combo read out of its store.
pub struct Score<'p, 'c> {
    pub pl: &'p mut [u8],
    pub cx: Ctx<'c>,
    pub combo: Combo,
}

impl<'p, 'c> Score<'p, 'c> {
    pub fn open(pl: &'p mut [u8], cx: Ctx<'c>) -> Self {
        let combo = Combo::read(pl).unwrap_or_default();
        Score { pl, cx, combo }
    }

    /// Store the combo and its chain count (`C+0x10`).
    pub fn close(self) {
        wu(self.pl, o::CHAIN_COUNT, self.combo.chains.len() as u32);
        self.combo.write(self.pl);
    }

    fn value(&self) -> f32 {
        self.cx.meter_value(&self.combo)
    }

    // --- M -------------------------------------------------------------

    pub fn meter(&self) -> f32 {
        rf(self.pl, o::VALUE)
    }
    pub fn full(&self) -> bool {
        rb(self.pl, o::FULL) != 0
    }

    /// `FUN_004f6d80(v)`.
    pub fn meter_set(&mut self, v: f32) {
        let mut v = v;
        if v < FULL_CLEAR {
            wb(self.pl, o::FULL, 0);
            wf(self.pl, o::CLOCK, 0.0);
        }
        if v < 0.0 {
            v = 0.0;
        } else if v > 1.0 {
            v = 1.0;
        }
        wf(self.pl, o::VALUE, v);
        if v == 1.0 {
            // Sound 0x68 on the rising edge (not modelled).
            wb(self.pl, o::FULL, 1);
        }
    }

    /// `FUN_004f6d20(d)`: the meter rises by a positive change only.
    fn meter_add(&mut self, d: f32) {
        if d > 0.0 {
            let v = d + self.meter();
            self.meter_set(v);
        }
    }

    /// `FUN_004f6d50(d)`.
    fn meter_sub(&mut self, d: f32) {
        if d > 0.0 {
            let v = self.meter() - d;
            self.meter_set(v);
        }
    }

    /// `FUN_004f6ac0` (the respawn, `0x4cc0d4`): `M+8..M+0x28 := 0`.
    pub fn meter_reset(&mut self) {
        for off in (o::VALUE..=o::PERFECT).step_by(4) {
            wu(self.pl, off, 0);
        }
    }

    /// `FUN_0059b810(code, player, arg)` to S's and M's listeners.
    fn send(&mut self, code: u32, arg: u32) {
        match code {
            0 => self.s_landing(arg),
            1 => self.bank(false),
            3 => self.s_surface(),
            _ => {}
        }
        // M (`FUN_004f6c50`).
        match code {
            4 => {
                let k = ru(self.pl, o::EVENTS) as i32;
                let w = if (0..=5).contains(&k) { WINDOWS[k as usize] } else { WINDOW_REST };
                wf(self.pl, o::WINDOW, w);
                wu(self.pl, o::EVENTS, (k + 1) as u32);
            }
            0 => {
                let n = ru(self.pl, o::PERFECT);
                wu(self.pl, o::PERFECT, if arg & 1 != 0 { n.wrapping_add(1) } else { 0 });
            }
            7 => wu(self.pl, o::PERFECT, 0),
            _ => {}
        }
    }

    // --- S's methods (SCORE.md 5) ------------------------------------------

    /// `FUN_004f3fc0(row)`: a trick entry.
    pub fn trick(&mut self, row: i32) {
        if self.combo.tail().entries.len() >= MAX_ENTRIES {
            return;
        }
        let f = self.cx.flags(row);
        if f & 1 != 0 {
            self.send(4, 0);
            self.send(5, 0);
        }
        let before = self.value();
        let r = usize::try_from(row).ok().filter(|&r| r < ROWS);
        let prior = r.map_or(0, |r| ru(self.pl, o::COUNTS + 4 * r) as i32);
        let mut eflags = 0;
        if self.combo.count_of(row) >= self.cx.t.cap_cool && f & 0x3000 == 0 {
            eflags |= 2;
        }
        let mouth = rf(self.pl, o::MOUTH);
        self.combo.tail().entries.push(Entry::new(0, row, mouth, prior, eflags));
        let d = self.value() - before;
        self.meter_add(d);
        if let Some(r) = r {
            let c = ru(self.pl, o::COUNTS + 4 * r).wrapping_add(1);
            wu(self.pl, o::COUNTS + 4 * r, c);
        }
        // 0x4f411b: a flag-0x200 row after a flag-8 row without 0x200 in
        // the tail chain: the bonus event 0x40.
        if f & 0x200 != 0 {
            let cx = self.cx;
            let hit = self.combo.tail().entries.iter().any(|e| {
                let g = cx.flags(e.id);
                e.kind == 0 && g & 8 != 0 && g & 0x200 == 0
            });
            if hit {
                self.event(0x40);
            }
        }
        // 0x4f416d..: the sequence patterns (0x66f930) are not ported
        // (SCORE.md 13: read only in outline).
    }

    /// `FUN_004f4300(id)`: an event entry.
    pub fn event(&mut self, id: i32) {
        if self.combo.tail().entries.len() >= MAX_ENTRIES {
            return;
        }
        let id = if (0..0xad).contains(&id) { id } else { 0 };
        if let Some(last) = self.combo.tail().entries.last() {
            if last.kind == 1 && last.id == id {
                return;
            }
        }
        self.send(4, 0);
        self.send(5, 0);
        let before = self.value();
        let mouth = rf(self.pl, o::MOUTH);
        self.combo.tail().entries.push(Entry::new(1, id, mouth, 0, 0));
        let d = self.value() - before;
        self.meter_add(d);
    }

    /// `FUN_004f4550(id)` (`FUN_004f57c0` on the tail chain): an event
    /// entry `id` is already in the tail chain.
    pub fn tail_has_event(&mut self, id: i32) -> bool {
        self.combo.tail().entries.iter().any(|e| e.kind == 1 && e.id == id)
    }

    /// The level objects' adds (`FUN_004abc10`, `0x4abcbc..0x4abcd7`,
    /// `0x4ac156..0x4ac168`): `FUN_004f4300(id)` unless the tail chain
    /// holds `id` already.
    pub fn pier_event(&mut self, id: i32) {
        if !self.tail_has_event(id) {
            self.event(id);
        }
    }

    /// `FUN_004f4570(case, v, mask)`: the last entry of the newest
    /// non-empty chain, a trick whose row has all of `mask`.
    pub fn entry_word(&mut self, case: u32, v: f32, mask: u32) {
        let before = self.value();
        let cx = self.cx;
        let e = self
            .combo
            .chains
            .iter_mut()
            .rev()
            .find(|c| !c.entries.is_empty())
            .and_then(|c| c.entries.last_mut());
        if let Some(e) = e {
            if e.kind == 0 && cx.flags(e.id) & mask == mask {
                match case {
                    0 => e.lip = v,
                    1 => e.mouth = v,
                    2 => e.hold = v,
                    3 => e.hold += v,
                    _ => {}
                }
            }
        }
        let d = self.value() - before;
        self.meter_add(d);
    }

    /// `FUN_004f46a0(case, v, mask)`: the newest trick entry whose row has
    /// all of `mask`, newest chain first: case 9 `E+0x10 += v`, 10
    /// `E+0x10 := v` (SCORE.md 5; the F-turn awards).
    pub fn entry_count(&mut self, case: u32, v: i32, mask: u32) {
        let before = self.value();
        let cx = self.cx;
        let e = self
            .combo
            .chains
            .iter_mut()
            .rev()
            .flat_map(|c| c.entries.iter_mut().rev())
            .find(|e| e.kind == 0 && cx.flags(e.id) & mask == mask);
        if let Some(e) = e {
            match case {
                9 => e.n += v,
                10 => e.n = v,
                _ => {}
            }
        }
        let d = self.value() - before;
        self.meter_add(d);
    }

    /// `FUN_004f4790(case, v)`: the tail chain. Before is taken around the
    /// whole case (`0x4f47aa`, `0x4f486d..0x4f487f`), so the auto row of
    /// case 9/10 fills the meter twice: its own add, then this one.
    pub fn tail_word(&mut self, case: u32, v: i32) {
        let before = self.value();
        match case {
            9 | 10 => {
                let c = self.combo.tail();
                c.n = if case == 9 { c.n + v } else { v };
                let auto = c.entries.is_empty() && c.n > 0;
                let row = if c.flags & 4 != 0 { 0x12 } else { 0x11 };
                if auto {
                    self.trick(row);
                }
            }
            11 => self.combo.tail().land = v,
            12 => self.combo.tail().flags |= v as u32,
            _ => {}
        }
        let d = self.value() - before;
        self.meter_add(d);
    }

    /// `FUN_004f48a0(case, on)`: the tail chain's flags (4 -> 2, 5 -> 1,
    /// 6 -> 4).
    pub fn tail_flag(&mut self, case: u32, on: bool) {
        let before = self.value();
        let bit = match case {
            4 => 2,
            5 => 1,
            6 => 4,
            _ => 0,
        };
        let c = self.combo.tail();
        if on {
            c.flags |= bit;
        } else {
            c.flags &= !bit;
        }
        let d = self.value() - before;
        self.meter_add(d);
    }

    /// Event 3 (the surface changed; `FUN_004d6110` sends it after its
    /// writes).
    pub fn surface_event(&mut self) {
        self.send(3, 0);
    }

    /// `FUN_0059b810(0, player, grade)`: the landing grade, to S and M.
    pub fn landing(&mut self, grade: u32) {
        self.send(0, grade);
    }

    /// `FUN_0059b810(1, player, 0)`: the wipe-out, S's bail.
    pub fn wipe_out(&mut self) {
        self.send(1, 0);
    }

    /// The landing grade (code 0 to S, `0x4f3db6..0x4f3e8f`).
    fn s_landing(&mut self, grade: u32) {
        let n = self.combo.tail().n;
        if n >= 2 {
            wu(self.pl, o::LAND2, ru(self.pl, o::LAND2).wrapping_add(1));
        }
        if n >= 3 {
            wu(self.pl, o::LAND3, ru(self.pl, o::LAND3).wrapping_add(1));
        }
        let mut q = 1;
        if grade & 1 != 0 {
            q = 0;
        }
        if grade & 2 != 0 {
            q = 2;
        }
        if grade & 4 != 0 {
            q = 3;
        }
        self.tail_word(11, q);
        if grade & 0x10 != 0 {
            self.tail_flag(4, true);
        }
        if q == 2 && self.combo.any() {
            let p = self.cx.t.pen_sloppy;
            self.meter_sub(p);
        } else if q == 3 && self.combo.any() {
            let p = self.cx.t.pen_junk;
            self.meter_sub(p);
        }
    }

    /// The surface change (code 3 to S, `0x4f3e9e..0x4f3f9c`): with the
    /// meter full a new chain, else the bank.
    fn s_surface(&mut self) {
        if self.full() {
            self.send(6, 1);
            if self.combo.chains.len() < MAX_CHAINS {
                self.combo.chains.push(Chain::default());
            }
        } else {
            self.bank(true);
        }
    }

    /// `FUN_004f4990(landed)`: the bank (SCORE.md 7), mode word 1.
    pub fn bank(&mut self, landed: bool) {
        wb(self.pl, o::KINDS, 0);
        wu(self.pl, o::LAST, 0);
        wu(self.pl, o::LAST_ENTRIES, 0);
        for k in 0..3 {
            wu(self.pl, o::LAST_SUB + 4 * k, 0);
        }
        let cx = self.cx;
        if landed {
            let pts = cx.combo_points(&self.combo);
            if pts > ru(self.pl, o::BEST) as i32 {
                // The copy to S+0x190 (FUN_004f5400) is not kept.
                wu(self.pl, o::BEST, pts as u32);
            }
            let mut seen = 0u32;
            for e in self.combo.chains.iter().flat_map(|c| &c.entries) {
                if e.kind != 0 {
                    continue;
                }
                let f = cx.flags(e.id);
                if f & 0x80 != 0 {
                    wu(self.pl, o::S1E8, 1);
                }
                seen |= f & 0xf;
                if seen == 0xf {
                    wb(self.pl, o::KINDS, 1);
                }
            }
            // 0x4f4d57: the total := points (mode 1).
            wu(self.pl, o::TOTAL, pts as u32);
            wu(self.pl, o::LAST, pts as u32);
            // *Inference*: FUN_004f5340 counts the combo's entries.
            let n: usize = self.combo.chains.iter().map(|c| c.entries.len()).sum();
            wu(self.pl, o::LAST_ENTRIES, n as u32);
        } else {
            for e in self.combo.chains.iter().flat_map(|c| &c.entries) {
                if e.kind != 0 {
                    continue;
                }
                if let Some(r) = usize::try_from(e.id).ok().filter(|&r| r < ROWS) {
                    let c = ru(self.pl, o::COUNTS + 4 * r).wrapping_sub(1);
                    wu(self.pl, o::COUNTS + 4 * r, c);
                }
                if cx.flags(e.id) & 0x20 != 0 {
                    wu(self.pl, o::S1E8, 2);
                }
            }
            // 0x4f4e5b (mode 1): the total := 0.
            wu(self.pl, o::TOTAL, 0);
        }
        self.send(6, u32::from(landed));
        self.send(7, u32::from(landed));
        self.combo = Combo::default();
    }

    // --- The end of the player update ------------------------------------

    /// `FUN_004f6ae0(h, s, id, c)`, `0x4cc55b` (SCORE.md 6.2).
    pub fn meter_update(&mut self, h: f32, s: u32, id: i32) {
        let t = self.cx.t;
        let c = self.combo.count_of(id);
        wu(self.pl, o::M_SURFACE, s);
        let busy = s == 1 || s == 2 || id != -1;
        wb(self.pl, o::BUSY, u8::from(busy));
        let full = self.full();
        let tf = if full { h + rf(self.pl, o::TIME_FULL) } else { 0.0 };
        wf(self.pl, o::TIME_FULL, tf);
        let mut drain = None;
        if !full {
            if s != 2 {
                drain = Some(t.drain * h);
            }
        } else if s != 1 && s != 2 {
            if id != -1 && self.cx.flags(id) & 0x80 != 0 {
                drain = Some(t.drain_special * h);
            } else if !(busy && c < 4) {
                let clock = h + rf(self.pl, o::CLOCK);
                wf(self.pl, o::CLOCK, clock);
                let g = ru(self.pl, o::PERFECT) as i32 as f32 * t.grace;
                let x = if clock < g { clock } else { (clock - g).max(0.0) };
                drain = Some((t.drain_full * x) * h);
            }
        }
        if let Some(d) = drain {
            self.meter_sub(d);
        }
        let w = rf(self.pl, o::WINDOW);
        if s == 0 && !busy && w > 0.0 {
            let w = w - h;
            if w < 0.0 {
                wu(self.pl, o::EVENTS, 0);
                wf(self.pl, o::WINDOW, 0.0);
            } else {
                wf(self.pl, o::WINDOW, w);
            }
        }
    }

    /// `FUN_004f3ca0(h)`, `0x4cc567`: clear `S+0x1e8`, the bank at the
    /// window's end, `S+0x1dc := P+0xfc`. The cash-in (action `0xc1`) is
    /// not in `Inputs` and is not ported.
    pub fn score_update(&mut self) {
        let k = ru(self.pl, o::S1E8);
        if k == 1 || k == 2 {
            wu(self.pl, o::S1E8, 0);
        }
        let s = ru(self.pl, o::SURFACE);
        let open = rf(self.pl, o::WINDOW) > WINDOW_OPEN;
        if s == 0 && !open && !self.full() && self.combo.any() {
            self.bank(true);
        }
        wu(self.pl, o::SURFACE_SEEN, s);
    }
}

/// `FUN_004d6170`: the running trick (mode 7: `0x14` in state `0x4e`, else
/// `P+0x1974`, or `P+0x1990` when that is -1; otherwise `P+0x1814`).
fn running_trick(pl: &[u8]) -> i32 {
    if ru(pl, o::MODE) == 7 {
        if ru(pl, o::STATE) == 0x4e {
            return 0x14;
        }
        let r = ru(pl, o::TUBE_TRICK) as i32;
        return if r == -1 { ru(pl, o::TUBE_TRICK2) as i32 } else { r };
    }
    ru(pl, o::CURRENT) as i32
}

/// Run `f` on the score object of a region, with the install's constants
/// and `setup`'s trick rows and wave letter. `None` (nothing runs) without
/// the constants or the trick table.
pub fn on_region<R>(pl: &mut [u8], setup: &WaveSetup, f: impl FnOnce(&mut Score) -> R) -> Option<R> {
    let t = setup.tuning.clone()?;
    let rows = setup.tricks.clone()?;
    let cx = Ctx { t: &t, rows: &rows.rows, wave: letter_factor(&t, setup) };
    let mut s = Score::open(pl, cx);
    let r = f(&mut s);
    s.close();
    Some(r)
}

/// Run `f` on the step's score object (the call sites' entry).
pub(super) fn with<R>(sim: &mut Sim, f: impl FnOnce(&mut Score) -> R) -> Option<R> {
    let setup = sim.world.setup?;
    on_region(&mut sim.pl, setup, f)
}

/// The manager update's pier check on the rider the player update left
/// (`FUN_004abc10`, LEVEL_BRANCHES.md 6.2; [`super::objects::Play::pier_frame`]),
/// then its events on the score object. Nothing on another level, with no
/// list, or without the score constants.
pub fn pier_frame(play: &mut super::objects::Play, rider: &mut RiderState, setup: &WaveSetup) {
    let Some(board) = super::ride::board_node_t(rider) else {
        return;
    };
    let ev = play.pier_frame(setup.level, &mut rider.raw_player, board);
    if ev.is_empty() {
        return;
    }
    on_region(&mut rider.raw_player, setup, |s| {
        for id in ev {
            s.pier_event(id);
        }
    });
}

/// The score's part of a frame that the step does not run, on the rider
/// the step left (`next`), from the rider it started from (`now`):
///
/// 1. a crash entry (mode 3 now, not before): `FUN_004b0520`'s meter reset
///    (`0x4b05a6`) and the bail (event 1, `0x4b0723`); the assisted crash
///    (`air/landing.rs`) already ran both, and a second bail of an empty
///    combo changes nothing;
/// 2. the respawn (mode 3 left): `FUN_004f6ac0`;
/// 3. the meter update and the score update (`0x4cc531..0x4cc567`).
///
/// The crash's reset and bail run here after the frame's other adds, where
/// the game runs them before the adds that follow the crash in the frame
/// (the wipe-out events, which no family adds yet).
pub fn frame_end(now: &RiderState, next: &mut RiderState, h: f32, setup: &WaveSetup) {
    let m0 = ru(&now.raw_player, o::MODE);
    let pl = &mut next.raw_player;
    let m1 = ru(pl, o::MODE);
    let id = running_trick(pl);
    on_region(pl, setup, |s| {
        if m1 == 3 && m0 != 3 {
            s.meter_set(0.0);
            s.send(1, 0);
        }
        if m0 == 3 && m1 != 3 {
            s.meter_reset();
        }
        let surf = ru(s.pl, o::SURFACE);
        s.meter_update(h, surf, id);
        s.score_update();
    });
}

// ---------------------------------------------------------------------------
// The call sites' helpers
// ---------------------------------------------------------------------------

impl Sim<'_> {
    /// `FUN_004d6110(kind)`: `P+0x100 := P+0xfc`, `P+0xfc := kind`; a
    /// change sends event 3 to the score object (`0x4d6110..0x4d6145`).
    pub(super) fn set_surface(&mut self, kind: u32) {
        let last = ru(&self.pl, o::SURFACE);
        wu(&mut self.pl, o::SURFACE_LAST, last);
        wu(&mut self.pl, o::SURFACE, kind);
        if last != kind {
            with(self, |s| s.surface_event());
        }
    }

    /// `FUN_004f4570(3, h, 0)` on the score object: the last trick's hold
    /// grows by the frame's step (the `0xe` arm `0x4d054a`, the `0x48` arm
    /// `0x4d0d75`).
    pub(super) fn score_hold(&mut self) {
        self.score_hold_mask(0);
    }

    /// `FUN_004f4570(3, h, mask)`: the tube's holds (`0x1000`, `0x2000`).
    pub(super) fn score_hold_mask(&mut self, mask: u32) {
        let h = self.h;
        with(self, |s| s.entry_word(3, h, mask));
    }

    /// `FUN_004f3fc0(row)` on the score object.
    pub(super) fn score_trick(&mut self, row: i32) {
        with(self, |s| s.trick(row));
    }

    /// `FUN_004f53c0(row)`: the live combo's trick entries of `row`;
    /// `None` without the score object.
    pub(super) fn combo_count(&mut self, row: i32) -> Option<i32> {
        with(self, |s| s.combo.count_of(row))
    }

    /// The tube's depth events `FUN_004f4300(2 level)` (`0x4da863`) and
    /// `(2 level + 1)` (`0x4da8a1`). Level 0 stands in for the BEACHDATA
    /// row (see [`Sim::over_the_back_event`]): every level gives 200 and
    /// 300.
    pub(super) fn tube_depth_event(&mut self, second: bool) {
        self.score_event(i32::from(second));
    }

    /// `FUN_004f4300(id)` on the score object.
    pub(super) fn score_event(&mut self, id: i32) {
        with(self, |s| s.event(id));
    }

    /// The `0x57` entry's `FUN_004f4300(0x5f + level)` (`0x4d0ba9`), `level`
    /// = `[*0x71bff4 + 0x268]`, the BEACHDATA row. The row's index is not in
    /// the wave setup; every level `0..=0x18` gives an event worth 750 (the
    /// table `0x633300`) and the event's id is only compared with the
    /// previous entry's (one level in a session), so level 0 stands in.
    pub(super) fn over_the_back_event(&mut self) {
        self.score_event(0x5f);
    }

    /// `FUN_004d9790` (JTURN.md 2 step 4; the mode-2 prologue's call at
    /// `0x4cfe0c`, mode 5's in its own prologue): outside zone 9, or with
    /// `FUN_004da5c0` false, the bytes `0x19a2`, `0x19a3` := 0. Else, `f`
    /// the rider node's offset from marker `0x35` along the unit `0x35 ->
    /// 0x36` line of length `L`: `f > 0.35 L` with `0x19a2` set and
    /// `0x19a3` clear: `FUN_004f4300(2 level + 1)`, `0x19a3 := 1`; then
    /// `f > 0.15 L` with `0x19a2` clear: `FUN_004f4300(2 level)`,
    /// `0x19a2 := 1` (`0x4d98b3`, `0x4d98fa`; level 0 stands in, see
    /// [`Sim::over_the_back_event`]). The markers are the step's wave's
    /// (`wave2`); without it nothing is added. The sounds are not modelled.
    pub(super) fn d9790(&mut self) {
        if self.zone() != 9 || !self.marker28_below() {
            wb(&mut self.pl, BONUS1, 0);
            wb(&mut self.pl, BONUS2, 0);
            return;
        }
        let at = |i: usize| -> Option<[f32; 3]> {
            let e = self.world.wave.extra.as_deref()?;
            let o = super::surface::wave2::MARKERS + 32 * i;
            (e.len() >= o + 20).then(|| [rf(e, o + 8), rf(e, o + 12), rf(e, o + 16)])
        };
        let (Some(a), Some(b)) = (at(0x35), at(0x36)) else {
            super::ride::note("unported:FUN_004d9790 markers (no wave2)");
            return;
        };
        let mut u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let l = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
        if 0.0 < l {
            let k = 1.0 / l;
            u = [u[0] * k, u[1] * k, u[2] * k];
        }
        let n = self.now_node;
        let f = (n[0] - a[0]) * u[0] + (n[1] - a[1]) * u[1] + (n[2] - a[2]) * u[2];
        if DEPTH_FAR * l < f && rb(&self.pl, BONUS2) == 0 && rb(&self.pl, BONUS1) != 0 {
            self.score_event(1);
            wb(&mut self.pl, BONUS2, 1);
        }
        if f <= DEPTH_NEAR * l || rb(&self.pl, BONUS1) != 0 {
            return;
        }
        self.score_event(0);
        wb(&mut self.pl, BONUS1, 1);
    }

    /// The mouth band, the start of the board update `FUN_004d78b0`
    /// (`0x4d78b0..0x4d79c4`, SCORE.md 4.5): `x` = `[P+0x374]+0x20`, the
    /// body's position x after this frame's RK4 (RIDER_STEP.md: `P+0x374`
    /// is the body pointer; SCORE.md calls it the board node, and record
    /// N's board node lags the recorded band by a frame), `d` its distance from the break segments of the table's list
    /// 2 (`0x90ce2c + 0x18 i`, count `[0x90ce5c]`): 0 inside one, before
    /// the first `|x - start0|`, between two the nearer edge, past the last
    /// `x - end_last`; with no segment `|x - [0x90cd38]|` (list 0's first
    /// end). `S+0x1e4` := 0 when `d <= mouth_near`, 0.5 when
    /// `d <= mouth_far`, else 1 (`FUN_004f4960`). The table is the one the
    /// step reads (`duck::step_table`: the ends the draw after record N
    /// wrote, the counts of tick N+1); without record N's wave, or with an
    /// end never drawn, `S+0x1e4` keeps its value.
    pub(super) fn mouth_band(&mut self) {
        let (Some(setup), Some(prev), Some(t)) = (self.world.setup, self.world.prev_wave, self.world.setup.and_then(|s| s.tuning.clone())) else {
            return;
        };
        let x = self.pos()[0];
        let (table, _) = super::duck::step_table(setup, prev, self.world.wave, x, None);
        let l = &table.lists[2];
        let d = if l.n == 0 {
            match table.lists[0].b[0] {
                Some(e) => (x - e).abs(),
                None => {
                    super::ride::note("unported:mouth band (no end drawn)");
                    return;
                }
            }
        } else {
            let n = l.n.min(super::duck::MAX_SEGMENTS);
            let mut seg = Vec::with_capacity(n);
            for i in 0..n {
                match (l.a[i], l.b[i]) {
                    (Some(a), Some(b)) => seg.push((a, b)),
                    _ => {
                        super::ride::note("unported:mouth band (no end drawn)");
                        return;
                    }
                }
            }
            let mut d = None;
            if x < seg[0].0 {
                d = Some((x - seg[0].0).abs());
            }
            for (i, &(a, b)) in seg.iter().enumerate() {
                if d.is_some() {
                    break;
                }
                if a <= x && x <= b {
                    d = Some(0.0);
                } else if let Some(&(na, _)) = seg.get(i + 1) {
                    if b < x && x < na {
                        d = Some((x - b).min(na - x));
                    }
                }
            }
            d.unwrap_or(x - seg[n - 1].1)
        };
        let v = if d <= t.mouth_dist[0] {
            0.0
        } else if d <= t.mouth_dist[1] {
            0.5
        } else {
            1.0
        };
        wf(&mut self.pl, o::MOUTH, v);
    }

    /// `FUN_004cd2a0(full)`, the carve family (SCORE.md 5; the row choice
    /// read at `0x4cd2a0..0x4cd351`): `f` = `(0, 0, 1)` through node2's
    /// matrix; facing the break (`f.x > 0` with the level's break flag, or
    /// `f.x < 0` without) gives row `0x57` (`f.z > 0`) or `0x55`, else
    /// `0x56` or `0x54`; then the lip `FUN_004f4570(0, v, 0)` with `v` = 1
    /// when `full`, else the take-off ratio `FUN_004cdc10` times 0.5
    /// (`[0x669f84]`, the level table's `+0x84` set) or 0.55 (`[0x669f80]`).
    pub(super) fn carve_score(&mut self, full: bool, ratio: f32) {
        let f = self.node_rows[2];
        let flag = self.beach.breaks_right;
        let facing = (f[0] > 0.0 && flag) || (f[0] < 0.0 && !flag);
        let row = match (facing, f[2] > 0.0) {
            (true, true) => 0x57,
            (true, false) => 0x55,
            (false, true) => 0x56,
            (false, false) => 0x54,
        };
        let k = match self.tube_table() {
            Some(true) => CARVE_LIP_K40,
            Some(false) => CARVE_LIP_K,
            None => {
                super::ride::note("unported:carve lip (no BEACHDATA column 40)");
                CARVE_LIP_K
            }
        };
        let v = if full { 1.0 } else { ratio * k };
        with(self, |s| {
            s.trick(row);
            s.entry_word(0, v, 0);
        });
    }

    /// `FUN_004aeed0(rad, 0)`'s credit (`0x4aef43..0x4aef5f`):
    /// `FUN_004f4790(9, 1)` on the score object.
    pub(super) fn half_turn(&mut self) {
        with(self, |s| s.tail_word(9, 1));
    }

    /// `FUN_004aeed0(0, 1)` (`0x4aef26..0x4aef41`): one more half-turn when
    /// `|air_spin|` is within the tolerance of pi.
    pub(super) fn half_turn_landing(&mut self, spin: f32) {
        if PI - HALF_TURN_TOL < spin.abs() {
            self.half_turn();
        }
    }
}

#[cfg(test)]
#[path = "points_tests.rs"]
mod tests;
