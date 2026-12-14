//! The objects family: collision with level objects
//! (`tools/compare/OBJECTS.md`). No states of its own: the collision test
//! `FUN_004ab790` runs inside the crash test (`FUN_004b0dd0`, ride.rs) and
//! at the end of the jump's board update (`FUN_004b50e0`, takeoff.rs), and
//! the level-object list (`*0x6e8d60`) lives beside the session.
//!
//! - **The list** ([`Level`], OBJECTS.md 2 and 3): the beach script's and the
//!   break scripts' static entities, in list order (push front, so last line
//!   first). Each spawns when the session clock `0x71c07c` passes its time
//!   (beach script, once per reset) or the time in the wave passes it (break
//!   script), drifts by `(-[0x948cc8], 0, -[0x948cac]) * dt` unless
//!   `dont_move`, and fades out past the grid's far z edge. A reset
//!   (`FUN_004aa5f0`) at session start and at a ride start (mode 1); a break
//!   change (`FUN_004ab480`) despawns. Surfing entities are triggers moved
//!   by their own controller and are not listed (OBJECTS.md 7.1 item 6);
//!   billboards are not collidable; events carry no object.
//! - **The test** ([`test`], OBJECTS.md 4): the board sphere against each
//!   live, active, collidable object's sphere, then the mesh test. The mesh
//!   test `FUN_0052afb0` is unread as a whole: its stand-in is **FITTED**
//!   (the board sphere against the object's collide triangles).
//! - **Response**: a trigger (`smashable`) records the hit and does not
//!   crash; otherwise the direction code 0..3 from the board's rows, the
//!   body momentum negated, and code `0xc` through the wipe-out entry,
//!   **once** (the session clock's +10 applied once, OBJECTS.md 11).
//! - **The pier lists** (LEVEL_BRANCHES.md 6): while airborne the board
//!   update asks [`Level::over`] which object the rider is over
//!   (`FUN_004ac180`) and appends it to list A (`FUN_004cc580`, limits.rs);
//!   on level 9 the manager update ([`Play::pier_frame`], `FUN_004abc10`)
//!   scores list A as event `0xab` once grounded, keeps list B of the pier
//!   pieces the board is under, and scores `0xaa` when it leaves them.
//! - **The active bit** (bit 9 of `obj+0x70`, LEVEL_BRANCHES.md 6.0): all
//!   three tests keep only active entries. The spawn activates an entry
//!   (`0x425360(1)`) unless bit 18 of `obj+0x18c` keeps it off
//!   ([`Entry::kept_off`]); the parser, the despawn, the reset and the
//!   break change clear it. Bit 18 is set as a bit by the debug
//!   object-visibility menu (`FUN_00576010`), and the mask setters
//!   `vtbl+0x58` (`0x41ae30`; `0x570c30`, which also walks the children)
//!   can set or clear it with their callers' masks (not audited), so it is
//!   not shown to be debug-only, though no caller has been shown to pass
//!   `0x40000` (LEVEL_BRANCHES.md 6.0). Live it is 0 on every pier
//!   piece (`captures/compare/b6-pier-bit18.md`); the port keeps it clear.
//!   Live on row 9 the pier is active only from its one spawn per load
//!   (the clock past 25 s, usually by the +10 at a wipe-out) to the next
//!   break change, about 4 s (LEVEL_BRANCHES.md 6.6).
//!
//! **ORACLE-FED** (`object_hit`, OBJECTS.md 7.2 rule 2): a recording does not
//! hold the list, the session clock or the resets, so with record N+1 at
//! hand (`World::oracle`) the step takes "an object was hit" from it: N+1 in
//! mode 3 with code `0xc`, reached after the crash test's other raises
//! (zone 0, marker `0x2f`) did not fire on record N's state, mode, airborne
//! flag and axis A and the step's own query (zone). Play (`World::oracle`
//! `None`) runs the list the session holds ([`Play`]) and the FITTED test.

use std::cell::RefCell;

use super::ride::{Sim, V, b, note, p, ru, rv, wv};
use super::step::{Family, Handler};
use super::timeline::Timeline;
use crate::levelobj::{Class, LevelData, TextMesh};

