//! The rider update for standing, turning and coasting: states `0x4a`,
//! `0x1c`, `0x3d` and `0x32`, as `tools/compare/RIDER_STEP.md` reads them
//! out of `kspsOLD.exe`.
//!
//! One call is one game frame of the player update (`FUN_004cc3d0`): the
//! state machine (`FUN_004d6f30`, chaining handlers until one finishes the
//! frame), the body's integration (`FUN_004eff90`) and the board update
//! (`FUN_004b2480`): the surface query, the lip routine and crash test, the
//! force and momentum, the placement on the wave, the orientation rebuilt
//! from a second query, the node mirror and the lean.
//!
//! The query runs through [`surface::solve`] whenever the record carries the
//! `wave2` region. Files recorded before it fall back to reading the query
//! outputs from the next record; every such read is marked `ORACLE-FED` and
//! counted ([`take_counts`]).
//!
//! Arithmetic is f32 in the binary's order where that order was read; the
//! game runs the x87 at 24-bit precision (WAVE_QUERY.md).

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::state::{Inputs, RiderState};
use super::step::{Family, Handler, World, chain_handler};
use super::surface::{self, Globals, PrevRecord, Request, Section, Solved, WarmStart, WaveSetup};

/// The states this module steps: the riding states `0x4a`, `0x1c`, `0x3d`,
/// `0x32`, then the pick states `0x32` chains into ([`Sim::pick`]). A frame
/// can end in a pick state (the backwards test leaves `0x30`), and the next
/// frame's chain then starts there.
pub const STATES: [u32; 10] = [0x4a, 0x1c, 0x3d, 0x32, 0x2d, 0x33, 0x26, 0x27, 0x30, 0x31];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
pub const FAMILY: Family = Family {
    name: "ride",
    states: &STATES,
    by_mode: &[],
    chain_only: &[],
    oracle_reads: ORACLE_READS,
    chain,
};

/// The chain handlers of [`STATES`].
fn chain(state: u32) -> Option<Handler> {
    let h: Handler = match state {
        0x4a => |s| s.stand(),
        0x32 => |s| s.repick(),
        0x2d | 0x33 | 0x26 | 0x27 | 0x30 | 0x31 => |s| s.pick(),
        0x1c => |s| s.turning(5),
        0x3d => |s| s.turning(4),
        _ => return None,
    };
    Some(h)
}

/// Every field read from record N+1 instead of computed. Each read in this
/// file is marked with an `ORACLE-FED:` comment naming one of these.
pub const ORACLE_READS: &[&str] = &[
    "query_point",
    "surface_normal",
    "water_velocity",
    "zone",
    "surface_point",
    "query2_point",
    "query_ok_flags",
    "tube_refused",
];

thread_local! {
    static COUNTS: RefCell<BTreeMap<String, usize>> = RefCell::new(BTreeMap::new());
}

/// Count one use of `key` in the current step.
pub(crate) fn note(key: &str) {
    COUNTS.with(|c| *c.borrow_mut().entry(key.to_string()).or_default() += 1);
}

/// The counts since the last call, then reset: `oracle:<field>` for every
/// `ORACLE-FED` read, `unported:<what>` for a path the port does not follow
/// (it then keeps the value the record had), `query:port` for a step whose
/// queries ran through the ported solve.
pub fn take_counts() -> BTreeMap<String, usize> {
    COUNTS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

// ---------------------------------------------------------------------------
// Offsets
// ---------------------------------------------------------------------------

/// Player-object offsets (`P`); `M = P + 0x36c` is the motion object.
pub(super) mod p {
    pub const STATE: usize = 0x2c;
    pub const BASE_STATE: usize = 0x30;
    pub const MODE: usize = 0x34;
    pub const MODE_COPY: usize = 0x38;
    /// `M+4`: the push scale (17).
    pub const M4: usize = 0x370;
    /// `M+0xc`: the heading `c`.
    pub const HEADING: usize = 0x378;
    /// `M+0x18`: the handler's push.
    pub const THRUST: usize = 0x384;
    /// `M+0x1c..0x24`: an extra force, zeroed on every pass.
    pub const EXTRA_FORCE: usize = 0x388;
    /// `M+0x34`, `M+0x38`, `M+0x3c`, `M+0x40`: lean_max / turn_scale pairs.
    pub const M34: usize = 0x3a0;
    pub const M38: usize = 0x3a4;
    pub const M3C: usize = 0x3a8;
    pub const M40: usize = 0x3ac;
    pub const LEAN_MAX: usize = 0x448;
    pub const TURN_SCALE: usize = 0x44c;
    pub const AIRBORNE: usize = 0x454;
    pub const AIRBORNE_PREV: usize = 0x455;
    /// `M+0xec`: the orientation-fallback counter.
    pub const FALLBACK: usize = 0x458;
    /// `M+0xf8`: the board's forward in its own frame, `(0, 0, 1)`.
    pub const FORWARD_LOCAL: usize = 0x464;
    pub const TUBE_REFUSED: usize = 0x470;
    pub const BREAK_ACTIVE: usize = 0x474;
    pub const BREAK_MODE: usize = 0x478;
    pub const BREAK_STAGE: usize = 0x480;
    pub const BREAK_STAGE_K: usize = 0x484;
    /// `M+0x11c`: the second query's record.
    pub const RECORD2: usize = 0x488;
    /// `M+0x338`: the main query's record.
    pub const RECORD: usize = 0x6a4;
    /// `M+0x98c` (second query) and `M+0x98d` (main query) result bytes.
    pub const OK2: usize = 0xcf8;
    pub const OK: usize = 0xcf9;
    pub const QUERY_POINT: usize = 0xcfc;
    pub const QUERY2_POINT: usize = 0xd08;
    pub const STEER_MODE: usize = 0xd14;
    pub const STEER_AMOUNT: usize = 0xd18;
    pub const LEAN_RATE: usize = 0xd1c;
    pub const LEAN: usize = 0xd20;
    pub const WATER_VELOCITY: usize = 0xd54;
    pub const NORMAL: usize = 0xd60;
    /// `M+0xa08`.
    pub const WIPED: usize = 0xd74;
    /// `M+0xa10`: when set, `FUN_004ae810` can end the board update early.
    pub const A10: usize = 0xd7c;
    pub const CRASH_CODE: usize = 0xda0;
    pub const BACKWARD_TIMER: usize = 0xda4;
    /// `M+0xa3c`, `M+0xa40` (LIMITS.md section 1).
    pub const WIPE_TIMER: usize = 0xda8;
    pub const WIPE_LIMIT: usize = 0xdac;
    pub const RESPAWN_CLOCK: usize = 0xdb0;
    pub const ZONE: usize = 0xdb4;
    pub const ZONE_PREV: usize = 0xdb8;
    pub const TURNED_ABS: usize = 0xdc0;
    pub const TURNED: usize = 0xdc4;
    pub const MANEUVER: usize = 0xdd4;
    pub const TURN_RATE: usize = 0xdd8;
    pub const LEAN_INTEGRAL: usize = 0xddc;
    pub const SURFACE_POINT: usize = 0xdf4;
    /// `M+0xa94`: the drag ramp's axis `A`.
    pub const AXIS_A: usize = 0xe00;
    pub const CLASS: usize = 0x15b8;
    pub const CLASS_PREV: usize = 0x15bc;
    pub const CLASS_CHANGED: usize = 0x15c0;
    pub const LEAN_STEP: usize = 0x15c4;
    pub const STEER_CACHED: usize = 0x15c8;
    pub const STEER_ABS: usize = 0x15cc;
    pub const CLASS_ZONE_PREV: usize = 0x15d0;
    pub const CLASS_ZONE: usize = 0x15d4;
    pub const B15D8: usize = 0x15d8;
    pub const SM_CLOCK: usize = 0x15dc;
    pub const SOLVED_COPY: usize = 0x182c;
    pub const SOLVED_COPY_PREV: usize = 0x1838;
    pub const SM_DONE: usize = 0x1844;
    pub const SM_PASS_TIMER: usize = 0x1848;
    pub const IDLE_TIMER: usize = 0x18e0;
    pub const B1913: usize = 0x1913;
    /// The alternate-clip word (`0x190c`).
    pub const CLIP_ALT: usize = 0x190c;
    /// `trick_event_new`: a one-frame flag the trick awards raise.
    pub const TRICK_EVENT: usize = 0x1824;
    /// A byte mode 6 raises, the board updates read (not in the field map).
    pub const B1828: usize = 0x1828;
    pub const STAT: usize = 0x19f8;
    pub const ZONE_EXIT: usize = 0x1a04;
}

/// Body offsets.
pub(super) mod b {
    pub const MASS: usize = 0x0;
    pub const VELOCITY: usize = 0x14;
    pub const POSITION: usize = 0x20;
    pub const ORIENTATION: usize = 0x2c;
    pub const MOMENTUM: usize = 0x6c;
    pub const STEP: usize = 0x80;
}

/// Words of the `wave` region (SNAPSHOT.md order).
const W_CLOCK: usize = 0;
const W_LIFE: usize = 7;
const W_STAGE: usize = 9;
const W_STAGE_K: usize = 10;
const W_MODE: usize = 11;
pub(super) const W_FLIP: usize = 12;

// ---------------------------------------------------------------------------
// Constants of the image
// ---------------------------------------------------------------------------

/// `0x6330e4 * 0x62e41c`: degrees to radians as the game forms it.
pub(super) fn deg() -> f32 {
    std::f32::consts::PI * 0.005_555_555_7
}
/// `trick_pending` (byte), `trick_event_last`, `trick_current`: the
/// upside-down entry's writes (FLIP.md 2, 7).
const FLIP_TRICK_PENDING: usize = 0x1827;
const FLIP_TRICK_EVENT_LAST: usize = 0x1818;
const FLIP_TRICK_CURRENT: usize = 0x1814;
/// `M+0xf0`, `M+0xf1`, `M+0xf2`, `M+0xf6` (`air_lip_launch`, `0x45d`,
/// `air_pull_line`, `air_assist`), `M+0xa00` / `M+0xa04` (`air_clock`,
/// `air_time_est`): the airborne branch's words (FLIP.md 4).
const AIR_LIP_LAUNCH: usize = 0x45c;
const AIR_45D: usize = 0x45d;
const AIR_PULL_LINE: usize = 0x45e;
const AIR_ASSIST: usize = 0x462;
const AIR_CLOCK: usize = 0xd6c;
const AIR_TIME_EST: usize = 0xd70;
/// `0x633024`, `0x62e338`: the `0x462` force's gravity factor and push.
const ASSIST_G: f32 = 0.8;
const ASSIST_PUSH: f32 = 15.0;
/// `0x6322bc`, `0x62e328`: the pull's z offset and rate (`FUN_004b5d40`).
const PULL_Z: f32 = -0.5;
const PULL_RATE: f32 = 4.0;
/// `0x62e5ac`: the airborne height.
pub(super) const AIR_HEIGHT: f32 = 0.05;

/// `Inputs::buttons` bits (`tap_real.BUTTON_CONTROLS`) of the controls the
/// riding states read: F (`0xce`/`0xcf`), J (`0xcd`), G (`0xc9`), C (`0xd1`).
pub(super) const BTN_F: u32 = 1 << 0;
pub(super) const BTN_J: u32 = 1 << 1;
pub(super) const BTN_G: u32 = 1 << 2;
const BTN_C: u32 = 1 << 3;
/// `0x6e2b28`: the request offset, turned by the body orientation.
pub(super) const REQUEST_OFFSET: f32 = 0.2;
/// The second query's request offset (immediate at `0x4b437a`).
const REQUEST2_OFFSET: f32 = 0.5;
/// `0x633674`: the keel and drag clamp factor.
const CLAMP_FACTOR: f32 = 0.95;
/// `0x6682b4`: the drag ramp's slope.
const RAMP_SLOPE: f32 = 15.0;
/// `0x62e3b4`: the share of the along-wave water speed the keel ignores, and
/// the blend weight's floor.
const HALF: f32 = 0.5;
/// `0x62e478`: the share of the water velocity the keel and the drag of
/// state 0x57 / zone 7 read (LEFTOVER.md 6.2).
const WATER_BACK: f32 = 0.6;
/// Byte `P+0x1574`: the stats' bonus; `0x669f58` (`k_1`) and `0x669f60`.
const B1574: usize = 0x1574;
const STAT1_K: f32 = 0.85;
const STAT_BONUS: f32 = 0.1;
/// `0x633670`: forward assist on an upright board.
const UPRIGHT: f32 = 0.966;
/// `0x668330`: forward assist in zones 4 and `0xe`.
const ASSIST: f32 = 5.0;
/// `0x668348`: the boundary push.
const BOUNDARY: f32 = 25.0;
/// `0x633664`, `0x633660`: the orientation fallback's thresholds.
const FALLBACK_DOT: f32 = 0.866;
const FALLBACK_NORMAL: f32 = 0.99;
/// `0x668340`.
const FALLBACK_FRAMES: i32 = 15;
/// `0x62f8e8`: the lean integral's time constant.
const LEAN_TAU: f32 = 0.4;
/// `0x6330e0`: the normalisation guard.
pub(super) const TINY: f32 = 1.0e-5;
/// `0x3e333333`: the blend of the `0x30`/`0x31` picks' clip calls.
const PICK_BLEND: f32 = 0.175;
/// `0x66a26c`: the backward timer's scale, 1.0 in the image. Read only at
/// `0x4b0efd`, `0x4b0f83` and `0x4b10ee`; no instruction stores to it. The
/// one other reference, `push 0x66a26c` at `0x4e8f98`, registers it with a
/// tuning slider (`FUN_004eebf0`, range 0..3, step 0.01), not a write.
/// `FUN_004add10` does not touch it. Data agree: `0x53` starts at 0.65 s.
const BACKWARD_SCALE: f32 = 1.0;
/// `0x63363c`: riding backwards means `momentum . c < -0.96`.
const BACKWARD_DOT: f32 = -0.96;
/// `0x633610`, `0x633020`: the timer's crash (code 9) and `0x53` thresholds.
const BACKWARD_CRASH: f32 = 1.3;
const BACKWARD_TURN: f32 = 0.65;
// FITTED: the rider node sits this far up the board node's up axis. It
// stands in for the rider node's own local transform (a child of the board
// node, set by the animation/skeleton system, not by the rider update; the
// value is in neither the executable nor the update's code). Measured: the
// `node` region against `node2` on every riding record of
// `query_sebastian_1`, 6038 of 6056; the other 18 read 0.6152, which
// suggests an animation-driven pose. Refit (plan 11 B6) on the live pier
// logs `captures/compare/live/b4-pier/{a1,p1,f1}.csv` against their
// recordings: the model's world translation `*(P+0xe1c)+0x4c -> +0x30` sits
// -0.61921 (mean) along the `P+8` node's row 1, every not-wiped record
// within 0.0007 (the CSV's 3 decimals); `tools/compare/checks/pier/node_fit.py`.
pub(super) const RIDER_NODE_UP: f32 = 0.61922;
/// The board node's offset in the body frame, from the binary: `(0, 0.1, 0)`
/// built on the stack at `0x4b24ca..0x4b24e0` and `(0, 0, 0.2)` in the
/// global `0x6e2b28` (set by `0x4ad920`), each turned by the body rows
/// (`0x4b4b65`, `0x4b4b97`) and added to the position (`FUN_004b4d30`) for
/// `FUN_004b4d60` at `0x4b4c02`.
const NODE_UP: f32 = 0.1;
const NODE_FORWARD: f32 = 0.2;

/// Marker records the board update reads (`FUN_005c2470(i)`): the record
/// index and its static column and row parameters (initialiser
/// `0x5b9a00..`; the same on every beach and wave recorded).
const M_RAMP_FROM: (usize, f32, f32) = (0x1b, 11.8, 9.0);
const M_RAMP_TO: (usize, f32, f32) = (0x1d, 13.0, 9.0);
const M_LIP28: (usize, f32, f32) = (0x28, 4.6, 9.0);
const M_BEHIND: (usize, f32, f32) = (0x2f, 3.0, 3.0);
const M_BOX_A: (usize, f32, f32) = (0x38, 1.5, 1.25);
const M_BOX_B: (usize, f32, f32) = (0x39, 13.5, 13.0);

// ---------------------------------------------------------------------------
// The beach
// ---------------------------------------------------------------------------

/// `[0x633900]`: `0x4a`'s stick-back bound for clip `0xfa` (`0x4d00fc`).
const STAND_LEAN_BACK: f32 = -0.85;
/// `0x3e99999a`: the blend of `0x4a`'s clip sets.
const STAND_BLEND: f32 = 0.3;

/// The per-beach constants `FUN_004add10` copies out of the level's
/// `BEACHDATA.DAT` record (`0x6e9910 + level * 0x214`, which starts at
/// column 7): `+0x0c..+0x20` are columns 10..15.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beach {
    /// Column 10, `0x6682a4`: drag `D`.
    pub drag: f32,
    /// Column 11, `0x6682a8`: keel `K`.
    pub keel: f32,
    /// Column 12, `0x6682ac`: pump.
    pub pump: f32,
    /// Column 13, record `+0x18` (`0x6e9928`): gravity.
    pub gravity: f32,
    /// Column 14, `0x66a270`: the force scale `S`.
    pub scale: f32,
    /// Column 15, `0x66a274`: the snap-turn factor `B`.
    pub snap: f32,
    /// Column 7, record `+0`: the break direction (`0x4a`'s `-> 0x47` test).
    pub breaks_right: bool,
}

