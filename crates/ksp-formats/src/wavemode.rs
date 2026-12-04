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
/// The arithmetic and the durations are both recovered exactly; see
/// [`WavePhase::at`].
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

    /// Where a wave is in its life, given the clock and the wave's length.
    ///
    /// `FUN_005bdf00` lays the three phases out exactly:
    ///
    /// ```text
    /// d[0] = 5.0                              // DAT_006841bc, building
    /// d[2] = 5.0                              // DAT_006841c0, closing out
    /// d[1] = life - d[0] - d[2]               // standing: whatever is left
    /// if (d[1] < 0) { d[0] = d[2] = life * 0.5; d[1] = 0; }
    /// start[0] = 0;  start[1] = d[0];  start[2] = d[0] + d[1];
    /// ```
    ///
    /// so building and closing are **fixed** five-unit stretches and standing
    /// absorbs the remainder. A wave too short to afford both gets no standing
    /// phase at all, splitting its life evenly between building and closing.
    pub fn at(clock: f32, life: f32) -> WavePhase {
        let life = life.max(0.0);
        let (mut d0, mut d2) = (BUILD_DURATION, CLOSE_DURATION);
        let mut d1 = life - d0 - d2;
        if d1 < 0.0 {
            d0 = life * 0.5;
            d2 = d0;
            d1 = 0.0;
        }
        let frac = |elapsed: f32, len: f32| {
            if len > 0.0 {
                (elapsed / len).clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        if clock < d0 {
            WavePhase {
                phase: 0,
                progress: frac(clock, d0),
            }
        } else if clock < d0 + d1 {
            WavePhase {
                phase: 1,
                progress: frac(clock - d0, d1),
            }
        } else {
            WavePhase {
                phase: 2,
                progress: frac(clock - d0 - d1, d2),
            }
        }
    }
}

/// The wait the stage machine re-schedules with when it wraps to stage 0.
///
/// `FUN_005beec0` calls `FUN_005bd8d0(0x3f800000)` — one second — so a break
/// cycle is this plus the mode's five stage durations.
pub const RESCHEDULE_WAIT: f32 = 1.0;

/// Length of the building phase, `DAT_006841bc`.
pub const BUILD_DURATION: f32 = 5.0;

/// Length of the closing phase, `DAT_006841c0`.
pub const CLOSE_DURATION: f32 = 5.0;

/// How fast the wave moves, and how it gets up to speed.
///
/// `FUN_005beac0` writes the wave's current velocity each frame from the
/// phase. Written out, with `base` the beach's `SpeedZ`/`SpeedX` and `ease`
/// its matching ease term:
///
/// ```text
/// phase 0, building:  v = base * p * (1 + ease * (1 - p))
/// phase 1, standing:  v = base
/// phase 2, closing:   v = base * (1 - p)
/// ```
///
/// So the wave eases in over [`BUILD_DURATION`], holds, and eases out over
/// [`CLOSE_DURATION`]. The `(1 - p)` factor on the building term is why the
/// acceleration falls off as the wave gets going, instead of the speed
/// ramping linearly and then being clipped.
///
/// # How this was recovered, and checked
///
/// The constants come from `WAVEDATA.DAT` ([`crate::wavedata::SPEED_X_SLOT`]
/// and friends) and the durations from the binary. The *check* comes from the
/// shipped `.RPL` demos, which record the wave's phase every single frame
/// ([`crate::replay`]) and which had no hand in producing either. Evaluating
/// this formula against the three recorded channels gives a mean error of
/// **0.017 to 0.024** over the whole five-second build — under 0.2% of
/// `SpeedZ` — and the standing phase holds flat to 0.1. Dropping the ease
/// term multiplies the mean error by about seventy.
///
/// Two things are deliberately left out. The engine also scales these into
/// grid units by a factor built from [`crate::wavedata::SPEED_SCALE_SLOTS`]
/// and the grid's x extent, with the sign of the z factor taken from the flag
/// for which way the wave breaks; and at the last lifecycle stage it adds a
/// further term read through a pointer. Neither is reproduced here, because
/// the quantity the demos pin down is the unscaled one, and that is the only
/// part this type can claim to have checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveVelocity {
    /// `SpeedZ`, raw from the table.
    pub speed_x: f32,
    /// `SpeedX`, raw from the table.
    pub speed_z: f32,
    /// The ease applied to `speed_x` while building.
    pub ease_x: f32,
    /// The ease applied to `speed_z` while building.
    pub ease_z: f32,
}

impl WaveVelocity {
    /// Read the four values out of a `WAVEDATA.DAT` record.
    ///
    /// `None` when any of the four slots is not a float, which would mean the
    /// record is not the shape this reading describes.
    pub fn from_record(record: &crate::wavedata::Record) -> Option<WaveVelocity> {
        use crate::wavedata::{SPEED_EASE_SLOTS, SPEED_Z_SLOT, SPEED_X_SLOT};
        Some(WaveVelocity {
            speed_x: record.float(SPEED_X_SLOT)?,
            speed_z: record.float(SPEED_Z_SLOT)?,
            ease_x: record.float(SPEED_EASE_SLOTS[0])?,
            ease_z: record.float(SPEED_EASE_SLOTS[1])?,
        })
    }

