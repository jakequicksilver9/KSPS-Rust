//! The wave timeline: the wave's own per-frame update (`FUN_005bb5d0`), as
//! `tools/compare/WAVE_TIMELINE.md` reads it out of `kspsOLD.exe`. A port of
//! the bit-exact model `tools/compare/checks/timeline/timeline_model.py`:
//! every `+ - * /` is an f32 operation in the binary's order (the x87 runs at
//! 24-bit precision), so the same order gives the same bits.
//!
//! What the tick does, in the binary's order (section 1), and what is ported:
//!
//! 1. `clock += dt`: ported.
//! 2. the wrapped counter `0x952a18`: **left out** (a render-side counter;
//!    nothing in the rider reads it, section 8a).
//! 3. `FUN_005bf230`, the render columns (wave2 `+8`): ported
//!    ([`Timeline::cols`]), for the viewer's wave drawing and the checks.
//! 4. `FUN_005beac0`, speeds and phases: ported.
//! 5. `FUN_005bece0`, life, life phase, stage machine, break schedule:
//!    ported, with the rolls (`FUN_005bddf0`) and the wave start.
//! 6. `FUN_005be9d0` lip and foam globals, 7. `FUN_005bffb0` the breaking
//!    line at the columns, 8. `FUN_005bcf70`, 9. `FUN_005bcfe0` the column
//!    intervals, 10. the per-player hooks `FUN_005b6510`, 11. `FUN_005bbf80`
//!    (not run in the image): **left out**. Section 8a: nothing the rider or
//!    the wave query reads comes from them.
//! 12. `FUN_005c23e0`, the break-state copy: ported as a function of the
//!    break state ([`Timeline::break_state`]), which is what the rider calls;
//!    the `0x90e6e8` copy itself is only read by wave-side code.
//!
//! The fractions `fx`, `fz` (`0x938764`, `0x93875c`) are carried, though only
//! step 6 reads them.
//!
//! Rolls ([`Rolls`]): in play the game's generator (`0x41c64e6d`, `0x3039`,
//! scale f32(1/32767)) seeded from a clock, as the original seeds it from
//! `QueryPerformanceCounter`; in the checks the outcomes are fed from the
//! recording (`Rolls::Fed`, ORACLE-FED in `timelinecheck`).

use super::state::WaveGlobals;
use super::surface::WaveSetup;
use crate::breakfile::{Keyframe, Lcg, ROLL_SCALE};
use crate::{Error, Result};

/// The frame step a session runs at (`1/60` as an f32, `0.016666668`: the
/// recordings' `dt` and `h`).
pub const DT: f32 = 1.0 / 60.0;

/// The beaches the timeline port was checked on (the recorded ones:
/// the level table's ids, upper case). A beach not listed still runs; the
/// viewer and the web menu mark it unchecked. `beach_census` reports which
/// rows are in this list. Plan 11 Task 6 (B3) added rows 0-8, 10, 13-16
/// and 23, then 18, 19, 21, 22 and the long rides (one feedback life per
/// row through stage 5; row 2 has no keyframes so stays at stage 0), from
/// `plan11_b3_row*.snap` (`timelinecheck`: single and free
/// bit-exact; test `tests/timeline_rows_b3.rs`).
///
/// Stage coverage of the B3 rows: the break stages the recordings reach
/// (life phases 0 and 1; the long rides hold a whole feedback life through
/// stage 5 without a wipe-out; none reaches a life end). A
/// stage a row never reaches is ported but unchecked on that beach.
pub const CHECKED_BEACHES: &[&str] = &[
    "SEBASTIAN",
    "TRESTLES",
    "INDOOR",
    "ANTARCTICA",   // row 0: stages 0-5
    "BELLS",        // row 1: stages 0-5 (long ride)
    "CORTESBANK",   // row 2: stage 0 only, by design: its break record holds no keyframes
    "GLAND",        // row 3: stages 0-5 (long ride)
    "JAWS",         // row 4: stages 0-5
    "JEFFERSONBAY", // row 5: stages 0-3
    "MAVERICKS",    // row 6: stages 0-5
    "MUNDAKA",      // row 7: stages 0-5 (long ride)
    "TEAEVE",       // row 23: stages 0-5 (long ride)
    "PIPELINE",     // row 8: stages 0-5 (long ride)
    "TEAHUPOO",     // row 10: stages 0-5 (long ride)
    "COSMOS",       // row 13: stages 0-5
    "CURRENSPOINT", // row 14: stages 0-5
    "BELLSNIGHT",   // row 15: stages 0-1
    "GLAND2",       // row 16: stages 0-5 (long ride)
    "KIRRA",        // row 18: stages 0-5
    "KIRRA2",       // row 19: stages 0-5
    "MUNDAKA2",     // row 21: stage 0 only (lives too short to reach a break)
    "TEANIGHT",     // row 22: stage 0 only (lives too short to reach a break)
];

/// Stage durations `D[mode][0..6]`, the tables each mode object's `+4`
/// points at (`0x684358, 0x684390, 0x6843c8, 0x684400, 0x684468,
/// 0x6844d0`). `D[m][0]` is overwritten by every install.
pub const DURATIONS: [[f32; 6]; 6] = [
    [3.0, 10.0, 2.5, 0.0, 0.0, 10.0],
    [3.0, 12.0, 2.5, 0.0, 0.0, 12.0],
    [3.0, 10.0, 2.5, 0.0, 0.0, 10.0],
    [3.0, 10.0, 2.5, 0.0, 0.0, 12.0],
    [2.0, 8.0, 1.0, 8.0, 1.0, 10.0],
    [2.0, 8.0, 1.0, 8.0, 1.0, 12.0],
];
/// `0x684134`: the base column masses.
pub const COL_WEIGHTS: [f32; 16] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 1.5, 3.0, 2.0, 1.0, 1.0, 1.0, 2.0,
];
/// `0x684170`: the rider's column weight.
pub const FOCUS_WEIGHT: f32 = 2.0;
/// `0x684174`: the rider's column window, a fraction of the grid width.
pub const FOCUS_FRAC: f32 = 0.1;
/// `0x684334`: `FUN_005bd2e0`'s step divisor.
pub const PROBE_STEPS: u32 = 200;
/// `[0x6841bc]`, `[0x6841c0]`: the build and close lengths.
pub const BUILD_TIME: f32 = 5.0;
pub const CLOSE_TIME: f32 = 5.0;
/// `[0x6840e8]`: the shortest life, and the stage-hold margin.
pub const MIN_LIFE: f32 = 15.0;
/// How many render column positions the table holds (`0x951088`, 51; the
/// recording holds the first 50).
pub const COLUMNS: usize = 50;

