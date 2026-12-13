//! The trick family: the trick-input matcher `FUN_004f1c30` in
//! `kspsOLD.exe` (through `FUN_004f1210`, `FUN_004f15c0`, `FUN_004f1b40`
//! and `FUN_004c8e40`), its flush `FUN_004f10a0` and the trick table it
//! reads. The account is `tools/compare/TRICK.md`. State 1, the arm that
//! plays a requested trick in the air, is mode 6's (`air/flip.rs`); it
//! reads the table through [`Sim::trick_row`].
//!
//! The player update `FUN_004cc400` runs the matcher once a frame, after
//! the idle timer and before the state machine `FUN_004d6f30` (PRIMER,
//! frame order), unless the mode is 1, 3, 4 or 8; `ride.rs`'s frame calls
//! [`Sim::trick_input`] there. The matcher object `T = P+0xe2c` lives in
//! the player bytes (the snapshot seeds it), and every field is read and
//! written in place, float32 where the binary keeps float32.
//!
//! The table (TRICK.md 3): the exe image holds each row's id, clips, flags
//! and type (`0x66c8e0`, stride `0x58`) and the surfers' trick lists
//! (`0x66a34c`, stride `0x28c`); the keys and the window are install data,
//! `TRICKDATA.DAT` in `SYSTEM.ST2`. Both are read from the install at run
//! time ([`load_table`], held by [`super::surface::WaveSetup::tricks`]):
//! no value of either is in this repository.
//!
//! Reads outside record N: none. The matcher reads record N's words and
//! the step's own stick, buttons and `h` (TRICK.md 9). The flushes and the
//! request-word clears of TRICK.md 4.1/4.2 are called by the arms that take
//! each transition ([`Sim::trick_flush`], [`Sim::trick_clear`]).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use super::exe_tables::ExeTables;
use crate::install::{DirInstall, Install};
use super::ride::{Sim, note, rb, rf, ru, wb, wf, wu};
use super::step::{Family, Handler};

#[cfg(test)]
mod tests;

/// The states this module steps: none (state 1 is mode 6's, `air/flip.rs`).
pub const STATES: [u32; 0] = [];

/// Every field read from record N+1 instead of computed: none.
pub const ORACLE_READS: &[&str] = &[];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "trick",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: ORACLE_READS,
    chain,
};

/// The chain dispatches no state to this family.
fn chain(_: u32) -> Option<Handler> {
    None
}

thread_local! {
    /// Whether the matcher's flag-0x80 rows need the special meter's full
    /// byte `P+0x1574` (`0x4f167b..0x4f1688`). On by default, as in the
    /// game; a session turns it off for play without the meter
    /// ([`hold_meter_gate`]).
    static METER_GATE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Sets whether the next steps on this thread test the full meter before a
/// flag-0x80 row (TRICK.md 12.3). The game always does; play has no special
/// meter, so the specials are always available there (owner's choice, plan
/// 10). Off skips only that test: the unlock test (`0x4f169d`,
/// [`super::points::specials_unlocked`]) still applies, and nothing else
/// sees a full meter (the stat bonus `FUN_004c8d20`, the score
/// `FUN_004f3ca0` and the meter update read the real byte).
pub fn hold_meter_gate(on: bool) {
    METER_GATE.with(|c| c.set(on));
}

fn meter_gate() -> bool {
    METER_GATE.with(|c| c.get())
}

// ---------------------------------------------------------------------------
// The trick table
// ---------------------------------------------------------------------------

/// `0x66c8e0`: the table's first row; rows are `0x58` bytes, 95 of them
/// (`FUN_00502a50` loops to `0x66e9d8`).
const ROW0: u32 = 0x0066_c8e0;
const STRIDE: u32 = 0x58;
pub const ROWS: usize = 95;
/// `0x66a34c`: the surfer table's field `+0x14`, 70 trick ids per surfer,
/// surfers `0x28c` bytes apart (TRICK.md 2.2).
const LISTS: u32 = 0x0066_a34c;
const LIST_STRIDE: u32 = 0x28c;
const LIST_LEN: usize = 70;
/// Surfer lists read (the surfer table has 14 rows, `SURFERDATA.DAT`; the
/// read stops at the end of the section).
const SURFERS: usize = 16;
/// The build the table is read from (`limits::load_crash_table`'s).
const PE_TIMESTAMP: u32 = 0x3f40_da1b;

/// `FUN_00502680`: the key names of `TRICKDATA.DAT` and their codes
/// (TRICK.md 2.0). A name not here leaves the key byte as the exe has it,
/// 0.
const KEY_NAMES: [(&str, u8); 19] = [
    ("PAD_U", 1),
    ("PAD_D", 2),
    ("PAD_L", 3),
    ("PAD_R", 4),
    ("PAD_UL", 5),
    ("PAD_UR", 6),
    ("PAD_DL", 7),
    ("PAD_DR", 8),
    ("PAD_CIRCLE", 9),
    ("PAD_CROSS", 10),
    ("PAD_TRIANGLE", 0xb),
    ("PAD_SQUARE", 0xc),
    ("PAD_L1", 0xd),
    ("PAD_L2", 0xe),
    ("PAD_R1", 0xf),
    ("PAD_R2", 0x10),
    ("PAD_NONE", 0xff),
    ("PAD_RELEASE", 0x11),
    ("PAD_LAUNCH", 0x12),
];

/// One row of the trick table as the game has it after `FUN_00502a50`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrickRow {
    /// `+0`: the id (the row index).
    pub id: i32,
    /// `+4`, `+8`: the clip and the second channel's clip.
    pub clip: i32,
    pub clip2: i32,
    /// `+0xc`: flags (TRICK.md 3).
    pub flags: u32,
    /// `+0x18`: the type (TRICK.md 2.2 step 3).
    pub ty: i32,
    /// `+0x1c..0x1e`: the three keys (install data).
    pub keys: [u8; 3],
    /// `+0x50`: the window, in frames of the scale `T+0x1d0` (install).
    pub window: i32,
    /// `+0x54`: the second int of the line (*inference*: the score).
    pub points: i32,
}