/// The states this module adds to the step (none).
pub const STATES: [u32; 0] = [];

/// The reads from record N+1 (see the module notes).
pub const ORACLE_READS: [&str; 1] = ["object_hit"];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "objects",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: &ORACLE_READS,
    chain,
};

/// The chain handlers of [`STATES`]: none.
fn chain(_state: u32) -> Option<Handler> {
    None
}

/// `[0x62e2cc]`: the smallest radius taken as a bound.
const MIN_RADIUS: f32 = 0.01;
/// `0x4b8873..0x4b8887`: the fade's slope past `zhi + fade_distance`.
const FADE_SLOPE: f32 = 0.02;
/// The alpha below which the fade despawns.
const FADE_OUT: f32 = 0.025;
/// `0x4abab8..0x4abb2a`: the direction code's threshold, `cos 45`.
const DIR_COS: f32 = 0.7071;
/// The direction's normalisation guard, `1e-5` squared.
const DIR_EPS2: f32 = 1e-5 * 1e-5;
/// The code the callers set on a hit (`0x4b11a6`, `0x4b58d4`).
pub const HIT_CODE: u32 = 0xc;

/// A collide shape in its entity's frame: the triangles, and the bounding
/// sphere the sphere test uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub tris: Vec<[V; 3]>,
    /// The collide mesh's vertices. *Inference*: the records the pier box
    /// reads (`*(obj+0x13c)+0x10`, 0x24 bytes each, LEVEL_BRANCHES.md 6.2)
    /// hold these positions in the entity's frame.
    pub verts: Vec<V>,
    /// FITTED: the bound (`vtbl+0x68`, not read) is taken as the sphere
    /// round the collide mesh's box centre through its farthest vertex.
    pub centre: V,
    pub radius: f32,
}

impl Shape {
    /// The shape of a collide mesh; `None` with no vertices.
    pub fn from_mesh(m: &TextMesh) -> Option<Shape> {
        let (lo, hi) = m.bounds()?;
        let centre = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5];
        let radius = m
            .verts
            .iter()
            .map(|v| len(sub(*v, centre)))
            .fold(0.0f32, f32::max);
        let tris = m
            .tris
            .iter()
            .map(|t| t.map(|i| m.verts[i as usize]))
            .collect();
        Some(Shape {
            tris,
            verts: m.verts.clone(),
            centre,
            radius,
        })
    }

    /// An axis-aligned box `lo..hi` as twelve triangles (test data).
    pub fn boxed(lo: V, hi: V) -> Shape {
        let c = |i: usize| -> V {
            [
                if i & 1 != 0 { hi[0] } else { lo[0] },
                if i & 2 != 0 { hi[1] } else { lo[1] },
                if i & 4 != 0 { hi[2] } else { lo[2] },
            ]
        };
        let quads = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        let mut verts = Vec::new();
        let mut tris = Vec::new();
        for i in 0..8 {
            verts.push(c(i));
        }
        for q in quads {
            tris.push([q[0], q[1], q[2]]);
            tris.push([q[0], q[2], q[3]]);
        }
        Shape::from_mesh(&TextMesh { verts, tris }).expect("eight corners")
    }
}

/// One list entry (OBJECTS.md 2.2): the script's values and the run-time
/// fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The scene object's name `obj+0x7c`: the spawn line's entity name in
    /// lower case (`0x4b827c..0x4b8291`). Empty when not from a script.
    pub name: String,
    /// `+0x8`.
    pub time: f32,
    /// `+0xc`: -1 for the beach script.
    pub break_index: i32,
    /// `+0x20`.
    pub spawn_count: i32,
    /// `+0x15`.
    pub smashable: bool,
    /// `+0x17`.
    pub never_despawn: bool,
    /// `+0x18`.
    pub collidable: bool,
    /// `+0x2ac`.
    pub dont_move: bool,
    /// `+0x298`.
    pub fade_distance: f32,
    /// `+0x284`: the scripted position.
    pub position: V,
    /// The collide mesh (`None`: the object is never tested past the
    /// sphere, `vtbl+0xd8` null).
    pub shape: Option<Shape>,
    /// `+0x10`.
    pub times_spawned: i32,
    /// `+0x14`.
    pub spawned: bool,
    /// The scene object's bit 9 of `obj+0x70` (`vtbl+0xa8` = `0x41b020`):
    /// what the three tests check (LEVEL_BRANCHES.md 6.0).
    pub active: bool,
    /// Bit 18 of `obj+0x18c`: while set the setter `0x425360` refuses to
    /// activate ([`Entry::set_active`]). Written by the debug visibility
    /// menu (`FUN_00576010`) and possibly by the `vtbl+0x58` mask setters
    /// (LEVEL_BRANCHES.md 6.0); 0 live on every pier piece, never set here.
    pub kept_off: bool,
    /// `+0x16`.
    pub live: bool,
    /// `+0x19`.
    pub was_hit: bool,
    /// `+0x30`.
    pub alpha: f32,
    /// `obj+0x3c..0x44`: the object's translation.
    pub at: V,
}