/// `0x62e344`, `0x684540`, `0x62e534`.
const F01: f32 = 0.1;
const F02: f32 = 0.2;
const F1E4: f32 = 1e-4;
const FLT_MAX: f32 = f32::MAX;

/// `wave2` offsets the tick writes (SNAPSHOT.md).
pub mod w2 {
    /// `0x948cac`, `c`.
    pub const C: usize = 0x0;
    /// `0x951088`: the render columns (50 recorded).
    pub const COLS: usize = 0x8;
    /// The six mode objects, `MODE_SIZE` apart.
    pub const MODES: usize = 0x5724;
    pub const MODE_SIZE: usize = 0x2f0;
    /// A mode object's six stage starts (`+8`).
    pub const STARTS: usize = 0x8;
    /// The region's length.
    pub const LEN: usize = 0x6b78;
}

fn ftol(v: f32) -> i32 {
    if v.is_finite() && v > -2_147_483_648.0 && v < 2_147_483_648.0 {
        v.trunc() as i32
    } else {
        i32::MIN
    }
}

/// A 32-bit word of a PE image at a virtual address (file-backed sections
/// only), for checking the constants above against the install's
/// executable.
pub fn image_u32(d: &[u8], va: u32) -> Option<u32> {
    let u16_at = |o: usize| d.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |o: usize| {
        d.get(o..o + 4)
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    };
    let pe = u32_at(0x3c)? as usize;
    let nsec = u16_at(pe + 6)? as usize;
    let opt = u16_at(pe + 20)? as usize;
    let base = u32_at(pe + 24 + 28)?;
    let mut off = pe + 24 + opt;
    for _ in 0..nsec {
        let va0 = base.wrapping_add(u32_at(off + 12)?);
        let rsz = u32_at(off + 16)?;
        let raw = u32_at(off + 20)?;
        if va0 <= va && va + 4 <= va0.wrapping_add(rsz) {
            return u32_at((raw + (va - va0)) as usize);
        }
        off += 40;
    }
    None
}

// ---------------------------------------------------------------------------
// Rolls: FUN_005bddf0
// ---------------------------------------------------------------------------

/// One keyframe's roll from a 15-bit draw: `r = draw * f32(1/32767)`; the
/// first mode whose running weight sum exceeds `r` (equality does not win);
/// 6, "no break", if none does.
pub fn roll_keyframe(weights: &[f32; 6], draw: u32) -> u32 {
    let r = draw as f32 * ROLL_SCALE;
    let mut s = 0.0f32;
    for (m, w) in weights.iter().enumerate() {
        s += w;
        if s > r {
            return m as u32;
        }
    }
    6
}

/// What a fed roll is asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RollQuery {
    /// The `.BEACH` row whose keyframe is read.
    pub wave: u32,
    pub keyframe: usize,
    /// The clock when it is read.
    pub clock: f32,
}

/// Where the keyframe rolls come from.
pub enum Rolls {
    /// The game's shared generator at `*[0x6edea8]`: one draw per keyframe,
    /// in keyframe order, at each wave start (WAVE_TIMELINE.md section 3).
    Lcg(u32),
    /// Outcomes supplied from outside, asked when a keyframe is first read
    /// (the checks read them back from a recording).
    Fed(Box<dyn FnMut(RollQuery) -> u32>),
}

// ---------------------------------------------------------------------------
// Distributions: FUN_005bf230's helpers
// ---------------------------------------------------------------------------

/// A piecewise-constant distribution: knots `x`, widths
/// `w[i] = x[i+1] - x[i]` and masses `v[i]` of the segments.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dist {
    pub x: Vec<f32>,
    pub w: Vec<f32>,
    pub v: Vec<f32>,
}

/// `FUN_005bfa60`: `x' = s*x + o`, `w' = s*w`.
fn shifted(src: &Dist, scale: f32, off: f32) -> Dist {
    Dist {
        x: src.x.iter().map(|&x| scale * x + off).collect(),
        w: src.w.iter().map(|&w| scale * w).collect(),
        v: src.v.clone(),
    }
}

/// `FUN_005bfef0`: the sequential sum of the masses.
pub fn mass(s: &Dist) -> f32 {
    let mut t = 0.0f32;
    for v in &s.v {
        t += v;
    }
    t
}

/// `FUN_005bfb00`, in place: drop what lies outside `[lo, hi]`, cut the
/// boundary segments with `v' = (w'/w) v`.
fn clip(s: &mut Dist, lo: f32, hi: f32) {
    let n = s.x.len();
    let mut i = 0;
    while i < n && !(s.x[i] >= lo) {
        i += 1;
    }
    if i == n {
        // Every knot is below lo. The binary reads x[n], which in the
        // allocator's layout is w[0]; when that is above lo the struct
        // collapses to the single knot lo.
        s.x = if n >= 2 && s.w[0] > lo && s.x[n - 1] < lo {
            vec![lo]
        } else {
            vec![]
        };
        s.w.clear();
        s.v.clear();
        return;
    }
    if i > 0 {
        if s.x[i] > lo && s.x[i - 1] < lo {
            i -= 1;
            s.x[i] = lo;
            let wo = s.w[i];
            s.w[i] = s.x[i + 1] - lo;
            s.v[i] = (s.w[i] / wo) * s.v[i];
        }
        s.x.drain(..i);
        s.w.drain(..i.min(s.w.len()));
        s.v.drain(..i.min(s.v.len()));
    }
    let n = s.x.len();
    let mut k = 0;
    while k < n && s.x[k] <= hi {
        k += 1;
    }
    if k < n && k > 0 && s.x[k] > hi && s.x[k - 1] < hi {
        s.x[k] = hi;
        let wo = s.w[k - 1];
        s.w[k - 1] = hi - s.x[k - 1];
        s.v[k - 1] = (s.w[k - 1] / wo) * s.v[k - 1];
        k += 1;
    }
    s.x.truncate(k);
    s.w.truncate(k.saturating_sub(1));
    s.v.truncate(k.saturating_sub(1));
}

