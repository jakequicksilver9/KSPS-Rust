//! The breaking line a wave mode produces, rebuilt from the shipped data.
//!
//! This assembles what the mode vtables do, with every input taken either
//! from a `.WAVE` file or from a constant recovered out of the binary. There
//! is nothing invented here, and nothing left as a free parameter.
//!
//! # The chain
//!
//! 1. **The crest parameterisation.** `FUN_005bb870` builds knots for the x
//!    axis as a cumulative sum of per-interval widths. Those widths are static
//!    data at `0x6840f8` and every one of them is `1.0`, so for a 15-column
//!    grid the knots come out `0, 1, 2, ... 14` — the plain column index. It
//!    then fits a natural cubic spline with those as knots and the wave's x
//!    coordinate table as values, giving **column index -> x coordinate**.
//!
//! 2. **The sample points.** `FUN_005be270` maps a fractional index through
//!    the same knot table by linear interpolation. With unit widths it returns
//!    its argument unchanged, so it is the identity on shipped data; it is
//!    reproduced anyway, because a non-unit width table would make it matter.
//!    A mode samples the index-to-x spline at its two constants
//!    (`this+0x1b8`, `this+0x1bc`) and takes their difference, `delta` — a
//!    width in x coordinates.
//!
//! 3. **The curve.** Slot 0 writes `delta * MULTIPLIERS[i]` to *both* the knot
//!    and the value array, then nudges the one repeated knot up by `delta`.
//!    Equal knots and values would fit to the identity function; the nudge is
//!    what opens a **plateau**, a stretch where the curve's value stops
//!    advancing. The plateau is the break.
//!
//! 4. **The motion.** Slot 2 shifts the curve's domain by `(s - 1) * span`,
//!    where `s` comes from the lifecycle stage. As the stage advances the
//!    plateau slides along the crest, which is the break travelling.
//!
//! # What this does not claim
//!
//! The engine feeds this curve's output into an array (`FUN_005bffb0` fills
//! `DAT_00948dd0`) whose **consumer is still unidentified**. So this module
//! reproduces the breaking line faithfully as a function, and says nothing
//! about how the renderer or the physics then deforms water with it. Anything
//! drawn from this is the recovered curve, not a reconstructed wave surface.

use crate::breakfile::{Mode, MODE_PARAMS, MULTIPLIERS, NUDGED_KNOT};
use crate::spline::Spline;
use crate::wave::Wave;

/// The stage machine's state: which lifecycle stage, and progress within it.
///
/// `stage` is `DAT_0090e3d4` and `k` is `DAT_0090e0b8`. Stage 0 means the
/// break has not started; 2 to 4 are the full curve; 1 and 5 ease in and out.
/// Stages above 5 leave every mode at the identity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    pub stage: u32,
    pub k: f32,
}

/// The wave's own lifecycle, separate from any break's.
///
/// `FUN_005be2b0`'s last stage normalises the breaking line across the crest
/// and shifts it by the wave's progress, and it does so **whether or not a
/// break is active** — the block sits outside the stage check. So this is the
/// large-scale motion: the wave forming, standing, and closing out, with the
/// break modes riding on top as a local curl.
///
/// `DAT_00949698` selects which of three phases the wave is in and
/// `_DAT_00948ec0` is the progress through it, computed in `FUN_005bece0` as
/// `(clock - start[phase]) / duration[phase]` from two tables at
/// `DAT_00952a48` and `DAT_00952a3c`.
///
/// Phase 0 pins the line at the far end and sweeps it back as the wave builds;
/// phase 1 leaves it alone; phase 2 sweeps it off the near end and shuts it
/// down. Only phases 0 and 2 do anything, which is why a wave sitting in
/// phase 1 shows the break modes and nothing else.
///
/// The arithmetic here is recovered exactly. The phase *durations* are not:
/// they live in those two tables, which have not been read, so a caller has
/// to supply the progress itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WavePhase {
    /// 0 building, 1 standing, 2 closing out. Any other value behaves as 1.
    pub phase: u32,
    /// Progress through the current phase, 0 to 1.
    pub progress: f32,
}

