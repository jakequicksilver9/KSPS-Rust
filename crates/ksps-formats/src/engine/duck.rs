//! The break-segment table at `0x90cce0` and the ratio `FUN_004d9ad0` the
//! duck dive reads (`tools/compare/DUCK.md` sections 0, 3, 4).
//!
//! Three lists of `0x80` bytes. Each list has an x span `lo..hi` fixed at
//! wave load (`FUN_005bcb20`), up to two segments of render columns whose
//! breaking line lies in the span, recomputed by every wave tick
//! (`FUN_005bcfe0`, step 9), and the segments' end points, written by the
//! wave draw (`FUN_005c07b0`) from the render columns. The rider reads the
//! counts this tick computed and the ends the last draw wrote.
//!
//! [`BreakTable`] keeps the table across frames as the binary does
//! ([`BreakTable::load`], [`BreakTable::tick`], [`BreakTable::draw`]); the
//! tube's readers of `FUN_004d9ad0` (`FUN_004da5f0`, `FUN_004d8b20`) can use
//! it and [`ratio`] as they stand. [`step_table`] rebuilds the table one step
//! reads from record N and the step's own wave (record N+1's, which ticks
//! before the rider).

use super::state::WaveGlobals;
use super::surface::{self, Globals, WaveSetup};
use super::timeline;

/// `0x6840c4`: the render columns the tick scans (`0..N-1`); the draw runs
/// `0..=N`, column `N` being the wave's `xhi`.
pub const NCOLS: usize = 50;
/// `0x68453c`: the segment hysteresis, as a share of the wave's x extent.
const MARGIN_SHARE: f32 = 0.02;
/// `0x62e3b4`.
const HALF: f32 = 0.5;
/// `FUN_005bcb20`'s lists: (type, mask). Type 0 tests the region plane
/// (`+0x2000`), type 1 the marker plane (`+0x2400`), with
/// `mask & (1 << (value & 31))`.
pub const LISTS: [(u32, u32); 3] = [(0, 8), (1, 4), (0, 0x200)];
/// Segments a list holds (`+0x1c..+0x28`); a third overwrites the next
/// fields (asm-only, never recorded).
pub const MAX_SEGMENTS: usize = 2;
/// `[0x66a020]`: the ratio's span scale.
pub const SPAN_SCALE: f32 = 2.1;
/// `[0x668338]`: the duck's clamp on the ratio (`0x4b3dd0..0x4b3e66`).
pub const RATIO_CLAMP: f32 = 0.8;
/// The marker columns and rows `S` is measured between: markers `0xc` and
/// `0x16` (the initialiser's stores at `0x5b9b6f`, `0x5b9c9b`).
const SPAN_MARKERS: [(f32, f32); 2] = [(8.0, 3.5), (10.0, 9.0)];

/// One list of the table.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct List {
    /// `+0x0c`, `+0x10` (`FUN_005bcb20`); `None` when no grid point carries
    /// the list's bit (the binary then reads outside the knot table,
    /// asm-only).
    pub span: Option<(f32, f32)>,
    /// `+0x1c..+0x28`: start and end render column of each segment
    /// (`FUN_005bcfe0`); -1 never matches a column.
    pub start: [i32; MAX_SEGMENTS],
    pub end: [i32; MAX_SEGMENTS],
    /// `+0x7c`: the segment count.
    pub n: usize,
    /// The x of each segment's ends `a`, `b` (`+0x4c + 0x18 i`,
    /// `+0x58 + 0x18 i`, `FUN_005c07b0`); `None` before any draw wrote it.
    pub a: [Option<f32>; MAX_SEGMENTS],
    pub b: [Option<f32>; MAX_SEGMENTS],
    /// The tick found more than [`MAX_SEGMENTS`] segments (asm-only).
    pub overflow: bool,
}

/// The table at `0x90cce0`: lists 0 (region 3), 1 (marker value 2) and 2
/// (region 9, the tube zone).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BreakTable {
    pub lists: [List; 3],
}

/// `FUN_005bcb20` for one list: the x span of the grid points whose plane
/// value has the mask's bit set.
fn span(setup: &WaveSetup, kind: u32, mask: u32) -> Option<(f32, f32)> {
    let (nx, nr) = (setup.cols, setup.rows);
    let xk = &setup.x_knots;
    let (mut xmin, mut xmax) = (usize::MAX, 0usize);
    for x in 0..nx {
        for r in 0..nr {
            let Some(pt) = setup.grid.point(x, r) else {
                continue;
            };
            let v = u32::from(if kind == 0 { pt.region } else { pt.marker });
            if mask & (1u32 << (v & 31)) != 0 {
                xmin = xmin.min(x);
                xmax = xmax.max(x);
            }
        }
    }
    if xmin == usize::MAX {
        return None;
    }
    let mid = |a: f32, b: f32| ((a as f64 + b as f64) * HALF as f64) as f32;
    let lo = if xmin == 0 { xk[0] } else { mid(xk[xmin - 1], xk[xmin]) };
    let hi = if xmax == nx - 1 { xk[xmax] } else { mid(xk[xmax + 1], xk[xmax]) };
    Some((lo, hi))
}