impl Entry {
    /// A static entity as the spawn parser leaves it (inactive).
    pub fn new(position: V, time: f32, shape: Option<Shape>) -> Entry {
        Entry {
            name: String::new(),
            time,
            break_index: -1,
            spawn_count: -1,
            smashable: false,
            never_despawn: false,
            collidable: true,
            dont_move: false,
            fade_distance: 0.0,
            position,
            shape,
            times_spawned: 0,
            spawned: false,
            // The spawn parser's `vtbl+0xac(0)` (`0x4b8264`).
            active: false,
            kept_off: false,
            live: false,
            was_hit: false,
            alpha: 0.0,
            at: position,
        }
    }

    /// `0x425360` (`vtbl+0xac`): on sets bit 9 only while bit 18 of
    /// `obj+0x18c` is clear (`0x42537a..0x425386`); off clears it always.
    pub fn set_active(&mut self, on: bool) {
        if on {
            if !self.kept_off {
                self.active = true;
            }
        } else {
            self.active = false;
        }
    }

    /// `FUN_004b8900`: the static spawn, when the count allows.
    fn spawn(&mut self) {
        if self.times_spawned == self.spawn_count {
            return;
        }
        self.alpha = 1.0;
        // `0x4b89e3`: `vtbl+0xac(1)`.
        self.set_active(true);
        self.at = self.position;
        self.spawned = true;
        self.times_spawned += 1;
    }

    /// The despawn (`vtbl+8`): `+0x14 := 0` and `vtbl+0xac(0)`
    /// (`0x4b8b16`).
    fn despawn(&mut self) {
        self.spawned = false;
        self.set_active(false);
    }

    /// `FUN_004b99d0` then the fade `FUN_004b8810`: false to despawn.
    fn update(&mut self, dt: f32, rate: f32, c: f32, zhi: f32) -> bool {
        if !self.dont_move {
            self.at[0] += -rate * dt;
            self.at[2] += -c * dt;
        }
        let fd = self.fade_distance;
        if fd >= 0.0 && self.at[2] > zhi + fd {
            let a = 1.0 - (self.at[2] - zhi - fd) * FADE_SLOPE;
            self.alpha = self.alpha.min(a);
            if self.alpha < FADE_OUT {
                return false;
            }
        }
        true
    }
}

/// A hit, as the test found it (for the session test and the notes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// The entry's index in [`Level::entries`].
    pub entry: usize,
    pub trigger: bool,
    /// `d`, the unit vector from the board's centre to the object's.
    pub d: V,
    /// The board's world rows 0 and 2.
    pub r0: V,
    pub r2: V,
    /// The direction code passed to the first wipe-out call.
    pub code: u32,
    /// The body momentum before and after the flip.
    pub before: V,
    pub after: V,
}

/// The level-object list (`*0x6e8d60`, `mgr+0x29c`) and the board's shape.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Level {
    /// In list order.
    pub entries: Vec<Entry>,
    /// The board's collide shape (`BOARD` node of the rider's model).
    pub board: Option<Shape>,
    /// `mgr+0x2a0`, the current break.
    pub current_break: i32,
}