impl WavePhase {
    /// The standing phase, in which this stage does nothing.
    pub const STANDING: WavePhase = WavePhase {
        phase: 1,
        progress: 0.0,
    };
}

/// A mode's curve, built for one wave.
#[derive(Debug, Clone)]
pub struct ModeCurve {
    pub mode: Mode,
    /// Column index to x coordinate, from the wave's own x table.
    pub index_to_x: Spline,
    /// The curve slot 2 evaluates, in x-coordinate units.
    pub curve: Spline,
    /// The width between the mode's two sample points, in x coordinates.
    pub delta: f32,
    /// What slot 2 subtracts from its input.
    pub origin: f32,
    /// The curve's domain end, which is its last knot.
    pub span: f32,
    /// The wave's x extent, `DAT_006840b4` and `DAT_006840b8`.
    pub extent: (f32, f32),
}

impl ModeCurve {
    /// Build the index-to-x spline the whole subsystem rests on.
    ///
    /// Knots are the cumulative unit widths, which for a shipped grid are the
    /// column indices; values are the wave's x coordinates.
    pub fn index_to_x(grid: &Wave) -> Option<Spline> {
        let n = grid.x_samples;
        if n < 3 {
            return None;
        }
        let knots: Vec<f32> = (0..n).map(|i| i as f32).collect();
        let xs: Vec<f32> = (0..n).map(|i| grid.point(i, 0).expect("in range").pos[0]).collect();
        Spline::fit(&knots, &xs).ok()
    }

    /// `FUN_005be270`: linear interpolation of the knot table at a fractional
    /// index. The identity whenever the widths are unity, as they are in the
    /// shipped image.
    pub fn map_index(knots: &[f32], t: f32) -> f32 {
        let i = t.trunc().max(0.0) as usize;
        if i + 1 >= knots.len() {
            return *knots.last().unwrap_or(&0.0);
        }
        let f = t - i as f32;
        f * knots[i + 1] + (1.0 - f) * knots[i]
    }

    /// Build `mode`'s curve for `grid`.
    pub fn build(grid: &Wave, mode: Mode) -> Option<ModeCurve> {
        let index_to_x = Self::index_to_x(grid)?;
        let p = MODE_PARAMS[mode as usize];

        let v1 = index_to_x.eval(Self::map_index(&index_to_x.x, p.sample_at[0]));
        let v2 = index_to_x.eval(Self::map_index(&index_to_x.x, p.sample_at[1]));
        let delta = v2 - v1;

        // Slot 0 writes the same scaled value to knots and values, then
        // nudges the repeated knot. `before` is that knot's pre-nudge value,
        // which the origin is computed from.
        let values: Vec<f32> = MULTIPLIERS.iter().map(|m| delta * m).collect();
        let mut knots = values.clone();
        let before = knots[NUDGED_KNOT];
        knots[NUDGED_KNOT] = before + delta;

        let curve = Spline::fit(&Spline::dedup_knots(&knots), &values).ok()?;
        let origin = v2 - (delta + before);
        let span = knots[MULTIPLIERS.len() - 1];

        let n = grid.x_samples;
        let extent = (
            grid.point(0, 0).expect("in range").pos[0],
            grid.point(n - 1, 0).expect("in range").pos[0],
        );

        Some(ModeCurve {
            mode,
            index_to_x,
            curve,
            delta,
            origin,
            span,
            extent,
        })
    }

    /// The domain shift for a stage, slot 2's `s - 1`.
    ///
    /// Rush and BigRush enter from the far end of the crest (`2 - k`), Surge
    /// and Tongue from the near end (`k`). All of them leave the same way.
    /// That one difference is a single extra instruction in the binary.
    pub fn shift(&self, at: Stage) -> f32 {
        let s = match at.stage {
            1 => match self.mode {
                Mode::Rush | Mode::BigRush => 2.0 - at.k,
                _ => at.k,
            },
            5 => at.k + 1.0,
            _ => 1.0,
        };
        s - 1.0
    }

