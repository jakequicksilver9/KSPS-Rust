//! The engine's cubic spline, recovered from `FUN_004f0b30`.
//!
//! One routine in the binary fits every curve the wave subsystem uses, and it
//! is called from eleven sites. Three of those sites are inside functions
//! Ghidra never recognised as code (the wave modes' vtable methods), which is
//! why a caller list alone under-reports it.
//!
//! The call at `0x5c6bcf`, inside a mode's vtable slot 0, pushes seven
//! arguments and gives the signature outright:
//!
//! ```text
//! push [esi+0x238] ; a      push [esi+0x220] ; b
//! push [esi+0x208] ; c      push [esi+0x1f0] ; d
//! push 6           ; n
//! push [esi+0x1d8] ; y      push [esi+0x1c0] ; x
//! call 0x4f0b30 ; add esp, 0x1c        <- 7 dwords
//! ```
//!
//! and the consumer confirms the order independently: the curve evaluator at
//! `0x5c6c40` reads those same four tables back by Horner's method as the
//! cubic, quadratic, linear and constant terms, in exactly that sequence.
//! Two unrelated sites agreeing on the layout is what makes it unambiguous.
//!
//! # Which spline it is
//!
//! A **natural** cubic spline, solved by the Thomas algorithm. The boundary
//! condition is explicit in the code rather than inferred: `param_4[0] = 0.0`
//! and `param_5[n-1] = 0` zero the second derivative at both ends, which is
//! the definition of the natural spline. The back substitution carries the
//! classic `1/3` factors (`0.33333334` appears literally in the binary).
//!
//! On a segment starting at knot `i`, with `dt = t - x[i]`:
//!
//! ```text
//! s(t) = a[i] + b[i]*dt + c[i]*dt^2 + d[i]*dt^3
//! ```
//!
//! # Fidelity
//!
//! The engine stores every array as `f32` and reads values back out of those
//! arrays mid-algorithm, so the rounding is part of the result and this
//! implementation reproduces it: the tables here are `f32` and are written and
//! re-read at the same points.
//!
//! The one quantity the original keeps in a register across iterations is the
//! Thomas sweep's reciprocal, which on x86 lives in an 80-bit x87 register.
//! There is no 80-bit type here, so it is held as `f64` — the closest IEEE
//! type, and nearer the original than `f32` would be. This is the only
//! deliberate numerical deviation in the module.

use crate::{Error, Result};

/// A fitted natural cubic spline over `n` knots.
///
/// The four coefficient tables are kept separate rather than interleaved,
/// matching the engine's own layout so a reader can line them up against the
/// offsets in `docs/`.
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    /// Knot positions, strictly increasing.
    pub x: Vec<f32>,
    /// Constant term; equal to the fitted value at each knot.
    pub a: Vec<f32>,
    /// Linear term.
    pub b: Vec<f32>,
    /// Quadratic term; zero at both ends, which is what makes it *natural*.
    pub c: Vec<f32>,
    /// Cubic term.
    pub d: Vec<f32>,
}