/// The breaking line at each render column (`0x948dd0`, `FUN_005bffb0`):
/// columns 0 and [`NCOLS`] are the wave's ends (swapped under flip).
pub fn lines(setup: &WaveSetup, g: &Globals, cols: &[f32]) -> Vec<f32> {
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    (0..=NCOLS)
        .map(|c| match c {
            0 => {
                if g.flip {
                    xhi
                } else {
                    xlo
                }
            }
            NCOLS => {
                if g.flip {
                    xlo
                } else {
                    xhi
                }
            }
            _ => surface::breaking_line(setup, g, cols[c]),
        })
        .collect()
}

/// The render columns a wave state holds (`0x951088`): `wave2 + 8`, 50
/// floats, then `xhi`. `None` without a `wave2` region.
pub fn recorded_columns(setup: &WaveSetup, w: &WaveGlobals) -> Option<Vec<f32>> {
    let e = w.extra.as_deref()?;
    let raw = e.get(8..8 + 4 * NCOLS)?;
    let mut cols: Vec<f32> = raw
        .chunks(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    cols.push(setup.xhi);
    Some(cols)
}

/// The render columns the next tick computes from `w`'s words
/// (`FUN_005bf230`: `wphase, wk, stage, sk, mode, flip`) and the body's x
/// (WAVE_TIMELINE.md 5.2), then `xhi`.
pub fn next_columns(setup: &WaveSetup, w: &WaveGlobals, body_x: f32) -> Vec<f32> {
    let g = Globals::from_wave(setup, w);
    let base = timeline::base_dist(&setup.x_knots);
    let dist = timeline::mode_dist(setup, (g.mode as usize).min(5), &base, g.flip);
    let mut cols = timeline::render_cols(
        &base,
        g.wphase,
        g.wphase_k,
        g.stage,
        g.stage_k,
        &dist,
        Some(body_x),
        setup.xlo,
        setup.xhi,
        g.flip,
    );
    cols.truncate(NCOLS);
    cols.resize(NCOLS, setup.xhi);
    cols.push(setup.xhi);
    cols
}

/// `S = 2.1 * |X(8.0) - X(10.0)|` (`FUN_004d9ad0`'s scale; markers `0xc`
/// and `0x16`, static: mirroring does not change the difference).
pub fn ratio_span(setup: &WaveSetup) -> f32 {
    let [(c0, r0), (c1, r1)] = SPAN_MARKERS;
    let a = setup.marker_point(c0, r0, false)[0];
    let b = setup.marker_point(c1, r1, false)[0];
    SPAN_SCALE * (a - b).abs()
}

impl BreakTable {
    /// The wave load: `FUN_005bcb20` (spans) and `FUN_005bcac0` (header
    /// points, not kept here). No segments, no ends.
    pub fn load(setup: &WaveSetup) -> BreakTable {
        let mut t = BreakTable::default();
        for (l, &(kind, mask)) in t.lists.iter_mut().zip(LISTS.iter()) {
            l.span = span(setup, kind, mask);
            l.start = [-1; MAX_SEGMENTS];
            l.end = [-1; MAX_SEGMENTS];
        }
        t
    }

    /// `FUN_005bcfe0` (wave tick step 9): each list's segments over the
    /// breaking line `lines` (from [`lines`]) and its count. The ends stay
    /// as the last draw left them.
    pub fn tick(&mut self, setup: &WaveSetup, lines: &[f32]) {
        let (xlo, xhi) = (setup.xlo, setup.xhi);
        let m = (xhi - xlo) as f64 * MARGIN_SHARE as f64 * HALF as f64;
        for l in &mut self.lists {
            let Some((lo, hi)) = l.span else {
                l.n = 0;
                continue;
            };
            let enter_lo = (m + lo as f64) as f32;
            let enter_hi = (hi as f64 - m) as f32;
            let leave_lo = (lo as f64 - m) as f32;
            let leave_hi = (m + hi as f64) as f32;
            let (mut inseg, mut inflag, mut outflag) = (false, false, false);
            let (mut start, mut end) = (-1i32, -1i32);
            let mut k = 0usize;
            let put = |k: usize, s: i32, e: i32, l: &mut List| {
                if k < MAX_SEGMENTS {
                    l.start[k] = s;
                    l.end[k] = e;
                } else {
                    l.overflow = true;
                }
            };
            l.overflow = false;
            let mut cur = -1i32;
            for (col, &v) in lines.iter().enumerate().take(NCOLS) {
                let col = col as i32;
                let inside = lo < v && v <= hi;
                if !inseg {
                    if !inside {
                        inflag = false;
                    } else if !inflag {
                        start = col;
                        inflag = true;
                    }
                    if v > enter_lo && v <= enter_hi {
                        inseg = true;
                        inflag = false;
                        cur = start;
                    }
                } else {
                    if !inside {
                        if !outflag {
                            end = col;
                            outflag = true;
                        }
                    } else {
                        outflag = false;
                    }
                    if v <= leave_lo || v > leave_hi {
                        put(k, cur, end, l);
                        k += 1;
                        inseg = false;
                        outflag = false;
                    }
                }
            }
            if inseg {
                put(k, cur, NCOLS as i32, l);
                k += 1;
            }
            l.n = k;
        }
    }

    /// `FUN_005c07b0` (the draw, every column `0..=50`), the x part: for
    /// each segment `i < n`, `a = cols[start]`, `b = cols[end]`. Ends past
    /// the count, and a start of -1, keep their old values.
    pub fn draw(&mut self, cols: &[f32]) {
        let at = |j: i32| usize::try_from(j).ok().and_then(|j| cols.get(j)).copied();
        for l in &mut self.lists {
            for i in 0..l.n.min(MAX_SEGMENTS) {
                if let Some(a) = at(l.start[i]) {
                    l.a[i] = Some(a);
                }
                if let Some(b) = at(l.end[i]) {
                    l.b[i] = Some(b);
                }
            }
        }
    }

    /// `FUN_004d9ad0(0, 0, 1e6)` at the board x `x` with span scale `s`
    /// ([`ratio_span`]), clamped as the duck clamps it (`0..=0.8`). Also
    /// returns whether a segment the count names had no end drawn yet
    /// (skipped).
    pub fn ratio(&self, x: f32, s: f32) -> (f32, bool) {
        let l = &self.lists[if self.lists[2].n != 0 { 2 } else { 1 }];
        let inv = 1.0f32 / s;
        let mut r = 1.0f32;
        let mut missing = false;
        for i in 0..l.n.min(MAX_SEGMENTS) {
            let (Some(a), Some(b)) = (l.a[i], l.b[i]) else {
                missing = true;
                continue;
            };
            if a <= x && x <= b {
                return (0.0, missing);
            }
            r = r.min((a - x).abs() * inv).min((x - b).abs() * inv);
        }
        (r.clamp(0.0, RATIO_CLAMP), missing)
    }
}

/// The table the rider step from record N to N+1 reads (DUCK.md 0, 4):
/// the ends as the draw after record N wrote them (record N's segments at
/// record N's columns), the counts as tick N+1 computed them (record N+1's
/// lines at its columns). `prev` is record N's wave, `next` the step's own
/// (record N+1's), `body_x` record N's body x.
///
/// Without `wave2` in record N the columns of tick N+1 stand in for record
/// N's (one tick late; DUCK.md 0, measured speed p95 7.1e-4); without it in
/// record N+1 they are rebuilt with `render_cols` from record N's words and
/// body x. `carried` holds ends past record N's count (play: the table kept
/// from the last draw); returns the table and whether the columns were
/// rebuilt.
pub fn step_table(
    setup: &WaveSetup,
    prev: &WaveGlobals,
    next: &WaveGlobals,
    body_x: f32,
    carried: Option<&BreakTable>,
) -> (BreakTable, bool) {
    let next_cols = recorded_columns(setup, next);
    let prev_cols = recorded_columns(setup, prev);
    let late = prev_cols.is_none();
    let next_cols = match next_cols {
        Some(c) => c,
        None => next_columns(setup, prev, body_x),
    };
    let prev_cols = prev_cols.unwrap_or_else(|| next_cols.clone());
    let loaded = BreakTable::load(setup);
    let same = |c: &&BreakTable| (0..3).all(|i| c.lists[i].span == loaded.lists[i].span);
    let mut t = carried.filter(same).copied().unwrap_or(loaded);
    let gp = Globals::from_wave(setup, prev);
    t.tick(setup, &lines(setup, &gp, &prev_cols));
    t.draw(&prev_cols);
    let gn = Globals::from_wave(setup, next);
    t.tick(setup, &lines(setup, &gn, &next_cols));
    (t, late)
}

/// The draw after the step: record N+1's segments at its columns (what a
/// kept table holds going into the next step).
pub fn drawn_after(setup: &WaveSetup, t: &BreakTable, next: &WaveGlobals, body_x: f32, prev: &WaveGlobals) -> BreakTable {
    let cols = recorded_columns(setup, next).unwrap_or_else(|| next_columns(setup, prev, body_x));
    let mut d = *t;
    d.draw(&cols);
    d
}