/// The trick table and the surfers' trick lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrickTable {
    pub rows: Vec<TrickRow>,
    /// The surfers' 70-id lists, in the matcher's order.
    pub lists: Vec<Vec<i32>>,
}

/// The bytes at virtual address `va` of a PE image of the expected build.
fn exe_at(d: &[u8], va: u32, n: usize) -> Option<&[u8]> {
    let u16_at = |o: usize| d.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |o: usize| d.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let pe = u32_at(0x3c)? as usize;
    if u32_at(pe + 8)? != PE_TIMESTAMP {
        return None;
    }
    let nsec = u16_at(pe + 6)? as usize;
    let opt = u16_at(pe + 20)? as usize;
    let base = u32_at(pe + 24 + 28)?;
    let mut off = pe + 24 + opt;
    for _ in 0..nsec {
        let va0 = u32_at(off + 12)?;
        let rsz = u32_at(off + 16)?;
        let raw = u32_at(off + 20)?;
        let start = base.wrapping_add(va0);
        if start <= va && u64::from(va) + n as u64 <= u64::from(start) + u64::from(rsz) {
            let at = (raw + (va - start)) as usize;
            return d.get(at..at + n);
        }
        off += 40;
    }
    None
}

/// The table out of the executable's image and the `TRICKDATA.DAT` text:
/// each line parsed as `"%[^,], %[^,], %[^,], %d, %d, "` (`0x679034`), the
/// names mapped by `FUN_00502680`.
pub fn table_from(exe: &[u8], trickdata: &[u8]) -> Option<TrickTable> {
    table_with(
        |r| exe_at(exe, ROW0 + r as u32 * STRIDE, ROW_USED),
        |s| exe_at(exe, LISTS + s as u32 * LIST_STRIDE, 4 * LIST_LEN),
        trickdata,
    )
}

/// The bytes of each row the table reads (`+0` .. `+0x1c`).
pub(crate) const ROW_USED: usize = 0x1c;
pub(crate) const LIST_BYTES: usize = 4 * LIST_LEN;
pub(crate) const LISTS_MAX: usize = SURFERS;

