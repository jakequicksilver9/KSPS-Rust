//! The tube family: mode 7, states `0x4c`, `0x4e` and `0x4f`, as
//! `tools/compare/TUBE.md` reads them out of `kspsOLD.exe`.
//!
//! The driver `FUN_004d6f30` dispatches mode 7 to `FUN_004da5f0`
//! ([`Sim::tube_pass`]) by mode, so the three states are in [`FAMILY`]'s
//! `by_mode` and the chain switch never dispatches them (`ride.rs`'s state
//! machine calls the pass). The entry `FUN_004da400` ([`Sim::tube_entry`])
//! is shared by the `0x47` and `0x48` arms (TUBE.md 2.1). The board
//! update's two mode-7 momentum paths ([`Sim::tube_momentum`],
//! [`Sim::tube_ground_momentum`]) and the mode-7 turn ([`Sim::tube_turn`])
//! are called from `ride.rs`.
//!
//! The driver loop runs three times: the entry frame runs one tube pass
//! after the `0x47` arm; a crash leaves the done byte clear, so the mode-3
//! handler runs in the same frame; the clean exit (`FUN_004da520`) leaves
//! it clear too, so the mode-2 handler runs `0x4a` in the same frame.
//!
//! Reads outside record N ([`ORACLE_READS`], each counted `oracle:<name>`
//! and marked in code), with their play-time rules (TUBE.md 8):
//! - `tube_depth`: the depth `d` along the break segment (`FUN_004d9ad0`
//!   on the run-time table `0x90cd2c`, not recorded), recovered from record
//!   N+1's sound filter, `d = T3 * (P+0x19c0(N+1) + P+0x19b8(N))` (the entry
//!   pass sees the filter just reset, so `P+0x19b8` is 0 there). Play: the
//!   routine on the break-segment table the duck dive builds
//!   (`duck::step_table`; [`Sim::tube_table_depth`]), which gives the
//!   recorded `d` on all 222 tube pairs of the three `wave2` files (within
//!   1e-3; on files without `wave2` the rebuilt columns are off by ~1e-3).
//!   Replay counts `tube:table depth agrees/differs` against the oracle.
//! - `tube_balance_sign`: the sign of the balance's first kick, drawn from
//!   the rider generator `*(0x6ed9b8)` (not recorded): record N+1's
//!   `P+0x10` sign. Play: the generator itself, `x := x*0x41c64e6d +
//!   0x3039`, on the word a session holds ([`hold_generator`], seeded
//!   with the session's seed); with none held, a positive kick.
//! The `0x4e` ground block's ratio follows from `d` (the routine at the
//! same x on the same table), so it adds no read.
//!
//! The score calls (`FUN_004f4300`, `FUN_004f4570`, `FUN_004f3fc0`,
//! `FUN_004f53c0`) go to the score object (`points.rs`). Left out (sound,
//! hints): `FUN_00459c10/9d00/9bd0/9b90`,
//! `FUN_00447100`, `FUN_0059b810`; the sound filter's output `P+0x19b8`
//! (its state words are written; nothing in the rider reads the output);
//! `FUN_005b4460` for trick `0x4d` (effects only, TUBE.md 13.4). `[[0x71bff4]+0xa0]` is 1 (free surf), so the balance gains are
//! `(0.6, 0.007)`.

use std::cell::Cell;

use super::limits::{Fallback, acos_table};
use super::ride::{BTN_F, BTN_G, BTN_J, Sim, V, b, mul, note, p, rb, rf, rv, wb, wf, wv};
use super::step::{Family, Handler};
use super::trick::o as tr;

#[cfg(test)]
mod tests;

/// The states this module steps: mode 7's.
pub const STATES: [u32; 3] = [0x4c, 0x4e, 0x4f];

/// This module's row of the state-family table ([`super::step::FAMILIES`]).
/// The driver dispatches mode 7 by mode: no state of the family is in the
/// chain switch.
pub const FAMILY: Family = Family {
    name: "tube",
    states: &STATES,
    by_mode: &STATES,
    chain_only: &[],
    oracle_reads: ORACLE_READS,
    chain,
};

/// None of [`STATES`] is dispatched by state.
fn chain(_state: u32) -> Option<Handler> {
    None
}

/// Every field read from record N+1 instead of computed in this module.
/// Each read is marked with an `ORACLE-FED:` comment naming one of these.
pub const ORACLE_READS: &[&str] = &["tube_depth", "tube_balance_sign"];

thread_local! {
    /// The rider generator's word `*(0x6ed9b8)` for play (no recording),
    /// held per step like the duck dive's ratio.
    static GENERATOR: Cell<Option<u32>> = const { Cell::new(None) };
    /// Whether the balance tests may crash the rider (`0x4da97c..`). On by
    /// default, as in the game; a session turns it off for play without the
    /// balance meter ([`hold_balance_falls`]).
    static BALANCE_FALLS: Cell<bool> = const { Cell::new(true) };
}

/// Sets whether the next steps on this thread may crash the rider on the
/// tube balance (`|b| > 1`). The game always does; play without a balance
/// meter on screen turns it off (owner's call, 2026-12-11). Other tube
/// crashes (the normal-y tests) are unaffected.
pub fn hold_balance_falls(on: bool) {
    BALANCE_FALLS.with(|c| c.set(on));
}

/// Sets the play-time rider generator word (`*(0x6ed9b8)`) the next step
/// draws from (`None`: not held). A session holds it per session and reads
/// it back with [`take_generator`], as it does `limits::hold_duck_ratio`.
pub fn hold_generator(x: Option<u32>) {
    GENERATOR.with(|c| c.set(x));
}

/// The generator word after the last step on this thread (`None` when none
/// was held), then reset.
pub fn take_generator() -> Option<u32> {
    GENERATOR.with(|c| c.take())
}