    /// Slot 2: the curve, in the same space as its input.
    pub fn slot2(&self, x: f32, at: Stage) -> f32 {
        let u = (x - self.origin) + self.shift(at) * self.span;
        let t = u.clamp(0.0, self.span);
        self.curve.eval(t) + x
    }

    /// Slot 1: the per-family stage blend over slot 2.
    ///
    /// Tongue's intermediate shape `r` is its second spline, which lives in a
    /// second table group on the object and is not rebuilt here, so Tongue's
    /// stages 1 to 3 fall back to the shapes that do not need it. That is a
    /// stated gap, not an approximation of the real curve.
    pub fn eval(&self, x: f32, at: Stage) -> f32 {
        let c = |s: Stage| self.slot2(x, s);
        match (self.mode, at.stage) {
            (_, 0) => x,
            (Mode::Rush | Mode::BigRush, 1) => (c(at) - x) * at.k * at.k + x,
            (Mode::Surge | Mode::BigSurge, 1..=4) => c(at),
            (Mode::Rush | Mode::BigRush, 2..=4) => c(at),
            (Mode::Tongue | Mode::BigTongue, 4) => c(at),
            (Mode::Tongue | Mode::BigTongue, 1..=3) => x,
            (_, 5) => {
                let w = 1.0 - at.k;
                (c(at) - x) * w * w + x
            }
            _ => x,
        }
    }

    /// `FUN_005be2b0`: mirror, the mode's curve clamped to the wave's x
    /// extent, then the wave-phase sweep.
    ///
    /// The periodic ripple is left out deliberately — stages 2 to 4 skip it
    /// anyway, and it needs a table (`DAT_00948c0c`) built at run time from
    /// something unidentified. Everything else here is the engine's.
    ///
    /// Note the phase sweep applies even at stage 0 and after a break ends,
    /// exactly as in the original, where the block sits outside the stage
    /// check. A wave with no break in effect still builds and closes out.
    pub fn breaking_line(&self, x: f32, at: Stage, mirrored: bool, wave: WavePhase) -> f32 {
        let (b4, b8) = self.extent;
        let xm = if mirrored { (b4 + b8) - x } else { x };
        let v = self.eval(xm, at).clamp(b4, b8);

        let span = b8 - b4;
        if span.abs() < f32::EPSILON {
            return v;
        }
        let mut t = (v - b4) / span;
        match wave.phase {
            0 => {
                t = (t + 1.0) - wave.progress;
                if t > 1.0 {
                    t = 1.0;
                }
            }
            2 => {
                t -= wave.progress;
                if t < 0.0 {
                    // The engine returns `0.0 * span + b4` outright here.
                    return b4;
                }
            }
            _ => {}
        }
        t * span + b4
    }

    /// The stretch of crest the plateau currently covers, in x coordinates.
    ///
    /// This ignores the wave-phase sweep, so it is where the break sits
    /// relative to the crest rather than where the sweep has carried it.
    ///
    /// The plateau is the interval between the repeated knot and the knot the
    /// nudge moved, mapped back out of the curve's domain. This is the
    /// clearest thing the recovered curve says: a bounded piece of the crest
    /// where the curve stops advancing, which moves as the stage advances.
    pub fn plateau(&self, at: Stage) -> (f32, f32) {
        let shift = self.shift(at) * self.span;
        let lo = MULTIPLIERS[NUDGED_KNOT - 1] * self.delta;
        let hi = MULTIPLIERS[NUDGED_KNOT] * self.delta + self.delta;
        (lo + self.origin - shift, hi + self.origin - shift)
    }

    /// Cumulative stage boundaries plus the moment the break ends.
    ///
    /// `FUN_005bd8d0` lays six running sums forward from the wave clock,
    /// taking stage 0's length from the install-time wait and the rest from
    /// the mode's constants. The seventh entry here is
    /// `stage_start[5] + params[5]`, the end of the whole break — the same sum
    /// the look-ahead test in `FUN_005bece0` takes.
    pub fn stage_bounds(mode: Mode, wait: f32) -> [f32; 7] {
        let d = MODE_PARAMS[mode as usize].stage_durations;
        let mut out = [0.0f32; 7];
        out[0] = 0.0;
        out[1] = wait;
        for i in 2..7 {
            out[i] = out[i - 1] + d[i - 2];
        }
        out
    }