impl Level {
    /// The list from a level's scripts: its static entities (the beach
    /// script's and the break scripts'), pushed front. Entities placed by a
    /// marker, rotated or scaled are listed without a shape (not ported:
    /// none of them is a static entity on the recorded beaches).
    pub fn from_data(d: &LevelData) -> Level {
        let mut entries = Vec::new();
        for l in d.lines.iter().filter(|l| l.class == Class::Static) {
            let plain = l.marker.is_none()
                && l.scale.is_none()
                && l.rotate == [0.0; 3];
            let shape = d
                .collide
                .get(&l.name.to_ascii_uppercase())
                .filter(|_| plain)
                .and_then(Shape::from_mesh);
            let mut e = Entry::new(l.position.unwrap_or([0.0; 3]), l.time, shape);
            e.name = l.name.to_ascii_lowercase();
            e.break_index = l.break_index;
            e.spawn_count = l.spawn_count;
            e.smashable = l.smashable;
            e.never_despawn = l.never_despawn;
            e.dont_move = l.dont_move;
            e.fade_distance = l.fade_distance;
            entries.insert(0, e);
        }
        let mut lv = Level {
            entries,
            board: d.board.as_ref().and_then(Shape::from_mesh),
            current_break: 0,
        };
        lv.reset();
        lv
    }

    /// `FUN_004aa5f0`: despawn every spawned entry, counts to 0, recompute
    /// the break gate `+0x16`.
    pub fn reset(&mut self) {
        let cur = self.current_break;
        for e in &mut self.entries {
            if e.spawned {
                e.despawn();
            }
            e.times_spawned = 0;
            e.live = e.break_index == cur || e.break_index == -1;
        }
    }

    /// `FUN_004ab480`: the break change; despawn what is not
    /// `never_despawn` (counts kept), recompute the gate.
    pub fn change_break(&mut self, brk: i32) {
        self.current_break = brk;
        for e in &mut self.entries {
            if e.spawned && !e.never_despawn {
                e.despawn();
            }
            e.live = e.break_index == brk || e.break_index == -1;
        }
    }

    /// `FUN_004ab5e0`: one frame of the list. `clock` is the session clock
    /// `0x71c07c`, `wave_time` the time in the wave (`0x949840 -
    /// 0x952a34`), `rate` and `c` `[0x948cc8]` and `[0x948cac]`, `zhi` the
    /// grid box's far z edge (`[0x6840c0]`).
    pub fn update(&mut self, clock: f32, wave_time: f32, dt: f32, rate: f32, c: f32, zhi: f32) {
        for e in &mut self.entries {
            if !e.live {
                continue;
            }
            if !e.spawned {
                let due = if e.break_index == -1 {
                    e.time < clock && e.times_spawned == 0
                } else {
                    e.time < wave_time
                };
                if due {
                    e.spawn();
                }
            } else if !e.update(dt, rate, c, zhi) {
                e.live = false;
                e.despawn();
            }
        }
    }

    /// `FUN_004ab790`: the board (centre of its node `t`, world rows
    /// `rows`) against the list. The first entry hit answers.
    pub fn test(&mut self, t: V, rows: &[V; 3]) -> Option<Hit> {
        let board = self.board.as_ref()?;
        let cb = to_world(board.centre, t, rows);
        let rb = board.radius.max(MIN_RADIUS);
        for (i, e) in self.entries.iter_mut().enumerate() {
            if !(e.live && e.collidable && e.active) {
                continue;
            }
            let Some(sh) = e.shape.as_ref() else {
                continue;
            };
            // The object's transform: identity rows at `at` (OBJECTS.md 6,
            // *inference*: the recorded beaches' statics carry no rotation).
            let co = add(sh.centre, e.at);
            let dc = sub(cb, co);
            let rr = rb + sh.radius;
            if dot(dc, dc) > rr * rr {
                continue;
            }
            // FITTED: `FUN_0052afb0` (the mesh test) is unread; the stand-in
            // is the board sphere (radius `rb`, margin 0) touching one of
            // the object's collide triangles.
            let touch = sh.tris.iter().any(|tr| {
                let q = closest_on_triangle(cb, add(tr[0], e.at), add(tr[1], e.at), add(tr[2], e.at));
                let v = sub(q, cb);
                dot(v, v) <= rb * rb
            });
            if !touch {
                continue;
            }
            let mut d = sub(co, cb);
            let n2 = dot(d, d);
            if n2 > DIR_EPS2 {
                d = mul(d, 1.0 / n2.sqrt());
            }
            e.was_hit = true;
            let (r0, r2) = (rows[0], rows[2]);
            return Some(Hit {
                entry: i,
                trigger: e.smashable,
                d,
                r0,
                r2,
                code: direction_code(d, r0, r2),
                before: [0.0; 3],
                after: [0.0; 3],
            });
        }
        None
    }