/// Player-object offsets of the tube words (TUBE.md 2.2, 3.1).
pub(super) mod w {
    /// The balance object at `P+0x10`: value, rate, clock, period, the
    /// channel byte and the player index.
    pub const BAL_VALUE: usize = 0x10;
    pub const BAL_RATE: usize = 0x14;
    pub const BAL_CLOCK: usize = 0x18;
    pub const BAL_PERIOD: usize = 0x1c;
    pub const BAL_CHANNEL: usize = 0x20;
    pub const BAL_PLAYER: usize = 0x24;
    pub const STANCE: usize = 0x1dc;
    /// `0x1824`: the one-frame event flag.
    pub const EVENT_FLAG: usize = 0x1824;
    pub const B15B0: usize = 0x15b0;
    pub const PLAYER: usize = 0x1594;
    pub const CURRENT: usize = 0x1814;
    /// The tube trick request: id, clip, the second clip.
    pub const REQ_ID: usize = 0x1974;
    pub const REQ_CLIP: usize = 0x1978;
    pub const TUBE_BALANCE: usize = 0x197c;
    pub const POSE: usize = 0x1980;
    /// Byte: the period is doubled (`L` of the last pass).
    pub const DOUBLED: usize = 0x1984;
    pub const PUSH_DIR: usize = 0x1988;
    pub const REQ_CLIP2: usize = 0x198c;
    pub const TRICK: usize = 0x1990;
    pub const TUBE_TRICK_TIME: usize = 0x1994;
    pub const TUBE_TIME: usize = 0x1998;
    pub const STARTED: usize = 0x199c;
    pub const TUBE_TRICK_HELD: usize = 0x19a0;
    pub const ROCK_SIDE: usize = 0x19a1;
    pub const BONUS1: usize = 0x19a2;
    pub const BONUS2: usize = 0x19a3;
    pub const P19A4: usize = 0x19a4;
    pub const P19A8: usize = 0x19a8;
    pub const P19AC: usize = 0x19ac;
    pub const OUT_CLOCK: usize = 0x19b0;
    pub const TUBE_TRICK_CLOCK: usize = 0x19b4;
    /// The sound filter `FUN_004df590` on `P+0x19b8..0x19c4`.
    pub const FILTER: usize = 0x19b8;
    /// Rider stat 3 (`P+0x19f4 + 4*3`).
    pub const STAT3: usize = 0x1a00;
    pub const B1574: usize = 0x1574;
    /// The rotation object `P+0x184c` (AIR.md 6.2).
    pub const ROT_COUNT: usize = 0x184c;
    pub const ROT_CLOCK: usize = 0x1850;
    pub const ROT_BUTTON_CLOCK: usize = 0x1854;
    pub const ROT_TYPE: usize = 0x1858;
    pub const ROT_RATE: usize = 0x185c;
    pub const ROT_DUR5: usize = 0x1874;
    pub const ROT_ACTIVE: usize = 0x1878;
    pub const ROT_SIGN: usize = 0x187c;
    pub const ROT_AXIS: usize = 0x1880;
}

/// Controls (`Inputs::buttons` bits): N (`0xd3`) and M (`0xd4`).
const BTN_N: u32 = 1 << 4;
const BTN_M: u32 = 1 << 5;

/// Marker `0x28`'s record (index, column, row), as `limits.rs` reads it.
const M28: (usize, f32, f32) = (0x28, 4.6, 9.0);
/// Marker `0x11` (the duck block's).
const M11: (usize, f32, f32) = (0x11, 6.0, 9.0);

/// `0x62e3b4`: the time outside the tube before the clean exit.
const EXIT_DELAY: f32 = 0.5;
/// `0x66a024`, `0x66a070`: the period `2 p3 stat3 + p3`.
const PERIOD_P3: f32 = 3.0;
const PERIOD_K: f32 = 2.0;
/// `0x66a060`, `0x66a064`: the balance gains `k`, `m` (free surf).
const BAL_K: f32 = 0.6;
const BAL_M: f32 = 0.007;
/// `0x66a074`.
const BAL_GAIN: f32 = 60.0;
/// `0x66a050`: the pose index is `trunc(4 b)`.
const POSE_K: f32 = 4.0;
/// `0x66a044`, `0x66a04c`, `0x66a048`: the normal-crash thresholds.
const NY_COL40: f32 = 0.25;
const NY_COL41: f32 = 0.15;
const NY_NEITHER: f32 = 0.2;
/// `0x66a058`: `0x4e -> 0x4c` below `T2 - 0.2`.
const HYST: f32 = 0.2;
/// `0x66a05c`: the tube tricks' turn amount on their own side.
const TURN_K: f32 = 1.4;
/// `0x669ff8`: a held tube trick's least time.
const TUBE_TRICK_HOLD: f32 = 0.9;
/// `0x66a028`, `0x66a030`, `0x66a02c`: `FUN_004da280`'s offset, the rock's
/// side and its `k`; `5.0` at the entry (`0x40a00000`).
const ROCK_OFFSET: f32 = -0.2;
const ROCK_SIDE: f32 = 0.1;
const ROCK_K: f32 = 60.0;
const ENTRY_K: f32 = 5.0;
/// `0x66a03c`: the replay blend factor; the clip blends.
const REPLAY_K: f32 = 1.4;
const BLEND: f32 = 0.3;
/// `0x3ee66667`.
const TUBE_TRICK_BLEND: f32 = f32::from_bits(0x3ee6_6667);
/// `0x66833c`: `0x4e`'s `vz` factor; `0x6682cc`: the mode-7 turn's.
const VZ_4E: f32 = 0.2;
const TURN_VZ: f32 = 2.0;
/// `0x633878`: type 5's duration per radian (LEFTOVER.md 5).
const LEVEL_K: f32 = f32::from_bits(0x3df4_7645);
/// The trick table's rows `0x66e4b8` and `0x66e510`: tricks `0x51`, `0x52`.
const TUBE_TRICK_N: u32 = 0x51;
const TUBE_TRICK_M: u32 = 0x52;
/// Trick `0x4d`: never ends in the tube.
const TUBE_TRICK_4D: u32 = 0x4d;
/// The four direction rows whose clip moves by 7 when `col7 xor goofy`
/// (`0x4da6b3..0x4da6f7`, TUBE.md 13.2).
const X_ROWS: [u32; 4] = [0x47, 0x48, 0x4a, 0x4c];
/// `0x40e00000`: the direction rows' clip offset.
const X_DIR: i32 = 7;
/// The exe flags column of rows `0x51`/`0x52` (TUBE.md 13.1 item 2): the
/// N/M request's path test without a trick table.
const NM_FLAGS: u32 = 0x20424;
/// `0x66c8e0`, `0x58`: the trick table's first row and its stride (a queue
/// slot holds the row's address, as `trick.rs` writes it).
const ROW0: u32 = 0x0066_c8e0;
const ROW_STRIDE: u32 = 0x58;