impl Spline {
    /// Fit a natural cubic spline through `(x, y)`, as `FUN_004f0b30` does.
    ///
    /// `x` must be strictly increasing. The original divides by the knot
    /// spacing without checking, so a repeated knot there yields infinities;
    /// both callers in the binary de-duplicate their knots first, by nudging a
    /// repeat upward, precisely to avoid that. Rather than reproduce a
    /// division by zero this returns an error, and callers that want the
    /// engine's behaviour can de-duplicate the way it does.
    ///
    /// Three knots is the true minimum: the original reads `x[2]` and `y[2]`
    /// unconditionally in its prologue, so a shorter call would read past the
    /// arrays.
    pub fn fit(x: &[f32], y: &[f32]) -> Result<Spline> {
        let n = x.len();
        if y.len() != n {
            return Err(Error::Invariant {
                what: "spline",
                detail: "x and y must be the same length",
            });
        }
        if n < 3 {
            return Err(Error::Invariant {
                what: "spline",
                detail: "needs at least 3 knots; the engine reads x[2] unconditionally",
            });
        }
        // Phrased as "not all increasing" so a NaN knot, which fails every
        // comparison, is refused rather than silently accepted.
        if !x.windows(2).all(|w| w[1] > w[0]) {
            return Err(Error::Invariant {
                what: "spline",
                detail: "knots must be strictly increasing",
            });
        }

        // `h` and `slope` occupy the arrays that end up holding `b` and `a`,
        // exactly as the original reuses `param_6` and `param_7`.
        let mut h = vec![0.0f32; n];
        let mut slope = vec![0.0f32; n];
        let mut c = vec![0.0f32; n];
        let mut d = vec![0.0f32; n];

        h[0] = x[1] - x[0];
        slope[0] = (y[1] - y[0]) / h[0];
        h[1] = x[2] - x[1];
        slope[1] = (y[2] - y[1]) / h[1];
        d[0] = 0.0;

        // The sweep's reciprocal: the one value held in a register, so it is
        // not rounded to f32 between iterations.
        let mut g = 1.0f64 / (2.0 * (f64::from(h[1]) + f64::from(h[0])));
        c[1] = ((f64::from(slope[1]) - f64::from(slope[0])) * 3.0 * g) as f32;

        for i in 2..n - 1 {
            h[i] = x[i + 1] - x[i];
            slope[i] = (y[i + 1] - y[i]) / h[i];
            d[i - 1] = (g * f64::from(h[i - 1])) as f32;
            g = 1.0
                / (2.0 * (f64::from(h[i]) + f64::from(h[i - 1]))
                    - g * f64::from(h[i - 1]) * f64::from(h[i - 1]));
            c[i] = (((f64::from(slope[i]) - f64::from(slope[i - 1])) * 3.0
                - f64::from(c[i - 1]) * f64::from(h[i - 1]))
                * g) as f32;
        }

        // Natural at the far end, then back-substitute.
        d[n - 2] = 0.0;
        c[n - 1] = 0.0;
        let mut a = vec![0.0f32; n];
        for i in (1..n - 1).rev() {
            let ci = c[i] - d[i] * c[i + 1];
            c[i] = ci;
            d[i] = (c[i + 1] - ci) / (h[i] * 3.0);
            // `b` overwrites `h`, and `a` overwrites `slope`, in that order:
            // the linear term needs the slope that the value then replaces.
            let bi = slope[i] - (ci + ci + c[i + 1]) * h[i] * (1.0 / 3.0);
            a[i] = y[i];
            h[i] = bi;
        }

        c[0] = 0.0;
        d[0] = c[1] / (h[0] * 3.0);
        h[0] = slope[0] - c[1] * h[0] * (1.0 / 3.0);
        a[0] = y[0];
        // The last knot ends the domain; no segment starts there. The engine
        // leaves those slots as whatever the sweep left behind, and nothing
        // reads them, because a clamped parameter never selects index n-1.
        a[n - 1] = y[n - 1];

        Ok(Spline {
            x: x.to_vec(),
            a,
            b: h,
            c,
            d,
        })
    }