    /// Entries spawned now.
    pub fn spawned(&self) -> usize {
        self.entries.iter().filter(|e| e.spawned).count()
    }

    /// Entries active now (bit 9).
    pub fn active(&self) -> usize {
        self.entries.iter().filter(|e| e.active).count()
    }

    /// `FUN_004ac180(p, r)` (LEVEL_BRANCHES.md 6.1): the first entry, in
    /// list order, that is live, collidable and active with the point
    /// `p` within `r` of its sphere in x and z. An entry named like a pier
    /// piece answers only when `p` is also over its box: `p.y` at or above
    /// the top, `p.x` and `p.z` inside (inclusive). An entry whose name
    /// holds the pier prefix without the trailing `_` never answers; any
    /// other entry answers on the circle alone.
    pub fn over(&self, p: V, r: f32) -> Option<usize> {
        for (i, e) in self.entries.iter().enumerate() {
            if !(e.live && e.collidable && e.active) {
                continue;
            }
            // Not ported: an entry with no collide mesh (its radius is
            // the drawn mesh's, which the port does not load).
            let Some(sh) = e.shape.as_ref() else {
                continue;
            };
            let (dx, dz) = (p[0] - e.at[0], p[2] - e.at[2]);
            let s = sh.radius + r;
            if dx * dx + dz * dz > s * s {
                continue;
            }
            if !e.name.contains(PIER) {
                return Some(i);
            }
            if !e.name.contains(PIER_PIECE) {
                continue;
            }
            let (lo, hi) = pier_box(sh, e.at);
            if hi[1] <= p[1] && lo[0] <= p[0] && p[0] <= hi[0] && lo[2] <= p[2] && p[2] <= hi[2] {
                return Some(i);
            }
        }
        None
    }

    /// `FUN_004abc10`'s second loop (`0x4abdd9..0x4ac0e2`): the entries
    /// named like a pier piece whose sphere meets the board's (`b`, radius
    /// `rb`) with the board's centre inside the box: below the top, strictly
    /// inside in x and z (no test against the bottom).
    pub fn under(&self, b: V, rb: f32) -> Vec<usize> {
        let mut out = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if !(e.live && e.collidable && e.active) || !e.name.contains(PIER_PIECE) {
                continue;
            }
            let Some(sh) = e.shape.as_ref() else {
                continue;
            };
            let d = sub(b, e.at);
            let s = sh.radius + rb;
            if dot(d, d) > s * s {
                continue;
            }
            let (lo, hi) = pier_box(sh, e.at);
            if b[1] < hi[1] && lo[0] < b[0] && b[0] < hi[0] && lo[2] < b[2] && b[2] < hi[2] {
                out.push(i);
            }
        }
        out
    }
}

/// `0x670744`: the name test of the score events (a find, case kept).
pub const PIER: &str = "sebastian_pier";
/// `0x670734`: the pier-piece test of the two box tests.
pub const PIER_PIECE: &str = "sebastian_pier_";
/// The level of `0x4abc48` (`CMP EAX,9`).
pub const PIER_LEVEL: u32 = 9;
/// `0x4b2daf`: the radius the board update passes to the query.
pub const OVER_RADIUS: f32 = 1.0;
/// `0x4abcc0`: the event for an object of list A once grounded.
pub const EVENT_OVER: i32 = 0xab;
/// `0x4ac13f`: the event when the board leaves the pier pieces.
pub const EVENT_UNDER: i32 = 0xaa;
/// `FLT_MIN` (`0x00800000`), the maxima's start value (`0x4ac36d`,
/// `0x4abf6c`).
const BOX_MAX_START: f32 = f32::MIN_POSITIVE;