/// [`table_from`] over the row and list bytes, however they are held.
fn table_with<'a>(
    row_at: impl Fn(usize) -> Option<&'a [u8]>,
    list_at: impl Fn(usize) -> Option<&'a [u8]>,
    trickdata: &[u8],
) -> Option<TrickTable> {
    let text = String::from_utf8_lossy(trickdata);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut rows = Vec::with_capacity(ROWS);
    for r in 0..ROWS {
        let b = row_at(r)?;
        let w = |i: usize| i32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        let f: Vec<&str> = lines.get(r)?.split(',').map(str::trim).collect();
        if f.len() < 5 {
            return None;
        }
        let key = |s: &str| KEY_NAMES.iter().find(|k| k.0 == s).map_or(0, |k| k.1);
        rows.push(TrickRow {
            id: w(0),
            clip: w(1),
            clip2: w(2),
            flags: w(3) as u32,
            ty: w(6),
            keys: [key(f[0]), key(f[1]), key(f[2])],
            window: f[3].parse().ok()?,
            points: f[4].parse().ok()?,
        });
    }
    let mut lists = Vec::new();
    for s in 0..SURFERS {
        let Some(b) = list_at(s) else {
            break;
        };
        lists.push(
            b.chunks_exact(4)
                .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
        );
    }
    Some(TrickTable { rows, lists })
}

/// `TRICKDATA.DAT` out of the install's `SYSTEM.ST2` (any `.ST2` under
/// `game_dir`, `Data/SYSTEM.ST2` first).
fn trickdata(inst: &dyn Install) -> Option<Vec<u8>> {
    if let Some(text) = inst.pack_tables().and_then(|t| t.trickdata()) {
        return Some(text.to_vec());
    }
    let mut paths = vec!["Data/SYSTEM.ST2".to_string()];
    paths.extend(crate::install::st2_paths(inst));
    for path in &paths {
        let Some(bytes) = inst.read(path) else {
            continue;
        };
        let Ok(stash) = crate::st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            let Ok(name) = e.name() else { continue };
            let upper = name.to_ascii_uppercase();
            if upper.rsplit(['\\', '/']).next() == Some("TRICKDATA.DAT") {
                if let Ok(p) = stash.payload(e) {
                    return Some(p.to_vec());
                }
            }
        }
    }
    None
}

/// The trick table of the install at `game_dir` (`kspsOLD.exe`, else
/// `ksps.exe`, of the expected build, in `game_dir`, its `Game` folder or
/// its parent; `TRICKDATA.DAT` from its stashes). Read once per folder.
pub fn load_table(game_dir: &Path) -> Option<Arc<TrickTable>> {
    load_table_in(&DirInstall::new(game_dir))
}

/// [`load_table`] over any install; cached by the install's id when it gives one.
pub fn load_table_in(inst: &dyn Install) -> Option<Arc<TrickTable>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Option<Arc<TrickTable>>>>> = OnceLock::new();
    let Some(key) = inst.id() else {
        return load_uncached(inst).map(Arc::new);
    };
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(t) = cache.lock().ok()?.get(&key) {
        return t.clone();
    }
    let t = load_uncached(inst).map(Arc::new);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, t.clone());
    }
    t
}

fn load_uncached(inst: &dyn Install) -> Option<TrickTable> {
    let text = trickdata(inst)?;
    table_from_tables(inst.exe_tables().as_ref(), &text)
}

/// The install's executable of the expected build, for the tests.
#[cfg(test)]
fn find_exe(game_dir: &Path) -> Option<Vec<u8>> {
    let mut dirs = vec![game_dir.to_path_buf(), game_dir.join("Game")];
    if let Some(parent) = game_dir.parent() {
        dirs.push(parent.to_path_buf());
    }
    for d in &dirs {
        for name in ["kspsOLD.exe", "ksps.exe"] {
            let Ok(bytes) = std::fs::read(d.join(name)) else {
                continue;
            };
            if exe_at(&bytes, ROW0, 4).is_some() {
                return Some(bytes);
            }
        }
    }
    None
}

/// [`table_from`] over the install's executable tables.
pub fn table_from_tables(tables: Option<&ExeTables>, trickdata: &[u8]) -> Option<TrickTable> {
    let t = tables?;
    table_with(|r| t.trick_row(r), |s| t.trick_list(s), trickdata)
}

/// The bytes at `va` of a PE image of the expected build.
pub(crate) fn exe_bytes(exe: &[u8], va: u32, n: usize) -> Option<&[u8]> {
    exe_at(exe, va, n)
}

/// Where the trick rows and lists sit in the image, and their strides.
pub(crate) const ROW_TABLE: (u32, u32, usize) = (ROW0, STRIDE, ROWS);
pub(crate) const LIST_TABLE: (u32, u32) = (LISTS, LIST_STRIDE);

// ---------------------------------------------------------------------------
// The matcher object T = P+0xe2c
// ---------------------------------------------------------------------------