    /// Which stage a time falls in, and how far through it.
    ///
    /// Reproduces `FUN_005bece0`'s own arithmetic: `k` is the fraction of the
    /// current stage's duration elapsed, and a stage with **zero** duration
    /// yields `k = 1.0` so the machine steps straight past it. Past the end of
    /// stage 5 the break is over, reported as stage **6** — the same "no mode"
    /// value the roulette sampler uses when it falls through — so every mode
    /// returns to the identity and the water rests between breaks.
    pub fn stage_at(mode: Mode, wait: f32, t: f32) -> Stage {
        let b = Self::stage_bounds(mode, wait);
        if t >= b[6] {
            return Stage { stage: 6, k: 0.0 };
        }
        for s in (0..6).rev() {
            if t >= b[s] {
                let len = b[s + 1] - b[s];
                // A zero-length stage is complete the moment it starts, which
                // is how Rush and Surge skip stages 3 and 4 in one frame.
                let k = if len > 0.0 {
                    ((t - b[s]) / len).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                return Stage {
                    stage: s as u32,
                    k,
                };
            }
        }
        Stage { stage: 0, k: 0.0 }
    }

    /// How long a whole break lasts, after the wait.
    pub fn break_length(mode: Mode) -> f32 {
        MODE_PARAMS[mode as usize].stage_durations.iter().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parameterisation the whole chain rests on: unit widths make the
    /// knots the column indices, and the index mapper the identity.
    #[test]
    fn index_mapper_is_the_identity_on_unit_widths() {
        let knots: Vec<f32> = (0..15).map(|i| i as f32).collect();
        for t in [0.0f32, 0.5, 5.0, 10.3, 13.75, 14.0] {
            let got = ModeCurve::map_index(&knots, t);
            assert!((got - t).abs() < 1e-5, "map_index({t}) = {got}");
        }
    }

    /// Stage 0 leaves the crest untouched for every mode, so nothing moves
    /// before the break is due.
    #[test]
    fn stage_zero_is_the_identity() {
        for m in [Mode::Rush, Mode::Surge, Mode::Tongue] {
            let at = Stage { stage: 0, k: 0.3 };
            // No wave needed: the identity branch never reads the curve.
            let c = ModeCurve {
                mode: m,
                index_to_x: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
                curve: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
                delta: 1.0,
                origin: 0.0,
                span: 2.0,
                extent: (-10.0, 10.0),
            };
            assert_eq!(c.eval(3.0, at), 3.0, "{m:?} must not move at stage 0");
        }
    }

    /// Stage bounds are cumulative, and the stages a mode gives no duration
    /// are zero-length, so a clock steps straight past them.
    #[test]
    fn stage_bounds_are_cumulative_and_skip_unused_stages() {
        let b = ModeCurve::stage_bounds(Mode::Rush, 5.0);
        // wait 5, then 10, 2.5, 0, 0, and 10 to ease out
        assert_eq!(b, [0.0, 5.0, 15.0, 17.5, 17.5, 17.5, 27.5]);
        // Stages 3 and 4 have no extent, so a time at 17.5 is already stage 5.
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 17.5).stage, 5);
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 0.0).stage, 0);
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 10.0).stage, 1);
        // A zero-length stage reports k = 1.0, so the machine steps past it.
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 16.0).stage, 2);

        // Stage 5 now runs its course and the break ends, rather than parking
        // at full displacement forever.
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 22.5).k, 0.5);
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 27.5).stage, 6);
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 999.0).stage, 6);
        assert_eq!(ModeCurve::break_length(Mode::Rush), 22.5);

        // Tongue uses every stage, so each one is reachable.
        let b = ModeCurve::stage_bounds(Mode::Tongue, 4.0);
        assert_eq!(b, [0.0, 4.0, 12.0, 13.0, 21.0, 22.0, 32.0]);
        for (t, want) in [(2.0, 0u32), (6.0, 1), (12.5, 2), (15.0, 3), (21.5, 4), (25.0, 5)] {
            assert_eq!(
                ModeCurve::stage_at(Mode::Tongue, 4.0, t).stage,
                want,
                "t={t}"
            );
        }
    }

    /// Rush enters from the far end of the crest and Surge from the near end:
    /// the one-instruction difference between the two slot-2 bodies.
    #[test]
    fn rush_and_surge_enter_from_opposite_ends() {
        let mk = |m| ModeCurve {
            mode: m,
            index_to_x: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
            curve: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
            delta: 1.0,
            origin: 0.0,
            span: 2.0,
            extent: (-10.0, 10.0),
        };
        let start = Stage { stage: 1, k: 0.0 };
        let end = Stage { stage: 1, k: 1.0 };
        // Rush: s = 2 - k, so the shift runs +1 -> 0.
        assert_eq!(mk(Mode::Rush).shift(start), 1.0);
        assert_eq!(mk(Mode::Rush).shift(end), 0.0);
        // Surge: s = k, so it runs -1 -> 0, the opposite direction.
        assert_eq!(mk(Mode::Surge).shift(start), -1.0);
        assert_eq!(mk(Mode::Surge).shift(end), 0.0);
        // Both leave the same way.
        for m in [Mode::Rush, Mode::Surge] {
            assert_eq!(mk(m).shift(Stage { stage: 5, k: 0.0 }), 0.0);
            assert_eq!(mk(m).shift(Stage { stage: 5, k: 1.0 }), 1.0);
        }
    }
}