impl Beach {
    pub fn from_row(row: &crate::beachdata::Beach) -> Option<Beach> {
        Some(Beach {
            drag: row.float(10)?,
            keel: row.float(11)?,
            pump: row.float(12)?,
            gravity: row.float(13)?,
            scale: row.float(14)?,
            snap: row.float(15)?,
            breaks_right: row.breaks_right(),
        })
    }
}

/// The marker points the board update reads, built from the setup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Markers {
    pub ramp_from: [f32; 3],
    pub ramp_to: [f32; 3],
    pub lip28: [f32; 3],
    pub behind: [f32; 3],
    pub box_a: [f32; 3],
    pub box_b: [f32; 3],
}

impl Markers {
    pub fn build(setup: &WaveSetup, flip: bool) -> Markers {
        let m = |(_, c, r): (usize, f32, f32)| setup.marker_point(c, r, flip);
        Markers {
            ramp_from: m(M_RAMP_FROM),
            ramp_to: m(M_RAMP_TO),
            lip28: m(M_LIP28),
            behind: m(M_BEHIND),
            box_a: m(M_BOX_A),
            box_b: m(M_BOX_B),
        }
    }

    /// The marker records these come from, for checks against `wave2`.
    pub fn records() -> [(usize, f32, f32); 6] {
        [M_RAMP_FROM, M_RAMP_TO, M_LIP28, M_BEHIND, M_BOX_A, M_BOX_B]
    }
}

// ---------------------------------------------------------------------------
// Bytes and vectors
// ---------------------------------------------------------------------------

pub(super) type V = [f32; 3];