/// Offsets into the player object (TRICK.md 2.0; `T+x` is `P+0xe2c+x`).
pub(super) mod o {
    pub const T: usize = 0xe2c;
    /// 32 events x 8: key u8, down u8, 2 bytes not written, time f32.
    pub const EVENTS: usize = T;
    /// 10 queue slots x 16: row pointer, key u8 (+4), time f32 (+8),
    /// queued-at f32 (+0xc).
    pub const QUEUE: usize = T + 0x100;
    /// The last value seen for each key 1..0x10 (`+key`).
    pub const KEY_STATE: usize = T + 0x1a0;
    pub const CLOCK: usize = T + 0x1b4;
    pub const COUNT: usize = T + 0x1b8;
    pub const HEAD: usize = T + 0x1bc;
    pub const INDEX: usize = T + 0x1c0;
    pub const HOLD_TIME: usize = T + 0x1c4;
    pub const HOLD_KEY: usize = T + 0x1c8;
    pub const LAST: usize = T + 0x1cc;
    pub const SCALE: usize = T + 0x1d0;
    pub const MATCHED: usize = T + 0x1d4;
    pub const ANY_KEY: usize = T + 0x1d5;

    /// The player words the matcher reads and writes.
    pub const P462: usize = 0x462;
    pub const D78: usize = 0xd78;
    pub const BONUS: usize = 0x1574;
    pub const SURFER: usize = 0x1598;
    pub const B15D8: usize = 0x15d8;
    pub const CURRENT: usize = 0x1814;
    pub const EVENT_LAST: usize = 0x1818;
    pub const REQUEST: usize = 0x181c;
    pub const LOOP: usize = 0x1825;
    pub const PENDING: usize = 0x1827;
    pub const W1924: usize = 0x1924;
    pub const W1928: usize = 0x1928;
    pub const W192C: usize = 0x192c;
    pub const IDLE: usize = 0x18e0;
}

/// `0x637500`, `0x62f8e8`: the stick thresholds of `FUN_004f1100`.
const STICK_LO: f32 = -0.4;
const STICK_HI: f32 = 0.4;
/// `0x66c7a0`: the stick bits (1 up, 2 down, 4 left, 8 right) to the
/// direction key (0, U, D, D, L, UL, DL, DL, R, UR, DR, DR, R, UR, DR, DR).
const DIRS: [u8; 16] = [0, 1, 2, 2, 3, 5, 7, 7, 4, 6, 8, 8, 4, 6, 8, 8];
/// `FUN_004f1210`'s buttons after the directions: (key, `Inputs::buttons`
/// bit). Action `0xb9` (control `0x0b`, G, bit 2) is CIRCLE, `0xbb` (C, bit
/// 3) SQUARE, `0xba` (F, bit 0) TRIANGLE, `0xb8` (J, bit 1) CROSS
/// (`FUN_00513730`, TRICK.md 2.1).
const BUTTON_KEYS: [(u8, u32); 4] = [(9, 2), (0xc, 3), (0xb, 0), (10, 1)];
/// `0x62e2fc`: a queued trick goes stale after 3 s.
const STALE: f64 = 3.0;

/// `FUN_004f1100`: the stick's direction key; `stick_y` is action `0xc2`
/// (Up = -1), `stick_x` action `0xc3` (Left = -1).
pub fn stick_dir(sx: f32, sy: f32) -> u8 {
    let mut u = 0;
    if sy < STICK_LO {
        u = 1;
    } else if sy > STICK_HI {
        u = 2;
    }
    if sx < STICK_LO {
        u |= 4;
    } else if sx > STICK_HI {
        u |= 8;
    }
    DIRS[u]
}

/// The player words the matcher reads (record N's) and the request words
/// it writes.
pub(super) struct Words {
    state: u32,
    mode: u32,
    air: bool,
    p462: bool,
    d78: u32,
    zone: u32,
    bonus: bool,
}