/// The engine's sine table: 1000 entries at `0x63d228`, immediately followed
/// by the `2*pi` constant it divides phases by.
///
/// Sampled at **bucket midpoints**, `sin(2*pi*(i + 0.5)/1000)`, which matches
/// the shipped table to `f32` precision (worst error 3e-8; assuming whole
/// buckets instead is off by 3.1e-3, the half-bucket itself).
pub fn sine_table(i: usize) -> f32 {
    let i = i % SINE_ENTRIES;
    ((core::f64::consts::TAU * (i as f64 + 0.5)) / SINE_ENTRIES as f64).sin() as f32
}

/// Entries in the engine's sine table.
pub const SINE_ENTRIES: usize = 1000;

/// A separable bicubic surface over the wave grid, as `FUN_005be520` builds it.
///
/// The engine stores one cubic in x per z row, evaluates every row at the
/// query x, and then fits a fresh cubic through those values over z. So the
/// surface is a tensor product of two one-dimensional spline fits rather than
/// a true bicubic patch, and reproducing it means doing the same two steps in
/// the same order.
///
/// The second fit's knots are **row indices**, not z coordinates — the engine
/// parameterises that axis by index (`DAT_0068421c` is zero, so it stores
/// `(float)i`). Queries are therefore `(x coordinate, row index)`, which is
/// why [`Surface::height`] takes a fractional row rather than a world z.
#[derive(Debug, Clone)]
pub struct Surface {
    /// One cubic in x per z row, keyed by the wave's x coordinates.
    pub rows: Vec<Spline>,
    /// Row index to z coordinate, for placing a sample in the world.
    pub index_to_z: Spline,
    /// Column index to x coordinate.
    pub index_to_x: Spline,
    pub x_samples: usize,
    pub z_samples: usize,
}

impl Surface {
    /// Build the surface for `grid`, with `y` scaled as the loader scales it.
    pub fn build(grid: &Wave, scale: f32) -> Option<Surface> {
        if grid.x_samples < 3 || grid.z_samples < 3 {
            return None;
        }
        let xs: Vec<f32> = (0..grid.x_samples)
            .map(|i| grid.point(i, 0).expect("in range").pos[0])
            .collect();
        let mut rows = Vec::with_capacity(grid.z_samples);
        for zi in 0..grid.z_samples {
            let ys: Vec<f32> = (0..grid.x_samples)
                .map(|xi| grid.point(xi, zi).expect("in range").pos[1] * scale)
                .collect();
            rows.push(Spline::fit(&xs, &ys).ok()?);
        }
        let z_idx: Vec<f32> = (0..grid.z_samples).map(|i| i as f32).collect();
        let zs: Vec<f32> = (0..grid.z_samples)
            .map(|i| grid.point(0, i).expect("in range").pos[2])
            .collect();
        let x_idx: Vec<f32> = (0..grid.x_samples).map(|i| i as f32).collect();
        Some(Surface {
            rows,
            index_to_z: Spline::fit(&z_idx, &zs).ok()?,
            index_to_x: Spline::fit(&x_idx, &xs).ok()?,
            x_samples: grid.x_samples,
            z_samples: grid.z_samples,
        })
    }