    /// The velocity at a point in the wave's life, as `(z, x)`.
    pub fn at(&self, phase: WavePhase) -> (f32, f32) {
        (
            Self::component(self.speed_x, self.ease_x, phase),
            Self::component(self.speed_z, self.ease_z, phase),
        )
    }

    fn component(base: f32, ease: f32, phase: WavePhase) -> f32 {
        let p = phase.progress;
        match phase.phase {
            0 => base * p * (1.0 + ease * (1.0 - p)),
            2 => base * (1.0 - p),
            // Any other value behaves as the standing phase, as elsewhere in
            // the wave code.
            _ => base,
        }
    }

    /// Whether this wave does not move at all.
    ///
    /// True for `OPENSEA`, the flat-water entry, whose oscillator amplitudes
    /// are zero for the same reason.
    pub fn is_still(&self) -> bool {
        self.speed_x == 0.0 && self.speed_z == 0.0
    }
}

/// The shortest life a wave is given, `_DAT_006840e8`.
///
/// `FUN_005bdd10` raises a wave's length to this floor before the phases are
/// laid out. At exactly the floor the three phases come out **5, 5, 5** — an
/// even split, which is what two five-unit constants against a fifteen-unit
/// floor are for.
pub const MIN_WAVE_LIFE: f32 = 15.0;

/// The periodic ripple, which is a **seventh mode object**.
///
/// `FUN_005be2b0` blends a ripple into the breaking line, and the thing
/// producing it turns out to be another object of exactly the mode shape,
/// based at `0x948a58`: its initialiser at `0x5ba470` writes the same fields,
/// its vtable `0x63d1f0` reuses Rush/Surge's slot 0 to rebuild itself and
/// Surge/Tongue's slot 2 as its curve, and every global the ripple block
/// touches is one of its offsets — `0x948c0c` is its multipliers at `+0x1b4`,
/// `0x948c18` its knots at `+0x1c0`, `0x948c2c` its **period** at `+0x1d4`
/// (its last knot, the same idiom), and `0x948ca8` its origin at `+0x250`.
///
/// So it is built exactly like a mode's curve, with the **same** multiplier
/// table, and its sample points are 7.5 and 8.7 (from `0x684500`/`0x684504`,
/// which is the next `0x38` record after BigTongue in the same array).
///
/// It is enabled on shipped data: the gate `DAT_00948a88` is its `+0x30`
/// enable flag, pointing at `0x684200`, whose value in the image is 1.
/// `FUN_005bd140` clears it only to silence the ripple during its probe pass
/// and restores it afterwards.
#[derive(Debug, Clone)]
pub struct Ripple {
    /// The ripple's own curve, same construction as a mode's.
    pub curve: Spline,
    /// One period: the curve's last knot.
    pub period: f32,
}

/// The ripple's sample points, `0x684500` and `0x684504`.
pub const RIPPLE_SAMPLE_AT: [f32; 2] = [7.5, 8.7];

impl Ripple {
    /// Build the ripple for a wave, from its index-to-x spline.
    pub fn build(index_to_x: &Spline) -> Option<Ripple> {
        let v1 = index_to_x.eval(ModeCurve::map_index(&index_to_x.x, RIPPLE_SAMPLE_AT[0]));
        let v2 = index_to_x.eval(ModeCurve::map_index(&index_to_x.x, RIPPLE_SAMPLE_AT[1]));
        let delta = v2 - v1;
        let values: Vec<f32> = MULTIPLIERS.iter().map(|m| delta * m).collect();
        let mut knots = values.clone();
        knots[NUDGED_KNOT] += delta;
        let curve = Spline::fit(&Spline::dedup_knots(&knots), &values).ok()?;
        let period = knots[MULTIPLIERS.len() - 1];
        Some(Ripple { curve, period })
    }

    /// The rippled value for a plain breaking-line value.
    ///
    /// ```text
    /// u = v + |phase| + (b8 - b4)
    /// w = u - trunc(u / period) * period
    /// return spline(w) + v - w
    /// ```
    ///
    /// The extent added before the wrap is a bias that makes a truncating
    /// modulo behave as a true one for negative inputs. The result adds the
    /// curve's **deviation from the identity** to the plain value, so what the
    /// ripple contributes is a periodic bump rather than a position.
    pub fn apply(&self, v: f32, phase: f32, extent: (f32, f32)) -> f32 {
        if self.period <= 0.0 {
            return v;
        }
        let u = v + phase.abs() + (extent.1 - extent.0);
        let w = u - (u / self.period).trunc() * self.period;
        self.curve.eval(w) + v - w
    }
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
    /// Tongue's intermediate shape `r`, the one its slot 1 crossfades through.
    ///
    /// Built from the mode's two authored column tables rather than from
    /// `delta * multiplier`: each table entry is a fractional column mapped
    /// through the index-to-x spline, the first giving knots and the second
    /// values. No knot is nudged and no origin is written, and crucially the
    /// result is an **absolute crest position** — slot 1 evaluates it with the
    /// raw argument and does not add the input back, because the values are
    /// already x coordinates.
    pub second: Option<Spline>,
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

        // Tongue's intermediate shape. Its tables are column positions, so
        // they go through the same index mapping the sample points do.
        let second = p.second_shape.and_then(|(ka, kb)| {
            let knots: Vec<f32> = ka
                .iter()
                .map(|c| index_to_x.eval(Self::map_index(&index_to_x.x, *c)))
                .collect();
            let values: Vec<f32> = kb
                .iter()
                .map(|c| index_to_x.eval(Self::map_index(&index_to_x.x, *c)))
                .collect();
            Spline::fit(&knots, &values).ok()
        });