/// The pier box (`0x4ac34f..0x4ac46b`, `0x4abf4e..0x4ac06a`): the collide
/// vertices moved by the object's translation. The minima start at
/// `FLT_MAX`, the maxima at `FLT_MIN` (`0x00800000`), not `-FLT_MAX`, so a
/// maximum below 0 reads as `FLT_MIN`: a piece at negative x or z has its
/// box stretched to that axis's 0.
pub fn pier_box(sh: &Shape, at: V) -> (V, V) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [BOX_MAX_START; 3];
    for v in &sh.verts {
        let w = add(*v, at);
        for k in 0..3 {
            if w[k] < lo[k] {
                lo[k] = w[k];
            }
            if hi[k] < w[k] {
                hi[k] = w[k];
            }
        }
    }
    (lo, hi)
}

/// `0x4abab8..0x4abb2a`: `s = -(d . R0)`; 0 ahead, 1 behind, else 2 or 3 by
/// the side of `R2`.
pub fn direction_code(d: V, r0: V, r2: V) -> u32 {
    let s = -dot(d, r0);
    if s > DIR_COS {
        0
    } else if s < -DIR_COS {
        1
    } else if dot(d, r2) > 0.0 {
        2
    } else {
        3
    }
}

// ---------------------------------------------------------------------------
// Play: the session's list and clock
// ---------------------------------------------------------------------------

/// The level objects a session runs (OBJECTS.md 7.1): the list and the
/// session clock `0x71c07c`. The clock is the timeline's own
/// (`[0x71c080] - [0x71c07c]`, advanced by the step except in mode 3 and
/// state 7, +10 at a crash, +5 at a duck entry): `clock = start - remaining`,
/// 0 at session start.
#[derive(Debug, Clone, Default)]
pub struct Play {
    level: Option<Level>,
    start: f32,
    clock: f32,
}

impl Play {
    /// The list of `beach` under the game folder, the clock at 0 for the
    /// timeline's `remaining`. No list when the scripts cannot be read.
    pub fn load(game_dir: &std::path::Path, level: &str, remaining: f32) -> Play {
        Play::load_in(&crate::install::DirInstall::new(game_dir), level, remaining)
    }

    /// [`Play::load`] over any install.
    pub fn load_in(inst: &dyn crate::install::Install, level: &str, remaining: f32) -> Play {
        let level = LevelData::load_in(inst, level).ok().map(|d| Level::from_data(&d));
        Play::with_level(level, remaining)
    }

    /// A given list (or none), the clock at 0.
    pub fn with_level(level: Option<Level>, remaining: f32) -> Play {
        Play {
            level,
            start: remaining,
            clock: 0.0,
        }
    }

    pub fn level(&self) -> Option<&Level> {
        self.level.as_ref()
    }

    pub fn level_mut(&mut self) -> Option<&mut Level> {
        self.level.as_mut()
    }

    /// The session clock `0x71c07c` as of the last tick.
    pub fn clock(&self) -> f32 {
        self.clock
    }

    /// Moves the clock to `clock` by moving its start (tests and seeding).
    pub fn set_clock(&mut self, clock: f32, remaining: f32) {
        self.start = remaining + clock;
        self.clock = clock;
    }

    /// The manager update before the rider's (*inference*, OBJECTS.md 11):
    /// a ride start (record N in mode 1) resets the list, a break change
    /// despawns, then spawn, drift and fade at the timeline's clock.
    pub fn tick(&mut self, t: &Timeline, zhi: f32, mode: u32, dt: f32) {
        self.clock = self.start - t.remaining;
        let Some(lv) = self.level.as_mut() else {
            return;
        };
        if mode == 1 {
            lv.reset();
        }
        let brk = t.wave as i32;
        if brk != lv.current_break {
            lv.change_break(brk);
        }
        lv.update(self.clock, t.clock - t.ls, dt, t.rate, t.c, zhi);
    }