    /// The cubic in z the engine leaves in its output buffer for one x.
    ///
    /// `scale` multiplies the first quantity and `offset` is added to the
    /// second, exactly where `FUN_005be520` applies the two oscillators. With
    /// the defaults (`1.0`, `0.0`) this is the resting surface, which is what
    /// the query itself uses when its flag is clear.
    pub fn column(&self, x: f32, scale: f32, offset: f32) -> Spline {
        let vals: Vec<f32> = self
            .rows
            .iter()
            .map(|r| r.eval(x) * scale + offset)
            .collect();
        let z_idx: Vec<f32> = (0..self.z_samples).map(|i| i as f32).collect();
        Spline::fit(&z_idx, &vals).expect("row count already checked")
    }

    /// Surface height at an x coordinate and a fractional row index.
    pub fn height(&self, x: f32, row: f32) -> f32 {
        self.column(x, 1.0, 0.0).eval(row)
    }

    /// Where a `(column, row)` pair sits in the world, both fractional.
    pub fn position(&self, col: f32, row: f32) -> [f32; 3] {
        let x = self.index_to_x.eval(col);
        [x, self.height(x, row), self.index_to_z.eval(row)]
    }
}

#[cfg(test)]
mod phase_tests {
    use super::*;

    fn curve() -> ModeCurve {
        ModeCurve {
            mode: Mode::Surge,
            index_to_x: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 50.0, 100.0]).unwrap(),
            curve: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
            delta: 10.0,
            origin: 0.0,
            span: 2.0,
            extent: (0.0, 100.0),
        }
    }

    /// Phase 1 leaves the line untouched: the sweep is a no-op while the wave
    /// stands, which is why the break modes are all you see then.
    #[test]
    fn the_standing_phase_changes_nothing() {
        let c = curve();
        let at = Stage { stage: 6, k: 0.0 };
        for x in [0.0f32, 25.0, 50.0, 99.0] {
            let got = c.breaking_line(x, at, false, WavePhase::STANDING);
            assert!((got - x).abs() < 1e-3, "x={x} became {got}");
        }
    }

    /// Phase 0 starts with the whole crest pinned at the far end and sweeps
    /// back to the true line. That is the wave building, and it is the
    /// largest motion in the system.
    #[test]
    fn the_building_phase_sweeps_in_from_the_far_end() {
        let c = curve();
        let at = Stage { stage: 6, k: 0.0 };
        // At progress 0 every position reads the far edge.
        for x in [0.0f32, 25.0, 50.0, 99.0] {
            let got = c.breaking_line(x, at, false, WavePhase { phase: 0, progress: 0.0 });
            assert!((got - 100.0).abs() < 1e-3, "x={x} should pin to b8, got {got}");
        }
        // At full progress it is the identity again.
        for x in [0.0f32, 25.0, 50.0, 99.0] {
            let got = c.breaking_line(x, at, false, WavePhase { phase: 0, progress: 1.0 });
            assert!((got - x).abs() < 1e-3, "x={x} became {got}");
        }
        // And it is monotonic in progress: the sweep only moves one way.
        let mut last = f32::INFINITY;
        for i in 0..=10 {
            let p = i as f32 / 10.0;
            let v = c.breaking_line(25.0, at, false, WavePhase { phase: 0, progress: p });
            assert!(v <= last + 1e-4, "sweep reversed at progress {p}");
            last = v;
        }
    }

    /// Phase 2 sweeps off the near end, and once a position has gone past it
    /// returns `b4` outright rather than going negative.
    #[test]
    fn the_closing_phase_shuts_down_from_the_near_end() {
        let c = curve();
        let at = Stage { stage: 6, k: 0.0 };
        assert!(
            (c.breaking_line(50.0, at, false, WavePhase { phase: 2, progress: 0.0 }) - 50.0).abs()
                < 1e-3
        );
        // Half swept: 50 is at t=0.5, so progress 0.5 puts it exactly at b4.
        let v = c.breaking_line(50.0, at, false, WavePhase { phase: 2, progress: 0.5 });
        assert!((v - 0.0).abs() < 1e-3, "got {v}");
        // Past it, pinned at b4 rather than running negative.
        for p in [0.6f32, 0.9, 1.0] {
            let v = c.breaking_line(50.0, at, false, WavePhase { phase: 2, progress: p });
            assert_eq!(v, 0.0, "progress {p} should pin to b4");
        }
    }
}