    /// The segment index the engine's binary search would select for `t`.
    ///
    /// This reproduces the search in the curve evaluators rather than a
    /// textbook one: it narrows `[lo, hi]` by halving until they are adjacent
    /// and returns `lo`, which means a `t` below the first knot selects
    /// segment 0 and a `t` above the last selects the final segment. Callers
    /// in the binary clamp `t` to the domain first, so neither case arises
    /// there.
    pub fn segment(&self, t: f32) -> usize {
        let mut lo = 0usize;
        let mut hi = self.x.len() - 1;
        while hi - lo > 1 {
            let mid = (hi + lo) / 2;
            if self.x[mid] < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// Evaluate the spline at `t` by Horner's method, as the engine does.
    pub fn eval(&self, t: f32) -> f32 {
        let i = self.segment(t);
        let dt = t - self.x[i];
        ((self.d[i] * dt + self.c[i]) * dt + self.b[i]) * dt + self.a[i]
    }

    /// The domain's end, which the engine reads as the last knot.
    ///
    /// Two unrelated places use this same idiom — a mode object's `+0x1d4` is
    /// `+0x1c0 + 5*4`, and the ripple's period `DAT_00948c2c` is
    /// `DAT_00948c18 + 5*4` — so "the span is the final knot" is a convention
    /// of this engine rather than a coincidence at one site.
    pub fn span(&self) -> f32 {
        self.x[self.x.len() - 1]
    }

    /// Nudge repeated knots apart the way the engine's callers do.
    ///
    /// Both fit sites walk their knots looking for a value equal to its
    /// predecessor and move the repeat up before fitting, because the fit
    /// divides by the spacing. Returns the adjusted knots.
    pub fn dedup_knots(x: &[f32]) -> Vec<f32> {
        let mut out = x.to_vec();
        for i in 1..out.len() {
            if out[i] <= out[i - 1] {
                // The smallest step that is representable next to the
                // previous knot, so the fit sees a strictly increasing run
                // without materially moving the curve.
                let mut next = f32::from_bits(out[i - 1].to_bits() + 1);
                if next <= out[i - 1] || next.is_nan() {
                    next = out[i - 1] + f32::EPSILON;
                }
                out[i] = next;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spline through collinear points is that line, to rounding.
    #[test]
    fn straight_line_is_reproduced() {
        let x: Vec<f32> = (0..6).map(|i| i as f32).collect();
        let y: Vec<f32> = x.iter().map(|v| 3.0 * v + 1.0).collect();
        let s = Spline::fit(&x, &y).expect("fit");
        for i in 0..=50 {
            let t = i as f32 * 0.1;
            assert!(
                (s.eval(t) - (3.0 * t + 1.0)).abs() < 1e-4,
                "t={t} gave {}",
                s.eval(t)
            );
        }
    }

    /// The defining property: it passes through every knot.
    #[test]
    fn interpolates_its_knots() {
        let x = [0.0f32, 1.0, 2.5, 4.0, 6.0, 9.0];
        let y = [0.0f32, 2.0, -1.0, 3.0, 0.5, 1.0];
        let s = Spline::fit(&x, &y).expect("fit");
        for i in 0..x.len() {
            assert!(
                (s.eval(x[i]) - y[i]).abs() < 1e-4,
                "knot {i} at x={} gave {} not {}",
                x[i],
                s.eval(x[i]),
                y[i]
            );
        }
    }

    /// Natural means the second derivative vanishes at both ends. The
    /// quadratic coefficient *is* half that second derivative, so this reads
    /// the condition straight off the table the engine stores.
    #[test]
    fn is_natural_at_both_ends() {
        let x = [0.0f32, 1.0, 2.5, 4.0, 6.0, 9.0];
        let y = [0.0f32, 2.0, -1.0, 3.0, 0.5, 1.0];
        let s = Spline::fit(&x, &y).expect("fit");
        assert_eq!(s.c[0], 0.0, "second derivative at the first knot");
        assert_eq!(s.c[x.len() - 1], 0.0, "second derivative at the last knot");
    }

    /// Adjacent segments must agree in value and slope at the knot they share,
    /// or the curve is not a spline at all.
    #[test]
    fn segments_join_smoothly() {
        let x = [0.0f32, 1.0, 2.5, 4.0, 6.0, 9.0];
        let y = [0.0f32, 2.0, -1.0, 3.0, 0.5, 1.0];
        let s = Spline::fit(&x, &y).expect("fit");
        for i in 0..x.len() - 2 {
            let h = x[i + 1] - x[i];
            // value and first derivative of segment i at its right end
            let v = ((s.d[i] * h + s.c[i]) * h + s.b[i]) * h + s.a[i];
            let dv = (3.0 * s.d[i] * h + 2.0 * s.c[i]) * h + s.b[i];
            assert!((v - s.a[i + 1]).abs() < 1e-3, "value break at knot {}", i + 1);
            assert!((dv - s.b[i + 1]).abs() < 1e-3, "slope break at knot {}", i + 1);
        }
    }

    #[test]
    fn span_is_the_final_knot() {
        let x = [0.0f32, 1.0, 2.5, 4.0, 6.0, 9.0];
        let y = [0.0f32, 2.0, -1.0, 3.0, 0.5, 1.0];
        let s = Spline::fit(&x, &y).expect("fit");
        assert_eq!(s.span(), 9.0);
    }

    #[test]
    fn rejects_what_the_engine_would_divide_by_zero_on() {
        let x = [0.0f32, 1.0, 1.0, 4.0];
        let y = [0.0f32, 2.0, -1.0, 3.0];
        assert!(Spline::fit(&x, &y).is_err(), "repeated knot must be refused");
        let fixed = Spline::dedup_knots(&x);
        assert!(fixed[2] > fixed[1], "dedup must break the tie");
        assert!(Spline::fit(&fixed, &y).is_ok(), "deduped knots must fit");
    }

    #[test]
    fn rejects_too_few_knots() {
        assert!(Spline::fit(&[0.0, 1.0], &[0.0, 1.0]).is_err());
        assert!(Spline::fit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 0.0]).is_ok());
    }

    /// The search must land on the segment containing `t`.
    #[test]
    fn segment_search_matches_the_engines() {
        let x = [0.0f32, 1.0, 2.5, 4.0, 6.0, 9.0];
        let y = [0.0f32; 6];
        let s = Spline::fit(&x, &y).expect("fit");
        assert_eq!(s.segment(0.5), 0);
        assert_eq!(s.segment(1.5), 1);
        assert_eq!(s.segment(3.0), 2);
        assert_eq!(s.segment(5.0), 3);
        assert_eq!(s.segment(7.0), 4);
        // Outside the domain the search saturates rather than failing, which
        // is why every caller clamps first.
        assert_eq!(s.segment(-10.0), 0);
        assert_eq!(s.segment(100.0), 4);
    }
}