    /// `FUN_004ab480` from the break change (`FUN_005bdd80`), on the frame
    /// the session moves to wave slot `brk` (the respawn's wave restart,
    /// inside the player update): despawn what is not `never_despawn`.
    /// Live the pier despawns on the frame the break index changes
    /// (`captures/compare/b6-pier-bit18.md`). [`Play::tick`] catches any
    /// other change a frame later.
    pub fn change_break(&mut self, brk: i32) {
        if let Some(lv) = self.level.as_mut() {
            if brk != lv.current_break {
                lv.change_break(brk);
            }
        }
    }

    /// Lends the list to the step (see [`test`]).
    pub fn install(&mut self) {
        LEVEL.with(|c| *c.borrow_mut() = self.level.take());
    }

    /// Takes the list back after the step.
    pub fn uninstall(&mut self) {
        self.level = LEVEL.with(|c| c.borrow_mut().take());
    }
}

thread_local! {
    /// The list a session lends its step ([`Play::install`]).
    static LEVEL: RefCell<Option<Level>> = const { RefCell::new(None) };
    /// The last hit the step found.
    static LAST_HIT: RefCell<Option<Hit>> = const { RefCell::new(None) };
}

/// The last hit a play step found (for the session tests). Reset by the
/// call.
pub fn take_hit() -> Option<Hit> {
    LAST_HIT.with(|c| c.borrow_mut().take())
}

/// [`Level::over`] on the list the session lent the step: the entry and
/// whether its name holds the pier prefix. `None` with no list lent.
pub(super) fn over_lent(p: V, r: f32) -> Option<(usize, bool)> {
    LEVEL.with(|c| {
        let c = c.borrow();
        let lv = c.as_ref()?;
        let i = lv.over(p, r)?;
        Some((i, lv.entries[i].name.contains(PIER)))
    })
}

/// The entry's `+0x19` := 1 (`vtbl+0x1c`, `0x4b74e0`) on the lent list.
pub(super) fn mark_hit_lent(i: usize) {
    LEVEL.with(|c| {
        if let Some(e) = c.borrow_mut().as_mut().and_then(|lv| lv.entries.get_mut(i)) {
            e.was_hit = true;
        }
    });
}

impl Play {
    /// `FUN_004abc10` (LEVEL_BRANCHES.md 6.2), from the manager update after
    /// the player update, on the stepped rider (record N+1). Only on level
    /// [`PIER_LEVEL`] and with a list:
    ///
    /// 1. grounded (`P+0x454` clear): each list-A entry whose name holds
    ///    the pier prefix gives [`EVENT_OVER`];
    /// 2. the board node (`board`, its translation) against the pier
    ///    pieces ([`Level::under`]): each is appended to list B
    ///    (`FUN_004cc680`);
    /// 3. wiped (`P+0xd74`): list B := 0. Else, with no piece met this
    ///    frame and list B not empty: list B := 0 and [`EVENT_UNDER`].
    ///
    /// Returns the events in order; the caller adds each unless the tail
    /// chain holds it already (`FUN_004f4550`, [`super::points::pier_event`]).
    /// The board's radius is the FITTED collide sphere of [`Level::board`]
    /// (the game reads the `BOARD` node's drawn mesh, `node+0x88`); with no
    /// board shape no piece is met.
    pub fn pier_frame(&mut self, level: Option<u32>, pl: &mut [u8], board: V) -> Vec<i32> {
        use super::limits::{prop_list, prop_list_add, prop_list_clear, q};
        let mut ev = Vec::new();
        if level != Some(PIER_LEVEL) {
            return ev;
        }
        let Some(lv) = self.level.as_ref() else {
            return ev;
        };
        if pl.len() < super::ride::p::WIPED + 1 {
            return ev;
        }
        let named = |id: u32| {
            (id as usize)
                .checked_sub(1)
                .and_then(|i| lv.entries.get(i))
                .is_some_and(|e| e.name.contains(PIER))
        };
        if pl[super::ride::p::AIRBORNE] == 0 {
            for id in prop_list(pl, q::LIST_A) {
                if named(id) {
                    ev.push(EVENT_OVER);
                }
            }
        }
        let met = match lv.board.as_ref() {
            Some(bs) => lv.under(board, bs.radius),
            None => Vec::new(),
        };
        for i in &met {
            prop_list_add(pl, q::LIST_B, *i as u32 + 1);
        }
        if pl[super::ride::p::WIPED] != 0 {
            prop_list_clear(pl, q::LIST_B);
        } else if met.is_empty() && (ru(pl, q::LIST_B + q::LIST_COUNT) as i32) > 0 {
            prop_list_clear(pl, q::LIST_B);
            ev.push(EVENT_UNDER);
        }
        ev
    }
}

