//! `sin` and `cos` for `f32`, the same bits on every target.
//!
//! `f32::sin` and `f32::cos` call the platform's maths library, and the
//! libraries disagree in the last bit for a few arguments: MSVC's `cosf`
//! gives `0x3f7ffe1b` for `cos(-0.0075998)` where wasm's gives
//! `0x3f7ffe1c` (the value nearer the true cosine). The engine ties a
//! rider's matrix to these results, so a native run and a wasm run drifted
//! apart (PIPELINE tick 2503, seed 7). These functions are plain `f64`
//! arithmetic (`+ - * /` only, which IEEE fixes on every target): a
//! Cody-Waite reduction to a quarter turn (pi/2 in two parts), then the
//! Taylor series on the reduced argument, rounded once to `f32`.

const INV_PIO2: f64 = 6.366_197_723_675_813_824_33e-01;
/// pi/2 cut to 33 significant bits, so `f * PIO2_1` is exact for `|f| < 2^20`.
const PIO2_1: f64 = 1.570_796_326_734_125_6;
/// pi/2 - PIO2_1.
const PIO2_1T: f64 = 6.077_100_506_506_192e-11;
/// `1.5 / EPSILON`: adding and subtracting it rounds to the nearest integer.
const TOINT: f64 = 1.5 / f64::EPSILON;

/// sin on [-pi/4 - e, pi/4 + e]: the Taylor series (1/n! as exact IEEE
/// divisions) to x^17; the next term is below 1e-19.
fn sin_kernel(x: f64) -> f64 {
    let z = x * x;
    // Horner on z: 1 - z/3! + z^2/5! - ... + z^8/17!
    let mut r = 1.0 / 355_687_428_096_000.0;
    r = r * z - 1.0 / 1_307_674_368_000.0;
    r = r * z + 1.0 / 6_227_020_800.0;
    r = r * z - 1.0 / 39_916_800.0;
    r = r * z + 1.0 / 362_880.0;
    r = r * z - 1.0 / 5_040.0;
    r = r * z + 1.0 / 120.0;
    r = r * z - 1.0 / 6.0;
    x + x * z * r
}

/// cos on the same range, to x^18.
fn cos_kernel(x: f64) -> f64 {
    let z = x * x;
    // 1 - z/2! + z^2/4! - ... + z^9/18!
    let mut r = -(1.0 / 6_402_373_705_728_000.0);
    r = r * z + 1.0 / 20_922_789_888_000.0;
    r = r * z - 1.0 / 87_178_291_200.0;
    r = r * z + 1.0 / 479_001_600.0;
    r = r * z - 1.0 / 3_628_800.0;
    r = r * z + 1.0 / 40_320.0;
    r = r * z - 1.0 / 720.0;
    r = r * z + 1.0 / 24.0;
    r = r * z - 0.5;
    1.0 + z * r
}

/// `(quadrant, reduced)` with `x = quadrant * pi/2 + reduced`.
fn reduce(x: f32) -> (i64, f64) {
    let x = f64::from(x);
    if x.abs() < 1.0e6 {
        let f = (x * INV_PIO2 + TOINT) - TOINT;
        (f as i64, (x - f * PIO2_1) - f * PIO2_1T)
    } else {
        // Far outside anything the engine passes (angles are radians of a
        // lean or a turn). `%` (fmod) is exact for the f64 TAU, so the result
        // is the same on every target; TAU is not 2*pi, so past 1e6 radians
        // the reduced angle is off by about |x| * 2.4e-16, and that is all.
        let r = x % core::f64::consts::TAU;
        let f = (r * INV_PIO2 + TOINT) - TOINT;
        (f as i64, (r - f * PIO2_1) - f * PIO2_1T)
    }
}

pub fn sinf(x: f32) -> f32 {
    if !x.is_finite() {
        return f32::NAN;
    }
    if x == 0.0 {
        // sin(-0.0) is -0.0; the series below would give +0.0.
        return x;
    }
    let (n, y) = reduce(x);
    (match n & 3 {
        0 => sin_kernel(y),
        1 => cos_kernel(y),
        2 => -sin_kernel(y),
        _ => -cos_kernel(y),
    }) as f32
}

pub fn cosf(x: f32) -> f32 {
    if !x.is_finite() {
        return f32::NAN;
    }
    let (n, y) = reduce(x);
    (match n & 3 {
        0 => cos_kernel(y),
        1 => -sin_kernel(y),
        2 => -cos_kernel(y),
        _ => sin_kernel(y),
    }) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_case_that_split_native_from_wasm() {
        let x = f32::from_bits(0xbbf9_07bd);
        assert_eq!(cosf(x).to_bits(), 0x3f7f_fe1c);
    }

    #[test]
    fn agrees_with_f64_maths_to_f32_precision() {
        let mut worst = 0.0f64;
        let mut x = -20.0f32;
        while x < 20.0 {
            for (a, b) in [(sinf(x), f64::from(x).sin()), (cosf(x), f64::from(x).cos())] {
                worst = worst.max((f64::from(a) - b).abs());
            }
            x += 0.000_731;
        }
        assert!(worst < 7.0e-8, "worst {worst}");
    }

    #[test]
    fn exact_points() {
        assert_eq!(sinf(0.0), 0.0);
        assert_eq!(cosf(0.0), 1.0);
        assert_eq!(cosf(-0.0), 1.0);
        assert!(sinf(f32::NAN).is_nan() && cosf(f32::INFINITY).is_nan());
    }

    #[test]
    fn sin_keeps_the_sign_of_zero() {
        assert_eq!(sinf(-0.0).to_bits(), (-0.0f32).to_bits());
        assert_eq!(sinf(0.0).to_bits(), 0);
    }
}