/// The float local `X` (`[ESP+0x1c]`, `0x4da6a5..0x4da7c9`, TUBE.md 13.2)
/// from the running trick `P+0x1990`, the request `P+0x1974` (after this
/// frame's matcher), the level's column 7 and the stance (goofy): 7 for the
/// direction rows when `col7 xor goofy`, else 0; for a goofy rider +1 for
/// `0x51` and -1 for `0x52`; else 0. Always a whole number, so the game's
/// `__ftol(float clip + X)` equals the integer sum (clip ids are small).
/// Asm-only beyond `X = 7` (column 7 set, regular): the `X = 0` branch of
/// the direction rows and the goofy `+-1` are not recorded.
pub(super) fn clip_offset(running: u32, requested: u32, col7: bool, goofy: bool) -> i32 {
    let either = |id: u32| running == id || requested == id;
    if X_ROWS.iter().any(|&id| either(id)) {
        if col7 != goofy { X_DIR } else { 0 }
    } else if goofy && either(TUBE_TRICK_N) {
        1
    } else if goofy && either(TUBE_TRICK_M) {
        -1
    } else {
        0
    }
}

/// The start's two clips (`0x4db17f..0x4db2b9`, TUBE.md 13.3): `clip + (flags
/// & 0x40 ? pose : 0) + X`, and the row's own second clip, `+ X` for
/// `0x51`/`0x52` only (`FILD [ESI+0x198c]` at `0x4db22e`). `nm` says the
/// start is an N/M row.
pub(super) fn start_clips(clip: i32, clip2: i32, flags: u32, pose: i32, x: i32, nm: bool) -> (i32, i32) {
    let p = if flags & 0x40 != 0 { pose } else { 0 };
    (clip + p + x, if nm { clip2 + x } else { clip2 })
}

/// wave table slots 121..123 (`0x92c8cc`): `T1`, `T2`, `T3`; 116 and 119
/// (`0x92c8b8`, `0x92c8c4`): the duck block's line.
const SLOT_T1: usize = 121;
const SLOT_A: usize = 116;
const SLOT_C: usize = 119;
/// `wave2 + 0x68dc`: the wave table record's copy, slot `i` at `+4i`.
const WAVE2_WAVETABLE: usize = 0x68dc;