/// `FUN_004ab790` and its callers' response, from the crash test and the
/// jump's board update. `Some(0xc)` for a crash; the caller raises it.
pub(super) fn test(s: &mut Sim) -> Option<u32> {
    if let Some(next) = s.world.oracle {
        // ORACLE-FED: `object_hit` (OBJECTS.md 7.2 rule 2). From N+1: the
        // mode and the crash code; the other raises of `FUN_004b0dd0` were
        // tested on N's state, mode, airborne flag and axis A and the step's
        // own zone before this point. Play: the list (`Play`).
        note("oracle:object_hit");
        let hit = ru(&next.raw_player, p::MODE) == 3
            && ru(&next.raw_player, p::CRASH_CODE) == HIT_CODE;
        if !hit {
            return None;
        }
        note("objects:hit (fed)");
        // The object's position, and so the direction code, is not known
        // from N+1; the code is overwritten by `0xc` the same frame.
        flip_momentum(s);
        return Some(HIT_CODE);
    }
    let rows = s.node_rows;
    let t = s.node_t;
    let hit = LEVEL.with(|c| c.borrow_mut().as_mut().and_then(|lv| lv.test(t, &rows)))?;
    if hit.trigger {
        // `mgr+0x2a8 := obj`; no crash.
        note("objects:trigger");
        LAST_HIT.with(|c| *c.borrow_mut() = Some(hit));
        return None;
    }
    note("objects:hit");
    // `FUN_004b0520(code, 0)`, then the momentum flip; the callers' `0xc`
    // follows. The two wipe-out entries are one here (OBJECTS.md 11: the
    // +10 once).
    let (before, after) = flip_momentum(s);
    LAST_HIT.with(|c| *c.borrow_mut() = Some(Hit { before, after, ..hit }));
    Some(HIT_CODE)
}

/// `*(P+0x374)+0x6c..0x74 *= -1`.
fn flip_momentum(s: &mut Sim) -> (V, V) {
    let before = rv(&s.bd, b::MOMENTUM);
    let after = [-before[0], -before[1], -before[2]];
    wv(&mut s.bd, b::MOMENTUM, after);
    (before, after)
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

fn add(a: V, c: V) -> V {
    [a[0] + c[0], a[1] + c[1], a[2] + c[2]]
}
fn sub(a: V, c: V) -> V {
    [a[0] - c[0], a[1] - c[1], a[2] - c[2]]
}
fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, c: V) -> f32 {
    a[0] * c[0] + a[1] * c[1] + a[2] * c[2]
}
fn len(a: V) -> f32 {
    dot(a, a).sqrt()
}

/// A point in a node's frame to the world: `l . rows + t`.
fn to_world(l: V, t: V, rows: &[V; 3]) -> V {
    let mut o = t;
    for (k, r) in rows.iter().enumerate() {
        o = add(o, mul(*r, l[k]));
    }
    o
}

/// The point of triangle `abc` closest to `q`.
fn closest_on_triangle(q: V, a: V, b: V, c: V) -> V {
    let (ab, ac, aq) = (sub(b, a), sub(c, a), sub(q, a));
    let (d1, d2) = (dot(ab, aq), dot(ac, aq));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bq = sub(q, b);
    let (d3, d4) = (dot(ab, bq), dot(ac, bq));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, mul(ab, d1 / (d1 - d3)));
    }
    let cq = sub(q, c);
    let (d5, d6) = (dot(ab, cq), dot(ac, cq));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, mul(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let den = 1.0 / (va + vb + vc);
    add(a, add(mul(ab, vb * den), mul(ac, vc * den)))
}

#[cfg(test)]
mod tests;