/// `FUN_005bfc30`: a segment `[lo, x0]` of mass `m` in front, if `lo < x0`.
fn with_left(src: &Dist, lo: f32, m: f32) -> Dist {
    let mut d = src.clone();
    if let Some(&x0) = src.x.first() {
        if lo < x0 {
            d.x.insert(0, lo);
            d.w.insert(0, x0 - lo);
            d.v.insert(0, m);
        }
    }
    d
}

/// `FUN_005bfce0`: a segment `[x_last, hi]` of mass `m` behind, if
/// `hi > x_last`.
fn with_right(src: &Dist, hi: f32, m: f32) -> Dist {
    let mut d = src.clone();
    if let Some(&xl) = src.x.last() {
        if !(hi <= xl) {
            d.w.push(hi - xl);
            d.x.push(hi);
            d.v.push(m);
        }
    }
    d
}

/// `FUN_005bfda0`: clip to `[x0 + e, x_last]`, `e = (x_last - x0) * 1e-4`,
/// and put a sliver `[x0, x0 + e]` of mass `m` in front.
fn squeeze_left(src: &Dist, m: f32) -> Dist {
    let (x0, xl) = (src.x[0], src.x[src.x.len() - 1]);
    let e = (xl - x0) * F1E4;
    let mut d = src.clone();
    let lo = e + x0;
    clip(&mut d, lo, xl);
    d.x.insert(0, x0);
    d.w.insert(0, lo - x0);
    d.v.insert(0, m);
    d
}

/// `FUN_005bfe60`: the mirror of [`squeeze_left`].
fn squeeze_right(src: &Dist, m: f32) -> Dist {
    let (x0, xl) = (src.x[0], src.x[src.x.len() - 1]);
    let e = (xl - x0) * F1E4;
    let mut d = src.clone();
    let hi = xl - e;
    clip(&mut d, x0, hi);
    d.w.push(xl - hi);
    d.x.push(xl);
    d.v.push(m);
    d
}

/// `FUN_005bef10`: the union of the two knot sets (an equal knot counted
/// once); each new segment's mass from A's and B's masses over it (mode 0:
/// `(1-t) a + t b`; mode 2: `a` times B's segment mass), trimmed to the
/// first..last segment with mass above 0.
fn merge(a: &Dist, b: &Dist, mode: u32, t: f32) -> Dist {
    let (mut ox, mut ow, mut ov) = (Vec::new(), Vec::new(), Vec::new());
    let mut nmax = a.x.len() + b.x.len();
    let (mut ia, mut ib) = (0usize, 0usize);
    let mut ax = a.x.first().copied().unwrap_or(FLT_MAX);
    let mut bx = b.x.first().copied().unwrap_or(FLT_MAX);
    let (mut av, mut ainv, mut bv, mut binv) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut prev = 1e10f32;
    let (mut first, mut last) = (0usize, 0usize);
    let mut j = 0usize;
    while j < nmax {
        let d = ax - bx;
        let (x, adv_a, adv_b) = if d < 0.0 {
            (ax, true, false)
        } else if d == 0.0 {
            nmax -= 1;
            (ax, true, true)
        } else {
            (bx, false, true)
        };
        if j > 0 {
            let wseg = x - prev;
            ow.push(wseg);
            let ma = (ainv * wseg) * av;
            let mb = (wseg * binv) * bv;
            let val = if mode == 0 {
                (1.0 - t) * ma + mb * t
            } else {
                ma * bv
            };
            if val > 0.0 {
                if last == 0 {
                    first = j - 1;
                }
                last = j;
            }
            ov.push(val);
        }
        ox.push(x);
        if adv_a {
            ia += 1;
            if ia < a.x.len() {
                ax = a.x[ia];
                av = a.v[ia - 1];
                ainv = 1.0 / a.w[ia - 1];
            } else {
                ax = FLT_MAX;
                av = 0.0;
                ainv = 0.0;
            }
        }
        if adv_b {
            ib += 1;
            if ib < b.x.len() {
                bx = b.x[ib];
                bv = b.v[ib - 1];
                binv = 1.0 / b.w[ib - 1];
            } else {
                bx = FLT_MAX;
                bv = 0.0;
                binv = 0.0;
            }
        }
        prev = x;
        j += 1;
    }
    let hi = (last + 1).min(ox.len());
    Dist {
        x: ox[first.min(hi)..hi].to_vec(),
        w: ow[first.min(last)..last.min(ow.len())].to_vec(),
        v: ov[first.min(last)..last.min(ov.len())].to_vec(),
    }
}

/// `FUN_005bf930`: `m+1` positions splitting the mass into `m` equal parts
/// (`out[0] = x0`, `out[m] = x_last`).
fn sample(s: &Dist, m: usize) -> Vec<f32> {
    let tot = mass(s);
    let x0 = s.x.first().copied().unwrap_or(0.0);
    let mut out = vec![x0];
    let (mut cx, mut xv) = (x0, x0);
    let (mut big_a, mut dens, mut rem) = (1.0f32, 1.0f32, 0.0f32);
    let mf = m as f32;
    let (mut xi, mut wi) = (1usize, 0usize);
    for _ in 0..m.saturating_sub(1) {
        if big_a > rem {
            let mut a = big_a;
            loop {
                let (Some(&w), Some(&vv), Some(&nxt)) = (s.w.get(wi), s.v.get(wi), s.x.get(xi))
                else {
                    break;
                };
                a -= rem;
                rem = w;
                wi += 1;
                xi += 1;
                a /= dens;
                dens = (rem * tot) / (mf * vv);
                a *= dens;
                xv = cx + a;
                cx = nxt;
                if !(a > rem) {
                    break;
                }
            }
            big_a = a;
        }
        out.push(xv);
        xv += dens;
        big_a += dens;
    }
    out.push(s.x.last().copied().unwrap_or(x0));
    out
}

/// The column distribution `0x90ccbc`: the grid's x knots, widths
/// `0x92c618[i] = x[i+1] - x[i]` (`FUN_005bb870`), masses from `0x684134`.
pub fn base_dist(x_knots: &[f32]) -> Dist {
    let n = x_knots.len();
    Dist {
        x: x_knots.to_vec(),
        w: (0..n.saturating_sub(1))
            .map(|i| x_knots[i + 1] - x_knots[i])
            .collect(),
        v: (0..n.saturating_sub(1))
            .map(|i| COL_WEIGHTS.get(i).copied().unwrap_or(1.0))
            .collect(),
    }
}