impl Sim<'_> {
    fn tube_f(&self, o: usize) -> f32 {
        rf(&self.pl, o)
    }

    /// wave table slot `i` of the wave ridden: record N+1's `wave2` copy, else
    /// the shipped record.
    fn tube_wave_slot(&self, i: usize) -> Option<f32> {
        if let Some(e) = self.world.wave.extra.as_deref() {
            let o = WAVE2_WAVETABLE + 4 * i;
            if e.len() >= o + 4 {
                return Some(rf(e, o));
            }
        }
        self.world.setup?.wavedata.as_ref()?.float(i)
    }

    /// `FUN_004da5c0`: marker `0x28`'s z is at most the board node's z.
    fn tube_in_z(&self) -> bool {
        self.marker(M28)[2] <= self.node_t[2]
    }

    /// The trick table's flags of `id` (`0x66c8ec + 0x58 id`); 0 without a
    /// row.
    fn tube_trick_flags(&self, id: u32) -> u32 {
        self.trick_row(id).map_or(0, |r| r.flags)
    }

    fn tube_clip(&mut self, id: i32, blend: f32, looped: bool) {
        match u16::try_from(id) {
            Ok(c) => self.set_clip(c, blend, looped),
            Err(_) => note("unported:tube clip id below 0"),
        }
    }

    // -----------------------------------------------------------------------
    // Entry
    // -----------------------------------------------------------------------

    /// The tube test the `0x47` and `0x48` arms share (`0x4d0d83..0x4d0e4d`,
    /// TUBE.md 2.1), and on success `FUN_004da400`. True when the rider
    /// entered: the arm then ends without the done byte, so the driver runs
    /// the tube pass in the same frame.
    pub(super) fn tube_entry(&mut self) -> bool {
        if self.zone() != 9 {
            return false;
        }
        // `0x4d0d98..0x4d0da3`: skip when node.z <= m28.z.
        if !(self.node_t[2] > self.marker(M28)[2]) {
            return false;
        }
        let x = self.node_rows[2][0];
        let col7 = self.beach.breaks_right;
        let facing = (x < 0.0 && col7) || (x > 0.0 && !col7) || x == 0.0;
        if !facing {
            return false;
        }
        let Some(col40) = self.tube_table() else {
            note("unported:tube entry (no level table column 40)");
            return false;
        };
        self.tube_setup(col40);
        true
    }

    /// `FUN_004da400` (TUBE.md 2.2).
    fn tube_setup(&mut self, col40: bool) {
        wb(&mut self.pl, w::DOUBLED, 0);
        self.set_u(w::TRICK, u32::MAX);
        self.set_u(p::MODE, 7);
        // FUN_004df570(0): the filter's four words.
        for i in 0..4 {
            self.set_f(w::FILTER + 4 * i, 0.0);
        }
        self.set_u(p::STATE, if col40 { 0x4e } else { 0x4c });
        self.tube_rock(0.0, ENTRY_K);
        // FUN_004db5d0(P+0x1594, 0, 3.0, stat3, fresh), fresh =
        // (FUN_004f53c0(0x13) == 0) on the score object; not fresh, the
        // value, rate and clock carry over (asm-only).
        let fresh = self.combo_count(0x13).is_none_or(|n| n == 0);
        let player = self.u(w::PLAYER);
        self.set_u(w::BAL_PLAYER, player);
        let t = PERIOD_K * PERIOD_P3 * self.tube_stat3() + PERIOD_P3;
        self.set_f(w::BAL_PERIOD, t);
        if fresh {
            self.set_f(w::BAL_VALUE, 0.0);
            self.set_f(w::BAL_RATE, 0.0);
            self.set_f(w::BAL_CLOCK, t * 0.5);
        }
        wb(&mut self.pl, w::BAL_CHANNEL, 0);
        self.set_f(w::TUBE_BALANCE, 0.0);
        self.tube_d6110(2);
        self.score_trick(0x13);
        wb(&mut self.pl, w::EVENT_FLAG, 1);
        wb(&mut self.pl, w::BONUS1, 0);
        wb(&mut self.pl, w::BONUS2, 0);
        self.set_u(w::P19A4, 0);
        self.set_u(w::P19A8, 0);
        if let Some(s) = self.pl.get_mut(w::P19AC..w::P19AC + 2) {
            s.fill(0);
        }
        self.set_f(w::TUBE_TIME, 0.0);
        wb(&mut self.pl, p::B1828, 1);
        self.set_u(w::PUSH_DIR, u32::MAX);
        wb(&mut self.pl, w::B15B0, 1);
        self.set_u(w::STARTED, 0);
        self.set_f(w::OUT_CLOCK, 0.0);
    }

    /// `FUN_004c8d20(3)`: rider stat 3, plus the bonus (`0x669f60`, 0.1)
    /// when the bonus byte `0x1574` is set.
    fn tube_stat3(&self) -> f32 {
        let v = self.tube_f(w::STAT3);
        if rb(&self.pl, w::B1574) != 0 {
            return 0.1 + v;
        }
        v
    }

    /// `FUN_004d6110(k)`: `P+0x100 := P+0xfc`, `P+0xfc := k`, and the
    /// score object's event 3 on a change (points.rs).
    fn tube_d6110(&mut self, k: u32) {
        self.set_surface(k);
    }

    /// `FUN_004da280(a, k)` (TUBE.md 6.2): the type-5 rotation toward the
    /// wave's axis, offset along z by `a - 0.2`.
    fn tube_rock(&mut self, a: f32, k: f32) {
        let pz = ROCK_OFFSET + a;
        let s = if self.node_rows[2][0] <= 0.0 { -1.0f32 } else { 1.0 };
        let mut t = [s, 0.0, pz];
        let l2 = t[0] * t[0] + t[1] * t[1] + t[2] * t[2];
        if 9.999_999_4e-11 < l2 {
            let inv = 1.0 / l2.sqrt();
            t = [t[0] * inv, t[1] * inv, t[2] * inv];
        }
        self.tube_level_out(t, k);
    }

    /// `FUN_004c8070(P+0x184c, 5, a, T, k)` (`0x4c83ec..0x4c86d3`), as
    /// `leftover.rs` ports it for `0x57`/`0xf`: turn node2's horizontal
    /// forward round to `T` at `480 / k` degrees per second.
    fn tube_level_out(&mut self, tgt: V, k: f32) {
        let f = self.node_rows[2];
        let d = (f[2] * 0.0 + f[1] * 1.0) + f[0] * 0.0;
        let fh = super::ride::normalize([f[0] - 0.0 * d, f[1] - 1.0 * d, f[2] - 0.0 * d]);
        let c = ((tgt[2] * fh[2] + tgt[1] * fh[1]) + tgt[0] * fh[0]).clamp(-1.0, 1.0);
        let theta = acos_table()[(((c + 1.0) * 8192.0) as i32).clamp(0, 0x4000) as usize];
        let u = self.node_rows[1];
        let cr = [
            tgt[2] * fh[1] - tgt[1] * fh[2],
            fh[2] * tgt[0] - tgt[2] * fh[0],
            tgt[1] * fh[0] - fh[1] * tgt[0],
        ];
        let sign: f32 = if (cr[2] * u[2] + cr[1] * u[1]) + cr[0] * u[0] <= 0.0 {
            1.0
        } else {
            -1.0
        };
        let dur = theta.abs() * LEVEL_K * k;
        let rate = if theta == 0.0 {
            0.0
        } else {
            theta / dur * (180.0 / std::f32::consts::PI)
        };
        self.set_f(w::ROT_DUR5, dur);
        self.set_f(w::ROT_RATE, rate);
        self.set_f(w::ROT_SIGN, sign);
        wv(&mut self.pl, w::ROT_AXIS, mul(u, sign));
        self.set_u(w::ROT_TYPE, 5);
        self.set_u(w::ROT_COUNT, 0);
        self.set_f(w::ROT_CLOCK, 0.0);
        self.set_f(w::ROT_BUTTON_CLOCK, 0.0);
        wb(&mut self.pl, w::ROT_ACTIVE, 1);
    }

    // -----------------------------------------------------------------------
    // The pass, FUN_004da5f0
    // -----------------------------------------------------------------------

    /// The tube depth `d` this pass reads (TUBE.md 4.1).
    fn tube_depth(&self, t3: f32) -> f32 {
        let table = self.tube_table_depth();
        match self.world.oracle {
            Some(o) if o.raw_player.len() >= w::FILTER + 12 => {
                note("oracle:tube_depth");
                let s2 = rf(&o.raw_player, w::FILTER + 8); // ORACLE-FED: tube_depth
                let d = (s2 + self.tube_f(w::FILTER)) * t3;
                // The play-time rule checked against the recording.
                match table {
                    Some(t) if (t - d).abs() < 1e-3 => note("tube:table depth agrees"),
                    Some(_) => note("tube:table depth differs"),
                    None => note("tube:table depth missing"),
                }
                d
            }
            _ => table.unwrap_or_else(|| {
                note("unported:tube depth (no break-segment table; d = 0)");
                0.0
            }),
        }
    }

    /// Play: `d := -FUN_004d9ad0(&in, 0, 1e6)`, 0 outside a segment
    /// (`0x4da68a..0x4da69d`), on the break-segment table this step reads
    /// (`duck::step_table`, as the duck dive builds it) at the board node's
    /// x: inside `[a, b]` the routine returns `-f` (column 7 set) or
    /// `f - 1`, `f = (x - a) / (b - a)` (TUBE.md 4.1). `None` without
    /// record N's wave.
    fn tube_table_depth(&self) -> Option<f32> {
        let setup = self.world.setup?;
        let prev = self.world.prev_wave?;
        let (t, _) = super::duck::step_table(setup, prev, self.world.wave, self.pos()[0], None);
        let l = &t.lists[if t.lists[2].n != 0 { 2 } else { 1 }];
        if l.n == 0 {
            // `in_segment` clear: d := 0.
            return Some(0.0);
        }
        let x = self.node_t[0];
        let inv = 1.0f32 / super::duck::ratio_span(setup);
        let mut r = 1.0f32;
        for i in 0..l.n.min(super::duck::MAX_SEGMENTS) {
            let (Some(a), Some(b)) = (l.a[i], l.b[i]) else {
                continue;
            };
            if a <= x && x <= b {
                let f = (x - a) / (b - a);
                let ret = if self.beach.breaks_right { -f } else { f - 1.0 };
                return Some(-ret);
            }
            r = r.min((a - x).abs() * inv).min((x - b).abs() * inv);
        }
        // Outside every segment: the distance, and `in_segment` set (the
        // recordings' negative depths; TUBE.md 4.1 reads it as clear).
        Some(-r)
    }

    /// `FUN_004db640(u, h)`: one balance update (TUBE.md 3.2). Returns `b`.
    fn tube_balance_step(&mut self, u: f32) -> f32 {
        let h = self.h;
        let t0 = self.tube_f(w::BAL_CLOCK);
        self.set_f(w::BAL_CLOCK, h + t0);
        let q = (h + t0) / self.tube_f(w::BAL_PERIOD);
        let (k, m) = (BAL_K, BAL_M);
        let mut v = self.tube_f(w::BAL_VALUE);
        if v == 0.0 {
            let mut kick = q * 0.7 * k * h;
            if self.tube_first_sign_negative() {
                kick = -kick;
            }
            v = kick;
            self.set_f(w::BAL_VALUE, v);
        }
        // `0x4db6ee..0x4db70a`: `(h 0.5 u k) (q 0.7) + r`, in that order.
        let r = h * 0.5 * u * k * (q * 0.7) + self.tube_f(w::BAL_RATE);
        let a = v.abs() * 10.0 * m * h;
        let r = if r <= 0.0 { r - a } else { a + r };
        self.set_f(w::BAL_RATE, r);
        let col87 = self
            .world
            .setup
            .and_then(|s| s.beach_row.as_ref())
            .and_then(|r| r.float(87))
            .unwrap_or_else(|| {
                note("unported:level table column 87");
                1.0
            });
        let v = col87 * r * BAL_GAIN * h + v;
        self.set_f(w::BAL_VALUE, v);
        v
    }

    /// The generator's draw for the balance's first kick: minus when
    /// `((x >> 16) & 0x7fff) * 6.103702e-05 - 1 <= 0`.
    fn tube_first_sign_negative(&self) -> bool {
        if let Some(o) = self.world.oracle {
            if o.raw_player.len() >= w::BAL_VALUE + 4 {
                note("oracle:tube_balance_sign");
                return rf(&o.raw_player, w::BAL_VALUE) < 0.0; // ORACLE-FED: tube_balance_sign
            }
        }
        GENERATOR.with(|c| match c.get() {
            Some(x) => {
                let x = x.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
                c.set(Some(x));
                ((x >> 16) & 0x7fff) as f32 * 6.103_702e-5 - 1.0 <= 0.0
            }
            None => {
                // No generator held (a session does not hold one yet): the
                // kick is positive, so play stays deterministic per session.
                note("unported:rider generator not held (first kick +)");
                false
            }
        })
    }

    /// `FUN_004b5fd0(k)` on `M`: the push `thrust := k * push_scale`, the
    /// momentum's x scaled by `|axis_x|`, y and z zeroed, then the push
    /// along the heading (record N's `P+0x378`).
    fn tube_push(&mut self, k: f32) {
        let thrust = k * self.tube_f(p::M4);
        self.set_f(p::THRUST, thrust);
        let m = self.mass();
        let inv = 1.0 / m;
        let mo = self.momentum();
        let ax = self.tube_f(p::AXIS_A).abs();
        let x = ax * inv * mo[0] * m;
        let z = m * inv * mo[2] * 0.0;
        let y = m * inv * mo[1] * 0.0;
        let c = rv(&self.pl, p::HEADING);
        let t = self.tube_f(p::THRUST);
        wv(
            &mut self.bd,
            b::MOMENTUM,
            [t * c[0] + x, t * c[1] + y, t * c[2] + z],
        );
    }

    fn tube_zero_vx(&mut self) {
        wf(&mut self.bd, b::MOMENTUM, 0.0);
    }

    /// `FUN_004da5f0`: one pass of mode 7 (TUBE.md 2.3-6).
    pub(super) fn tube_pass(&mut self) {
        let h = self.h;
        let mut l25 = false;
        if self.u(w::STARTED) == 0 {
            self.set_u(w::STARTED, 1);
            self.set_u(p::BASE_STATE, 0);
        }
        if self.zone() == 9 && self.tube_in_z() {
            self.set_f(w::OUT_CLOCK, 0.0);
        } else {
            let t = h + self.tube_f(w::OUT_CLOCK);
            self.set_f(w::OUT_CLOCK, t);
            if EXIT_DELAY < t {
                // FUN_004b04e0 on M, then FUN_004da520; done stays clear:
                // the mode-2 handler runs `0x4a` in this frame.
                self.set_f(p::RESPAWN_CLOCK, 0.0);
                self.set_f(p::BACKWARD_TIMER, 0.0);
                self.tube_exit();
                return;
            }
        }
        let sy = self.sy.clamp(-1.0, 1.0);
        wb(&mut self.pl, p::B1828, 1);
        let col7 = self.beach.breaks_right;
        let col40 = self.tube_table().unwrap_or_else(|| {
            note("unported:tube (no level table column 40)");
            false
        });
        let col41 = self.level_int(41).is_some_and(|v| v != 0);
        let (t1, t2, t3) = match (
            self.tube_wave_slot(SLOT_T1),
            self.tube_wave_slot(SLOT_T1 + 1),
            self.tube_wave_slot(SLOT_T1 + 2),
        ) {
            (Some(a), Some(b), Some(c)) => (a, b, c),
            _ => {
                note("unported:tube thresholds (no wave table record)");
                (f32::INFINITY, f32::INFINITY, f32::INFINITY)
            }
        };
        // `0x4da6a5..0x4da7c9`: the clip offset X from the running trick and
        // the request (after this frame's matcher), column 7 and the stance.
        let x = clip_offset(self.u(w::TRICK), self.u(w::REQ_ID), col7, rb(&self.pl, w::STANCE) != 0);
        let d = self.tube_depth(t3);
        let sc = self.clamp_stick();
        self.set_f(p::STEER_CACHED, sc);
        let md = self.mode();
        self.set_u(p::MODE_COPY, md);
        let tt = h + self.tube_f(w::TUBE_TIME);
        self.set_f(w::TUBE_TIME, tt);
        self.tube_d6110(2);
        // `0x4da7fa`: the pose from the balance before this pass's update.
        let mut pose = (POSE_K * self.tube_f(w::TUBE_BALANCE)) as i32;
        let stance = rb(&self.pl, w::STANCE) != 0;
        if stance {
            pose = -pose;
        }
        // The depth bonuses: FUN_004f4300 on the score object, the flags.
        if t1 < d && rb(&self.pl, w::BONUS1) == 0 && !col40 {
            self.tube_depth_event(false);
            wb(&mut self.pl, w::BONUS1, 1);
        }
        if t2 < d && rb(&self.pl, w::BONUS2) == 0 && !col40 {
            self.tube_depth_event(true);
            wb(&mut self.pl, w::BONUS2, 1);
        }
        let x_filter = d / t3;
        if sc == 0.0 && sy == 0.0 {
            wb(&mut self.pl, w::TUBE_TRICK_HELD, 0);
        }
        let f_held = self.held(BTN_F);
        let trick_held = rb(&self.pl, w::TUBE_TRICK_HELD) != 0;
        let u = if (f_held && trick_held) || (-0.1 <= sc && sc <= 0.1) {
            Some(0.0)
        } else if 0.1 < sc {
            Some(1.0)
        } else if sc < -0.1 {
            Some(-1.0)
        } else {
            None
        };
        if !BALANCE_FALLS.with(Cell::get) {
            // Play without a balance meter: the balance is held centred, so
            // the pose above (which follows it) stays upright instead of
            // wobbling toward a fall that cannot come.
            self.set_f(w::TUBE_BALANCE, 0.0);
        } else if let Some(u) = u {
            let bv = self.tube_balance_step(u);
            self.set_f(w::TUBE_BALANCE, bv);
        }
        // The crash tests (`0x4da97c..0x4daacd`), record N's normal y.
        let ny = self.tube_f(p::NORMAL + 4);
        let bal = self.tube_f(w::TUBE_BALANCE);
        let falls = BALANCE_FALLS.with(Cell::get);
        let code = if falls && !(bal <= 1.0) {
            Some(0x12 - u32::from(stance))
        } else if falls && !(-1.0 <= bal) {
            Some(0x11 + u32::from(stance))
        } else if (self.state() != 0x4e || !col40)
            && ((col40 && ny < NY_COL40)
                || (col41 && ny < NY_COL41)
                || (!col40 && !col41 && ny < NY_NEITHER))
        {
            Some(self.b1830_code())
        } else {
            None
        };
        if let Some(code) = code {
            // FUN_004b0520(code, 0); the mode-3 handler runs in this frame.
            if self.crash(code) {
                self.node_kept = true;
            }
        }
        // The push block (`0x4daad2..0x4dac17`).
        let held = f_held && rb(&self.pl, w::TUBE_TRICK_HELD) != 0;
        let dir: i32;
        if ((self.held(BTN_J) || sy < -0.25) && !held)
            || self.u(w::REQ_ID) == TUBE_TRICK_4D
            || self.u(w::TRICK) == TUBE_TRICK_4D
        {
            self.tube_push(0.09);
            l25 = !col40;
            dir = 1;
        } else if d <= t3 {
            if d <= t2 {
                if sy <= 0.25 || held {
                    dir = 0;
                    self.tube_zero_vx();
                } else {
                    self.tube_push(-0.09);
                    dir = -1;
                }
            } else {
                dir = 0;
                self.tube_zero_vx();
            }
        } else {
            self.tube_zero_vx();
            self.tube_push(0.18);
            dir = -1;
        }
        let g = self.held(BTN_G);
        let mut arm_ran = true;
        match self.state() {
            0x4c => self.tube_4c(pose, dir, d, t2, x),
            0x4e => {
                self.tube_4e(pose, d, t2, col7, col40, stance, g, &mut l25);
            }
            0x4f => self.tube_4f(pose, col7, x),
            _ => arm_ran = false,
        }
        if arm_ran {
            self.done = true;
        }
        // LAB_004db2de: the period doubles or halves on `L`.
        if (rb(&self.pl, w::DOUBLED) != 0) != l25 {
            let t = self.tube_f(w::BAL_PERIOD);
            let t = if l25 { t + t } else { t * 0.5 };
            self.set_f(w::BAL_PERIOD, t);
            wb(&mut self.pl, w::DOUBLED, u8::from(l25));
        }
        self.set_u(w::POSE, pose as u32);
        self.set_u(w::PUSH_DIR, dir as u32);
        // FUN_004df590(&x, h, 0.8, 1e6): the filter's state words (its
        // output, the sound level at `P+0x19b8`, is left out).
        let (s0, s2) = (self.tube_f(w::FILTER), self.tube_f(w::FILTER + 8));
        self.set_f(w::FILTER + 8, x_filter - s0);
        self.set_f(w::FILTER + 4, s0);
        self.set_f(w::FILTER + 12, s2);
    }

    /// `FUN_004da520`: the clean exit to `0x4a`, mode 2.
    fn tube_exit(&mut self) {
        let md = self.mode();
        self.set_u(p::MODE_COPY, md);
        self.set_u(p::STEER_MODE, 0);
        let st = self.state();
        self.set_u(p::BASE_STATE, st);
        self.set_u(p::STATE, 0x4a);
        self.set_u(p::MODE, 2);
        // FUN_005b4420 (the `0x4d` effect clock: true while `0x951b70 +
        // 1.54 >= G_CLOCK`, TUBE.md 13.4) gates `thrust := 0.18 *
        // push_scale`; the driver zeroes the push again before the mode-2
        // handler (`0x4d732d`), so it is never seen.
        wb(&mut self.pl, p::B1828, 0);
    }

    /// State `0x4c` (`0x4daf76..0x4db2d7`, TUBE.md 5.1).
    fn tube_4c(&mut self, pose: i32, dir: i32, d: f32, t2: f32, x: i32) {
        self.set_u(w::CURRENT, u32::MAX);
        let base = if dir == 1 { 0x20 } else { 0x19 };
        if self.u(p::BASE_STATE) == 0x4c {
            let prev = self.u(w::POSE) as i32;
            let pdir = self.u(w::PUSH_DIR) as i32;
            if prev != pose || pdir != dir {
                self.tube_clip(pose + base, REPLAY_K * 0.3, true);
            }
        } else {
            self.tube_clip(pose + base, BLEND, true);
            self.set_clip2(0);
            let st = self.state();
            self.set_u(p::BASE_STATE, st);
        }
        if rb(&self.pl, w::ROT_ACTIVE) == 0 {
            if rb(&self.pl, w::ROCK_SIDE) == 0 {
                self.tube_rock(-ROCK_SIDE, ROCK_K);
                wb(&mut self.pl, w::ROCK_SIDE, 1);
            } else {
                self.tube_rock(ROCK_SIDE, ROCK_K);
                wb(&mut self.pl, w::ROCK_SIDE, 0);
            }
        }
        self.score_hold_mask(0x1000);
        let free = self.u(w::REQ_ID) == u32::MAX && self.u(w::TRICK) == u32::MAX;
        if self.held(BTN_G) || t2 < d {
            self.set_u(p::STATE, 0x4e);
        } else if self.held(BTN_N) && free {
            self.tube_request(TUBE_TRICK_N);
        } else if self.held(BTN_M) && free {
            self.tube_request(TUBE_TRICK_M);
        } else if (self.u(w::REQ_ID) as i32) >= 0 {
            self.tube_trick_start(pose, x);
        }
        self.tube_turn(4, 0.0, 4.5);
    }

    /// `FUN_004f14a0(row, 0, 0)` for the N and M rows (TRICK.md 2.3,
    /// TUBE.md 13.5): in zone 9 the tube path hands the trick to
    /// `FUN_004da580`; outside it (the out-of-tube clock running) the row is
    /// queued like any row with flags. Only the row's exe columns are read
    /// (id, clip, clip2, flags); without a trick table the path test uses
    /// the rows' exe flags, and only the tube path, which needs the clip
    /// columns, has nothing to hand on.
    fn tube_request(&mut self, id: u32) {
        let row = self.trick_row(id);
        let flags = row.map_or(NM_FLAGS, |r| r.flags);
        if self.u(tr::COUNT) == 10 {
            return;
        }
        if flags & 0x10 != 0 && id == self.u(tr::LAST) {
            return;
        }
        wb(&mut self.pl, tr::MATCHED, 1);
        if let Some(r) = row.filter(|r| r.flags & 2 != 0) {
            // The hold path (`0x4f14df`); rows 0x51/0x52 have no hold flag
            // (TUBE.md 13.1 item 1), so it is not reached.
            self.set_u(tr::W1924, r.id as u32);
            self.set_u(tr::W1928, r.clip as u32);
            self.set_u(tr::W192C, r.clip2 as u32);
            self.set_f(tr::HOLD_TIME, 0.0);
            wb(&mut self.pl, tr::HOLD_KEY, 0);
            return;
        }
        if flags & 4 != 0 && self.zone() == 9 && self.state() != 0x4f {
            let Some(r) = row else {
                note("unported:tube trick row (no trick table)");
                return;
            };
            self.da580(r.id, r.clip, r.clip2);
            self.set_f(tr::HOLD_TIME, 0.0);
            wb(&mut self.pl, tr::HOLD_KEY, 0);
            return;
        }
        if flags != 0 {
            // The queue path (`trick.rs` `trick_enqueue`) with key 0, time 0.
            let n = self.u(tr::COUNT);
            let i = ((self.u(tr::HEAD) + n) % 10) as usize;
            let q = tr::QUEUE + 16 * i;
            self.set_u(q, ROW0 + id * ROW_STRIDE);
            wb(&mut self.pl, q + 4, 0);
            self.set_f(q + 8, 0.0);
            let c = self.tube_f(tr::CLOCK);
            self.set_f(q + 0xc, c);
            self.set_u(tr::COUNT, n + 1);
            self.set_u(tr::LAST, id);
        }
    }

    /// `FUN_004da580(id, clip, clip2)`: the tube trick request, from the
    /// trick queue's tube path (`FUN_004f14a0`, `trick.rs`) and the `0x4c`
    /// arm's N and M.
    pub(super) fn da580(&mut self, id: i32, clip: i32, clip2: i32) {
        self.set_u(w::REQ_ID, id as u32);
        self.set_u(w::REQ_CLIP2, clip2 as u32);
        self.set_u(w::REQ_CLIP, clip as u32);
        self.set_u(w::TRICK, u32::MAX);
        wb(&mut self.pl, w::TUBE_TRICK_HELD, 0);
        self.set_f(w::TUBE_TRICK_CLOCK, 0.0);
    }

    /// The tube trick's start in the `0x4c` arm (`0x4db18a..0x4db2b0`).
    /// `x` is the pass's clip offset (TUBE.md 13.2).
    fn tube_trick_start(&mut self, pose: i32, x: i32) {
        wb(&mut self.pl, w::TUBE_TRICK_HELD, 1);
        let id = self.u(w::REQ_ID);
        let fl = self.tube_trick_flags(id);
        let nm = matches!(self.u(w::TRICK), TUBE_TRICK_N | TUBE_TRICK_M) || matches!(id, TUBE_TRICK_N | TUBE_TRICK_M);
        let (clip, clip2) =
            start_clips(self.u(w::REQ_CLIP) as i32, self.u(w::REQ_CLIP2) as i32, fl, pose, x, nm);
        let looped = (fl >> 4) & 1 != 0;
        self.tube_clip(clip, BLEND, looped);
        match u16::try_from(clip2) {
            Ok(c) => self.set_clip2(c),
            Err(_) => note("unported:tube clip2 below 0"),
        }
        // Trick 0x4d also calls FUN_005b4460(0.0, &0) here (`0x4db278`):
        // effects only (the barrel effect, an emitter, sound event 0x2b; TUBE.md
        // 13.4). It touches no player, body, wave or random word, so the rider
        // needs nothing; 0x4d's rider-side differences (the forced push, no
        // exit test) are in the pass and in `tube_4f`.
        self.set_u(w::REQ_ID, u32::MAX);
        self.set_u(w::TRICK, id);
        self.set_u(p::STATE, 0x4f);
        self.set_f(w::TUBE_TRICK_TIME, 0.0);
        self.c8ec0(id);
        self.set_u(w::CURRENT, id);
    }

    /// State `0x4e` (`0x4dae1b..0x4daf70`, TUBE.md 5.2).
    #[allow(clippy::too_many_arguments)]
    fn tube_4e(
        &mut self,
        pose: i32,
        d: f32,
        t2: f32,
        col7: bool,
        col40: bool,
        stance: bool,
        g: bool,
        l25: &mut bool,
    ) {
        self.set_u(w::CURRENT, u32::MAX);
        if self.u(p::BASE_STATE) != 0x4e {
            self.set_u(p::BASE_STATE, 0x4e);
            if !col40 {
                self.c8ec0(0x14);
            }
        }
        if !col40 {
            *l25 = true;
        }
        let id = if col7 != stance { 0x74 } else { 0x6d };
        self.tube_clip(pose + id, BLEND, true);
        self.set_clip2(0);
        self.score_hold_mask(if col40 { 0x1000 } else { 0x2000 });
        if d <= t2 - HYST && !g && !col40 {
            self.set_u(p::STATE, 0x4c);
        }
        if t2 - HYST < d && !col40 && !g {
            *l25 = false;
        }
        if (self.u(w::REQ_ID) as i32) >= 0 {
            self.set_u(w::REQ_ID, u32::MAX);
        }
    }

    /// State `0x4f` (`0x4dac40..0x4dae16`, TUBE.md 5.3).
    fn tube_4f(&mut self, pose: i32, col7: bool, x: i32) {
        let h = self.h;
        self.set_u(p::BASE_STATE, 0x4f);
        let tc = h + self.tube_f(w::TUBE_TRICK_CLOCK);
        self.set_f(w::TUBE_TRICK_CLOCK, tc);
        let trick = self.u(w::TRICK);
        let fl = self.tube_trick_flags(trick);
        if self.u(w::POSE) as i32 != pose && fl & 0x40 != 0 {
            // `0x4dac57..0x4daca3`: `__ftol(clip + p + X)` (TUBE.md 13.1 item 5).
            let clip = self.u(w::REQ_CLIP) as i32 + pose + x;
            self.tube_clip(clip, TUBE_TRICK_BLEND, (fl >> 4) & 1 != 0);
        }
        if trick == TUBE_TRICK_N {
            let a = if col7 { TURN_K } else { 1.0 };
            self.tube_push(-0.09);
            self.tube_turn(5, a, 4.5);
        } else if trick == TUBE_TRICK_M {
            let a = if col7 { 1.0 } else { TURN_K };
            self.tube_push(-0.09);
            self.tube_turn(4, a, 4.5);
        }
        let tt = h + self.tube_f(w::TUBE_TRICK_TIME);
        self.set_f(w::TUBE_TRICK_TIME, tt);
        self.score_hold();
        self.score_hold_mask(0x1000);
        if self.u(w::REQ_ID) == TUBE_TRICK_4D || trick == TUBE_TRICK_4D {
            return;
        }
        let exit = if fl & 0x20 == 0 {
            !self.trick_held() && TUBE_TRICK_HOLD <= tc
        } else {
            self.clip_finished(Fallback::StateLeft(0x4f))
        };
        if exit {
            self.tube_clip(pose + 0x19, BLEND, true);
            self.set_u(p::STATE, 0x4c);
            wb(&mut self.pl, p::B15D8, 0);
            self.set_u(w::TRICK, u32::MAX);
        }
    }

    // -----------------------------------------------------------------------
    // The board update's mode-7 paths
    // -----------------------------------------------------------------------

    /// `FUN_004aefb0` in mode 7, not wiped (`0x4aefd0..0x4af0a2`, TUBE.md
    /// 4.4): no steering; `vz` moved by `h 20 2 amount`.
    pub(super) fn tube_turn(&mut self, dir: u32, amount: f32, rate_k: f32) {
        if self.wiped() {
            return;
        }
        let amt = if self.beach.breaks_right { amount } else { -amount };
        let h = self.h;
        let m = self.mass();
        let inv = 1.0 / m;
        let mo = self.momentum();
        let vx = inv * mo[0];
        let vy = inv * mo[1];
        let vz = inv * mo[2];
        let k = h * 20.0 * TURN_VZ * amt;
        let vz = if dir == 5 { vz - k } else { vz + k };
        wv(&mut self.bd, b::MOMENTUM, [vx * m, vy * m, m * vz]);
        self.set_f(p::STEER_AMOUNT, 0.0);
        self.set_f(p::LEAN_RATE, rate_k);
    }

    /// `0x4b3f98..0x4b4094`: mode 7 off the `0x4e` ground block. `c` is the
    /// heading this board update wrote (`P+0x378`).
    pub(super) fn tube_momentum(&mut self, c: V) {
        let h = self.h;
        let m = self.mass();
        let mut vx = 1.0 / m * self.momentum()[0];
        let t = h * 12.0;
        let zx = self.node_rows[2][0];
        if zx > 0.25 {
            vx -= t;
        } else if zx < -0.25 {
            vx += t;
        }
        let vx = vx.clamp(-10.0, 10.0);
        let th = self.tube_f(p::THRUST);
        let mo = [th * c[0] + vx * m, th * c[1] + m * 0.0, th * c[2] + m * 0.0];
        wv(&mut self.bd, b::MOMENTUM, mo);
    }

    /// `0x4b3cdc..0x4b3f93` for `0x4e` on the ground: the duck dive's block
    /// with `vx` clamped to 30 and `vz` scaled by 0.2 (TUBE.md 4.3).
    /// `local` is this frame's placement point.
    pub(super) fn tube_ground_momentum(&mut self, local: V) -> V {
        let h = self.h;
        let m = self.mass();
        let inv = 1.0 / m;
        let mo = self.momentum();
        let (mut vx, vy) = (inv * mo[0], inv * mo[1]);
        let t = h * 12.0;
        let zx = self.node_rows[2][0];
        if zx > 0.25 {
            vx -= t;
        } else if zx < -0.25 {
            vx += t;
        }
        let vx = vx.clamp(-30.0, 30.0);
        let (Some(a), Some(c)) = (self.tube_wave_slot(SLOT_A), self.tube_wave_slot(SLOT_C)) else {
            note("unported:0x4e momentum without wave table");
            return mo;
        };
        let [xlo, xhi, _, _] = self.box_;
        let fr = (local[0] - xlo) / (xhi - xlo);
        let dz = ((1.0 - fr) * a + fr * c - local[2]).min(1.9);
        let x = self.node_t[0];
        let m11 = self.marker(M11)[0];
        let flag = self.beach.breaks_right;
        let mut vz = if (x < m11 && flag) || (x > m11 && !flag) {
            let r = self.tube_ratio();
            dz * 3.0 * (1.0 - r)
        } else {
            dz * 6.0
        };
        vz *= VZ_4E;
        [vx * m, vy * m, vz * m]
    }

    /// `clamp(FUN_004d9ad0(), 0, 0.8)` for the `0x4e` block. The board
    /// update reads the routine at the same node x and on the same table as
    /// this frame's tube pass, which stored `d / T3` in the filter
    /// (`P+0x19c0 + P+0x19bc`): inside a segment (`d > 0`) the routine
    /// returns `<= 0`, so `r = 0`; outside (`d < 0`) it returns `-d`; with
    /// no segment (`d = 0`) it returns 1, clamped to 0.8.
    fn tube_ratio(&self) -> f32 {
        let x = self.tube_f(w::FILTER + 8) + self.tube_f(w::FILTER + 4);
        let d = x * self.tube_wave_slot(SLOT_T1 + 2).unwrap_or(1.0);
        if d > 0.0 {
            0.0
        } else if d < 0.0 {
            (-d).clamp(0.0, 0.8)
        } else {
            0.8
        }
    }
}