impl Sim<'_> {
    /// The trick table of the setup, if the install had one.
    pub(super) fn trick_table(&self) -> Option<&TrickTable> {
        self.world.setup?.tricks.as_deref()
    }

    /// Row `id` of the trick table, if the table was read and `id` is a row.
    pub(super) fn trick_row(&self, id: u32) -> Option<TrickRow> {
        self.trick_table()?.rows.get(id as usize).copied()
    }

    fn ev_key(&self, i: usize) -> u8 {
        rb(&self.pl, o::EVENTS + 8 * i)
    }
    fn ev_down(&self, i: usize) -> u8 {
        rb(&self.pl, o::EVENTS + 8 * i + 1)
    }
    fn ev_t(&self, i: usize) -> f32 {
        rf(&self.pl, o::EVENTS + 8 * i + 4)
    }
    fn t_clock(&self) -> f32 {
        rf(&self.pl, o::CLOCK)
    }
    fn t_index(&self) -> usize {
        (ru(&self.pl, o::INDEX) as i32).rem_euclid(32) as usize
    }

    /// `FUN_004f1c30(h)` as `FUN_004cc400` calls it (`0x4cc4de`), with the
    /// idle timer's read of `T+0x1d5` just before it.
    pub(super) fn trick_input(&mut self) {
        // The idle timer (`0x18e0`): zeroed instead of advanced when the
        // previous frame's `T+0x1d5` ("a trick key is down") is set. The
        // frame has advanced it already.
        if rb(&self.pl, o::ANY_KEY) != 0 {
            wf(&mut self.pl, o::IDLE, 0.0);
        }
        // 0x4cc4c4..0x4cc4d5: not in modes 3, 8, 4, 1 (record N's mode).
        if matches!(self.mode(), 1 | 3 | 4 | 8) {
            return;
        }
        wb(&mut self.pl, o::MATCHED, 0);
        wb(&mut self.pl, o::ANY_KEY, 0);
        self.trick_read_keys();
        self.trick_match();
        self.trick_dequeue();
        // 0x4f1c54..0x4f1c66: the clock, float32.
        let c = self.h + self.t_clock();
        wf(&mut self.pl, o::CLOCK, c);
        if rb(&self.pl, o::MATCHED) != 0 {
            wu(&mut self.pl, o::LAST, u32::MAX);
        }
    }

    /// `FUN_004f1190(k, v)`: a key's change appended to the event ring.
    fn trick_key(&mut self, k: u8, v: bool) {
        let v = u8::from(v);
        if v != 0 {
            wb(&mut self.pl, o::ANY_KEY, 1);
        }
        let ks = o::KEY_STATE + k as usize;
        if rb(&self.pl, ks) != v {
            wb(&mut self.pl, ks, v);
            let i = self.t_index();
            let e = o::EVENTS + 8 * i;
            wb(&mut self.pl, e, k);
            wb(&mut self.pl, e + 1, v);
            let c = self.t_clock();
            wf(&mut self.pl, e + 4, c);
            wu(&mut self.pl, o::INDEX, ((i + 1) % 32) as u32);
        }
    }

    /// `FUN_004f1210`: the eight directions, then CIRCLE, SQUARE, TRIANGLE,
    /// CROSS, then keys `0xd..0x10` (never down).
    fn trick_read_keys(&mut self) {
        let d = stick_dir(self.sx, self.sy);
        for k in 1..=8u8 {
            self.trick_key(k, d == k);
        }
        for (k, bit) in BUTTON_KEYS {
            let v = self.held(1 << bit);
            self.trick_key(k, v);
        }
        for k in 0xd..=0x10u8 {
            self.trick_key(k, false);
        }
    }

    /// `FUN_004f13d0(start, skip, W, stop, 0)`: walk back from
    /// `start - skip` to the first press; -1 when an event (key != 0) is
    /// older than the window or the walk comes back to `stop`.
    fn trick_find(&self, start: usize, skip: usize, w: f32, stop: usize) -> Option<usize> {
        let clock = f64::from(self.t_clock());
        let mut u = (start + 32 - skip) % 32;
        loop {
            if self.ev_key(u) != 0 {
                if f64::from(w) < clock - f64::from(self.ev_t(u)) {
                    return None;
                }
                if self.ev_down(u) != 0 {
                    return Some(u);
                }
            }
            u = (u + 31) % 32;
            if u == stop {
                return None;
            }
        }
    }

    /// `FUN_004f1450(key, 1)`: the newest press of `key` loses its key byte.
    fn trick_consume(&mut self, key: u8) {
        let wi = self.t_index();
        let mut i = (wi + 31) % 32;
        loop {
            if self.ev_key(i) == key && self.ev_down(i) == 1 {
                wb(&mut self.pl, o::EVENTS + 8 * i, 0);
                return;
            }
            i = (i + 31) % 32;
            if i == wi {
                return;
            }
        }
    }

    /// `FUN_004f1370`: with a hold key, true when no release of it is newer
    /// than the hold time; false with no hold key (`0x4f1379`).
    pub(super) fn trick_held(&self) -> bool {
        let hk = rb(&self.pl, o::HOLD_KEY);
        if hk == 0 {
            return false;
        }
        let ht = f64::from(rf(&self.pl, o::HOLD_TIME));
        let wi = self.t_index();
        let mut i = (wi + 31) % 32;
        loop {
            if i == wi {
                return true;
            }
            if self.ev_key(i) == hk && self.ev_down(i) == 0 && ht < f64::from(self.ev_t(i)) {
                return false;
            }
            i = (i + 31) % 32;
        }
    }

    pub(super) fn trick_words(&self) -> Words {
        Words {
            state: self.state(),
            mode: self.mode(),
            air: self.airborne(),
            p462: rb(&self.pl, o::P462) != 0,
            d78: ru(&self.pl, o::D78),
            zone: self.zone(),
            bonus: rb(&self.pl, o::BONUS) != 0,
        }
    }

    /// `FUN_004f15c0`: the surfer's list against the ring; at most one row
    /// queued (TRICK.md 2.2). The cheat byte `*(0x71bea8)+0x5d` is 0.
    fn trick_match(&mut self) {
        let Some(table) = self.world.setup.and_then(|s| s.tricks.clone()) else {
            note("unported:trick table (not in the install)");
            return;
        };
        let w = self.trick_words();
        // *Inference* (TRICK.md 2.2, 12): the list index is `P+0x1598`.
        let s = ru(&self.pl, o::SURFER) as usize;
        let Some(list) = table.lists.get(s) else {
            note("unported:trick list of surfer (out of the table)");
            return;
        };
        for &rid in list {
            let Some(r) = usize::try_from(rid).ok().and_then(|i| table.rows.get(i)).copied() else {
                continue;
            };
            // 1. Flags bit 7 (the byte `R+0xc` negative): the meter.
            if r.flags & 0x80 != 0 {
                // 0x4f167b: FUN_004f6e00 on the meter, the byte `0x1574`;
                // play's switch ([`hold_meter_gate`]) skips this test only.
                if !w.bonus && meter_gate() {
                    continue;
                }
                // FUN_00561e60(s, id, 0): the unlock test, a save-game
                // lookup (SCORE.md 8). A clean-room port has no save: the
                // port option `points::specials_unlocked` stands in (play-
                // time rule; unlocked unless set), whether or not the full
                // byte above is asked.
                if !super::points::specials_unlocked() {
                    continue;
                }
            }
            let [k1, k2, k3] = r.keys;
            // 2.
            if k1 == 0xff || r.flags & 0x400 != 0 {
                continue;
            }
            // 3. The type gates.
            let ty = r.ty;
            if ty == 6 && !(w.air && w.p462) {
                continue;
            }
            if ty == 4 {
                if w.mode != 7 {
                    continue;
                }
            } else if w.mode == 7 {
                continue;
            }
            if ty == 1 && !matches!(w.state, 0xd | 0xe) && !w.air && w.d78 == 0 {
                continue;
            }
            if matches!(ty, 8 | 4 | 5) && w.air {
                continue;
            }
            if matches!(ty, 0 | 9) && !w.air {
                continue;
            }
            // 4.
            let three = k3 != 0xff;
            let (a, b, c) = if three { (k2, k3, k1) } else { (k1, k2, 0) };
            // 5.
            let s0 = (self.t_index() + 31) % 32;
            let win = r.window as f32 * rf(&self.pl, o::SCALE);
            let consume = r.flags & 0x10 == 0 && r.flags & 2 == 0;
            if !three && (1..=8).contains(&a) && !(1..=8).contains(&b) {
                // 6. A direction and a button.
                let Some(e1) = self.trick_find(s0, 0, win, s0) else {
                    continue;
                };
                let e2 = self.trick_find(e1, 1, win, s0);
                let d = stick_dir(self.sx, self.sy);
                if d == 0 && e2.is_none() {
                    continue;
                }
                if let Some(e2) = e2 {
                    if self.ev_key(e1) == a && self.ev_key(e2) == b {
                        let t = self.ev_t(e2);
                        if consume {
                            self.trick_consume(a);
                            self.trick_consume(b);
                        }
                        self.trick_enqueue(&r, b, t, &w);
                        return;
                    }
                    if self.ev_key(e2) == a && self.ev_key(e1) == b {
                        if consume {
                            self.trick_consume(a);
                        }
                        let t = self.ev_t(e1);
                        if consume {
                            self.trick_consume(b);
                        }
                        self.trick_enqueue(&r, b, t, &w);
                        return;
                    }
                    continue;
                }
                // One press in the window: the stick now must be A.
                if d != a {
                    continue;
                }
                if self.ev_key(e1) == b {
                    let t = self.ev_t(e1);
                    if consume {
                        self.trick_consume(b);
                    }
                    self.trick_enqueue(&r, b, t, &w);
                    return;
                }
                if r.flags & 2 == 0 || rb(&self.pl, o::HOLD_KEY) != b || !self.trick_held() {
                    continue;
                }
                let t = self.t_clock();
                self.trick_enqueue(&r, b, t, &w);
                return;
            }
            // 7. Every other row.
            let Some(e1) = self.trick_find(s0, 0, win, s0) else {
                // 0x4f19c0: the whole search ends.
                return;
            };
            let Some(e2) = self.trick_find(e1, 1, win, s0) else {
                continue;
            };
            if self.ev_key(e2) != a || self.ev_key(e1) != b {
                continue;
            }
            let t = self.ev_t(e1);
            if three {
                match self.trick_find(e2, 1, win, s0) {
                    Some(e) if self.ev_key(e) == c => {}
                    _ => continue,
                }
            }
            if consume {
                self.trick_consume(a);
                self.trick_consume(b);
                if three {
                    if let Some(k) = self.third_key(r.id, c) {
                        self.trick_consume(k);
                    }
                }
            }
            self.trick_enqueue(&r, b, t, &w);
            return;
        }
    }

    /// The third consume's key byte (`0x4f1a99..0x4f1a9d`, TRICK.md 12.2):
    /// `MOV BL,[ESP + 4*id + 0x48]`, a stack slot of which only index 0 is
    /// written (the saved C, `0x4f1a53`); for every other row id the byte
    /// is what the call chain left there. Play-time rule (TRICK.md 12.2,
    /// `trick_model.third_key`): the bytes the binary fixes, and nothing
    /// (`None`) where it reads a run-time value. A byte with no press in
    /// the ring consumes nothing.
    fn third_key(&self, id: i32, c: u8) -> Option<u8> {
        match id {
            // The saved third key.
            0 => Some(c),
            // The return addresses 0x4f1c4d, 0x4cc4e3, 0x528331: never a
            // pressable key (1..0xc), so nothing is consumed.
            10 => Some(0x4d),
            12 => Some(0xe3),
            17 => Some(0x31),
            // FUN_005279f0's player counter EDI, 2 for the first player.
            14 => Some(2),
            // `h` pushed as float32 (0x4f1211, 0x4cc4d7, 0x52832d).
            8 | 13 | 18 => Some(self.h.to_bits() as u8),
            // 9, 11: the player object's address (`P + 0xe2c`, `P`), which
            // the port has none of; every recorded `P` is 16-aligned and
            // 127 of 128 give no pressable byte: nothing.
            // 25: an object pointer whose low byte FUN_005279f0's switch
            // (0x52809e/0x5280b4) leaves 0 or 1, or the pointer's own low
            // byte; run-time, so nothing.
            // Every other id: a local of FUN_005279f0 or what an earlier
            // call left at that depth (run-time): nothing.
            _ => None,
        }
    }

    /// `FUN_004f14a0(R, key, time)` (TRICK.md 2.3).
    pub(super) fn trick_enqueue(&mut self, r: &TrickRow, key: u8, t: f32, w: &Words) {
        let n = ru(&self.pl, o::COUNT);
        if n == 10 {
            return;
        }
        if r.flags & 0x10 != 0 && r.id == ru(&self.pl, o::LAST) as i32 {
            return;
        }
        wb(&mut self.pl, o::MATCHED, 1);
        if r.flags & 2 != 0 {
            wu(&mut self.pl, o::W1924, r.id as u32);
            wu(&mut self.pl, o::W1928, r.clip as u32);
            wu(&mut self.pl, o::W192C, r.clip2 as u32);
            wf(&mut self.pl, o::HOLD_TIME, t);
            wb(&mut self.pl, o::HOLD_KEY, key);
            return;
        }
        if r.flags & 4 != 0 && w.zone == 9 && w.state != 0x4f {
            // FUN_004da580(id, clip, clip2): the tube trick (tube.rs).
            self.da580(r.id, r.clip, r.clip2);
            wf(&mut self.pl, o::HOLD_TIME, t);
            wb(&mut self.pl, o::HOLD_KEY, key);
            return;
        }
        if r.flags != 0 {
            let i = ((ru(&self.pl, o::HEAD) + n) % 10) as usize;
            let q = o::QUEUE + 16 * i;
            wu(&mut self.pl, q, ROW0 + r.id as u32 * STRIDE);
            wb(&mut self.pl, q + 4, key);
            wf(&mut self.pl, q + 8, t);
            let c = self.t_clock();
            wf(&mut self.pl, q + 0xc, c);
            wu(&mut self.pl, o::COUNT, n + 1);
            wu(&mut self.pl, o::LAST, r.id as u32);
        }
    }

    /// `FUN_004f1b40`: at most one trick off the queue, requested through
    /// `FUN_004c8e40` (TRICK.md 2.4).
    fn trick_dequeue(&mut self) {
        let n = ru(&self.pl, o::COUNT);
        if n == 0 || rb(&self.pl, o::B15D8) != 0 {
            return;
        }
        let hd = ru(&self.pl, o::HEAD) % 10;
        let q = o::QUEUE + 16 * hd as usize;
        if f64::from(self.t_clock()) - f64::from(rf(&self.pl, q + 0xc)) < STALE {
            let key = rb(&self.pl, q + 4);
            let t = rf(&self.pl, q + 8);
            wb(&mut self.pl, o::HOLD_KEY, key);
            wf(&mut self.pl, o::HOLD_TIME, t);
            for e in 0..32 {
                let k = self.ev_key(e);
                if self.ev_down(e) != 0 && k != 0 && k != key {
                    wb(&mut self.pl, o::EVENTS + 8 * e, 0);
                    wb(&mut self.pl, o::EVENTS + 8 * e + 1, 0);
                }
            }
            let ptr = ru(&self.pl, q);
            let id = ptr.wrapping_sub(ROW0) / STRIDE;
            match self.trick_row(id) {
                Some(r) => {
                    if r.flags & 0x20 != 0 {
                        // 0x4f1bec.
                        wb(&mut self.pl, o::B15D8, 1);
                    }
                    self.trick_request(id, r.flags);
                }
                None => note("unported:queued trick row outside the table"),
            }
        }
        wu(&mut self.pl, o::HEAD, (hd + 1) % 10);
        wu(&mut self.pl, o::COUNT, n - 1);
    }

    /// `FUN_004c8e40(id)`: a request, dropped when `id` is the trick
    /// running (`0x1814`).
    fn trick_request(&mut self, id: u32, flags: u32) {
        if id != ru(&self.pl, o::CURRENT) {
            wu(&mut self.pl, o::REQUEST, id);
            wb(&mut self.pl, o::PENDING, 1);
            wb(&mut self.pl, o::LOOP, ((flags >> 4) & 1) as u8);
        }
    }

    /// `FUN_004f10a0(P+0xe2c)`, the matcher's flush (TRICK.md 4.1): the
    /// event key bytes, the queue, the hold key and time, the count, the
    /// head, the event slot, `T+0x1d4` and `T+0x1d5`. The key states, the
    /// event down bytes and times, the clock, `T+0x1cc` and the scale stay.
    pub(super) fn trick_flush(&mut self) {
        for i in 0..32 {
            wb(&mut self.pl, o::EVENTS + 8 * i, 0);
        }
        for i in 0..10 {
            let q = o::QUEUE + 16 * i;
            wu(&mut self.pl, q, 0);
            wb(&mut self.pl, q + 4, 0);
            wf(&mut self.pl, q + 8, 0.0);
            wf(&mut self.pl, q + 0xc, 0.0);
        }
        wb(&mut self.pl, o::HOLD_KEY, 0);
        wf(&mut self.pl, o::HOLD_TIME, 0.0);
        for w in [o::COUNT, o::HEAD, o::INDEX] {
            wu(&mut self.pl, w, 0);
        }
        wb(&mut self.pl, o::MATCHED, 0);
        wb(&mut self.pl, o::ANY_KEY, 0);
    }

    /// `FUN_004c8f10`: `0x15d8`, `0x1827` := 0; `0x181c`, `0x1814`,
    /// `0x1818` := -1 (TRICK.md 4.2).
    pub(super) fn trick_clear(&mut self) {
        wb(&mut self.pl, o::B15D8, 0);
        wb(&mut self.pl, o::PENDING, 0);
        for w in [o::REQUEST, o::CURRENT, o::EVENT_LAST] {
            wu(&mut self.pl, w, u32::MAX);
        }
    }
}