/// `FUN_005be2b0` as the probe runs it: stage 2, phase 1, ripple off. For
/// Rush .. BigSurge slot 1 at stage 2 is slot 2 with `s = 1` and the cached
/// span ([`super::surface::cached_span`]); for the Tongues, the second shape.
fn probe_line(setup: &WaveSetup, m: usize, x: f32, flip: bool) -> f32 {
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    let v = if flip { (xhi + xlo) - x } else { x };
    let obj = &setup.modes[m];
    let r = if m < 4 {
        let span = super::surface::cached_span(setup, m as u32);
        let u = (v - obj.origin) + 0.0 * span;
        let mut t = if u > 0.0 { u } else { 0.0 };
        if !(t < span) {
            t = span;
        }
        (obj.curve.eval(t) + v) - t
    } else {
        obj.second.as_ref().map_or(v, |s| s.eval(v))
    };
    let r = if r < xlo {
        xlo
    } else if r > xhi {
        xhi
    } else {
        r
    };
    let w = xhi - xlo;
    let s = (r - xlo) / w;
    s * w + xlo
}

/// `FUN_005bd2e0` for mode `m`: walk x across the grid in steps of
/// `mass(base) * w / (v * 200)` of the base segment the breaking line is
/// in, and put a knot wherever the line leaves that segment, its mass the
/// number of steps since the last knot.
pub fn mode_dist(setup: &WaveSetup, m: usize, base: &Dist, flip: bool) -> Dist {
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    let n = base.x.len();
    let tot = mass(base);
    let (mut xs, mut ws, mut vs) = (vec![xlo], Vec::new(), Vec::new());
    let (mut x, mut out, mut cnt, mut it, mut seg) = (xlo, false, 0u32, 0u32, 0usize);
    while x <= xhi {
        let xq = if flip { (xhi + xlo) - x } else { x };
        let l = probe_line(setup, m, xq, flip);
        if it > 0 && (l < base.x[seg] || l > base.x[seg + 1]) {
            out = true;
        }
        let (mut lo, mut hi) = (0usize, n - 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if base.x[mid] >= l {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        seg = lo;
        let step = (tot * base.w[seg]) / (base.v[seg] * PROBE_STEPS as f32);
        if out {
            xs.push(x);
            ws.push(xs[xs.len() - 1] - xs[xs.len() - 2]);
            vs.push(cnt as f32);
            cnt = 0;
            out = false;
        }
        x = step + x;
        it += 1;
        cnt += 1;
        if it > 1_000_000 {
            break;
        }
    }
    if !(xs[xs.len() - 1] > xhi) {
        xs.push(xhi);
        ws.push(xs[xs.len() - 1] - xs[xs.len() - 2]);
        vs.push(cnt as f32);
    } else {
        let k = xs.len() - 1;
        xs[k] = xhi;
        if k > 0 {
            ws[k - 1] = xs[k] - xs[k - 1];
        }
    }
    Dist {
        x: xs,
        w: ws,
        v: vs,
    }
}

/// `FUN_005bf230`, column half (flags `0x6842cc` clear, `0x6842d0`,
/// `0x6842d4`, `0x6842d8` set): the `COLUMNS + 1` positions at
/// `0x951088`. `body_x` is the active player's body x (`None`: no player).
#[allow(clippy::too_many_arguments)]
pub fn render_cols(
    base: &Dist,
    wphase: u32,
    wk: f32,
    stage: u32,
    sk: f32,
    mode_dist: &Dist,
    body_x: Option<f32>,
    xlo: f32,
    xhi: f32,
    flip: bool,
) -> Vec<f32> {
    let count = COLUMNS;
    let w = xhi - xlo;
    let mut e = base.clone();
    if wphase == 0 && wk < 1.0 {
        let mut s = shifted(base, 1.0, -(w * (1.0 - wk)));
        let s1 = mass(&s);
        clip(&mut s, xlo, xhi);
        let s2 = mass(&s);
        let m = ((1.0 - wk) * F02) * s1;
        let b = with_right(&s, xhi, m);
        let r = (s1 - s2) - m;
        // With no mass left to squeeze the binary reads an unfilled
        // struct; no recording reaches it, and the swept table stands.
        e = if r > 0.0 && !b.x.is_empty() {
            squeeze_left(&b, r)
        } else {
            b
        };
    } else if wphase == 2 && wk > 0.0 {
        let mut s = shifted(base, 1.0, w * wk);
        let s1 = mass(&s);
        clip(&mut s, xlo, xhi);
        let s2 = mass(&s);
        let m = (F02 * wk) * s1;
        let b = with_left(&s, xlo, m);
        let r = (s1 - s2) - m;
        e = if r > 0.0 && !b.x.is_empty() {
            squeeze_right(&b, r)
        } else {
            b
        };
    }
    match stage {
        1 => e = merge(&e, mode_dist, 0, sk),
        2..=4 => e = mode_dist.clone(),
        5 => e = merge(&e, mode_dist, 0, 1.0 - sk),
        _ => {}
    }
    if let (Some(bx), false) = (body_x, e.x.is_empty()) {
        let lo = xlo + F01;
        let hi = xhi - F01;
        let c = if bx > lo { bx } else { lo };
        let mut xb = if !(c < hi) {
            hi
        } else if bx > lo {
            bx
        } else {
            lo
        };
        if flip {
            xb = (xlo + xhi) - xb;
        }
        let h = (w * FOCUS_FRAC) * 0.5;
        let (x0, xl) = (e.x[0], e.x[e.x.len() - 1]);
        let (a, b) = (x0 + F01, xb - h);
        let x1 = if a > b { a } else { b };
        let (a2, b2) = (xl - F01, h + xb);
        let x2 = if a2 < b2 { a2 } else { b2 };
        let f = Dist {
            x: vec![x0, x1, x2, xl],
            w: vec![x1 - x0, x2 - x1, xl - x2],
            v: vec![1.0, FOCUS_WEIGHT, 1.0],
        };
        e = merge(&e, &f, 2, 0.0);
    }
    let mut out = sample(&e, count);
    out.resize(count + 1, out.last().copied().unwrap_or(xhi));
    if flip {
        let s = xlo + xhi;
        let pre = out.clone();
        for i in 0..=count / 2 {
            out[i] = s - pre[count - i];
            out[count - i] = s - pre[i];
        }
    }
    out
}

// ---------------------------------------------------------------------------
// The state
// ---------------------------------------------------------------------------

/// One `.BEACH` row's schedule: its life and its break keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub life: f32,
    pub keyframes: Vec<Keyframe>,
}

/// The wave build's products for one row (`FUN_005bb870`): the speeds
/// constants (`FUN_005bbb30`), the grid box and the column distributions
/// (`FUN_005bd140`).
#[derive(Debug, Clone, PartialEq)]
pub struct Build {
    pub sx: f32,
    pub sz: f32,
    pub bc0: f32,
    pub bb8: f32,
    pub ex: f32,
    pub ez: f32,
    pub xlo: f32,
    pub xhi: f32,
    pub flip: bool,
    pub base: Dist,
    pub dists: Vec<Dist>,
}

impl Build {
    /// From the shipped tables. `flip` is the break flag the wave start
    /// sets (`0x952a20`, BEACHDATA's column 7).
    pub fn new(setup: &WaveSetup, flip: bool) -> Result<Build> {
        let rec = setup.wavedata.as_ref().ok_or_else(|| Error::Grammar {
            detail: format!(
                "{} wave {}: no WAVEDATA record",
                setup.beach, setup.wave_slot
            ),
        })?;
        let r = |i: usize| rec.float(i).unwrap_or(0.0);
        let (xlo, xhi, zlo, zhi) = (setup.xlo, setup.xhi, setup.zlo, setup.zhi);
        // FUN_005bbb30.
        let a = if flip { r(2) } else { -r(2) };
        let sx = a / (xhi - xlo);
        let sz = r(3) / (zhi - zlo);
        let base = base_dist(&setup.x_knots);
        let dists = (0..6).map(|m| mode_dist(setup, m, &base, flip)).collect();
        Ok(Build {
            sx,
            sz,
            bc0: r(6) * sx,
            bb8: r(7) * sz,
            ex: r(8),
            ez: r(9),
            xlo,
            xhi,
            flip,
            base,
            dists,
        })
    }
}

/// `FUN_005c23e0`: the break state as its readers copy it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreakState {
    /// `+0`: `stage != 0`.
    pub active: bool,
    /// `+4`: the current keyframe's chosen mode.
    pub mode: u32,
    /// `+8`: `(stage active ? D[5] + S[5] : S[1]) - clock`.
    pub remaining: f32,
    /// `+0xc`.
    pub stage: u32,
    /// `+0x10`.
    pub sk: f32,
}