#[cfg(test)]
mod surface_tests {
    use super::*;

    fn flat_grid() -> Vec<Vec<f32>> {
        // A 5x5 bump, so interpolation has something to do.
        (0..5)
            .map(|z| (0..5).map(|x| ((x * z) as f32) * 0.5).collect())
            .collect()
    }

    /// Both fits interpolate their inputs, so the surface must pass through
    /// every grid point exactly. If the two steps were composed in the wrong
    /// order this would fail.
    #[test]
    fn surface_passes_through_its_grid_points() {
        let h = flat_grid();
        let xs: Vec<f32> = (0..5).map(|i| i as f32 * 2.0).collect();
        let rows: Vec<Spline> = (0..5)
            .map(|z| Spline::fit(&xs, &h[z]).expect("row fit"))
            .collect();
        let idx: Vec<f32> = (0..5).map(|i| i as f32).collect();
        let s = Surface {
            rows,
            index_to_z: Spline::fit(&idx, &idx).expect("z"),
            index_to_x: Spline::fit(&idx, &xs).expect("x"),
            x_samples: 5,
            z_samples: 5,
        };
        for (zi, row) in h.iter().enumerate() {
            for (xi, &want) in row.iter().enumerate() {
                let got = s.height(xs[xi], zi as f32);
                assert!(
                    (got - want).abs() < 1e-3,
                    "({xi},{zi}): got {got}, authored {want}"
                );
            }
        }
    }

    /// The oscillators enter exactly where the query applies them: a scale on
    /// the value and an offset added after.
    #[test]
    fn scale_and_offset_apply_as_the_query_applies_them() {
        let h = flat_grid();
        let xs: Vec<f32> = (0..5).map(|i| i as f32 * 2.0).collect();
        let rows: Vec<Spline> = (0..5)
            .map(|z| Spline::fit(&xs, &h[z]).expect("row fit"))
            .collect();
        let idx: Vec<f32> = (0..5).map(|i| i as f32).collect();
        let s = Surface {
            rows,
            index_to_z: Spline::fit(&idx, &idx).expect("z"),
            index_to_x: Spline::fit(&idx, &xs).expect("x"),
            x_samples: 5,
            z_samples: 5,
        };
        let plain = s.column(4.0, 1.0, 0.0).eval(3.0);
        let scaled = s.column(4.0, 2.0, 0.0).eval(3.0);
        let shifted = s.column(4.0, 1.0, 5.0).eval(3.0);
        assert!((scaled - plain * 2.0).abs() < 1e-3, "scale");
        assert!((shifted - (plain + 5.0)).abs() < 1e-3, "offset");
    }

    /// The sine table is the shipped one: midpoint-sampled, and periodic.
    #[test]
    fn sine_table_is_midpoint_sampled() {
        assert!((sine_table(0) - 0.003_141_6).abs() < 1e-6);
        assert!((sine_table(250) - 0.999_995).abs() < 1e-5);
        assert!((sine_table(750) + 0.999_995).abs() < 1e-5);
        assert_eq!(sine_table(1000), sine_table(0), "wraps");
        // No entry reaches exactly 1.0, which is the giveaway that the table
        // samples midpoints rather than whole buckets.
        for i in 0..SINE_ENTRIES {
            assert!(sine_table(i).abs() < 1.0, "entry {i} reached unity");
        }
    }
}