        Some(ModeCurve {
            mode,
            index_to_x,
            curve,
            delta,
            origin,
            span,
            extent,
            second,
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
    ///
    /// `(curve(t) + x) - t`: `x` plus the curve's deviation from the identity
    /// at `t`. The `- t` is the `fsubrp` at `0x5c6d44` / `0x5c6efa`
    /// (WAVE_QUERY.md, "The mode curve"); without it the line is off by `t`,
    /// 3 to 18 units on the recorded breaks.
    pub fn slot2(&self, x: f32, at: Stage) -> f32 {
        let u = (x - self.origin) + self.shift(at) * self.span;
        let t = u.clamp(0.0, self.span);
        (self.curve.eval(t) + x) - t
    }

    /// Tongue's intermediate shape at a crest position.
    ///
    /// Evaluated with the raw argument: no origin, no clamp, and no input
    /// added back. The shape's own domain is the whole crest, because its
    /// first table runs column 0 to 14.
    pub fn second_at(&self, x: f32) -> Option<f32> {
        self.second.as_ref().map(|s| s.eval(x))
    }

    /// Slot 1: the per-family stage blend over slot 2.
    ///
    /// Tongue passes through three shapes rather than two — the identity, its
    /// own folded shape `r`, and the slot-2 curve — crossfading between them
    /// across stages 1 to 4. If `r` could not be built the Tongue stages that
    /// need it fall back to the identity rather than substituting a shape the
    /// engine would not use.
    pub fn eval(&self, x: f32, at: Stage) -> f32 {
        let c = |s: Stage| self.slot2(x, s);
        let r = || self.second_at(x);
        match (self.mode, at.stage) {
            (_, 0) => x,
            (Mode::Rush | Mode::BigRush, 1) => (c(at) - x) * at.k * at.k + x,
            (Mode::Surge | Mode::BigSurge, 1..=4) => c(at),
            (Mode::Rush | Mode::BigRush, 2..=4) => c(at),
            // Tongue: identity -> r -> c, then the shared ease-out.
            (Mode::Tongue | Mode::BigTongue, 1) => match r() {
                Some(r) => (1.0 - at.k) * x + at.k * r,
                None => x,
            },
            (Mode::Tongue | Mode::BigTongue, 2) => r().unwrap_or(x),
            (Mode::Tongue | Mode::BigTongue, 3) => match r() {
                Some(r) => at.k * c(at) + (1.0 - at.k) * r,
                None => x,
            },
            (Mode::Tongue | Mode::BigTongue, 4) => c(at),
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
    /// The ripple is left out here; it is [`Ripple`] (built like a mode's
    /// curve from the grid), and [`Self::breaking_line_rippled`] blends it in.
    /// Stages 2 to 4 skip it anyway. The engine-exact line, rounded to f32 in
    /// the binary's order, is `crate::engine::surface::breaking_line`.
    ///
    /// Note the phase sweep applies even at stage 0 and after a break ends,
    /// exactly as in the original, where the block sits outside the stage
    /// check. A wave with no break in effect still builds and closes out.
    pub fn breaking_line(&self, x: f32, at: Stage, mirrored: bool, wave: WavePhase) -> f32 {
        self.breaking_line_rippled(x, at, mirrored, wave, None, 0.0)
    }

    /// `FUN_005be2b0` in full, with the ripple.
    ///
    /// The ripple is blended by the break's lifecycle stage, and the weights
    /// are worth reading closely: at stage **0** the ripple is taken *alone*,
    /// so a wave with no break in effect is not flat — it ripples. Stage 1
    /// eases from the ripple to the plain curve as the break takes hold and
    /// stage 5 eases back, while stages 2 to 4 ignore it entirely.
    pub fn breaking_line_rippled(
        &self,
        x: f32,
        at: Stage,
        mirrored: bool,
        wave: WavePhase,
        ripple: Option<&Ripple>,
        phase: f32,
    ) -> f32 {
        let (b4, b8) = self.extent;
        let xm = if mirrored { (b4 + b8) - x } else { x };
        let plain = self.eval(xm, at).clamp(b4, b8);

        let v = match ripple {
            Some(r) => {
                let rippled = r.apply(plain, phase, self.extent);
                let blended = match at.stage {
                    0 => rippled,
                    1 => at.k * plain + (1.0 - at.k) * rippled,
                    5 => at.k * rippled + (1.0 - at.k) * plain,
                    _ => plain,
                };
                blended.clamp(b4, b8)
            }
            None => plain,
        };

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
    /// yields `k = 1.0` so the machine steps straight past it.
    ///
    /// **The machine does not cycle on shipped data.** `FUN_005beec0`
    /// advances with `stage = (stage + 1) % 6`, and on the wrap to 0 it
    /// re-runs the same mode after one second **only when `BreakLoop`
    /// (`DAT_006841f4`) is set, which defaults to 0**. With it off, the wrap
    /// to 0 instead moves the cursor to the next `.BREAK` keyframe
    /// (`FUN_005bd860`) and schedules stage 0 to last until that keyframe's
    /// time. So a wave breaks **once per keyframe**, with stage 0 filling
    /// every gap, and `BreakLoop` is a debug aid that makes it repeat.
    ///
    /// Use [`Self::stage_within`] against a keyframe schedule for shipped
    /// behaviour. This function models the `BreakLoop` path and is kept for
    /// the viewer's own break-watching mode, where a continuous cycle is the
    /// point.
    ///
    /// Stage 0 is the wait between cycles, and it is not "nothing happening":
    /// the mode curve is gated off there, but `FUN_005be2b0` takes the
    /// **ripple alone** at stage 0, so the water still moves between breaks.
    ///
    /// Two earlier versions of this were wrong. One reported a stage **6**
    /// past the end, borrowed from the roulette sampler's "no mode" value —
    /// a confusion of a mode index with a stage. The other stopped at stage 0
    /// and stayed there, which made every break a one-shot event that ramped
    /// in, held briefly and ramped back out to flat water for good.
    pub fn stage_at(mode: Mode, wait: f32, t: f32) -> Stage {
        let first = Self::stage_bounds(mode, wait)[6];
        if t < first {
            return Self::stage_within(mode, wait, t);
        }
        // Every cycle after the first re-schedules with a one-second wait.
        let cycle = RESCHEDULE_WAIT + Self::break_length(mode);
        if cycle <= 0.0 {
            return Stage { stage: 0, k: 1.0 };
        }
        Self::stage_within(mode, RESCHEDULE_WAIT, (t - first).rem_euclid(cycle))
    }

    /// One pass of the stage machine, without the cycling.
    fn stage_within(mode: Mode, wait: f32, t: f32) -> Stage {
        let b = Self::stage_bounds(mode, wait);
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

    /// One pass of the stage machine from a break's start time, which is
    /// what shipped data does.
    ///
    /// Before the break's keyframe and after its stages have run out, the
    /// machine sits in stage 0, where the mode curve is gated off entirely
    /// and `FUN_005be2b0` takes the ambient ripple alone. That is the gap
    /// between breaks, and it is most of a wave's life: Bells' keyframes are
    /// twenty to sixty seconds apart and a break lasts 22.5 to 28.
    pub fn stage_from(mode: Mode, started: f32, t: f32) -> Stage {
        if t < started {
            return Stage { stage: 0, k: 0.0 };
        }
        let within = t - started;
        if within >= Self::break_length(mode) {
            return Stage { stage: 0, k: 1.0 };
        }
        Self::stage_within(mode, 0.0, within)
    }

    /// How long one pass through stages 1 to 5 lasts, after the wait.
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
                second: None,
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
        // Past the end the machine wraps to stage 0 for one second and then
        // runs the whole cycle again -- it does not stop.
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 27.5).stage, 0);
        assert_eq!(ModeCurve::break_length(Mode::Rush), 22.5);
        let cycle = RESCHEDULE_WAIT + ModeCurve::break_length(Mode::Rush);
        assert_eq!(cycle, 23.5);
        // One second into the second cycle is still the wait; just after it
        // the break is building again.
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 27.5 + 0.5).stage, 0);
        assert_eq!(ModeCurve::stage_at(Mode::Rush, 5.0, 27.5 + 1.5).stage, 1);
        // And it is still cycling much later, rather than parked.
        let late = ModeCurve::stage_at(Mode::Rush, 5.0, 27.5 + cycle * 9.0 + 1.5);
        assert_eq!(late.stage, 1, "the machine must still be breaking");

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

    /// Slot 2 is `(curve(t) + x) - t`: on an identity curve it returns `x`
    /// wherever `t` lands, which the old `curve(t) + x` did not.
    #[test]
    fn slot2_adds_only_the_deviation_from_identity() {
        let c = ModeCurve {
            mode: Mode::Rush,
            index_to_x: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
            curve: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
            delta: 1.0,
            origin: 0.0,
            span: 2.0,
            extent: (-10.0, 10.0),
            second: None,
        };
        let at = Stage { stage: 2, k: 0.0 };
        for x in [0.25f32, 1.0, 1.75] {
            assert!((c.slot2(x, at) - x).abs() < 1e-5, "x={x}: {}", c.slot2(x, at));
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
            second: None,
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
/// the shipped table bit for bit on 996 of the 1000 entries (assuming whole
/// buckets instead is off by 3.1e-3, the half-bucket itself). The other four
/// are the entries next to a zero crossing (0, 499, 500, 999), where the
/// shipped magnitude is `0x3b4de315`, 3 ulp below the rounded sine; they are
/// returned as shipped.
pub fn sine_table(i: usize) -> f32 {
    let i = i % SINE_ENTRIES;
    match i {
        0 | 499 => f32::from_bits(0x3b4d_e315),
        500 | 999 => -f32::from_bits(0x3b4d_e315),
        _ => ((core::f64::consts::TAU * (i as f64 + 0.5)) / SINE_ENTRIES as f64).sin() as f32,
    }
}

/// Entries in the engine's sine table.
pub const SINE_ENTRIES: usize = 1000;

/// The two sinusoids that `FUN_005be520` applies to the surface.
///
/// One scales the surface and one displaces it, and each takes a **pair** of
/// `WAVEDATA.DAT` slots: a rate inside the sine's argument and an amplitude on
/// its output.
///
/// ```text
/// FUN_005be820:  scale  = SINE[(phase/TAU * scale_rate  * 1000) % 1000] * scale_amp + 1.0
/// FUN_005be8f0:  offset = SINE[(phase/TAU * offset_rate * 1000) % 1000] * offset_amp
/// ```
///
/// The `+ 1.0` on one and not the other is what makes the scale oscillate
/// about unity and the offset about zero. (This once read `1.0 -`; the binary
/// adds, and the recorded row values match with `+` to 8e-7 and with `-` to
/// 0.18: WAVE_QUERY.md, "FUN_005be520".)
///
/// The engine's phase argument is `DAT_00938758` **plus the query x**
/// (`(rw_phase + x) / TAU`), so the oscillators vary along the crest; callers
/// here pass whatever phase they want sampled. In the build phase the scale
/// is also tapered toward the far end (`crate::engine::surface::scale_at`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oscillators {
    pub offset_amp: f32,
    pub offset_rate: f32,
    pub scale_amp: f32,
    pub scale_rate: f32,
}

impl Oscillators {
    /// Read the four slots out of a `WAVEDATA.DAT` record.
    pub fn from_record(record: &crate::wavedata::Record) -> Option<Oscillators> {
        let s = crate::wavedata::OSC_SLOTS;
        Some(Oscillators {
            offset_amp: record.float(s.offset_amp)?,
            offset_rate: record.float(s.offset_rate)?,
            scale_amp: record.float(s.scale_amp)?,
            scale_rate: record.float(s.scale_rate)?,
        })
    }

    /// The engine's sine lookup: normalise the phase by `TAU`, scale by the
    /// rate, take 1000 buckets of it and index the table.
    ///
    /// The truncation and the wrap are the original's: a C remainder by
    /// 1000, and for a negative remainder `r` the table entry `-r`, negated
    /// (`0x5be86f`: the address `0x63d228 - 4r`, then `fchs`).
    fn sine(phase: f32, rate: f32) -> f32 {
        let cycles = (phase / core::f32::consts::TAU) * rate;
        let i = (cycles * SINE_ENTRIES as f32).trunc() as i64;
        let r = i % SINE_ENTRIES as i64;
        if r >= 0 {
            sine_table(r as usize)
        } else {
            -sine_table((-r) as usize)
        }
    }

    /// The multiplicative term, oscillating about 1.0.
    pub fn scale(&self, phase: f32) -> f32 {
        Self::sine(phase, self.scale_rate) * self.scale_amp + 1.0
    }

    /// The additive term, oscillating about 0.0.
    pub fn offset(&self, phase: f32) -> f32 {
        Self::sine(phase, self.offset_rate) * self.offset_amp
    }

    /// Whether either term can move the surface at all.
    ///
    /// `OPEN SEA`, the flat-water beach, has both amplitudes at exactly zero.
    pub fn is_inert(&self) -> bool {
        self.offset_amp == 0.0 && self.scale_amp == 0.0
    }
}

/// The wave surface, as `FUN_005be520` evaluates it.
///
/// The query is a **separable bicubic**: one cubic in x per z row, every row
/// evaluated at the query x, then a fresh cubic fitted through those values
/// over z. It does this for **two quantities at once**, and which two is the
/// thing that makes a wave possible.
///
/// `FUN_005be090` fits them from two different planes of the wave struct —
/// `esi - 0x400` and `esi`, which against the layout (`+0x1800` y, `+0x1c00`
/// z) are the **y plane and the z plane**. `FUN_005be520` then multiplies the
/// first by the scale oscillator and adds the offset oscillator to the
/// second, which matches what those two quantities are for: `.BEACH`'s
/// `scale` column multiplies y, and a wave advancing shoreward displaces z.
///
/// So a query returns a **(y, z) pair** for each `(x, row)`. The surface is
/// therefore **parametric**, not a height field, and that is what lets it
/// overhang — a height field with z fixed per row could never barrel.
#[derive(Debug, Clone)]
pub struct Surface {
    /// One cubic in x per z row, for the y plane.
    pub rows_y: Vec<Spline>,
    /// One cubic in x per z row, for the z plane.
    pub rows_z: Vec<Spline>,
    /// Column index to x coordinate.
    pub index_to_x: Spline,
    pub x_samples: usize,
    pub z_samples: usize,
    /// The authored zone of every grid vertex, in `[row][column]` order.
    ///
    /// This is `Point::region`, straight out of the `.WAVE` file, and the
    /// engine reads it exactly as data: `FUN_005c0cd0` rounds the solved
    /// cross-section parameter to the nearest point index `i` and the solved
    /// x to the nearest slice `j`, and returns `table[(i + 0x80) * 0x10 + j]`
    /// -- the loader having stored it at `+0x2000 + point * 0x40 + slice * 4`.
    ///
    /// So where a rider is on a wave is **looked up, not computed**. Nothing
    /// in the engine derives the face, the lip or the back from the geometry;
    /// the author of each beach painted it on.
    pub zones: Vec<u8>,
}

/// One cross-section of the surface: y and z as functions of the row index.
#[derive(Debug, Clone)]
pub struct Profile {
    pub y: Spline,
    pub z: Spline,
}

impl Profile {
    /// The `(y, z)` pair at a fractional row.
    pub fn at(&self, row: f32) -> (f32, f32) {
        (self.y.eval(row), self.z.eval(row))
    }
}

impl Surface {
    /// Build the surface for `grid`, with `y` scaled the way the loader
    /// scales it.
    pub fn build(grid: &Wave, scale: f32) -> Option<Surface> {
        if grid.x_samples < 3 || grid.z_samples < 3 {
            return None;
        }
        let xs: Vec<f32> = (0..grid.x_samples)
            .map(|i| grid.point(i, 0).expect("in range").pos[0])
            .collect();
        let mut rows_y = Vec::with_capacity(grid.z_samples);
        let mut rows_z = Vec::with_capacity(grid.z_samples);
        for zi in 0..grid.z_samples {
            let ys: Vec<f32> = (0..grid.x_samples)
                .map(|xi| grid.point(xi, zi).expect("in range").pos[1] * scale)
                .collect();
            let zs: Vec<f32> = (0..grid.x_samples)
                .map(|xi| grid.point(xi, zi).expect("in range").pos[2])
                .collect();
            rows_y.push(Spline::fit(&xs, &ys).ok()?);
            rows_z.push(Spline::fit(&xs, &zs).ok()?);
        }
        let x_idx: Vec<f32> = (0..grid.x_samples).map(|i| i as f32).collect();
        let mut zones = Vec::with_capacity(grid.x_samples * grid.z_samples);
        for zi in 0..grid.z_samples {
            for xi in 0..grid.x_samples {
                zones.push(grid.point(xi, zi).expect("in range").region);
            }
        }
        Some(Surface {
            rows_y,
            rows_z,
            index_to_x: Spline::fit(&x_idx, &xs).ok()?,
            x_samples: grid.x_samples,
            z_samples: grid.z_samples,
            zones,
        })
    }

    /// The authored zone at a column and row, both rounded as the engine
    /// rounds them.
    ///
    /// `FUN_005c0cd0` takes the nearest point index and the nearest slice and
    /// indexes the grid; there is no interpolation, so a zone changes in
    /// steps as a rider crosses a wave.
    /// The fractional grid column a world `x` falls on.
    ///
    /// The inverse of [`Surface::index_to_x`], by bisection, because the
    /// forward map is a spline through unevenly spaced samples -- Bells' are
    /// at -36, -30, -20, -12, -7, 1, 3, 5, 8, 12, 19, 35, 70, 107 and 140, so
    /// nothing linear will do.
    ///
    /// **This was missing, and [`Surface::zone`] was being handed a world `x`
    /// where it wanted a column.** It rounds and clamps to `x_samples - 1`, so
    /// on Bells every x of 14 or more read as column 14 and everything at or
    /// below zero as column 0. Column 14 is authored as zone 0x0e over rows 1
    /// to 8 and zone 0 above them, which is precisely the "37% in the flat in
    /// front, 7% off the grid" that two commits took for a rider who could
    /// not climb. He was on the wave; the lookup was not.
    pub fn column_of(&self, x: f32) -> f32 {
        let last = (self.x_samples - 1) as f32;
        let (x0, x1) = (self.index_to_x.eval(0.0), self.index_to_x.eval(last));
        let rising = x1 >= x0;
        if (rising && x <= x0) || (!rising && x >= x0) {
            return 0.0;
        }
        if (rising && x >= x1) || (!rising && x <= x1) {
            return last;
        }
        let (mut a, mut b) = (0.0f32, last);
        for _ in 0..32 {
            let mid = 0.5 * (a + b);
            if (self.index_to_x.eval(mid) < x) == rising {
                a = mid;
            } else {
                b = mid;
            }
        }
        0.5 * (a + b)
    }

    pub fn zone(&self, column: f32, row: f32) -> u8 {
        if self.zones.is_empty() {
            return 0;
        }
        let j = (column.round().max(0.0) as usize).min(self.x_samples - 1);
        let i = (row.round().max(0.0) as usize).min(self.z_samples - 1);
        self.zones[i * self.x_samples + j]
    }

    /// The cross-section the engine leaves in its output buffer for one x.
    ///
    /// `y_scale` multiplies the y quantity and `z_offset` is added to the z
    /// quantity, exactly where `FUN_005be520` applies its two oscillators.
    /// With the defaults (`1.0`, `0.0`) this is the resting surface, which is
    /// what the query itself uses when its flag is clear.
    pub fn profile(&self, x: f32, y_scale: f32, z_offset: f32) -> Profile {
        let row_idx: Vec<f32> = (0..self.z_samples).map(|i| i as f32).collect();
        let ys: Vec<f32> = self.rows_y.iter().map(|r| r.eval(x) * y_scale).collect();
        let zs: Vec<f32> = self.rows_z.iter().map(|r| r.eval(x) + z_offset).collect();
        Profile {
            y: Spline::fit(&row_idx, &ys).expect("row count already checked"),
            z: Spline::fit(&row_idx, &zs).expect("row count already checked"),
        }
    }

    /// Surface height at an x coordinate and a fractional row.
    pub fn height(&self, x: f32, row: f32) -> f32 {
        self.profile(x, 1.0, 0.0).y.eval(row)
    }

    /// Where a `(column, row)` pair sits in the world, both fractional.
    ///
    /// Unlike a height-field reading, `z` comes from the query rather than
    /// from a per-row constant, so this is the engine's actual surface.
    pub fn position(&self, col: f32, row: f32) -> [f32; 3] {
        let x = self.index_to_x.eval(col);
        let (y, z) = self.profile(x, 1.0, 0.0).at(row);
        [x, y, z]
    }
}

#[cfg(test)]
mod phase_tests {
    use super::*;

    /// The three phases, from the engine's own constants.
    #[test]
    fn phase_layout_matches_the_engine() {
        // At the floor the split is even: 5 building, 5 standing, 5 closing.
        let life = MIN_WAVE_LIFE;
        assert_eq!(WavePhase::at(0.0, life).phase, 0);
        assert_eq!(WavePhase::at(4.9, life).phase, 0);
        assert_eq!(WavePhase::at(5.1, life).phase, 1);
        assert_eq!(WavePhase::at(9.9, life).phase, 1);
        assert_eq!(WavePhase::at(10.1, life).phase, 2);
        assert_eq!(WavePhase::at(15.0, life).phase, 2);
        // Progress runs 0 to 1 within each.
        assert!((WavePhase::at(2.5, life).progress - 0.5).abs() < 1e-5);
        assert!((WavePhase::at(12.5, life).progress - 0.5).abs() < 1e-5);

        // A longer wave spends the extra time standing, with the building and
        // closing stretches unchanged at five units each.
        let long = 45.0;
        assert_eq!(WavePhase::at(4.9, long).phase, 0);
        assert_eq!(WavePhase::at(5.1, long).phase, 1);
        assert_eq!(WavePhase::at(39.9, long).phase, 1);
        assert_eq!(WavePhase::at(40.1, long).phase, 2);
    }

    /// A wave too short for both fixed stretches gets no standing phase, so
    /// it builds for half its life and closes for the other half.
    #[test]
    fn a_short_wave_has_no_standing_phase() {
        let life = 6.0;
        assert_eq!(WavePhase::at(0.0, life).phase, 0);
        assert_eq!(WavePhase::at(2.9, life).phase, 0);
        // Nothing stands: past half-life it is already closing.
        assert_eq!(WavePhase::at(3.1, life).phase, 2);
        assert!((WavePhase::at(3.0, life).progress - 0.0).abs() < 1e-5);
        assert!((WavePhase::at(6.0, life).progress - 1.0).abs() < 1e-5);
    }

    fn curve() -> ModeCurve {
        ModeCurve {
            mode: Mode::Surge,
            index_to_x: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 50.0, 100.0]).unwrap(),
            curve: Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).unwrap(),
            delta: 10.0,
            origin: 0.0,
            span: 2.0,
            extent: (0.0, 100.0),
            second: None,
        }
    }

    /// Phase 1 leaves the line untouched: the sweep is a no-op while the wave
    /// stands, which is why the break modes are all you see then.
    #[test]
    fn the_standing_phase_changes_nothing() {
        let c = curve();
        let at = Stage { stage: 0, k: 0.0 };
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
        let at = Stage { stage: 0, k: 0.0 };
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
        let at = Stage { stage: 0, k: 0.0 };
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

    /// A 5x5 patch whose z varies with **both** indices, so a reading that
    /// took z from the row alone would fail this.
    fn patch() -> (Vec<f32>, Vec<Vec<f32>>, Vec<Vec<f32>>) {
        let xs: Vec<f32> = (0..5).map(|i| i as f32 * 2.0).collect();
        let ys: Vec<Vec<f32>> = (0..5)
            .map(|z| (0..5).map(|x| ((x * z) as f32) * 0.5).collect())
            .collect();
        let zs: Vec<Vec<f32>> = (0..5)
            .map(|z| (0..5).map(|x| z as f32 * 3.0 + x as f32 * 0.75).collect())
            .collect();
        (xs, ys, zs)
    }

    fn surface() -> Surface {
        let (xs, ys, zs) = patch();
        let rows_y: Vec<Spline> = (0..5)
            .map(|z| Spline::fit(&xs, &ys[z]).expect("y fit"))
            .collect();
        let rows_z: Vec<Spline> = (0..5)
            .map(|z| Spline::fit(&xs, &zs[z]).expect("z fit"))
            .collect();
        let idx: Vec<f32> = (0..5).map(|i| i as f32).collect();
        Surface {
            rows_y,
            rows_z,
            index_to_x: Spline::fit(&idx, &xs).expect("x"),
            x_samples: 5,
            z_samples: 5,
            // The test patch is plain geometry with no authored zones; zone 0
            // reads as the back of a wave, which none of these tests ask
            // about.
            zones: vec![0; 25],
        }
    }

    /// Both fits interpolate their inputs, so the surface must pass through
    /// every grid point in **y and z**. Composing the two steps in the wrong
    /// order would fail this.
    #[test]
    fn surface_passes_through_its_grid_points() {
        let (xs, ys, zs) = patch();
        let s = surface();
        for zi in 0..5 {
            for xi in 0..5 {
                let (y, z) = s.profile(xs[xi], 1.0, 0.0).at(zi as f32);
                assert!(
                    (y - ys[zi][xi]).abs() < 1e-3,
                    "({xi},{zi}) y: got {y}, authored {}",
                    ys[zi][xi]
                );
                assert!(
                    (z - zs[zi][xi]).abs() < 1e-3,
                    "({xi},{zi}) z: got {z}, authored {}",
                    zs[zi][xi]
                );
            }
        }
    }

    /// The z the query returns varies **along the crest**, not just down the
    /// rows. This is the property that makes the surface parametric, and the
    /// one a height-field reading throws away.
    #[test]
    fn z_varies_along_the_crest() {
        let s = surface();
        let row = 2.0;
        let near = s.profile(0.0, 1.0, 0.0).at(row).1;
        let far = s.profile(8.0, 1.0, 0.0).at(row).1;
        assert!(
            (far - near).abs() > 1.0,
            "z should move along the crest: {near} vs {far}"
        );
    }

    /// The oscillators enter exactly where the query applies them: a scale on
    /// the y quantity and an offset added to the z quantity. Crucially they
    /// are **not** interchangeable — the scale must not touch z.
    #[test]
    fn scale_hits_y_and_offset_hits_z() {
        let s = surface();
        let (y0, z0) = s.profile(4.0, 1.0, 0.0).at(3.0);
        let (y1, z1) = s.profile(4.0, 2.0, 0.0).at(3.0);
        let (y2, z2) = s.profile(4.0, 1.0, 5.0).at(3.0);
        assert!((y1 - y0 * 2.0).abs() < 1e-3, "scale must multiply y");
        assert!((z1 - z0).abs() < 1e-3, "scale must leave z alone");
        assert!((z2 - (z0 + 5.0)).abs() < 1e-3, "offset must add to z");
        assert!((y2 - y0).abs() < 1e-3, "offset must leave y alone");
    }

    /// The scale oscillates about unity and the offset about zero, which is
    /// the whole point of the asymmetric `+ 1.0`.
    #[test]
    fn the_oscillators_sit_about_unity_and_zero() {
        let o = Oscillators {
            offset_amp: 0.3,
            offset_rate: 0.8,
            scale_amp: 0.1,
            scale_rate: 0.3,
        };
        let mut s_lo = f32::INFINITY;
        let mut s_hi = f32::NEG_INFINITY;
        let mut o_lo = f32::INFINITY;
        let mut o_hi = f32::NEG_INFINITY;
        for i in 0..2000 {
            let phase = i as f32 * 0.05;
            s_lo = s_lo.min(o.scale(phase));
            s_hi = s_hi.max(o.scale(phase));
            o_lo = o_lo.min(o.offset(phase));
            o_hi = o_hi.max(o.offset(phase));
        }
        assert!(s_lo > 1.0 - 0.1 - 1e-3 && s_hi < 1.0 + 0.1 + 1e-3, "{s_lo}..{s_hi}");
        assert!(s_lo < 0.95 && s_hi > 1.05, "scale should swing: {s_lo}..{s_hi}");
        assert!(o_lo > -0.3 - 1e-3 && o_hi < 0.3 + 1e-3, "{o_lo}..{o_hi}");
        assert!(o_lo < -0.2 && o_hi > 0.2, "offset should swing: {o_lo}..{o_hi}");
    }

    /// The scale adds the sine (`S * amp + 1`, not `1 - S * amp`), and a
    /// negative bucket reads the negated table at its magnitude.
    #[test]
    fn the_scale_adds_and_negative_buckets_negate() {
        let o = Oscillators {
            offset_amp: 0.5,
            offset_rate: 1.0,
            scale_amp: 0.5,
            scale_rate: 1.0,
        };
        // phase/TAU * 1000 = 250.5: bucket 250, sine ~ +1.
        let ph = 250.5 * core::f32::consts::TAU / 1000.0;
        assert!((o.scale(ph) - 1.5).abs() < 1e-3, "{}", o.scale(ph));
        assert!((o.offset(ph) - 0.5).abs() < 1e-3, "{}", o.offset(ph));
        // Bucket -1: C remainder -1, so -table[1], not table[999].
        let neg = -1.5 * core::f32::consts::TAU / 1000.0;
        assert_eq!(o.offset(neg), -sine_table(1) * 0.5);
        assert_ne!(o.offset(neg), sine_table(999) * 0.5);
    }

    /// The four entries next to a zero crossing are the shipped values.
    #[test]
    fn sine_table_near_zero_is_the_shipped_value() {
        assert_eq!(sine_table(0).to_bits(), 0x3b4d_e315);
        assert_eq!(sine_table(499).to_bits(), 0x3b4d_e315);
        assert_eq!(sine_table(500).to_bits(), 0xbb4d_e315);
        assert_eq!(sine_table(999).to_bits(), 0xbb4d_e315);
    }

    /// A beach with zero amplitudes cannot move, whatever the phase.
    #[test]
    fn zero_amplitudes_are_inert() {
        let o = Oscillators {
            offset_amp: 0.0,
            offset_rate: 0.8,
            scale_amp: 0.0,
            scale_rate: 0.2,
        };
        assert!(o.is_inert());
        for i in 0..200 {
            let phase = i as f32 * 0.37;
            assert_eq!(o.scale(phase), 1.0);
            assert_eq!(o.offset(phase), 0.0);
        }
    }

    /// The sine table is the shipped one: midpoint-sampled, and periodic.
    #[test]
    fn sine_table_is_midpoint_sampled() {
        assert!((sine_table(0) - 0.003_141_6).abs() < 1e-6);
        assert!((sine_table(250) - 0.999_995).abs() < 1e-5);
        assert!((sine_table(750) + 0.999_995).abs() < 1e-5);
        assert_eq!(sine_table(1000), sine_table(0), "wraps");
        for i in 0..SINE_ENTRIES {
            assert!(sine_table(i).abs() < 1.0, "entry {i} reached unity");
        }
    }
}