/// The timeline state: the 13 `wave` words, `c`, and what the tick keeps
/// outside the recording.
pub struct Timeline {
    pub clock: f32,
    pub wphase: u32,
    pub wk: f32,
    pub phase: f32,
    pub phase_z: f32,
    pub rate: f32,
    pub vel: f32,
    pub life: f32,
    pub wave: u32,
    pub stage: u32,
    pub sk: f32,
    pub mode: u32,
    pub flip: u32,
    /// `0x948cac` (wave2 `+0`).
    pub c: f32,
    /// `0x948cc4`.
    pub vz: f32,
    /// `0x938764`, `0x93875c`.
    pub fx: f32,
    pub fz: f32,
    /// `0x952a34` life start, `0x952a30` life progress.
    pub ls: f32,
    pub lk: f32,
    /// `0x952a48` phase starts, `0x952a3c` phase lengths.
    pub ps: [f32; 3],
    pub pd: [f32; 3],
    /// Each mode object's durations (`*(obj+4)`) and stage starts (`+8`).
    pub durations: [[f32; 6]; 6],
    pub starts: [[f32; 6]; 6],
    /// The keyframe cursor (`0x938748`), an index into the row's keyframes;
    /// slots past the count read as zero ("Rush at time 0").
    pub cursor: usize,
    /// `0x71c084` (infinite session time) and `[0x71c080] - [0x71c07c]`.
    pub infinite: bool,
    pub remaining: f32,
    /// The wave-build constants of the current wave.
    pub sx: f32,
    pub sz: f32,
    pub bc0: f32,
    pub bb8: f32,
    pub ex: f32,
    pub ez: f32,
    /// Per `.BEACH` row: the schedule, and the build (`None` when not loaded).
    pub rows: Vec<Row>,
    pub builds: Vec<Option<Build>>,
    /// The current wave's rolled outcome per keyframe (`None`: not drawn
    /// yet).
    pub chosen: Vec<Option<u32>>,
    pub rolls: Rolls,
    /// The render columns (`0x951088`, `COLUMNS + 1`; empty before the
    /// first computation).
    pub cols: Vec<f32>,
    /// Paths this port does not follow that were reached (cleared by the
    /// caller).
    pub notes: Vec<String>,
}