/// How far a recorded rider's node (`RiderState::pos`) is from where the
/// node mirror puts it in live play: the board node from the body
/// ([`Sim::node_from_body`]: rows turned by the lean, offset `(0, 0.1, 0.2)`)
/// plus [`RIDER_NODE_UP`] along its up row. 0 on every live 0x57/0x59
/// record; the recorder's placed trials break it (score.rs).
pub fn rider_node_deviation(r: &RiderState) -> f32 {
    let (bd, pl) = (&r.raw_body, &r.raw_player);
    if bd.len() < b::ORIENTATION + 48 || pl.len() < p::LEAN + 4 {
        return 0.0;
    }
    let o = b::ORIENTATION;
    let rows = [rv(bd, o), rv(bd, o + 16), rv(bd, o + 32)];
    let l = rf(pl, p::LEAN);
    let (sn, cs) = (crate::math::sinf(l), crate::math::cosf(l));
    let up = add(mul(rows[0], sn), mul(rows[1], cs));
    let t = body_node_t(rv(bd, b::POSITION), &rows);
    let n = rider_node_t(t, up);
    let d = sub(r.pos, n);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The rider node (`P+8`, the recorded `node`) from the board node's
/// translation `t` and the up row: [`RIDER_NODE_UP`] along it (FITTED).
pub(super) fn rider_node_t(t: V, up: V) -> V {
    add(t, mul(up, RIDER_NODE_UP))
}

/// The inverse of [`rider_node_t`]: the model's world translation
/// (`*(P+0xe1c)+0x4c -> +0x30`, the recorded `node2`) from the rider node
/// `pos` and its rows `rot` (row 1 is the board node's up row). Exact on
/// the recordings' airborne records; the query of `0x4b2d95..0x4b2dd9`
/// reads this point (LEVEL_BRANCHES.md 6.1, 6.5).
pub(super) fn model_t(pos: V, rot: &[V; 3]) -> V {
    sub(pos, mul(rot[1], RIDER_NODE_UP))
}

/// The board node's translation from the body ([`Sim::node_from_body`]):
/// the position plus [`NODE_UP`] along row 1 and [`NODE_FORWARD`] along
/// row 2 (the lean turns rows 0 and 1 about row 2, so neither moves).
pub(super) fn body_node_t(pos: V, rows: &[V; 3]) -> V {
    add(add(pos, mul(rows[1], NODE_UP)), mul(rows[2], NODE_FORWARD))
}

/// The flight (`FUN_004b58f0`, steer 8) and the grounded jump
/// (`FUN_004b50e0`, steer 2) leave the board node at the body position,
/// with no offset (LIMITS.md section 3.2 item 6; TAKEOFF.md 5.4).
pub(super) fn node_at_body(steer: u32, airborne: bool) -> bool {
    steer == 8 || (steer == 2 && !airborne)
}

/// The board node's translation as the node mirror leaves it for `r`'s
/// body: what [`ride_step_timers`] starts the next step from. After the
/// player update this is the node the manager update reads (objects.rs,
/// `FUN_004abc10`). `None` when the regions are short.
pub(super) fn board_node_t(r: &RiderState) -> Option<V> {
    let (bd, pl) = (&r.raw_body, &r.raw_player);
    if bd.len() < b::ORIENTATION + 48 || pl.len() < p::WIPED + 1 {
        return None;
    }
    let pos = rv(bd, b::POSITION);
    if node_at_body(ru(pl, p::STEER_MODE), rb(pl, p::AIRBORNE) != 0) {
        return Some(pos);
    }
    let o = b::ORIENTATION;
    Some(body_node_t(pos, &[rv(bd, o), rv(bd, o + 16), rv(bd, o + 32)]))
}

pub(super) fn rf(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4)
        .map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
pub(super) fn ru(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
pub(super) fn rb(b: &[u8], o: usize) -> u8 {
    b.get(o).copied().unwrap_or(0)
}
pub(super) fn rv(b: &[u8], o: usize) -> V {
    [rf(b, o), rf(b, o + 4), rf(b, o + 8)]
}
pub(super) fn wf(b: &mut [u8], o: usize, v: f32) {
    if let Some(s) = b.get_mut(o..o + 4) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}
pub(super) fn wu(b: &mut [u8], o: usize, v: u32) {
    if let Some(s) = b.get_mut(o..o + 4) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}
pub(super) fn wb(b: &mut [u8], o: usize, v: u8) {
    if let Some(s) = b.get_mut(o) {
        *s = v;
    }
}
pub(super) fn wv(b: &mut [u8], o: usize, v: V) {
    for (i, x) in v.iter().enumerate() {
        wf(b, o + 4 * i, *x);
    }
}

pub(super) fn add(a: V, c: V) -> V {
    [a[0] + c[0], a[1] + c[1], a[2] + c[2]]
}
pub(super) fn sub(a: V, c: V) -> V {
    [a[0] - c[0], a[1] - c[1], a[2] - c[2]]
}
pub(super) fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
/// `x*y + ...` in the order the board update forms it: `(z + y) + x`.
pub(super) fn dot(a: V, c: V) -> f32 {
    a[2] * c[2] + a[1] * c[1] + a[0] * c[0]
}
pub(super) fn cross(a: V, c: V) -> V {
    [
        a[1] * c[2] - a[2] * c[1],
        a[2] * c[0] - a[0] * c[2],
        a[0] * c[1] - a[1] * c[0],
    ]
}
/// `FUN_004025e0` / `FUN_004025b0`: scale to unit length unless the length
/// is at most `1e-5`.
pub(super) fn normalize(v: V) -> V {
    let l2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if l2 > TINY * TINY {
        mul(v, 1.0 / l2.sqrt())
    } else {
        v
    }
}
/// A row vector times the rows of `r`: `v0 r0 + v1 r1 + v2 r2`.
pub(super) fn turn_by(v: V, r: &[V; 3]) -> V {
    [
        v[0] * r[0][0] + v[1] * r[1][0] + v[2] * r[2][0],
        v[0] * r[0][1] + v[1] * r[1][1] + v[2] * r[2][1],
        v[0] * r[0][2] + v[1] * r[1][2] + v[2] * r[2][2],
    ]
}

pub(super) fn read_record(pl: &[u8], base: usize) -> PrevRecord {
    let mut section: Section = [0.0; 128];
    for (i, v) in section.iter_mut().enumerate() {
        *v = rf(pl, base + 0x1c + 4 * i);
    }
    PrevRecord {
        t: rf(pl, base + 4),
        section,
    }
}

/// `FUN_005c1c60`'s fields that the port reproduces (the two render-table
/// indices are left as they were).
pub(super) fn write_record(pl: &mut [u8], base: usize, s: &Solved) {
    wf(pl, base, s.point[0]);
    wf(pl, base + 4, s.t);
    wf(pl, base + 8, s.line);
    wu(pl, base + 0xc, s.cell_a);
    wu(pl, base + 0x10, s.cell_b);
    for (i, v) in s.section.iter().enumerate() {
        wf(pl, base + 0x1c + 4 * i, *v);
    }
}

pub(super) fn wave_word(raw: &[u8], i: usize) -> u32 {
    ru(raw, 4 * i)
}

// ---------------------------------------------------------------------------
// The step
// ---------------------------------------------------------------------------

/// How the step gets its query outputs.
pub(super) enum Source<'a> {
    /// The ported solve on the recorded wave.
    Port(&'a WaveSetup, Globals),
    /// Record N+1's outputs.
    Oracle(&'a RiderState),
}

pub(super) struct Sim<'a> {
    pub(super) pl: Vec<u8>,
    pub(super) bd: Vec<u8>,
    pub(super) sx: f32,
    pub(super) sy: f32,
    /// This frame's and the previous frame's buttons (`Inputs::buttons`).
    pub(super) buttons: u32,
    pub(super) prev_buttons: u32,
    pub(super) h: f32,
    pub(super) beach: Beach,
    pub(super) markers: Markers,
    pub(super) box_: [f32; 4],
    pub(super) world: &'a World<'a>,
    pub(super) src: Source<'a>,
    /// The board node's world matrix at the start of the frame (record N):
    /// rows and translation.
    pub(super) node_rows: [V; 3],
    pub(super) node_t: V,
    pub(super) done: bool,
    /// Record N's rider node translation (`RiderState::pos`).
    pub(super) now_node: V,
    /// Record N's rider node rows (`RiderState::rot`).
    pub(super) now_rot: [V; 3],
    /// Record N's controller and clip label, as the world update left them:
    /// the pose the skeleton had when this frame reads a bone.
    pub(super) track_start: Option<super::limits::Track>,
    pub(super) clip_start: u16,
    /// The board update returned before the node mirror (a crash with a
    /// launch): the rider node keeps record N's transform.
    pub(super) node_kept: bool,
    /// The rider node (translation, rows) a family computed itself (the
    /// wipe-out's `FUN_004c8f40` and pelvis node with the root motion).
    pub(super) rider_node: Option<(V, [V; 3])>,
    /// The pelvis point ran (`FUN_004d7f70`) and set the rider node.
    pub(super) pelvis_ran: bool,
    /// A clip was started this frame on channel 0 (its controller is fresh).
    pub(super) clip_set: bool,
    /// A crash (`FUN_004b0520`) happened this frame.
    pub(super) crashed_now: bool,
    /// The crash's pelvis point is record N+1's (`pelvis_bone`, ORACLE-FED):
    /// the bone could not be posed.
    pub(super) bone_oracle: bool,
    /// The rider node's rows the pelvis's settle left (`FUN_004d5bc0`).
    pub(super) rider_rot: Option<[V; 3]>,
    /// Channel 0 of the rider node's animation controller: record N's
    /// (`World::timers`), restarted by a clip set this frame
    /// (`FUN_004ccc70`), advanced by the world update after the step.
    pub(super) track: Option<super::limits::Track>,
    /// The `timers` region the step hands on (record N's, with the board
    /// controller's writes).
    pub(super) timers_out: Option<Vec<u8>>,
    /// The jump's board update (`FUN_004b50e0`) put the board node at the
    /// body position, with no offset.
    pub(super) jump_node: bool,
}

/// One frame of the player update from a ported state, and the `timers`
/// region after the frame: the controller as the world update leaves it
/// (advanced by `h` after the player update, TAKEOFF.md section 3.3;
/// `None` when there was no region and no clip was set). `None` when the
/// world lacks what the step needs (no setup, no beach row, or neither a
/// `wave2` region nor an oracle).
pub(crate) fn ride_step_timers(
    now: &RiderState,
    inputs: &Inputs,
    h: f32,
    world: &World,
) -> Option<(RiderState, Option<Vec<u8>>)> {
    let mut s = Sim::new(now, inputs, h, world)?;
    if node_at_body(s.u(p::STEER_MODE), s.airborne()) {
        s.node_t = s.pos();
    }
    s.frame();
    // `0x40bd20(h)` from the world update (`0x5283d0`), after the player
    // update.
    let mut timers = s.timers_out.take();
    if let Some(mut tr) = s.track {
        tr.advance(h);
        tr.write(timers.get_or_insert_with(Vec::new));
    }
    Some((s.finish(now), timers))
}

/// The respawn routine on its own: `FUN_004b0110` and `FUN_004cbf80`'s
/// writes and the state entry of its h = 0 update (LIMITS.md 4.1,
/// SESSION_START.md section 1), as [`Sim::respawn`] runs them inside the
/// board update. Nothing advances the controller. A session runs the h = 0
/// player update itself afterwards (`step_with_timers` with `h = 0`) for the
/// board update's outputs. `None` when the world lacks what the step needs.
pub(crate) fn respawn_routine(
    now: &RiderState,
    world: &World,
) -> Option<(RiderState, Option<Vec<u8>>)> {
    let none = Inputs {
        stick_x: 0.0,
        stick_y: 0.0,
        buttons: 0,
    };
    let mut s = Sim::new(now, &none, 0.0, world)?;
    s.respawn();
    let mut timers = s.timers_out.take();
    if let Some(tr) = s.track {
        tr.write(timers.get_or_insert_with(Vec::new));
    }
    Some((s.finish(now), timers))
}

impl<'a> Sim<'a> {
    /// The frame's simulator at record N (`now`), the board node as the
    /// previous frame's mirror left it.
    fn new(now: &RiderState, inputs: &Inputs, h: f32, world: &'a World<'a>) -> Option<Sim<'a>> {
        let setup = world.setup?;
        let beach = Beach::from_row(setup.beach_row.as_ref()?)?;
        let flip = wave_word(&world.wave.raw, W_FLIP) & 0xff != 0;
        let src = if world.wave.extra.is_some() {
            Source::Port(setup, Globals::from_wave(setup, world.wave))
        } else {
            Source::Oracle(world.oracle?)
        };
        let mut s = Sim {
            pl: now.raw_player.clone(),
            bd: now.raw_body.clone(),
            sx: inputs.stick_x,
            sy: inputs.stick_y,
            buttons: inputs.buttons,
            prev_buttons: world.prev_buttons,
            h,
            beach,
            markers: Markers::build(setup, flip),
            box_: [setup.xlo, setup.xhi, setup.zlo, setup.zhi],
            world,
            src,
            node_rows: [[0.0; 3]; 3],
            node_t: [0.0; 3],
            done: false,
            now_node: now.pos,
            now_rot: now.rot,
            track_start: world.timers.and_then(super::limits::Track::read),
            clip_start: now
                .raw_player
                .get(0x210..0x212)
                .map_or(u16::MAX, |s| u16::from_le_bytes([s[0], s[1]])),
            node_kept: false,
            rider_node: None,
            pelvis_ran: false,
            clip_set: false,
            crashed_now: false,
            bone_oracle: false,
            rider_rot: None,
            track: world.timers.and_then(super::limits::Track::read),
            timers_out: world.timers.map(<[u8]>::to_vec),
            jump_node: false,
        };
        s.node_from_body();
        Some(s)
    }
}

impl Sim<'_> {
    pub(super) fn f(&self, o: usize) -> f32 {
        rf(&self.pl, o)
    }
    pub(super) fn u(&self, o: usize) -> u32 {
        ru(&self.pl, o)
    }
    pub(super) fn set_f(&mut self, o: usize, v: f32) {
        wf(&mut self.pl, o, v);
    }
    pub(super) fn set_u(&mut self, o: usize, v: u32) {
        wu(&mut self.pl, o, v);
    }
    pub(super) fn state(&self) -> u32 {
        self.u(p::STATE)
    }
    pub(super) fn mode(&self) -> u32 {
        self.u(p::MODE)
    }
    pub(super) fn zone(&self) -> u32 {
        self.u(p::ZONE)
    }
    pub(super) fn airborne(&self) -> bool {
        rb(&self.pl, p::AIRBORNE) != 0
    }
    pub(super) fn wiped(&self) -> bool {
        rb(&self.pl, p::WIPED) != 0
    }
    pub(super) fn maneuver(&self) -> u32 {
        self.u(p::MANEUVER)
    }
    pub(super) fn mass(&self) -> f32 {
        rf(&self.bd, b::MASS)
    }
    pub(super) fn pos(&self) -> V {
        rv(&self.bd, b::POSITION)
    }
    pub(super) fn momentum(&self) -> V {
        rv(&self.bd, b::MOMENTUM)
    }
    pub(super) fn rows(&self) -> [V; 3] {
        let o = b::ORIENTATION;
        [rv(&self.bd, o), rv(&self.bd, o + 16), rv(&self.bd, o + 32)]
    }
    pub(super) fn set_rows(&mut self, r: [V; 3]) {
        let o = b::ORIENTATION;
        wv(&mut self.bd, o, r[0]);
        wv(&mut self.bd, o + 16, r[1]);
        wv(&mut self.bd, o + 32, r[2]);
    }
    pub(super) fn wave_f(&self, i: usize) -> f32 {
        f32::from_bits(wave_word(&self.world.wave.raw, i))
    }
    fn is_trick(&self) -> bool {
        (7..=0xd).contains(&self.maneuver())
    }

    /// The board node (`node2`) as the previous frame's mirror left it:
    /// `Rz(lean) R` and `pos + (0, 0.1, 0.2) R` (RIDER_STEP.md 3.5).
    pub(super) fn node_from_body(&mut self) {
        let r = self.rows();
        let l = self.f(p::LEAN);
        let (sn, cs) = (crate::math::sinf(l), crate::math::cosf(l));
        self.node_rows = [
            sub(mul(r[0], cs), mul(r[1], sn)),
            add(mul(r[0], sn), mul(r[1], cs)),
            r[2],
        ];
        self.node_t = body_node_t(self.pos(), &r);
    }

    fn frame(&mut self) {
        let h = self.h;
        // FUN_004cc3d0: the idle timer, the trick-input matcher, then the
        // state machine.
        let idle = self.f(p::IDLE_TIMER) + h;
        self.set_f(p::IDLE_TIMER, idle);
        // FUN_004f1c30: the trick-input matcher (trick.rs).
        self.trick_input();
        self.state_machine();
        // FUN_004c7e90(P+0x184c, h) (0x4cc4f2): the rotation driver (air/flight.rs).
        self.rotation_driver();
        // FUN_004eff90: the body's step. For the free body this is
        // `pos += h * momentum / mass`; the velocity it leaves is
        // `momentum / mass` (measured: velocity(N+1) == momentum(N) / mass
        // on all 6056 riding pairs of query_sebastian_1).
        let m = self.mass();
        let inv = 1.0 / m;
        let v = mul(self.momentum(), inv);
        let pos = add(self.pos(), mul(v, h));
        wv(&mut self.bd, b::POSITION, pos);
        wv(&mut self.bd, b::VELOCITY, v);
        wf(&mut self.bd, b::STEP, h);
        // FUN_004d78b0: the board update unless steer_mode is 6.
        if self.u(p::STEER_MODE) != 6 {
            self.mouth_band();
            self.board_update();
        }
        // FUN_004d7500: while wiped with mode_copy 3, the pelvis point
        // (LIMITS.md section 3.5) sets the rider node.
        if self.wiped() && self.u(p::MODE_COPY) == 3 {
            self.pelvis();
        }
    }

    // -----------------------------------------------------------------------
    // The state machine
    // -----------------------------------------------------------------------

    fn state_machine(&mut self) {
        let h = self.h;
        let clock = self.f(p::SM_CLOCK) + h;
        self.set_f(p::SM_CLOCK, clock);
        // 0x4d6f56..0x4d6f6b: four byte clears, once per frame
        // (CARRIED.md 2): done, the trick-event flag `0x1824`, `0x1828`
        // (read by the board updates FUN_004b11f0/FUN_004b19e0, its writers
        // are mode 6's) and `0x1913`.
        wb(&mut self.pl, p::SM_DONE, 0);
        wb(&mut self.pl, p::TRICK_EVENT, 0);
        wb(&mut self.pl, p::B1828, 0);
        wb(&mut self.pl, p::B1913, 0);
        self.done = false;
        for _ in 0..16 {
            if self.mode() == 3 {
                // FUN_004d6f30 dispatches mode 3 to FUN_004d6ae0.
                self.wiped_handler();
                break;
            }
            self.set_f(p::THRUST, 0.0);
            wv(&mut self.pl, p::EXTRA_FORCE, [0.0; 3]);
            if self.mode() == 4 {
                // FUN_004d6f30 dispatches mode 4 to FUN_004cdd00.
                self.prone();
                if self.done {
                    break;
                }
                continue;
            }
            if self.mode() == 5 {
                // FUN_004d6f30 dispatches mode 5 to FUN_004ce8a0 (jturn.rs):
                // its own prologue, not FUN_004cf580's.
                self.mode5();
                if self.done {
                    break;
                }
                continue;
            }
            if self.mode() == 6 {
                // FUN_004d6f30 dispatches mode 6 to FUN_004d48d0 (air.rs):
                // its own prologue, not FUN_004cf580's.
                self.mode6();
                if self.done {
                    break;
                }
                continue;
            }
            if self.mode() == 7 {
                // FUN_004d6f30 dispatches mode 7 to FUN_004da5f0 (tube.rs).
                self.tube_pass();
                if self.done {
                    break;
                }
                continue;
            }
            if self.prologue() {
                break;
            }
            if self.mode() == 3 {
                // The prologue crashed the rider: the chain goes on in mode 3.
                continue;
            }
            if self.state() == 0x58 {
                // The mode-2 switch maps 0x58 to `0x4d30ce`, a return with
                // done clear (`0x4d46c8[0x56]`, FLIP.md 2): mode 6 next.
                continue;
            }
            // The switch: the state's handler from the family table
            // (`step::FAMILIES`).
            match chain_handler(self.state()) {
                Some(handler) => handler(self),
                None => {
                    // A state this port does not step: the chain ends in it.
                    note(&format!("unported:chain to {:#x}", self.state()));
                    self.done = true;
                }
            }
            if self.done {
                break;
            }
        }
        wb(&mut self.pl, p::SM_DONE, 1);
    }

    /// The prologue of `FUN_004cf580`. True when it ends the chain in a
    /// state this port does not step.
    fn prologue(&mut self) -> bool {
        // `0x4cf7a0..0x4cf7b2`: the flag `[esp+0x18]` (state 0x35 or 0x14),
        // read before the jump test can change the state (FLIP.md 2).
        let keep_upright = matches!(self.state(), 0x35 | 0x14);
        // The resets on a mode change, `mode_copy`, and the jump test
        // (takeoff.rs).
        self.prologue_takeoff();
        // `0x4cfb05`: FUN_004cf440, the trick-request check (face.rs,
        // FACETRICK.md 2). The return value is ignored: a picked `0x2e` or
        // `0x5f` runs in the switch below. The `0x47`/request-`0x15` rule
        // that follows (`0x4cfb0a`, state `0x48`) is deferred.
        self.cf440();
        self.duck_tap();
        // FUN_004cdc80: a grounded rider in zones 7, 0x10, 8, 2, 0xf.
        let zone = self.zone();
        if !self.airborne() && matches!(zone, 7 | 0x10 | 8 | 2 | 0xf) {
            let broke =
                rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5);
            if !(broke && self.state() == 0xe) {
                // `0x4cdcd2..0x4cdcec`: state 0x57, `0x15d8` and `0x1827`
                // := 0, FUN_004c8f00, mode 2. Mode 2 ignores the return
                // value: the prologue goes on and the switch runs 0x57's arm
                // (leftover.rs) in this frame (LEFTOVER.md 2.1).
                self.set_u(p::STATE, 0x57);
                wb(&mut self.pl, p::B15D8, 0);
                wb(&mut self.pl, FLIP_TRICK_PENDING, 0);
                self.c8f00();
                self.set_u(p::MODE, 2);
            }
        }
        // Upside down: the board node's up axis (`(0,1,0)` through the node,
        // `0x4cfd4e`) and the surface normal both point down.
        if self.node_rows[1][1] < 0.0 && self.f(p::NORMAL + 4) < 0.0 {
            if matches!(zone, 1 | 0xf | 9 | 0x10) {
                // FUN_004b1830's code, then FUN_004b0520; the chain goes on
                // in mode 3 (LIMITS.md section 3.1).
                let code = self.b1830_code();
                // A launch sets steer_mode 8: the board update then takes
                // the flight branch and returns before the node mirror.
                if self.crash(code) {
                    self.node_kept = true;
                }
                return false;
            }
            if !matches!(self.state(), 0xe | 0x57 | 2) && !keep_upright {
                // `0x4cfdb0..0x4cfdcc` (FLIP.md 2): then FUN_004c8f00
                // (`0x1814 := 0x1818 := -1`). The chain goes on: the 0x1a04
                // test below may still replace 0x58, else the mode-2 switch
                // returns with done clear and mode 6 runs 0x58's first pass
                // in this frame (`air/flip.rs`).
                wb(&mut self.pl, p::B15D8, 0);
                wb(&mut self.pl, FLIP_TRICK_PENDING, 0);
                self.set_u(p::STATE, 0x58);
                self.set_u(p::MODE, 6);
                self.set_u(FLIP_TRICK_EVENT_LAST, u32::MAX);
                self.set_u(FLIP_TRICK_CURRENT, u32::MAX);
            }
        }
        if rb(&self.pl, p::ZONE_EXIT) != 0 {
            // `0x4cfdfc`: ahead of whatever the state was (LIMITS.md 1.1).
            self.set_u(p::STATE, 0x24);
            self.set_u(p::MODE, 2);
        }
        // `0x4cfe0c`: FUN_004d9790, the depth events (points.rs).
        self.d9790();
        // FUN_005c25b0: rw_life - rw_clock < 2.5 ends the wave.
        if self.wave_f(W_LIFE) - self.wave_f(W_CLOCK) < 2.5 {
            if self.crash(0xc) {
                self.node_kept = true;
            }
            return false;
        }
        let t = if self.sy < -0.85 {
            0.0
        } else {
            self.f(p::SM_PASS_TIMER) + self.h
        };
        self.set_f(p::SM_PASS_TIMER, t);
        false
    }

    /// A transition as the crash test writes it: base_state := the old
    /// state, state, mode_copy := the old mode, mode.
    pub(super) fn set_state_mode(&mut self, state: u32, mode: u32) {
        let (st, md) = (self.state(), self.mode());
        self.set_u(p::BASE_STATE, st);
        self.set_u(p::STATE, state);
        self.set_u(p::MODE_COPY, md);
        self.set_u(p::MODE, mode);
    }

    pub(super) fn clamp_stick(&self) -> f32 {
        self.sx.clamp(-1.0, 1.0)
    }

    /// `FUN_004cd180`.
    pub(super) fn bucket(x: f32) -> i32 {
        if x > 0.0 {
            if x < 0.25 {
                1
            } else if x < 0.75 {
                2
            } else {
                3
            }
        } else if !(x < 0.0) {
            0
        } else if x > -0.25 {
            -1
        } else if x > -0.75 {
            -2
        } else {
            -3
        }
    }

    /// `FUN_004cd220`: the lean step.
    pub(super) fn lean_step(&self) -> i32 {
        let v = self.f(p::LEAN) / (deg() * self.f(p::LEAN_MAX)) * 9.0;
        let v = if v > 0.0 { v + 1.0 } else { v - 1.0 };
        let i = if v.is_finite() {
            v.trunc() as i32
        } else {
            i32::MIN
        };
        i.clamp(-9, 9)
    }

    /// `FUN_004cd270`.
    fn can_duck(&self) -> bool {
        match self.zone() {
            0xa | 4 => false,
            9 => self.marker28_below(),
            _ => true,
        }
    }

    /// `FUN_004da5c0`: marker `0x28`'s z is at most the board node's z.
    pub(super) fn marker28_below(&self) -> bool {
        self.markers.lip28[2] <= self.node_t[2]
    }

    /// `FUN_004c8c80(id)` for a button control: held this frame.
    pub(super) fn held(&self, bit: u32) -> bool {
        self.buttons & bit != 0
    }

    /// `FUN_004c8ca0(id)`: the control changed since the previous poll.
    /// `FUN_00597640` returns the sign of `cur - prev` (each thresholded at
    /// 0.75) and the caller tests it for nonzero, so a release counts as
    /// well as a press.
    pub(super) fn pressed(&self, bit: u32) -> bool {
        (self.buttons ^ self.prev_buttons) & bit != 0
    }

    /// `FUN_004cd8c0`: classify the input (`0x4cd8c0..0x4cdb26`).
    pub(super) fn classify(&mut self) {
        let zone_now = self.u(p::CLASS_ZONE);
        self.set_u(p::CLASS_ZONE_PREV, zone_now);
        let zone = self.zone();
        self.set_u(p::CLASS_ZONE, zone);
        let class_prev = self.u(p::CLASS);
        self.set_u(p::CLASS_PREV, class_prev);
        let stick = self.sx != 0.0;
        let class = if self.held(BTN_G) && (self.pressed(BTN_F) || (stick && self.held(BTN_F))) {
            5
        } else if self.held(BTN_G) {
            2
        } else if self.pressed(BTN_J) || (stick && self.held(BTN_J)) {
            0xe
        } else if rb(&self.pl, p::B1913) != 0 {
            7
        } else if self.pressed(BTN_C) || (stick && self.held(BTN_C)) {
            0xf
        } else if self.pressed(BTN_F) || (stick && self.held(BTN_F)) {
            4
        } else if stick {
            1
        } else {
            class_prev
        };
        self.set_u(p::CLASS, class);
        wb(&mut self.pl, p::B1913, 0);
        let left = zone_now == 0xe && zone != 0xe && !self.is_trick() && !matches!(class, 4 | 5);
        if class == class_prev && !left {
            self.set_u(p::CLASS_CHANGED, 0);
        } else {
            self.set_u(p::MANEUVER, 0);
            let (a, c) = (self.f(p::M34), self.f(p::M38));
            self.set_f(p::LEAN_MAX, a);
            self.set_f(p::TURN_SCALE, c);
            self.set_u(p::CLASS_CHANGED, 1);
        }
    }

    /// State `0x4a` (`0x4d00c7`): stand / coast.
    fn stand(&mut self) {
        self.set_u(p::MANEUVER, 1);
        let (a, c) = (self.f(p::M3C), self.f(p::M40));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
        // `0x4d00ef`: `0x15b0 := 1`; then the clip, before the base is set.
        wb(&mut self.pl, 0x15b0, 1);
        self.stand_clips();
        self.set_u(p::BASE_STATE, 0x4a);
        // `0x4d0253`: C held pushes `0.05 * M+4` (`0x62e5ac`).
        if self.held(BTN_C) {
            let push = 0.05 * self.f(p::M4);
            self.set_f(p::THRUST, push);
        }
        // `0x4d027b..0x4d02d1`: the board faces the break the right way.
        let x_neg = self.node_rows[2][0] < 0.0;
        let facing = if self.beach.breaks_right {
            x_neg
        } else {
            !x_neg
        };
        if facing && self.can_duck() && self.sy > 0.85 {
            // Chains into the duck dive's handler (LIMITS.md 2.3).
            self.set_u(p::STATE, 0x47);
            return;
        }
        // `0x4d02fb`: J held -> `0x23`, mode 5; chains.
        if self.held(BTN_J) {
            self.set_u(p::STATE, 0x23);
            self.set_u(p::MODE, 5);
            return;
        }
        if rb(&self.pl, p::B1913) == 0 && self.sx == 0.0 {
            self.turn(4, 0.0, 4.5);
            self.done = true;
        } else {
            self.set_u(p::STATE, 0x32);
        }
    }

    /// `0x4d00e3..0x4d024b`, the clip block of `0x4a` (read from the
    /// disassembly; no account covers it). `sy` is `FUN_004c8c80(0xcc)`,
    /// `[0x633900]` is -0.85. Every set has blend 0.3 (`0x3e99999a`).
    ///
    /// - clip not `0xfa` and `sy < -0.85`: clip `0xfa` looped, clip2 `0x54`;
    /// - else the stand clip `FUN_004db360` (looped, clip2 0) when the clip
    ///   is `0xfa` (`sy >= -0.85`), on the first pass (state != base), or
    ///   when the zone changed (`0xdb8 != 0xdb4`, clip not `0xfa`);
    /// - else in zone 9 with marker `0x28` at or below the node: the level
    ///   table's `+0x84` clear: `P+0x68` unless already playing; set: by
    ///   the break flag and the stance, `0x99` unless the clip is `0x6d`,
    ///   or `0x74` unless the clip is `0x90` (the binary compares and plays
    ///   different ids, `0x4d01cf`, `0x4d01ef`); clip2 0.
    fn stand_clips(&mut self) {
        let clip = self.clip();
        let sy = self.sy;
        if clip != 0xfa && sy < STAND_LEAN_BACK {
            self.set_clip(0xfa, STAND_BLEND, true);
            self.set_clip2(0x54);
            return;
        }
        let first = self.state() != self.u(p::BASE_STATE);
        let zone_changed = clip != 0xfa && self.u(p::ZONE_PREV) != self.zone();
        if (clip == 0xfa && sy >= STAND_LEAN_BACK) || first || zone_changed {
            let c = self.stand_clip();
            self.set_clip(c, STAND_BLEND, true);
            self.set_clip2(0);
            return;
        }
        if self.zone() != 9 || !self.marker28_below() {
            return;
        }
        let next = match self.tube_table() {
            None => {
                note("unported:0x4a zone-9 clip (no BEACHDATA column 40)");
                return;
            }
            Some(false) => {
                let c = self.u(0x68) as i32;
                (clip != c).then_some(c as u16)
            }
            Some(true) => {
                let stance = rb(&self.pl, 0x1dc) != 0;
                if self.beach.breaks_right == stance {
                    (clip != 0x6d).then_some(0x99)
                } else {
                    (clip != 0x90).then_some(0x74)
                }
            }
        };
        if let Some(c) = next {
            self.set_clip(c, STAND_BLEND, true);
            self.set_clip2(0);
        }
    }

    /// The level table's `+0x84` (`0x6e9994 + 0x214 level`, BEACHDATA
    /// column 40, read with `%d`) nonzero; `None` without the column.
    pub(super) fn tube_table(&self) -> Option<bool> {
        self.level_int(40).map(|v| v != 0)
    }

    /// The level table's column `col` when it is read with `%d`.
    pub(super) fn level_int(&self, col: usize) -> Option<i32> {
        match self.world.setup?.beach_row.as_ref()?.fields.get(col)? {
            crate::beachdata::Field::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// State `0x32` (`0x4d0f8b`): the re-pick.
    fn repick(&mut self) {
        self.classify();
        self.set_u(p::BASE_STATE, 0x32);
        let next = match self.u(p::CLASS) {
            0 => 0x33,
            1 => 0x2d,
            2 => 0x26,
            5 => 0x31,
            4 => 0x30,
            0xe => 0x2f,
            0xf => 0x27,
            _ => 0x2e,
        };
        if next == 0x2f {
            self.set_u(p::MODE, 5);
        }
        self.set_u(p::STATE, next);
    }

    /// The pick states `0x32` chains into: `0x2d` (class 1, `0x4d1954`),
    /// `0x33` (class 0, `0x4d18cf`), `0x26` (class 2, `0x4d101f`), `0x27`
    /// (class `0xf`, `0x4d1ad3`), `0x30` (class 4, `0x4d11a7`) and `0x31`
    /// (class 5, `0x4d10c4`). Each sets the maneuver and its lean/turn pair
    /// (`M+0x34..`, `P+0x3a0..`), caches the stick and picks a direction by
    /// its bucket; all chain. `0x30` and `0x31` also start the F-turn's or
    /// the rail grab's clip (CARRIED.md 5); `0x2d`, `0x26` and `0x27` start
    /// their turn clip ([`Sim::pick_clip`]); `0x33` starts none. The turns
    /// `0x1c`/`0x3d` themselves call no clip routine (`0x4d3b80..0x4d4081`
    /// and its callees), so the pick's clip is the turn's.
    fn pick(&mut self) {
        let me = self.state();
        self.set_u(p::BASE_STATE, me);
        if self.sx == 0.0 {
            // `0x4d43f0`.
            self.set_u(p::STATE, 0x4a);
            return;
        }
        // (maneuver, lean_max, turn_scale, lean step written, left, right)
        let (man, lm, ts, step, left, right) = match me {
            0x2d => (1, p::M3C, p::M40, true, 0x1c, 0x3d),
            0x33 => (0, p::M34, p::M38, false, 0x1c, 0x3d),
            0x26 => (2, 0x3b0, 0x3b4, true, 0x1c, 0x3d),
            0x27 => (0xf, 0x418, 0x41c, true, 0x1c, 0x3d),
            0x30 => (4, 0x3c0, 0x3c4, false, 0x29, 0x2a),
            _ => (5, 0x3c8, 0x3cc, false, 0x2b, 0x2c),
        };
        self.set_u(p::MANEUVER, man);
        let (a, c) = (self.f(lm), self.f(ts));
        self.set_f(p::LEAN_MAX, a);
        self.set_f(p::TURN_SCALE, c);
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        if step {
            let ls = self.lean_step();
            self.set_u(p::LEAN_STEP, ls as u32);
        }
        let next = if Self::bucket(st) < 0 { left } else { right };
        // The clip calls of `0x30` and `0x31` (CARRIED.md 5): FUN_004ccc70
        // (id, 0.175, looped) and FUN_004ccdf0 (id2), `alt` = `0x190c`.
        // `0x31`: `0x4d1131..0x4d119b`, looped; `0x30`: `0x4d1214..0x4d1296`.
        let alt = self.u(p::CLIP_ALT) as u16;
        let clips = match next {
            0x29 => Some((0x10a_u16.wrapping_add(alt), 0x66_u16.wrapping_add(alt), false)),
            0x2a => Some((0x10b_u16.wrapping_sub(alt), 0x67_u16.wrapping_sub(alt), false)),
            0x2b => Some((0xd_u16.wrapping_sub(alt), 0, true)),
            0x2c => Some((0xc_u16.wrapping_add(alt), 0, true)),
            _ => None,
        };
        if let Some((id, id2, looped)) = clips {
            self.set_clip(id, PICK_BLEND, looped);
            self.set_clip2(id2);
        }
        // The clip calls of `0x2d`, `0x26` and `0x27` (`0x33` has none,
        // `0x4d18cf..0x4d194f`): FUN_004ccc70(id, 0.175, looped) and
        // FUN_004ccdf0(0) on both sides.
        if let Some(id) = self.pick_clip(me) {
            match u16::try_from(id) {
                Ok(c) => {
                    self.set_clip(c, PICK_BLEND, true);
                    self.set_clip2(0);
                }
                Err(_) => note("unported:clip -1 played"),
            }
        }
        self.set_u(p::STATE, next);
    }

    /// The clip id of picks `0x2d` (`0x4d19b9..0x4d1a5e`), `0x26`
    /// (`0x4d109c`) and `0x27` (`0x4d1b50..0x4d1bd2`), from the lean step
    /// `ls` just written, `alt` = `0x190c` and the surfer's clip bases
    /// (`P+0xb4`/`P+0xd8` for `0x2d`, `P+0x6c`/`P+0x90` for `0x27`;
    /// FUN_004cba60). The tube set (`0x8f`/`0x98`) is `0x26`'s always, and
    /// `0x2d`'s/`0x27`'s in zone 9 with the level's tube word (`0x6e9994`)
    /// set and marker `0x28` below the board (FUN_004da5c0); `0x2d` in zone
    /// `0xe` adds `0x12` to its plain set.
    fn pick_clip(&self, me: u32) -> Option<i32> {
        let ls = self.u(p::LEAN_STEP) as i32;
        let a9 = (self.u(p::CLIP_ALT) as i32).wrapping_mul(9);
        let tube = |ls: i32| if ls < 0 { a9 - ls + 0x8f } else { ls - a9 + 0x98 };
        let plain = |lo: usize, hi: usize, k: i32| {
            if ls < 0 {
                a9 + self.u(lo) as i32 - ls + k
            } else {
                self.u(hi) as i32 - a9 + k + ls
            }
        };
        let in_tube = || {
            self.zone() == 9
                && match self.tube_table() {
                    Some(t) => t && self.marker28_below(),
                    None => {
                        note("unported:pick zone-9 clip (no BEACHDATA column 40)");
                        false
                    }
                }
        };
        match me {
            0x26 => Some(tube(ls)),
            0x2d if self.zone() == 0xe => Some(plain(0xb4, 0xd8, 0x11)),
            0x2d if in_tube() => Some(tube(ls)),
            0x2d => Some(plain(0xb4, 0xd8, -1)),
            0x27 if in_tube() => Some(tube(ls)),
            0x27 => Some(plain(0x6c, 0x90, -1)),
            _ => None,
        }
    }

    /// States `0x1c` (`dir` 5, stick left) and `0x3d` (`dir` 4).
    fn turning(&mut self, dir: u32) {
        let me = self.state();
        self.set_u(p::BASE_STATE, me);
        let b = Self::bucket(self.f(p::STEER_CACHED));
        if self.held(BTN_J) {
            // `0x4d3b92` / `0x4d3c94`: -> `0x3e` / `0x1d`, mode 5, and the
            // frame ends with the turn below.
            self.set_u(p::STATE, if me == 0x1c { 0x1d } else { 0x3e });
            self.set_u(p::MODE, 5);
        } else if self.u(p::CLASS) == 2 && !self.held(BTN_G) {
            // `0x4d3bc1` / `0x4d3cc3`: G released after class 2.
            self.set_u(p::CLASS, 0);
            self.set_u(p::STATE, 0x32);
        } else if (me == 0x1c && b >= 0) || (me == 0x3d && b <= 0) {
            self.set_u(p::STATE, 0x32);
        } else if self.lean_step() != self.u(p::LEAN_STEP) as i32 {
            self.set_u(p::STATE, 0x32);
        } else {
            self.classify();
            // `0x6ee590` is 0 in the image; constants `0x669f2c`/`0x669f34`.
            if matches!(self.u(p::CLASS), 0xf | 1) {
                let push = 0.5 * self.f(p::M4);
                self.set_f(p::THRUST, push);
            }
            if self.u(p::CLASS_CHANGED) != 0 {
                self.set_u(p::STATE, 0x32);
            }
        }
        // FUN_004cd8a0, then the turn, whatever the outcome.
        let st = self.clamp_stick();
        self.set_f(p::STEER_CACHED, st);
        self.set_f(p::STEER_ABS, st.abs());
        self.turn(dir, st.abs(), 4.5);
        self.done = true;
    }

    /// `FUN_004aefb0(dir, amount, h, rate_k)`.
    pub(super) fn turn(&mut self, dir: u32, amount: f32, rate_k: f32) {
        if self.wiped() {
            return;
        }
        if self.mode() == 7 {
            // `0x4aefd0..0x4af0a2` (tube.rs).
            self.tube_turn(dir, amount, rate_k);
            return;
        }
        let h = self.h;
        let stored = if self.airborne() { 0.0 } else { amount };
        self.set_f(p::STEER_AMOUNT, stored);
        self.set_f(p::LEAN_RATE, rate_k);
        let old = self.u(p::STEER_MODE);
        if old != dir {
            self.set_f(p::TURNED, 0.0);
            self.set_f(p::TURNED_ABS, 0.0);
        }
        if amount == 0.0 {
            self.set_u(p::STEER_MODE, 0);
            self.set_f(p::TURN_RATE, 0.0);
            return;
        }
        let trick = self.is_trick();
        let v = mul(self.momentum(), 1.0 / self.mass());
        let speed = (v[2] * v[2] + v[0] * v[0] + v[1] * v[1]).sqrt();
        let mut k = if 0.3 * speed <= 1.5 { 1.0f32 } else { 1.5 };
        if trick {
            k = 1.0;
        }
        let man = self.maneuver();
        if matches!(man, 4 | 5) {
            k = 1.35;
        }
        if man == 0x12 {
            note("unported:maneuver-0x12 turn");
            return;
        }
        let e0 = self.f(p::TURN_SCALE);
        let tabs = self.f(p::TURNED).abs();
        let zone = self.zone();
        let mut rate = self.f(p::TURN_RATE);
        let angle;
        if !trick && rate.abs() < 50.0 {
            // The ramp.
            let mut amt = amount;
            if dir == 4 {
                if old == 5 {
                    rate = 0.0;
                }
                amt = -amt;
            } else if old == 4 {
                rate = 0.0;
            }
            rate = if tabs <= 8.2 || rate == 0.0 {
                300.0 * amt * h + rate
            } else {
                rate / rate.abs() * 100.0
            };
            let ke = k * e0;
            let hi = 21.0 * ke;
            if hi < rate {
                rate = hi;
            }
            let lo = ke * -21.0;
            if !(lo <= rate) {
                rate = lo;
            }
            if tabs < 8.2 && matches!(zone, 5 | 0xb | 0xc) {
                rate *= 1.3;
            }
            self.set_f(p::TURN_RATE, rate);
            angle = h * rate * deg();
        } else {
            // The snap.
            rate = 2000.0 * e0 * self.beach.snap * k * amount * 0.016_666_668;
            if tabs > 8.2 && !matches!(man, 4 | 5) && !trick {
                rate = 100.0;
            }
            if dir == 4 {
                rate = -rate;
            }
            self.set_f(p::TURN_RATE, rate);
            let mut a = h * rate;
            if !trick && matches!(zone, 5 | 0xb | 0xc) {
                a *= 1.3;
            }
            angle = deg() * a;
        }
        let r = self.rows();
        let (c, s) = (crate::math::cosf(angle), crate::math::sinf(angle));
        self.set_rows([
            add(mul(r[0], c), mul(r[2], s)),
            r[1],
            sub(mul(r[2], c), mul(r[0], s)),
        ]);
        self.set_u(p::STEER_MODE, dir);
        let ta = angle.abs() + self.f(p::TURNED_ABS);
        self.set_f(p::TURNED_ABS, ta);
        let t = angle + self.f(p::TURNED);
        self.set_f(p::TURNED, t);
    }

    // -----------------------------------------------------------------------
    // The board update, FUN_004b2480
    // -----------------------------------------------------------------------

    fn board_update(&mut self) {
        let h = self.h;
        let r = self.rows();
        let off = turn_by([0.0, 0.0, REQUEST_OFFSET], &r);
        let mut pos = self.pos();
        // zone_prev := zone.
        let z0 = self.zone();
        self.set_u(p::ZONE_PREV, z0);
        // FUN_005c23e0: the break-state copy, from the wave globals.
        let stage = wave_word(&self.world.wave.raw, W_STAGE);
        wb(&mut self.pl, p::BREAK_ACTIVE, u8::from(stage != 0));
        let bmode = wave_word(&self.world.wave.raw, W_MODE);
        self.set_u(p::BREAK_MODE, bmode);
        self.set_u(p::BREAK_STAGE, stage);
        let sk = self.wave_f(W_STAGE_K);
        self.set_f(p::BREAK_STAGE_K, sk);
        if self.u(p::A10) != 0 {
            note("unported:FUN_004ae810");
        }
        // The wiped branch (`0x4b2574`, LIMITS.md section 1 item 3): the
        // wipe timer and the respawn, then the steer_mode dispatch.
        if self.wiped() {
            let wt = h + self.f(p::WIPE_TIMER);
            self.set_f(p::WIPE_TIMER, wt);
            if wt > self.f(p::WIPE_LIMIT) && self.mode() == 3 {
                self.respawn();
            }
        }
        let steer = self.u(p::STEER_MODE);
        if steer == 6 {
            return;
        }
        if steer == 2 && !self.airborne() {
            // FUN_004b50e0 (takeoff.rs).
            self.jump_board();
            return;
        }
        if steer == 8 {
            self.flight();
            return;
        }
        // The respawn above may have moved the body and turned it; the
        // request offset `off` and `pos` are the frame's start values
        // (`0x4b249f`, `0x4b24a4`), the rest is read afresh.
        let r = self.rows();

        // The request block (`0x4b2664`: the body position read afresh).
        let request = add(off, self.pos());
        let request = if request.iter().all(|v| *v > -1.0e30 && *v < 1.0e30) {
            request
        } else {
            [0.0; 3]
        };
        let warm = rb(&self.pl, p::OK) != 0;
        let d1 = if warm {
            let q = rv(&self.pl, p::QUERY_POINT);
            let d = sub(self.pos(), q);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() + 1.0
        } else {
            1.0
        };
        let d2 = if warm { d1 } else { 0.0 };

        // Gravity.
        let m = self.mass();
        let state = self.state();
        let mode = self.mode();
        let mut g = 1.0 * self.beach.gravity;
        if self.airborne() {
            g = 20.0 * 0.72;
        } else if state == 7 {
            g = 0.0;
        } else if mode == 4 {
            g = 5.0;
        }
        let gy = -(g * m);
        let mut force: V = [0.0, gy, 0.0];
        let air_at_entry = self.airborne();
        if rb(&self.pl, AIR_ASSIST) != 0 && air_at_entry {
            // `0x4b289c..0x4b2928` (FLIP.md 4.1): k = 0xd6c / 0xd70^2 (1
            // when 0xd70 <= 0, 0 when k > 1); F.y 0.8, F += 15 k (0,0,1).
            let d70 = self.f(AIR_TIME_EST);
            let mut k = 1.0f32;
            if d70 > 0.0 {
                k = self.f(AIR_CLOCK) / (d70 * d70);
                if k > 1.0 {
                    k = 0.0;
                }
            }
            let k15 = k * ASSIST_PUSH;
            force = [k15 * 0.0, gy * ASSIST_G + k15 * 0.0, k15 * 1.0];
        }

        // `bl`: zone 0xa, or zone 9 with marker 0x28 ahead of the node.
        let bl = z0 == 0xa || (z0 == 9 && !self.marker28_below());
        // The heading and the push.
        let fl = rv(&self.pl, p::FORWARD_LOCAL);
        let c = turn_by(fl, &r);
        wv(&mut self.pl, p::HEADING, c);
        let mut k_push = 1.0f32;
        if mode != 4 && bl {
            k_push = if self.maneuver() == 0xf { 4.5 } else { 3.0 };
        }
        let push = mul(c, k_push * self.f(p::THRUST));
        force = add(force, push);

        // The query.
        let mut height = 1.05f32;
        let mut solved = pos;
        let mut lip = false;
        if matches!(state, 0x58 | 0x12 | 0x25) {
            wb(&mut self.pl, p::OK2, 0);
        } else {
            solved = self.main_query(request, warm, d1, d2, self.pos());
            // `0x182c` and `0x1838` hold the query's normal and the previous
            // one (every recording: `0x182c` equals `0xd60` after the
            // update; LIMITS.md 3.6 reads `0x1838` as a normal).
            let prev = rv(&self.pl, p::SOLVED_COPY);
            wv(&mut self.pl, p::SOLVED_COPY_PREV, prev);
            let n = rv(&self.pl, p::NORMAL);
            wv(&mut self.pl, p::SOLVED_COPY, n);
            if air_at_entry {
                // FUN_004b5d40 (`0x4b2c00`), after the query's surface point.
                pos = self.air_pull(pos);
            }
            height = (off[1] + pos[1]) - solved[1];
            if !self.wiped() && self.state() != 7 {
                lip = self.lip_routine();
                if !lip {
                    if let Some(code) = self.crash_test() {
                        // FUN_004b0520; the board update returns only when
                        // it launched (steer_mode 8, `0x4b2d56`), else it
                        // goes on along the general path, now wiped.
                        if self.crash(code) {
                            // The launch frame keeps the rows: the general
                            // board update FUN_004b2480 calls no settle
                            // (CARRIED.md 1.3).
                            self.node_kept = true;
                            return;
                        }
                    }
                }
            }
        }

        // `0x4b2d95..0x4b2dd9`: the object the airborne rider is over, into
        // list A (limits.rs, LEVEL_BRANCHES.md 6.1).
        self.prop_over();

        // Lift and landing.
        let n = rv(&self.pl, p::NORMAL);
        let u = self.node_rows[1];
        if height < AIR_HEIGHT {
            let lift = (u[2] + u[0]) * 0.0 + u[1] * gy;
            let lift = if lift < 0.0 { -lift } else { lift };
            if n[2] * 0.0 + n[1] * 1.0 + n[0] * 0.0 > 0.0 {
                force = add(force, mul(u, lift));
            }
            if rv(&self.bd, b::VELOCITY)[1] < 0.0 {
                if self.airborne() {
                    self.set_f(p::LEAN_INTEGRAL, 1.0);
                }
                // `0x4b2ef4..0x4b2fdf` (FLIP.md 4.4, LANDING.md 2):
                // turn_rate 0, the landing test, then a clean landing or a
                // crash (`air/landing.rs`). A `FUN_004b19e0` crash that
                // launched returns here (`0x4b2fb6`): airborne kept, no
                // placement and no node mirror.
                if matches!(self.state(), 0xc | 0xb | 0x59 | 1) && self.landing_branch() {
                    self.node_kept = true;
                    return;
                }
                // `0x4b2fee`.
                wb(&mut self.pl, p::AIRBORNE, 0);
                wb(&mut self.pl, AIR_LIP_LAUNCH, 0);
                wb(&mut self.pl, AIR_45D, 0);
            }
        } else {
            wb(&mut self.pl, p::AIRBORNE, 1);
        }
        // The placement point.
        let mut local = self.pos();
        if height < AIR_HEIGHT {
            local = sub(solved, off);
        } else if !matches!(self.state(), 0x58 | 0x59 | 1 | 0x12 | 0x25 | 0xb | 0xc) {
            local = sub(solved, off);
            wb(&mut self.pl, p::AIRBORNE, 0);
        }

        if !self.airborne() {
            force = self.forces(force, local, c, &r, lip);
        }

        // Integrate.
        let state = self.state();
        let mode = self.mode();
        if !self.airborne() && matches!(state, 0x47 | 0x48) {
            let mo = self.duck_momentum(local);
            wv(&mut self.bd, b::MOMENTUM, mo);
        } else if !self.airborne() && state == 0x4e {
            // The `0x47` block, clamp 30 and `vz` 0.2 (tube.rs).
            let mo = self.tube_ground_momentum(local);
            wv(&mut self.bd, b::MOMENTUM, mo);
        } else if mode == 7 {
            // `0x4b3f98..0x4b4094` (tube.rs).
            self.tube_momentum(c);
        } else if state != 7 {
            let mo = add(self.momentum(), mul(force, h));
            wv(&mut self.bd, b::MOMENTUM, mo);
        }

        if self.airborne() && !self.wiped() {
            // `0x4b4d06`: the air clock.
            let t = self.f(AIR_CLOCK) + h;
            self.set_f(AIR_CLOCK, t);
        }

        if !self.airborne() && state != 7 {
            // Project onto the surface, keeping the speed.
            let inv = 1.0 / self.mass();
            let v = mul(self.momentum(), inv);
            let speed = (v[2] * v[2] + v[1] * v[1] + v[0] * v[0]).sqrt();
            let vn = v[2] * n[2] + v[1] * n[1] + v[0] * n[0];
            let t = normalize(sub(v, mul(n, vn)));
            wv(&mut self.bd, b::MOMENTUM, mul(t, speed));

            // The arena clamp (`0x4b4231..0x4b4323`): `FUN_005c2760` gives the
            // grid box inset by 5; a clamp on x (`0x4b42d0`) or z
            // (`0x4b431c`) clears both ok bytes `M+0x98c`/`M+0x98d`.
            let [xlo, xhi, zlo, zhi] = self.box_;
            let (minx, maxx, minz, maxz) = (xlo + 5.0, xhi - 5.0, zlo + 5.0, zhi - 5.0);
            let mut clamped = false;
            if local[0] < minx {
                local[0] = minx;
                clamped = true;
            } else if local[0] > maxx {
                local[0] = maxx;
                clamped = true;
            }
            if local[2] < minz {
                local[2] = minz;
                clamped = true;
            } else if local[2] > maxz {
                local[2] = maxz;
                clamped = true;
            }
            if clamped {
                wb(&mut self.pl, p::OK2, 0);
                wb(&mut self.pl, p::OK, 0);
            }
            if let Some(rn) = self.orientation(local, &r, n) {
                if !matches!(self.state(), 0x57 | 7) && self.zone() != 7 {
                    self.set_rows(rn);
                }
            }
        } else {
            wb(&mut self.pl, p::OK2, 0);
        }
        // State 7: the point's y may not exceed the RK4 y
        // (`0x4b4b2e..0x4b4b4e`, EXTRA.md 1.5 item 6).
        if state == 7 && local[1] > pos[1] {
            local[1] = pos[1];
        }

        // The node mirror (the board node is rebuilt from the body below),
        // the direct position write, then the lean.
        wv(&mut self.bd, b::POSITION, local);
        let lm = self.f(p::LEAN_MAX);
        let amt = self.f(p::STEER_AMOUNT);
        let target = match self.u(p::STEER_MODE) {
            5 => -(amt * lm) * deg(),
            4 => amt * lm * deg(),
            _ => 0.0,
        };
        let lean = self.f(p::LEAN);
        let lean = (target - lean) * self.f(p::LEAN_RATE) * h + lean;
        self.set_f(p::LEAN, lean);
        let air = rb(&self.pl, p::AIRBORNE);
        wb(&mut self.pl, p::AIRBORNE_PREV, air);
    }

    /// `FUN_004b5d40(&pos, h)` (FLIP.md 4.3): with `0x45c` and `0x45e` set
    /// and `0x462` clear, the body's x and z ease at 4/s towards this
    /// frame's surface point `0xdf4`, z offset by -0.5 (0 while the break is
    /// active in mode 4 or 5); written to the body and returned. f32 in the
    /// binary's order.
    fn air_pull(&mut self, pos: V) -> V {
        if rb(&self.pl, AIR_LIP_LAUNCH) == 0
            || rb(&self.pl, AIR_PULL_LINE) == 0
            || rb(&self.pl, AIR_ASSIST) != 0
        {
            return pos;
        }
        let broke = rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5);
        let (ox, oz) = if broke { (0.0, 0.0) } else { (0.0 * PULL_Z, 1.0 * PULL_Z) };
        let sp = rv(&self.pl, p::SURFACE_POINT);
        let h = self.h;
        let b0 = self.pos();
        let dx = b0[0] - (ox + sp[0]);
        let dz = b0[2] - (oz + sp[2]);
        let out = [
            b0[0] - dx * h * PULL_RATE,
            b0[1] - h * 0.0 * PULL_RATE,
            b0[2] - dz * h * PULL_RATE,
        ];
        wv(&mut self.bd, b::POSITION, out);
        out
    }

    /// The main query (`0x4b2b08`), the zone-16 veto and `FUN_005c22b0`, or
    /// the board update's off-grid branch. Returns the solved point.
    pub(super) fn main_query(&mut self, request: V, warm: bool, d1: f32, d2: f32, pos: V) -> V {
        let zone_before = self.zone();
        match self.src {
            Source::Port(setup, g) => {
                let inside = |v: f32, lo: f32, hi: f32| v < hi && v > lo;
                if !(inside(pos[0], setup.xlo, setup.xhi) && inside(pos[2], setup.zlo, setup.zhi)) {
                    // Off the grid: no query.
                    wv(&mut self.pl, p::NORMAL, [0.0, 1.0, 0.0]);
                    wb(&mut self.pl, p::OK, 0);
                    self.set_u(p::ZONE, 2);
                    note("query:off-grid");
                    return [request[0], 0.0, request[2]];
                }
                note("query:port");
                let on_water = !self.airborne() && self.state() != 7;
                let req = Request {
                    point: request,
                    warm,
                    on_water,
                    verify: true,
                    d1,
                    d2,
                    prev: Some(WarmStart::from_record(
                        setup,
                        &read_record(&self.pl, p::RECORD),
                    )),
                    iter_cap: self.iter_cap(),
                };
                let s = surface::solve(setup, &g, &req);
                wb(&mut self.pl, p::OK, u8::from(s.ok));
                wv(&mut self.pl, p::QUERY_POINT, s.point);
                wv(&mut self.pl, p::NORMAL, s.hit.normal);
                wv(&mut self.pl, p::WATER_VELOCITY, s.hit.water_velocity);
                self.set_u(p::ZONE, s.hit.zone);
                if s.on_grid {
                    write_record(&mut self.pl, p::RECORD, &s);
                }
                // The zone-16 veto (0x4b2b46..0x4b2bba).
                let flag71 =
                    self.veto_word() == 0 && self.state() != 0x57 && matches!(self.mode(), 2 | 5);
                if flag71 && s.hit.zone == 16 && self.break_allows_veto() {
                    self.set_u(p::ZONE, zone_before);
                    wb(&mut self.pl, p::TUBE_REFUSED, 1);
                } else if rb(&self.pl, p::TUBE_REFUSED) != 0 {
                    wb(&mut self.pl, p::ZONE_EXIT, 1);
                    wb(&mut self.pl, p::TUBE_REFUSED, 0);
                }
                wv(&mut self.pl, p::SURFACE_POINT, s.hit.surface_point);
                s.point
            }
            Source::Oracle(o) => {
                let op = &o.raw_player;
                let point = rv(op, p::QUERY_POINT); // ORACLE-FED: query_point
                let normal = rv(op, p::NORMAL); // ORACLE-FED: surface_normal
                let wvel = rv(op, p::WATER_VELOCITY); // ORACLE-FED: water_velocity
                let zone = ru(op, p::ZONE); // ORACLE-FED: zone
                let sp = rv(op, p::SURFACE_POINT); // ORACLE-FED: surface_point
                let ok = rb(op, p::OK); // ORACLE-FED: query_ok_flags
                let refused = rb(op, p::TUBE_REFUSED); // ORACLE-FED: tube_refused
                for k in [
                    "query_point",
                    "surface_normal",
                    "water_velocity",
                    "zone",
                    "surface_point",
                    "query_ok_flags",
                    "tube_refused",
                ] {
                    note(&format!("oracle:{k}"));
                }
                wb(&mut self.pl, p::OK, ok);
                wv(&mut self.pl, p::QUERY_POINT, point);
                wv(&mut self.pl, p::NORMAL, normal);
                wv(&mut self.pl, p::WATER_VELOCITY, wvel);
                self.set_u(p::ZONE, zone);
                wv(&mut self.pl, p::SURFACE_POINT, sp);
                if refused == 0 && rb(&self.pl, p::TUBE_REFUSED) != 0 {
                    wb(&mut self.pl, p::ZONE_EXIT, 1);
                }
                wb(&mut self.pl, p::TUBE_REFUSED, refused);
                if ok == 0 && zone == 2 {
                    [request[0], 0.0, request[2]]
                } else {
                    point
                }
            }
        }
    }

    /// The global iteration cap (`0x68455c`) as the query finds it: record
    /// N's `wave2` (see `World::prev_wave`), else record N+1's.
    pub(super) fn iter_cap(&self) -> u32 {
        let prev = self.world.prev_wave.and_then(|w| w.extra.as_deref());
        let extra = match prev {
            Some(e) => Some(e),
            None => {
                note("iter_cap:next-record");
                self.world.wave.extra.as_deref()
            }
        };
        extra.map_or(surface::ITER_CAP_START, |e| ru(e, surface::wave2::ITER_CAP))
    }

    /// The per-player word of the veto (`0x6e9998`), from `wave2`.
    fn veto_word(&self) -> u32 {
        self.world
            .wave
            .extra
            .as_deref()
            .map_or(0, |e| ru(e, surface::wave2::VETO_FLAG))
    }

    /// `FUN_004b23a0` on the break-state copy.
    fn break_allows_veto(&self) -> bool {
        let active = rb(&self.pl, p::BREAK_ACTIVE) != 0;
        let mode = self.u(p::BREAK_MODE);
        let stage = self.u(p::BREAK_STAGE);
        let k = self.f(p::BREAK_STAGE_K);
        if !active || mode <= 1 {
            return true;
        }
        match mode {
            2 | 3 => (stage == 1 && k > 0.3) || matches!(stage, 2 | 3) || (stage == 5 && k < 0.5),
            4 | 5 => (stage == 1 && k > 0.5) || matches!(stage, 2..=4) || (stage == 5 && k < 0.2),
            _ => false,
        }
    }

    /// `FUN_004b1ed0`: the lip routine. True when it acted (the crash test
    /// is then skipped).
    fn lip_routine(&mut self) -> bool {
        if self.airborne()
            || matches!(self.mode(), 4 | 3 | 1)
            || matches!(self.state(), 0xe | 7 | 0x57 | 2)
        {
            return false;
        }
        let zone = self.zone();
        if !matches!(zone, 5 | 0xc | 0) {
            return false;
        }
        let n = rv(&self.pl, p::NORMAL);
        let zn = n[2] * 1.0 + n[1] * 0.0 + n[0] * 0.0;
        let dz = normalize(sub([0.0, 0.0, 1.0], mul(n, zn)));
        let sp = rv(&self.pl, p::SURFACE_POINT);
        let node = self.node_t;
        let dproj = dot(sub(node, sp), dz);
        let cl = dproj > -0.2;
        let dl = zone == 0;
        // `0x6ecee4` is 0 in the image, so `P+0x15d8` is not consulted.
        if !(cl || dl) {
            return false;
        }
        let mut q = sub(sp, node);
        if !(q[2] <= 4.0) {
            return false;
        }
        if dproj > 0.0 && dl {
            // `0x4b2120..0x4b21f8`: in zone 0 the factor is 4 (`0x62e328`,
            // else 1 `0x62e2a8`) times 0.15 (`0x6682fc`); the board node and
            // the body move by `q`, and the scaled `q.z` feeds the momentum.
            note("lip:zone-0 move");
            q = mul(q, 4.0 * 0.15);
            let moved = add(node, q);
            self.node_t = moved;
            wv(&mut self.bd, b::POSITION, moved);
        }
        let mut mo = self.momentum();
        mo[2] = q[2].abs() * -10.0;
        wv(&mut self.bd, b::MOMENTUM, mo);
        if zone == 0 {
            let zp = self.u(p::ZONE_PREV);
            self.set_u(p::ZONE, zp);
        }
        true
    }

    /// `FUN_004b0dd0`: the crash test. `Some(code)` for a crash. Also the
    /// riding-backwards timer and its `0x53` state.
    pub(super) fn crash_test(&mut self) -> Option<u32> {
        let h = self.h;
        let mode = self.mode();
        // `0x6ecfdc` is 0 in the image.
        if mode == 1 {
            return None;
        }
        if self.airborne() {
            return super::objects::test(self);
        }
        let state = self.state();
        let zone = self.zone();
        let case = match zone {
            0 => 0,
            1 => 1,
            2 => 2,
            3 | 5..=0xd => 3,
            4 | 0xe => 4,
            0xf | 0x10 => 5,
            _ => 6,
        };
        match case {
            0 if state != 0x57 => return Some(0xc),
            1 => return Some(self.b1830_code()),
            2 if state != 0x57 => return Some(0),
            5 if state != 0x57 => return Some(8),
            6 => return Some(0),
            3 => {
                // `0x4b0e31`: zones 3, 5..0xd. A respawned rider (`0x55`)
                // whose clock has run out stands up: `0x4a`, mode 2.
                let clock = self.f(p::RESPAWN_CLOCK);
                if state == 0x55 && clock < 0.0 {
                    self.set_state_mode(0x4a, 2);
                }
                self.set_f(p::RESPAWN_CLOCK, clock - h);
            }
            // Zones 4 and 0xe (`0x4b0e71`), and 0, 2, 0xf, 0x10 in `0x57`.
            _ => {}
        }
        // The riding-backwards timer (`0x4b0e71..0x4b1051`, decay
        // `0x4b10bd`/`0x4b1024`). `c` is the heading `M+0xc`; the momentum is
        // not normalised.
        let c = rv(&self.pl, p::HEADING);
        let backwards = matches!(mode, 2 | 5)
            && dot(self.momentum(), c) < BACKWARD_DOT
            && rb(&self.pl, p::B15D8) == 0;
        let x = BACKWARD_SCALE;
        if backwards && dot(rv(&self.pl, p::WATER_VELOCITY), c) > 0.0 {
            let t = h + self.f(p::BACKWARD_TIMER);
            self.set_f(p::BACKWARD_TIMER, t);
            if !(t <= x * BACKWARD_CRASH) {
                return Some(9);
            }
            if !(t <= x * BACKWARD_TURN) {
                // `0x4b0fa0`: the turn-around state.
                self.set_state_mode(0x53, 2);
                // `0x4b0fb3..0x4b1018`: F held with the stick -> `0x30`.
                if self.held(BTN_F) && self.sx != 0.0 {
                    self.set_state_mode(0x30, 2);
                    self.set_f(p::BACKWARD_TIMER, 0.0);
                }
            }
        } else {
            let t = self.f(p::BACKWARD_TIMER) - h;
            if t < 0.0 {
                self.set_f(p::BACKWARD_TIMER, 0.0);
            } else {
                self.set_f(p::BACKWARD_TIMER, t);
                // `0x4b10e4`: out of `0x53` below the threshold.
                if self.state() == 0x53 && t < x * BACKWARD_TURN {
                    self.set_state_mode(0x4a, 2);
                }
            }
        }
        // `0x4b1051..0x4b10a9`: behind marker `0x2f` along `A` (`M+0xa94`),
        // gated on the mode at entry (`ebx`).
        if matches!(mode, 2 | 5) {
            let a = rv(&self.pl, p::AXIS_A);
            if dot(sub(self.pos(), self.markers.behind), a) < 0.0 {
                return Some(0xc);
            }
        }
        // FUN_004ab790: the level objects (objects.rs).
        super::objects::test(self)
    }

    /// `FUN_004b4e50`: the boundary push near the level box (inset 1), with
    /// distances from markers `0x38` and `0x39`.
    fn boundary_push(&self, at: V) -> V {
        let mut out = [0.0f32; 3];
        if self.mode() == 4 {
            return out;
        }
        let (a, c) = (self.markers.box_a, self.markers.box_b);
        let (xmin, xmax) = if c[0] <= a[0] {
            (c[0], a[0])
        } else {
            (a[0], c[0])
        };
        let (zmin, zmax) = if c[2] <= a[2] {
            (c[2], a[2])
        } else {
            (a[2], c[2])
        };
        let [xlo, xhi, zlo, zhi] = self.box_;
        let (bx0, bx1, bz0, bz1) = (xlo + 1.0, xhi - 1.0, zlo + 1.0, zhi - 1.0);
        let d = (xmin - bx0).abs();
        if (at[0] - bx0).abs() < d {
            out[0] += BOUNDARY - d;
        } else {
            let d = (xmax - bx1).abs();
            if (at[0] - bx1).abs() < d {
                out[0] += -(BOUNDARY - d);
            }
        }
        let d = (zmin - bz0).abs();
        if (at[2] - bz0).abs() < d {
            out[2] += BOUNDARY - d;
        } else {
            let d = (zmax - bz1).abs();
            if (at[2] - bz1).abs() < d {
                out[2] += -(BOUNDARY - d);
            }
        }
        out
    }

    /// The grounded force (`0x4b30e4..0x4b3cb0`): adds the remaining terms to
    /// `f0` (gravity, lift and push, the one accumulator at `esp+0x10`) and
    /// scales the whole. The airborne path jumps past it (`0x4b30de`), so
    /// an airborne force is not scaled.
    fn forces(&mut self, f0: V, local: V, c: V, r: &[V; 3], lip: bool) -> V {
        let h = self.h;
        let mode = self.mode();
        let state = self.state();
        let zone = self.zone();
        let mut f = add(f0, self.boundary_push(local));
        let w = rv(&self.pl, p::WATER_VELOCITY);
        let inv = 1.0 / self.mass();
        let v = mul(self.momentum(), inv);
        let mut vr = sub(v, w);
        // The pump's sign.
        let s = if !self.wiped() && !(c[2] * 0.0 + c[1] * 1.0 + c[0] * 0.0 > 0.0) && mode != 4 {
            if self.sy < 0.0 {
                -1.0
            } else if self.sy > 0.0 {
                1.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        // FUN_004c8d20(1) with the `0x1574` bonus (`0x4b3c81`; LEFTOVER.md
        // 6.4), times `0x668328` (1) and the beach's scale.
        let scale = self.stat1() * 1.0 * self.beach.scale;
        if state == 0xf {
            // `0x4b3268 -> 0x4b3c35` (LEFTOVER.md 6.1): f0, the boundary
            // push and `M+0x1c`, the lip clamp, the scale. No keel, drag,
            // pump or forward assist.
            f = add(f, rv(&self.pl, p::EXTRA_FORCE));
            if lip && f[2] > 0.0 {
                f[2] = 0.0;
            }
            return mul(f, scale);
        }
        // `0x4b34b2`/`0x4b34c1` -> `0x4b363e`, path `0x4b386e` (state not
        // 0x11): state 0x57 or zone 7, after the duck dive and mode 4.
        let back = state != 7 && mode != 4 && state != 0x11 && (state == 0x57 || zone == 7);
        // State 0x11 in zone 7 (`0x4b366b..0x4b3869`, LEFTOVER.md 6.3): the
        // same `wa` keel, then projected on `A` (`P+0xe00`), and the drag's
        // velocity is `A (wa . A)`.
        let keel11 = state == 0x11 && zone == 7 && mode != 4;
        let keel = if keel11 {
            let wa = mul(w, WATER_BACK);
            let d = dot(wa, c);
            let kr = mul(sub(wa, mul(c, d)), -self.beach.keel);
            let a = rv(&self.pl, p::AXIS_A);
            vr = mul(a, dot(wa, a));
            mul(a, dot(kr, a))
        } else if back {
            // `wa = 0.6 w` (`0x62e478`) is both the keel's and the drag's
            // velocity (LEFTOVER.md 6.2).
            vr = mul(w, WATER_BACK);
            let d = dot(vr, c);
            mul(sub(vr, mul(c, d)), -self.beach.keel)
        } else {
            // `[0x6ecee8]` is 0 in the image: no along-wave share in mode 4
            // (TAKEOFF.md section 4).
            if mode != 4 {
                vr[0] += w[0] * HALF;
            }
            let d = dot(vr, c);
            mul(sub(vr, mul(c, d)), -self.beach.keel)
        };
        let mut l74 = 1.0f32;
        let mut l60 = 1.0f32;
        let bl = zone == 0xa || (zone == 9 && !self.marker28_below());
        if state == 7 {
            // The duck dive (`0x4b3297`/`0x4b3328`, before the mode-4 test;
            // EXTRA.md 1.5 item 4): `mom += 4 h f`, its part along `f` capped
            // at 4; no keel, no drag. The force is not integrated.
            use super::takeoff::{DUCK_CAP, DUCK_PUSH};
            let fl = rv(&self.pl, p::FORWARD_LOCAL);
            let mut mo = add(self.momentum(), mul(fl, DUCK_PUSH * h));
            let d = dot(mo, fl);
            if d > DUCK_CAP {
                mo = add(mo, mul(fl, DUCK_CAP - d));
            }
            wv(&mut self.bd, b::MOMENTUM, mo);
            l74 = 0.0;
            l60 = 0.0;
        } else if mode == 4 {
            // `0x668310`, `0x668314`: 5, doubled when `bl` (TAKEOFF.md 4).
            let k = if bl { 10.0 } else { 5.0 };
            l74 = k;
            l60 = k;
        } else if back {
            // `0x4b3900..0x4b39c3`: gravity off node2's up `u`; when it
            // points along +z the force loses twice that part.
            let gy = -(1.0 * self.beach.gravity * self.mass());
            let u = self.node_rows[1];
            let q = u[1] * gy;
            let gp = [0.0 - u[0] * q, gy - u[1] * q, 0.0 - u[2] * q];
            if gp[2] > 0.0 {
                f = sub(f, mul(gp, 2.0));
            }
            // `0x4b39c7`: the body's mom.z := min(mom.z, 0).
            let mut mo = self.momentum();
            if mo[2] > 0.0 {
                mo[2] = 0.0;
                wv(&mut self.bd, b::MOMENTUM, mo);
            }
        } else if keel11 {
            // `0x4b374f..0x4b3869`: `g'` as above, taken off once when it
            // points along +z; then the body's momentum is projected on `A`
            // whatever the test gave. `l74 = l60 = 1`.
            let gy = -(1.0 * self.beach.gravity * self.mass());
            let u = self.node_rows[1];
            let q = u[1] * gy;
            let gp = [0.0 - u[0] * q, gy - u[1] * q, 0.0 - u[2] * q];
            if gp[2] > 0.0 {
                f = sub(f, gp);
            }
            let a = rv(&self.pl, p::AXIS_A);
            let mo = self.momentum();
            wv(&mut self.bd, b::MOMENTUM, mul(a, dot(mo, a)));
        } else if bl {
            l74 = 0.22;
            l60 = 0.22;
        } else if matches!(self.maneuver(), 4 | 5) {
            l74 = 0.22;
        } else if rb(&self.pl, p::BREAK_ACTIVE) != 0 && matches!(self.u(p::BREAK_MODE), 4 | 5) {
        } else {
            // The marker ramp.
            let a = rv(&self.pl, p::AXIS_A);
            let m1 = self.markers.ramp_from;
            let delta = sub(self.markers.ramp_to, m1);
            let ra = dot(sub(self.pos(), m1), a);
            if ra > 0.0 {
                l60 = ra / dot(delta, a) * RAMP_SLOPE + 1.0;
            }
        }
        let cd = if h > 0.0 {
            1.0 / (self.beach.drag * h)
        } else {
            1.0
        } * CLAMP_FACTOR;
        let ck = if h > 0.0 {
            1.0 / (self.beach.keel * h)
        } else {
            1.0
        } * CLAMP_FACTOR;
        if l60 > cd {
            l60 = cd;
        }
        if l74 > ck {
            l74 = ck;
        }
        f = add(f, mul(keel, l74));
        f = add(f, mul(mul(vr, l60), -self.beach.drag));
        f = add(f, mul(c, -(s * self.beach.pump)));
        // Forward assist.
        if matches!(zone, 4 | 0xe) && matches!(mode, 2 | 5) {
            f = add(f, [0.0, 0.0, ASSIST]);
        } else if r[1][2] * 0.0 + r[1][1] * 1.0 + r[1][0] * 0.0 > UPRIGHT && mode != 4 {
            f = add(f, [0.0, 0.0, 1.0]);
        }
        if self.maneuver() == 7 {
            // `0x4b3bef..0x4b3c33` (RIDER_STEP.md 3, item 9a): the snap
            // (`0x14`/`0x35`) has no x force, no forward force, and the
            // body's forward momentum is cut to at most 0.
            f[0] = 0.0;
            let mut mo = self.momentum();
            if 0.0 < mo[2] {
                mo[2] = 0.0;
                wv(&mut self.bd, b::MOMENTUM, mo);
            }
            if 0.0 < f[2] {
                f[2] = 0.0;
            }
        }
        f = add(f, rv(&self.pl, p::EXTRA_FORCE));
        // `0x4b3c40`: after the lip routine acted, no forward force.
        if lip && f[2] > 0.0 {
            f[2] = 0.0;
        }
        mul(f, scale)
    }

    /// `FUN_004c8d20(1)`: the stat `0x19f8`, with the `0x1574` bonus
    /// `(1 - 0.85) 0.1` (`0x669f58`, `0x669f60`; as `air/flight.rs` `stat`).
    /// The cheat flags `0x6e28b7..0x6e28bd` are taken clear (play: clear).
    fn stat1(&self) -> f32 {
        let v = self.f(p::STAT);
        if rb(&self.pl, B1574) != 0 {
            return v + (1.0 - STAT1_K) * STAT_BONUS;
        }
        v
    }

    /// The orientation rebuild (`0x4b4323..0x4b4b18`): the lean integral,
    /// the second query and the basis. Returns the rows `[X, Y, F]`.
    fn orientation(&mut self, local: V, r: &[V; 3], n: V) -> Option<[V; 3]> {
        let h = self.h;
        let req2 = add(turn_by([0.0, 0.0, REQUEST2_OFFSET], r), local);
        // The lean integral.
        let a = self.f(p::STEER_AMOUNT) * self.f(p::LEAN_MAX) * deg();
        let kk = if h != 0.0 { LEAN_TAU / h } else { 1.0 };
        let li = (kk * self.f(p::LEAN_INTEGRAL) + a) / kk;
        self.set_f(p::LEAN_INTEGRAL, li);
        let mut t = if li != 0.0 {
            self.f(p::LEAN).abs() / li
        } else {
            li
        };
        if t < HALF {
            t = HALF;
        }
        let up = add(mul(n, t), mul([0.0, 1.0, 0.0], 1.0 - t));
        // The second query (0x4b4595): warm on M+0x98c.
        let s2 = match self.src {
            Source::Port(setup, g) => {
                let warm = rb(&self.pl, p::OK2) != 0;
                let d1 = if warm {
                    let q = rv(&self.pl, p::QUERY2_POINT);
                    let d = sub(self.pos(), q);
                    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() + 1.0
                } else {
                    1.0
                };
                let req = Request {
                    point: req2,
                    warm,
                    on_water: true,
                    verify: true,
                    d1,
                    d2: if warm { d1 } else { 0.0 },
                    prev: Some(WarmStart::from_record(
                        setup,
                        &read_record(&self.pl, p::RECORD2),
                    )),
                    iter_cap: self.iter_cap(),
                };
                let s = surface::solve(setup, &g, &req);
                wb(&mut self.pl, p::OK2, u8::from(s.ok));
                wv(&mut self.pl, p::QUERY2_POINT, s.point);
                if s.on_grid {
                    write_record(&mut self.pl, p::RECORD2, &s);
                }
                s.point
            }
            Source::Oracle(o) => {
                let s2 = rv(&o.raw_player, p::QUERY2_POINT); // ORACLE-FED: query2_point
                let ok2 = rb(&o.raw_player, p::OK2); // ORACLE-FED: query_ok_flags
                note("oracle:query2_point");
                note("oracle:query_ok_flags");
                wb(&mut self.pl, p::OK2, ok2);
                wv(&mut self.pl, p::QUERY2_POINT, s2);
                s2
            }
        };
        let mut fwd = normalize(sub(s2, local));
        if rb(&self.pl, p::AIRBORNE_PREV) != 0 {
            self.set_u(p::FALLBACK, 0);
        }
        let ctr = self.u(p::FALLBACK) as i32;
        let r2 = r[2];
        let fallback = normalize(sub(add(local, turn_by([0.0, 0.0, 1.0], r)), local));
        if ctr >= 0
            && dot(fwd, r2) < FALLBACK_DOT
            && r2[1] < 0.0
            && fwd[2] > 0.0
            && self.zone() != 7
        {
            fwd = fallback;
            wb(&mut self.pl, p::OK2, 0);
            note("orientation:fallback");
        }
        if dot(fwd, n).abs() > FALLBACK_NORMAL {
            fwd = fallback;
            wb(&mut self.pl, p::OK2, 0);
            note("orientation:fallback");
        }
        if ctr >= 0 {
            let c = ctr + 1;
            self.set_u(
                p::FALLBACK,
                if c > FALLBACK_FRAMES {
                    u32::MAX
                } else {
                    c as u32
                },
            );
        }
        let x = normalize(cross(up, fwd));
        let y = cross(fwd, x);
        Some([x, y, fwd])
    }

    /// Package the frame's result.
    fn finish(mut self, now: &RiderState) -> RiderState {
        let (pos, rot) = if self.node_kept {
            // The board update returned before the node mirror (a launch),
            // or the pelvis point left the node alone (phase 1).
            (now.pos, now.rot)
        } else if let Some(n) = self.rider_node {
            n
        } else if self.pelvis_ran {
            // The pelvis point is the rider node's translation; its rows
            // come from the orientation settle FUN_004d5bc0.
            (
                rv(&self.pl, super::limits::q::PELVIS_POINT),
                self.rider_rot.unwrap_or(now.rot),
            )
        } else {
            self.node_from_body();
            if self.jump_node {
                self.node_t = self.pos();
            }
            let br = self.node_rows;
            let t = rider_node_t(self.node_t, br[1]);
            (t, [mul(br[2], -1.0), br[1], br[0]])
        };
        RiderState {
            pos,
            rot,
            momentum: self.momentum(),
            mass: self.mass(),
            state: self.state(),
            airborne: self.airborne(),
            body_pos: self.pos(),
            velocity: rv(&self.bd, b::VELOCITY),
            step_h: rf(&self.bd, b::STEP),
            raw_player: std::mem::take(&mut self.pl),
            raw_body: std::mem::take(&mut self.bd),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::engine::state::{Inputs, WaveGlobals};
    use crate::engine::step::{World, step};
    use std::path::PathBuf;

    fn install() -> Option<PathBuf> {
        crate::engine::testdata::game()
    }

    /// One of RIDER_STEP.md's worked examples (fm_ride.snap, Sebastian wave
    /// 0): the record-N fields the step reads, the record-N+1 query outputs
    /// (ORACLE-FED, the recording has no `wave2`) and the recorded results.
    struct Example {
        frame: u32,
        state: u32,
        stick_x: f32,
        h: f32,
        pos: V,
        rows: [V; 3],
        momentum: V,
        lean: f32,
        lean_integral: f32,
        steer_mode: u32,
        turn_rate: f32,
        turned: f32,
        zone: u32,
        /// `0x15c8` and `0x15c4`, the cached stick and lean step.
        steer_cached: f32,
        lean_step: i32,
        wave: [u32; 13],
        // Oracle-fed.
        solved: V,
        normal: V,
        water: V,
        surface_point: V,
        query2: V,
        // Recorded in N+1: the body position, momentum, the rider node's
        // rows (the `node` region) and the lean.
        next_pos: V,
        next_momentum: V,
        next_rot: [V; 3],
        next_lean: f32,
    }

    /// Record N's player and body regions from the example's fields. Every
    /// example shares `M+0x34..0x40 = (45, 4, 52, 6)`, class 1, maneuver 1,
    /// mode 2, `lean_max`/`turn_scale` 52/6, `M+4 = 17`, `stat = 0.93`, `A`,
    /// and the forward axis `(0, 0, 1)`.
    fn regions(e: &Example) -> RiderState {
        let mut pl = vec![0u8; 0x2000];
        let mut bd = vec![0u8; 0x100];
        wu(&mut pl, p::STATE, e.state);
        wu(&mut pl, p::MODE, 2);
        wu(&mut pl, p::CLASS, 1);
        wu(&mut pl, p::MANEUVER, 1);
        wf(&mut pl, p::M34, 45.0);
        wf(&mut pl, p::M38, 4.0);
        wf(&mut pl, p::M3C, 52.0);
        wf(&mut pl, p::M40, 6.0);
        wf(&mut pl, p::LEAN_MAX, 52.0);
        wf(&mut pl, p::TURN_SCALE, 6.0);
        wf(&mut pl, p::M4, 17.0);
        wf(&mut pl, p::STAT, 0.93);
        wv(&mut pl, p::AXIS_A, [-0.9991229, 0.0, 0.0418733]);
        wv(&mut pl, p::FORWARD_LOCAL, [0.0, 0.0, 1.0]);
        wf(&mut pl, p::LEAN, e.lean);
        wf(&mut pl, p::LEAN_INTEGRAL, e.lean_integral);
        wu(&mut pl, p::STEER_MODE, e.steer_mode);
        wf(&mut pl, p::TURN_RATE, e.turn_rate);
        wf(&mut pl, p::TURNED, e.turned);
        wu(&mut pl, p::ZONE, e.zone);
        wf(&mut pl, p::STEER_CACHED, e.steer_cached);
        wu(&mut pl, p::LEAN_STEP, e.lean_step as u32);
        wf(&mut bd, b::MASS, 1.0);
        wv(&mut bd, b::POSITION, e.pos);
        for (i, r) in e.rows.iter().enumerate() {
            wv(&mut bd, b::ORIENTATION + 16 * i, *r);
        }
        wv(&mut bd, b::MOMENTUM, e.momentum);
        RiderState {
            pos: [0.0; 3],
            rot: [[0.0; 3]; 3],
            momentum: e.momentum,
            mass: 1.0,
            state: e.state,
            airborne: false,
            body_pos: e.pos,
            velocity: [0.0; 3],
            step_h: 0.0,
            raw_player: pl,
            raw_body: bd,
        }
    }

    /// Record N+1's query outputs, the only fields read from the oracle.
    fn oracle(e: &Example) -> RiderState {
        let mut r = regions(e);
        let pl = &mut r.raw_player;
        pl.iter_mut().for_each(|b| *b = 0);
        wb(pl, p::OK2, 1);
        wb(pl, p::OK, 1);
        wv(pl, p::QUERY_POINT, e.solved);
        wv(pl, p::QUERY2_POINT, e.query2);
        wv(pl, p::WATER_VELOCITY, e.water);
        wv(pl, p::NORMAL, e.normal);
        wu(pl, p::ZONE, e.zone);
        wv(pl, p::SURFACE_POINT, e.surface_point);
        r
    }

    fn wave(words: &[u32; 13]) -> WaveGlobals {
        let raw: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        WaveGlobals {
            clock: f32::from_bits(words[0]),
            phase: 0.0,
            rate: 0.0,
            stage: words[9],
            break_right: words[12] != 0,
            raw,
            extra: None,
        }
    }

    fn close(a: V, b: V, tol: f32) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
    }

    /// RIDER_STEP.md's worked examples with full inputs: coast 51264, snap
    /// turn 51529, drag ramp 50950, lip write 51574. That is four; the
    /// document has no other example with every input listed. The fields
    /// the document does not list (the shared constants above, the cached
    /// stick and lean step, the wave words, the surface point) were read
    /// from the same records.
    #[test]
    fn worked_examples_step() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let setup = WaveSetup::load(&dir, "SEBASTIAN", 0).unwrap();
        let examples = [
            Example {
                frame: 51264,
                state: 0x4a,
                stick_x: 0.0,
                h: 0.019257817,
                pos: [13.520279, 0.8546557, 6.7062664],
                rows: [
                    [-0.16956627, 0.40693164, 0.89758235],
                    [-0.11623007, 0.89615756, -0.42824325],
                    [-0.9786408, -0.17694165, -0.10466041],
                ],
                momentum: [-10.590218, -1.2311434, -1.078708],
                lean: -0.27142343,
                lean_integral: 14.417536,
                steer_mode: 0,
                turn_rate: 0.0,
                turned: 0.0,
                zone: 0xb,
                steer_cached: -1.0,
                lean_step: -4,
                wave: [
                    0x4122aabc, 1, 0x3bab0312, 0xc4adfe02, 0xc4d02e23, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 0, 0x3e822230, 0, 1,
                ],
                solved: [13.120606, 0.7889613, 6.6718693],
                normal: [0.0, 0.67007, -0.742298],
                water: [5.5000005, 3.3589022, 3.03207],
                surface_point: [13.120606, 2.4109426, 7.6385946],
                query2: [12.827014, 0.73685175, 6.6394534],
                next_pos: [13.3163347, 0.8243496, 6.6928015],
                next_momentum: [-10.6416864, -1.3401608, -1.2097588],
                next_rot: [
                    [0.97876537, 0.17501791, 0.10670959],
                    [-0.06973338, 0.7738195, -0.6295558],
                    [-0.1927575, 0.6087463, 0.7695923],
                ],
                next_lean: -0.2479018,
            },
            Example {
                frame: 51529,
                state: 0x3d,
                stick_x: 1.0,
                h: 0.022524275,
                pos: [27.59228, -0.35724473, 0.550733],
                rows: [
                    [0.29168436, -0.021782074, 0.95626664],
                    [7.1123708e-5, 0.99974126, 0.022750655],
                    [-0.95651466, -0.0065679965, 0.29161042],
                ],
                momentum: [-6.794183, -0.24557136, 5.3876867],
                lean: 0.90300745,
                lean_integral: 21.524197,
                steer_mode: 4,
                turn_rate: -180.00003,
                turned: -3.1762738,
                zone: 0xe,
                steer_cached: 1.0,
                lean_step: 9,
                wave: [
                    0x41695520, 1, 0x3c1e9936, 0xc4b10769, 0xc4d2f126, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 0, 0x3ebaaa80, 0, 1,
                ],
                solved: [27.252546, -0.36308235, 0.7438427],
                normal: [0.0, 0.9990211, 0.04423488],
                water: [5.5000005, -0.19831516, 4.478843],
                surface_point: [27.252546, 2.6713276, 6.856702],
                query2: [26.972496, -0.365834, 0.8513762],
                next_pos: [27.4392452, -0.361464, 0.6721444],
                next_momentum: [-6.6751833, -0.2720532, 6.1441751],
                next_rot: [
                    [0.93350226, 0.008739993, -0.35846505],
                    [0.2811833, 0.6025109, 0.7469381],
                    [0.22250733, -0.7980628, 0.5599878],
                ],
                next_lean: 0.9034700,
            },
            Example {
                frame: 50950,
                state: 0x4a,
                stick_x: 0.0,
                h: 0.019736575,
                pos: [3.3232586, 0.5426604, 6.3488688],
                rows: [
                    [-0.3000875, 0.2862486, 0.90995],
                    [-0.09055647, 0.9410577, -0.32589847],
                    [-0.9496036, -0.18019995, -0.256478],
                ],
                momentum: [-12.184253, 0.33293605, 0.476815],
                lean: 0.16622132,
                lean_integral: 4.355638,
                steer_mode: 0,
                turn_rate: 0.0,
                turned: 0.0,
                zone: 0xb,
                steer_cached: 0.0,
                lean_step: 5,
                wave: [
                    0x409dddf1, 0, 0x3f7c964e, 0xc4aa64e9, 0xc4cce83c, 0xc0ae8252, 0xbf1131d2,
                    0x447a0000, 0, 0, 0x3dfc964e, 0, 1,
                ],
                solved: [2.8928626, 0.516315, 6.304794],
                normal: [0.0, 0.8187478, -0.5741533],
                water: [5.4534082, 2.5760171, 3.6734424],
                surface_point: [2.8928626, 1.6463869, 7.683069],
                query2: [2.6079814, 0.4597129, 6.2295485],
                next_pos: [3.0827832, 0.5523551, 6.3560896],
                next_momentum: [-12.1905918, 0.2300047, 0.3279887],
                next_rot: [
                    [0.9495429, 0.18527246, 0.25306612],
                    [-0.13986605, 0.9723401, -0.1870619],
                    [-0.28072375, 0.14222795, 0.949192],
                ],
                next_lean: 0.1514584,
            },
            Example {
                frame: 51574,
                state: 0x1c,
                stick_x: -1.0,
                h: 0.019907523,
                pos: [23.963718, 2.6563342, 6.5591702],
                rows: [
                    [0.3231348, 0.5865958, 0.7426233],
                    [0.2066701, 0.7220385, -0.6602635],
                    [-0.9235103, 0.3668321, 0.11208397],
                ],
                momentum: [-1.2093881, 1.6370406, 0.38969043],
                lean: -0.36480373,
                lean_integral: 22.541525,
                steer_mode: 5,
                turn_rate: 48.37424,
                turned: 0.036843695,
                zone: 5,
                steer_cached: -1.0,
                lean_step: -4,
                wave: [
                    0x41755514, 1, 0x3c2b02ab, 0xc4b18b6c, 0xc4d36935, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 0, 0x3ec44410, 0, 1,
                ],
                solved: [23.753408, 2.7605553, 6.580882],
                normal: [0.0, 0.23577538, -0.9718076],
                water: [5.5000005, 3.0774336, 0.74653965],
                surface_point: [23.753408, 2.7345374, 6.574543],
                query2: [23.47406, 2.8528602, 6.627196],
                next_pos: [23.939642, 2.6900907, 6.5621176],
                next_momentum: [-1.3867848, 1.2783644, 0.3101507],
                next_rot: [
                    [0.93586314, -0.32718205, -0.1308134],
                    [0.029000804, 0.4415061, -0.8967895],
                    [0.3511683, 0.8354785, 0.4226778],
                ],
                next_lean: -0.41342694,
            },
        ];
        for e in &examples {
            let now = regions(e);
            let orc = oracle(e);
            let wave = wave(&e.wave);
            let w = World {
                setup: Some(&setup),
                wave: &wave,
                oracle: Some(&orc),
                prev_buttons: 0,
                prev_wave: None,
                timers: None,
            };
            let inputs = Inputs {
                stick_x: e.stick_x,
                stick_y: 0.0,
                buttons: 0,
            };
            let next = step(&now, &inputs, e.h, &w);
            let f = e.frame;
            assert_eq!(next.state, e.state, "{f}: state");
            assert!(
                close(next.body_pos, e.next_pos, 1e-4),
                "{f}: pos {:?}",
                next.body_pos
            );
            assert!(
                close(next.momentum, e.next_momentum, 1e-4),
                "{f}: momentum {:?}",
                next.momentum
            );
            for i in 0..3 {
                assert!(
                    close(next.rot[i], e.next_rot[i], 1e-4),
                    "{f}: rot {i} {:?}",
                    next.rot[i]
                );
            }
            let lean = rf(&next.raw_player, p::LEAN);
            assert!((lean - e.next_lean).abs() < 1e-4, "{f}: lean {lean}");
        }
    }

    /// States this port does not step come back unchanged, with a full
    /// world as well as without one.
    #[test]
    fn unported_states_are_identity() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let setup = WaveSetup::load(&dir, "SEBASTIAN", 0).unwrap();
        let wave = wave(&[0x41755514, 1, 0, 0, 0, 0, 0, 0x447a0000, 0, 0, 0, 0, 1]);
        for state in [0x49, 0x50] {
            assert!(!crate::engine::step::ported(state), "{state:#x} is ported");
            let mut now = crate::engine::state::tests::sample_frame().rider;
            now.state = state;
            wu(&mut now.raw_player, p::STATE, state);
            let orc = now.clone();
            let w = World {
                setup: Some(&setup),
                wave: &wave,
                oracle: Some(&orc),
                prev_buttons: 0,
                prev_wave: None,
                timers: None,
            };
            let inputs = Inputs {
                stick_x: -1.0,
                stick_y: -1.0,
                buttons: 0xff,
            };
            assert_eq!(step(&now, &inputs, 1.0 / 60.0, &w), now, "state {state:#x}");
        }
    }

    /// The marker points rebuilt from the `.WAVE` grid (`FUN_005bcda0`'s
    /// arithmetic) match the ones the game wrote, in every recorded wave of
    /// the `wave2` corpus that is present.
    #[test]
    fn markers_match_the_recorded_ones() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let snap = crate::engine::testdata::snap_dir().join("query_sebastian_1.snap");
        let Ok((header, records)) = crate::snapshot::open(&snap) else {
            crate::engine::testdata::skip("no query recording");
            return;
        };
        let mut checked = 0;
        let mut seen = std::collections::BTreeSet::new();
        for r in records {
            let Some(f) = crate::engine::frame_from(&header, &r) else {
                continue;
            };
            let Some(extra) = &f.wave.extra else { continue };
            let rw = u32::from_le_bytes(f.wave.raw[32..36].try_into().unwrap());
            let flip = wave_word(&f.wave.raw, W_FLIP) & 0xff != 0;
            if !seen.insert((rw, flip)) {
                continue;
            }
            let setup = WaveSetup::load(&dir, &header.beach.to_ascii_uppercase(), rw).unwrap();
            for (idx, c, row) in Markers::records() {
                let got = setup.marker_point(c, row, flip);
                let rec = surface::wave2::MARKERS + 32 * idx;
                // A record is the column and row, then the point.
                assert_eq!(
                    (rf(extra, rec), rf(extra, rec + 4)),
                    (c, row),
                    "marker {idx:#x} params"
                );
                let want = rv(extra, rec + 8);
                assert!(
                    close(got, want, 1e-3),
                    "wave {rw} flip {flip} marker {idx:#x}: {got:?} vs {want:?}"
                );
            }
            checked += 1;
        }
        assert!(checked > 0);
    }

    #[test]
    fn oracle_fed_reads_are_listed() {
        let src = include_str!("ride.rs");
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
        assert_eq!(&all[..ORACLE_READS.len()], ORACLE_READS);
    }
}