impl Timeline {
    /// Nothing loaded: every field zero, the image's duration tables, no
    /// rows or builds, rolls from an LCG seeded 0.
    pub fn bare() -> Timeline {
        Timeline {
            clock: 0.0,
            wphase: 0,
            wk: 0.0,
            phase: 0.0,
            phase_z: 0.0,
            rate: 0.0,
            vel: 0.0,
            life: 0.0,
            wave: 0,
            stage: 0,
            sk: 0.0,
            mode: 0,
            flip: 0,
            c: 0.0,
            vz: 0.0,
            fx: 0.0,
            fz: 0.0,
            ls: 0.0,
            lk: 0.0,
            ps: [0.0; 3],
            pd: [0.0; 3],
            durations: DURATIONS,
            starts: [[0.0; 6]; 6],
            cursor: 0,
            infinite: true,
            remaining: 0.0,
            sx: 0.0,
            sz: 0.0,
            bc0: 0.0,
            bb8: 0.0,
            ex: 0.0,
            ez: 0.0,
            rows: Vec::new(),
            builds: Vec::new(),
            chosen: Vec::new(),
            rolls: Rolls::Lcg(0),
            cols: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// The schedule and builds of the beach's rows, from one setup per
    /// loaded row (each knows its slot; at least one). Not started: call
    /// [`Timeline::start`].
    pub fn new(setups: &[&WaveSetup], rolls: Rolls) -> Result<Timeline> {
        let first = setups.first().ok_or_else(|| Error::Grammar {
            detail: "timeline: no wave setup".into(),
        })?;
        let n = setups
            .iter()
            .map(|s| s.beach_rows.max(s.wave_slot + 1))
            .max()
            .unwrap_or(1) as usize;
        let mut t = Timeline::bare();
        t.rolls = rolls;
        t.rows = vec![
            Row {
                life: 1000.0,
                keyframes: Vec::new(),
            };
            n
        ];
        t.builds = vec![None; n];
        let flip = first.beach_row.as_ref().is_some_and(|r| r.breaks_right());
        for s in setups {
            let i = s.wave_slot as usize;
            t.rows[i] = Row {
                life: s.row.life,
                keyframes: s
                    .breaks
                    .as_ref()
                    .map(|b| b.keyframes.clone())
                    .unwrap_or_default(),
            };
            t.builds[i] = Some(Build::new(s, flip)?);
        }
        t.flip = u32::from(flip);
        Ok(t)
    }

    /// The timeline state at a recorded frame (WAVE_TIMELINE.md section 7,
    /// "Starting from a record"): the 13 words, `c` and the stage starts
    /// from the recording; the life laid at clock 0; the keyframe cursor and
    /// `D[mode][0]` from the keyframe whose time gives the recorded starts;
    /// `fx`, `fz` 0; infinite time. The wave constants come from the record's
    /// row's build, with the record's break flag.
    pub fn from_wave(setups: &[&WaveSetup], w: &WaveGlobals, rolls: Rolls) -> Result<Timeline> {
        let mut t = Timeline::new(setups, rolls)?;
        let word = |i: usize| {
            w.raw
                .get(4 * i..4 * i + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let fw = |i: usize| f32::from_bits(word(i));
        t.clock = fw(0);
        t.wphase = word(1);
        t.wk = fw(2);
        t.phase = fw(3);
        t.phase_z = fw(4);
        t.rate = fw(5);
        t.vel = fw(6);
        t.life = fw(7);
        t.wave = word(8);
        t.stage = word(9);
        t.sk = fw(10);
        t.mode = word(11);
        t.flip = word(12);
        let extra = w.extra.as_deref().unwrap_or(&[]);
        let ef = |o: usize| {
            extra
                .get(o..o + 4)
                .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        t.c = ef(w2::C);
        for m in 0..6 {
            for i in 0..6 {
                t.starts[m][i] = ef(w2::MODES + w2::MODE_SIZE * m + w2::STARTS + 4 * i);
            }
        }
        let flip = t.flip & 0xff != 0;
        if let Some(Some(b)) = t.builds.get(t.wave as usize) {
            if b.flip != flip {
                let s = setups
                    .iter()
                    .find(|s| s.wave_slot == t.wave)
                    .expect("a build has its setup");
                t.builds[t.wave as usize] = Some(Build::new(s, flip)?);
            }
        }
        t.load_build();
        // The life began at clock 0 (lives are 1000 s: no life has ended).
        let clock = t.clock;
        t.clock = 0.0;
        t.ls = 0.0;
        t.life_phases();
        t.clock = clock;
        t.wphase = word(1);
        t.wk = fw(2);
        // The installed keyframe: the one whose time gives the recorded
        // starts.
        let m = (t.mode as usize).min(5);
        let (s0, s1) = (t.starts[m][0], t.starts[m][1]);
        let times: Vec<f32> = t.row().keyframes.iter().map(|k| k.time).collect();
        let j = match_install(&times, 0, s0, t.mode, s0, s1).ok_or_else(|| Error::Grammar {
            detail: format!("timeline: no keyframe gives the recorded starts {s0}, {s1}"),
        })?;
        let tj = times.get(j).copied().unwrap_or(0.0);
        let d = tj - s0;
        t.durations[m][0] = if d != 0.0 { d } else { 1.0 };
        // Zero slots all match alike. A zero slot installed after clock 0 but
        // inside the build phase can only follow the zero slot installed at
        // the wave start, so the cursor is one past the first zero slot.
        t.cursor = if j >= times.len() && s0 != 0.0 && s0 < t.ps[1] {
            times.len() + 1
        } else {
            j
        };
        t.chosen = vec![None; times.len()];
        for c in t.chosen.iter_mut().take(j.min(times.len())) {
            *c = Some(6);
        }
        if j < times.len() {
            t.chosen[j] = Some(t.mode);
        }
        Ok(t)
    }

    fn row(&self) -> &Row {
        static EMPTY: Row = Row {
            life: 1000.0,
            keyframes: Vec::new(),
        };
        self.rows.get(self.wave as usize).unwrap_or(&EMPTY)
    }

    fn load_build(&mut self) {
        match self.builds.get(self.wave as usize) {
            Some(Some(b)) => {
                self.sx = b.sx;
                self.sz = b.sz;
                self.bc0 = b.bc0;
                self.bb8 = b.bb8;
                self.ex = b.ex;
                self.ez = b.ez;
                self.flip = u32::from(b.flip);
            }
            _ => self
                .notes
                .push(format!("not loaded: wave row {} (no build)", self.wave)),
        }
    }

    /// Reseed the generator (the respawn reseeds it after its wave start,
    /// `0x4da11b`). No effect on fed rolls.
    pub fn reseed(&mut self, seed: u32) {
        if let Rolls::Lcg(s) = &mut self.rolls {
            *s = seed;
        }
    }

    /// `FUN_005bdd00` and the session start: `wave := w`, then the wave
    /// start. The render columns are computed for the new state.
    pub fn start(&mut self, w: u32, body_x: Option<f32>) {
        self.wave = w;
        self.wave_start();
        self.render(body_x, None);
    }

    /// `FUN_005be040` (from the respawn, `FUN_005bdfd0(1)`, and the life
    /// end): the next row, cyclically, and its wave start. Returns quietly,
    /// as the binary does, only when the session time is finite and
    /// negative. The render columns are recomputed after the start, with the
    /// (respawned) body x.
    pub fn next_wave(&mut self, body_x: Option<f32>) {
        if self.life_end() {
            self.render(body_x, None);
        }
    }

    /// `FUN_00577840(dt, advance)` from `FUN_00517340` (`0x517483..0x5174be`,
    /// before the wave tick, single player): the session clock `0x71c07c`
    /// advances by the step (1/60 when `0x71c088 & 1`, else `dt`; the
    /// session's `dt` is always 1/60) unless `frozen`: the rider in mode 3
    /// or state 7, read before the frame's rider update (CARRIED.md 4).
    /// `remaining` is `[0x71c080] - [0x71c07c]`.
    pub fn session_clock(&mut self, dt: f32, frozen: bool) {
        if !frozen {
            self.remaining -= dt;
        }
    }

    /// `FUN_005778c0(0x71c07c + s)`: a penalty of `s` seconds on the
    /// session clock (the duck dive's +5, the crash's +10).
    pub fn penalise(&mut self, s: f32) {
        self.remaining -= s;
    }

    /// The restart's gate (`FUN_005be040`, `0x5be040..0x5be060`): infinite
    /// session time, or `[0x71c080] - [0x71c07c]` not below 0.
    pub fn restart_allowed(&self) -> bool {
        // 0x5be055: fcomp 0; test ah, 5; jnp ret -- returns only when T < 0.
        self.infinite || !(self.remaining < 0.0)
    }

    fn life_end(&mut self) -> bool {
        if self.restart_allowed() {
            let n = self.rows.len().max(1) as u32;
            self.wave = (self.wave + 1) % n;
            self.wave_start();
            true
        } else {
            false
        }
    }

    /// `FUN_005bdd10`, the timeline part, and the wave build's constants.
    fn wave_start(&mut self) {
        let mut life = self.row().life;
        if life < MIN_LIFE {
            life = MIN_LIFE;
            if let Some(r) = self.rows.get_mut(self.wave as usize) {
                r.life = life;
            }
        }
        self.lk = 0.0;
        self.ls = 0.0;
        self.life = life;
        self.clock = 0.0;
        self.life_phases();
        // FUN_005bddf0: one draw per keyframe, in keyframe order.
        let n = self.row().keyframes.len();
        self.chosen = vec![None; n];
        if let Rolls::Lcg(state) = &mut self.rolls {
            let mut g = Lcg::new(*state);
            let ks = &self.rows[self.wave as usize].keyframes;
            for (c, k) in self.chosen.iter_mut().zip(ks) {
                *c = Some(roll_keyframe(&k.weights, g.next_draw()));
            }
            *state = g.state;
        }
        self.cursor = 0;
        self.mode = self.keyframe(0).0;
        self.skip_none();
        let t = self.keyframe(self.cursor).1;
        self.install(t - self.clock);
        self.load_build();
    }

    /// `(chosen, time)` of keyframe `j` of the current row; slots past the
    /// count hold zeros (Rush at time 0, WAVE_TIMELINE.md section 3).
    fn keyframe(&mut self, j: usize) -> (u32, f32) {
        let n = self.row().keyframes.len();
        if j < n {
            let time = self.row().keyframes[j].time;
            if self.chosen.len() < n {
                self.chosen.resize(n, None);
            }
            let c = match self.chosen[j] {
                Some(c) => c,
                None => {
                    let q = RollQuery {
                        wave: self.wave,
                        keyframe: j,
                        clock: self.clock,
                    };
                    let c = match &mut self.rolls {
                        Rolls::Lcg(state) => {
                            let mut g = Lcg::new(*state);
                            let w = self.rows[self.wave as usize].keyframes[j].weights;
                            let c = roll_keyframe(&w, g.next_draw());
                            *state = g.state;
                            c
                        }
                        Rolls::Fed(f) => f(q),
                    };
                    self.chosen[j] = Some(c);
                    c
                }
            };
            return (c, time);
        }
        if j >= 8 {
            // Inference: past slot 7 the binary reads the next break
            // record's header; no recording reaches it.
            self.notes
                .push("not ported: keyframe cursor past slot 8".into());
        }
        (0, 0.0)
    }

    /// `FUN_005bd8a0`: walk past keyframes that rolled no mode (6).
    fn skip_none(&mut self) {
        while self.mode == 6 {
            self.cursor += 1;
            self.mode = self.keyframe(self.cursor).0;
        }
    }

    /// `FUN_005bd860`.
    fn next_keyframe(&mut self) {
        self.cursor += 1;
        self.mode = self.keyframe(self.cursor).0;
        self.skip_none();
        let t = self.keyframe(self.cursor).1;
        self.install(t - self.clock);
    }

    /// `FUN_005bd8d0`.
    fn install(&mut self, d: f32) {
        let m = self.mode as usize;
        let t = if self.infinite { 0.0 } else { self.remaining };
        self.durations[m][0] = if d != 0.0 { d } else { t + 1.0 };
        self.starts[m][0] = 0.0 + self.clock;
        for i in 1..6 {
            self.starts[m][i] = self.durations[m][i - 1] + self.starts[m][i - 1];
        }
        self.stage = 0;
        self.sk = 0.0;
    }

    /// `FUN_005bdf00`.
    fn life_phases(&mut self) {
        let a = self.life - self.clock;
        let (mut d0, mut d2) = (BUILD_TIME, CLOSE_TIME);
        let mut d1 = (a - d0) - d2;
        if d1 < 0.0 {
            let h = a * 0.5;
            d0 = h;
            d2 = h;
            d1 = 0.0;
        }
        self.pd = [d0, d1, d2];
        self.wphase = 0;
        self.wk = 0.0;
        let p0 = self.clock;
        let p1 = p0 + d0;
        self.ps = [p0, p1, p1 + d1];
    }

    /// `FUN_005beac0`.
    fn speeds(&mut self, dt: f32) {
        let p = self.wk;
        match self.wphase {
            0 => {
                let a = 1.0 - p;
                self.vel = ((self.ex * a + 1.0) * p) * self.bc0;
                self.vz = ((a * self.ez + 1.0) * p) * self.bb8;
            }
            1 => {
                self.vel = self.bc0;
                self.vz = self.bb8;
            }
            2 => {
                let a = 1.0 - p;
                self.vel = self.bc0 * a;
                self.vz = a * self.bb8;
            }
            _ => {}
        }
        if self.stage == 5 {
            let d5 = self.durations[(self.mode as usize).min(5)][5];
            self.vel = self.sx / d5 + self.bc0;
        }
        if self.flip != 0 {
            self.vel = -self.vel;
        }
        let frac = |v: f32| {
            let r = v - ftol(v) as f32;
            if r < 0.0 { r + 1.0 } else { r }
        };
        self.fx = frac(dt * self.vel + self.fx);
        self.fz = frac(dt * self.vz + self.fz);
        self.rate = self.vel / self.sx;
        self.c = self.vz / self.sz;
        self.phase = dt * self.rate + self.phase;
        self.phase_z = dt * self.c + self.phase_z;
    }

    /// `FUN_005bece0` (flags `0x6841f8, 0x6841f0, 0x6842ac, 0x68427c,
    /// 0x6841f4` clear, as in the image).
    fn stages(&mut self) {
        self.lk = (self.clock - self.ls) / (self.life - self.ls);
        if self.lk >= 1.0 {
            self.life_end();
        }
        let ph = (self.wphase as usize).min(2);
        self.wk = (self.clock - self.ps[ph]) / self.pd[ph];
        if self.wk >= 1.0 {
            // FUN_005bdfb0.
            self.wphase = (self.wphase + 1) % 3;
            self.wk = 0.0;
        }
        let st = self.stage as usize;
        let m = (self.mode as usize).min(5);
        let (d, s) = (self.durations[m], self.starts[m]);
        let t = if self.infinite { 0.0 } else { self.remaining };
        let end = ((d[5] + s[5]) - self.clock) + 15.0;
        let done = if d[st.min(5)] == 0.0 {
            self.sk = 1.0;
            true
        } else {
            self.sk = (self.clock - s[st.min(5)]) / d[st.min(5)];
            self.sk >= 1.0
        };
        if done && (self.infinite || !(t <= end) || st != 0) {
            self.advance();
        }
    }

    /// `FUN_005beec0`.
    fn advance(&mut self) {
        if self.stage != 0 || self.wphase == 1 {
            self.stage = (self.stage + 1) % 6;
            self.sk = 0.0;
            if self.stage != 0 {
                return;
            }
        }
        self.next_keyframe();
    }

    /// The render columns from the given state (`FUN_005bf230`); `pre` is
    /// `(wphase, wk, stage, sk, mode)` as the previous tick left them, `None`
    /// for the current state.
    fn render(&mut self, body_x: Option<f32>, pre: Option<(u32, f32, u32, f32, u32)>) {
        let (ph, wk, st, sk, mode) =
            pre.unwrap_or((self.wphase, self.wk, self.stage, self.sk, self.mode));
        if let Some(Some(b)) = self.builds.get(self.wave as usize) {
            let dist = &b.dists[(mode as usize).min(5)];
            self.cols = render_cols(
                &b.base,
                ph,
                wk,
                st,
                sk,
                dist,
                body_x,
                b.xlo,
                b.xhi,
                self.flip & 0xff != 0,
            );
        }
    }

    /// Recompute the render columns for the current state, as the wave start
    /// does after the respawn has moved the body (`FUN_005bdd10`'s tail).
    pub fn recompute_columns(&mut self, body_x: Option<f32>) {
        self.render(body_x, None);
    }

    /// `FUN_005bb5d0`, one frame: the clock, the render columns (from the
    /// state the previous tick left, with the active body's x), the speeds
    /// and the stage machine. The respawn's wave start comes after the
    /// rider, in the same frame ([`Timeline::next_wave`]).
    pub fn tick(&mut self, dt: f32, body_x: Option<f32>) {
        self.clock = dt + self.clock;
        let pre = (self.wphase, self.wk, self.stage, self.sk, self.mode);
        if body_x.is_some() || !self.cols.is_empty() {
            self.render(body_x, Some(pre));
        }
        self.speeds(dt);
        self.stages();
    }

    /// `FUN_005c23e0`: the break state for its readers (the rider's
    /// zone-16 veto copies it, `0x4b253a`).
    pub fn break_state(&self) -> BreakState {
        let m = (self.mode as usize).min(5);
        let (d, s) = (self.durations[m], self.starts[m]);
        let active = self.stage != 0;
        BreakState {
            active,
            mode: self.mode,
            remaining: (if active { d[5] + s[5] } else { s[1] }) - self.clock,
            stage: self.stage,
            sk: self.sk,
        }
    }

    /// Write the 13 words, `c`, the render columns and every mode's stage
    /// starts into `w` (a `wave2` region of [`w2::LEN`] bytes is made when
    /// there is none).
    pub fn write(&self, w: &mut WaveGlobals) {
        let words: [u32; 13] = [
            self.clock.to_bits(),
            self.wphase,
            self.wk.to_bits(),
            self.phase.to_bits(),
            self.phase_z.to_bits(),
            self.rate.to_bits(),
            self.vel.to_bits(),
            self.life.to_bits(),
            self.wave,
            self.stage,
            self.sk.to_bits(),
            self.mode,
            self.flip,
        ];
        w.raw = words.iter().flat_map(|v| v.to_le_bytes()).collect();
        w.clock = self.clock;
        w.phase = self.phase;
        w.rate = self.rate;
        w.stage = self.stage;
        w.break_right = self.flip == 1;
        let e = w.extra.get_or_insert_with(|| vec![0u8; w2::LEN]);
        if e.len() < w2::LEN {
            e.resize(w2::LEN, 0);
        }
        let mut put = |o: usize, v: f32| e[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(w2::C, self.c);
        for (i, v) in self.cols.iter().take(COLUMNS).enumerate() {
            put(w2::COLS + 4 * i, *v);
        }
        for m in 0..6 {
            for i in 0..6 {
                put(
                    w2::MODES + w2::MODE_SIZE * m + w2::STARTS + 4 * i,
                    self.starts[m][i],
                );
            }
        }
    }
}

/// The keyframe (from `j0`) whose install at `clock` gives the stage starts
/// `s0`, `s1` with mode `mode` (infinite time): `S[0] = clock` and
/// `clock + D[0] = S[1]`, `D[0] = time - clock` or 1. Slots past the count
/// are zero slots and only match Rush. `None` when no slot up to 8 does.
pub fn match_install(
    times: &[f32],
    j0: usize,
    clock: f32,
    mode: u32,
    s0: f32,
    s1: f32,
) -> Option<usize> {
    (j0..8).find(|&j| {
        let tj = times.get(j).copied().unwrap_or(0.0);
        let d = tj - clock;
        let d0 = if d != 0.0 { d } else { 1.0 };
        s0 == clock && clock + d0 == s1 && !(j >= times.len() && mode != 0)
    })
}

/// The wave's per-frame update on a wave region alone: the timeline state is
/// rebuilt from `wave` ([`Timeline::from_wave`], with `setup` as the only
/// row loaded), ticked once (render columns without a rider) and written
/// back. Rolls an install may need come from a generator seeded 0; a
/// session keeps a [`Timeline`] instead, which carries its rolls, cursor
/// and life phases from tick to tick.
pub fn tick(wave: &mut WaveGlobals, setup: &WaveSetup, dt: f32) {
    let Ok(mut t) = Timeline::from_wave(&[setup], wave, Rolls::Lcg(0)) else {
        return;
    };
    t.tick(dt, None);
    t.write(wave);
}

#[cfg(test)]
mod tests;
