//! The wave mesh the way the original builds it (WAVEMESH.md): the engine's
//! gameplay section drawn as is, on the game's column and row tables, inside a
//! flat ring, with per-grid-point colour, translucency mask and foam weight.
//! Values set by eye carry `// TUNED:` comments.

use bevy::prelude::*;
use ksps_formats::beachdata::Field;
use ksps_formats::engine::state::WaveGlobals;
use ksps_formats::engine::surface::{self, Globals, WaveSetup};
use ksps_formats::engine::timeline::w2;
use std::sync::atomic::{AtomicU32, Ordering};

/// Render columns across the crest (`0x6840c4` + 1) and rows (`0x6840c8` + 1).
pub const COLS: usize = 51;
pub const ROWS: usize = 31;

/// The deepest fold of the last mesh built, as f32 bits (diagnostic).
pub static LAST_FOLD: AtomicU32 = AtomicU32::new(0);

/// The static row masses (`0x684178`), per row segment.
const ROW_MASSES: [f32; 16] = [
    1.0, 2.0, 2.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 2.0, 4.0, 0.5, 0.5, 1.0, 1.0, 3.0,
];

/// The 31 row parameters: the row knots split into 30 parts of equal mass
/// (`FUN_005bf230`'s row half, `FUN_005bf930`).
pub fn render_rows(knots: &[f32]) -> Vec<f32> {
    let n = knots.len();
    let seg = n.saturating_sub(1);
    let mass: Vec<f32> = (0..seg)
        .map(|i| ROW_MASSES.get(i).copied().unwrap_or(1.0))
        .collect();
    let total: f32 = mass.iter().sum();
    let mut out = Vec::with_capacity(ROWS);
    out.push(knots[0]);
    for j in 1..ROWS - 1 {
        let mut want = total * j as f32 / (ROWS - 1) as f32;
        let mut r = knots[n - 1];
        for i in 0..seg {
            if want <= mass[i] || i + 1 == seg {
                r = knots[i] + (knots[i + 1] - knots[i]) * (want / mass[i]).min(1.0);
                break;
            }
            want -= mass[i];
        }
        out.push(r);
    }
    out.push(knots[n - 1]);
    out
}

/// The 51 render columns: the timeline's table, closed with `xhi`.
fn render_cols(setup: &WaveSetup, w: &WaveGlobals) -> Vec<f32> {
    let mut v: Vec<f32> = match &w.extra {
        Some(e) if e.len() >= w2::COLS + 200 => (0..COLS - 1)
            .map(|i| {
                let o = w2::COLS + 4 * i;
                f32::from_le_bytes(e[o..o + 4].try_into().unwrap())
            })
            .collect(),
        _ => (0..COLS - 1)
            .map(|i| setup.xlo + (setup.xhi - setup.xlo) * i as f32 / (COLS - 1) as f32)
            .collect(),
    };
    v.push(setup.xhi);
    v
}

/// Per-grid-point planes: tint (r, g, b, 0..1), translucency mask and foam
/// weight (0..1), column-major as the grid.
struct Planes {
    tint: Vec<[f32; 3]>,
    mask: Vec<f32>,
    foam: Vec<f32>,
    nz: usize,
}

/// BEACHDATA column 35, the foam mode.
fn foam_mode(setup: &WaveSetup) -> i32 {
    setup
        .beach_row
        .as_ref()
        .and_then(|b| match b.fields.get(35) {
            Some(Field::Int(v)) => Some(*v),
            _ => None,
        })
        .unwrap_or(0)
}

fn planes(setup: &WaveSetup) -> Planes {
    let g = &setup.grid;
    let (nx, nz) = (g.x_samples, g.z_samples);
    let mode = foam_mode(setup);
    let ([c_lo, r_lo], [c_hi, r_hi]) = setup.foam_box();
    let (mut tint, mut mask, mut foam) = (Vec::new(), Vec::new(), Vec::new());
    for ix in 0..nx {
        for iz in 0..nz {
            let p = g.point(ix, iz);
            // Plane-0 bytes 0, 1, 2 are B, G, R of the packed colour.
            let t = p.map_or([128; 4], |p| p.tint);
            tint.push([t[2] as f32 / 128.0, t[1] as f32 / 128.0, t[0] as f32 / 128.0]);
            // Rows below marker 30's row (2.3), but not row 0 or the end columns.
            let front = iz >= 1 && iz <= 2 && ix >= 1 && ix + 1 < nx;
            mask.push(if front { 0.0 } else { 1.0 });
            let region = p.map_or(0, |p| p.region);
            // Mode 1: the marker 41..42 box (WaveSetup::foam_box).
            let f = mode == 1
                && (c_lo..=c_hi).contains(&ix)
                && (r_lo..=r_hi).contains(&iz)
                && (region == 1 || region == 9);
            foam.push(if f { 1.0 } else { 0.0 });
        }
    }
    Planes { tint, mask, foam, nz }
}

/// Bilinear blend of a plane at x-segment `lo` / fraction `cf` and row `r`.
fn bilerp<T: Copy>(
    plane: &[T],
    nz: usize,
    nx: usize,
    lo: usize,
    cf: f32,
    r: f32,
    mix: impl Fn(T, f32) -> T + Copy,
    add: impl Fn(T, T) -> T,
    zero: T,
) -> T {
    let ri = (r.trunc() as usize).min(nz - 1);
    let f = r - r.trunc();
    let r1 = (ri + 1).min(nz - 1);
    let (l0, l1) = (lo.min(nx - 1), (lo + 1).min(nx - 1));
    let at = |c: usize, rr: usize| plane[c * nz + rr];
    let mut acc = zero;
    for (c, wc) in [(l0, 1.0 - cf), (l1, cf)] {
        for (rr, wr) in [(ri, 1.0 - f), (r1, f)] {
            acc = add(acc, mix(at(c, rr), wc * wr));
        }
    }
    acc
}

/// The view-angle colour ramp (the shader's `lerp(Far, Near, falloff(cos))`),
/// as a multiplier on the palette colour, which is already tuned to the
/// water as the camera sees it flat.
fn ramp(setup: &WaveSetup, cos: f32) -> [f32; 3] {
    let Some(b) = setup.beach_row.as_ref() else {
        return [1.0; 3];
    };
    let (Some(near), Some(far)) = (b.light_colour(0), b.light_colour(1)) else {
        return [1.0; 3];
    };
    let fall = |c: f32| {
        let s = b.float(49).unwrap_or(1.0);
        let o = b.float(50).unwrap_or(0.0);
        let lo = b.float(51).unwrap_or(0.0);
        let hi = b.float(52).unwrap_or(1.0);
        (c * s + o).clamp(lo.min(hi), hi.max(lo))
    };
    // TUNED: the palette is matched on flat water seen at this cosine.
    const REF_COS: f32 = 0.25;
    let (t, t0) = (fall(cos), fall(REF_COS));
    let mut m = [1.0; 3];
    for k in 0..3 {
        let at = |t: f32| far[k] + (near[k] - far[k]) * t;
        // TUNED: bounded so a near-black Near colour cannot erase a channel.
        m[k] = (at(t) / at(t0).max(1e-3)).clamp(0.45, 1.8);
    }
    m
}

/// `BumpFalloff(cos)`: BEACHDATA columns 53..56 (scale, offset, min, max),
/// `clamp((cos + off - 0.5) * scale + 0.5, min, max)` as `FUN_004a8410` packs it.
fn bump_falloff(setup: &WaveSetup, cos: f32) -> f32 {
    let Some(b) = setup.beach_row.as_ref() else {
        return 1.0;
    };
    let (s, o) = (b.float(53).unwrap_or(1.0), b.float(54).unwrap_or(0.0));
    let (lo, hi) = (b.float(55).unwrap_or(0.0), b.float(56).unwrap_or(1.0));
    ((cos + o - 0.5) * s + 0.5).clamp(lo.min(hi), hi.max(lo))
}

/// Cube sample to vertex-colour units. The vertex colour is multiplied by the
/// material albedo (0.06) and lit, while the game adds the cube after lighting.
// TUNED: against the bright lips of gfx-ref teahupoo real-05 and mundaka real-03.
const CUBE_GAIN: f32 = 2.4;
/// Share of the base colour the reflection displaces at full weight.
const BASE_DIM: f32 = 0.35;

/// Alpha of the front water: `1 - A(cos) * (1 - mask)`, with the beach's
/// alpha falloff (columns 57..60) and the camera-height fade.
fn front_alpha(setup: &WaveSetup, cos: f32, cam_y: f32) -> f32 {
    let Some(b) = setup.beach_row.as_ref() else {
        return 1.0;
    };
    let (s, o) = (b.float(57).unwrap_or(0.0), b.float(58).unwrap_or(0.0));
    let (lo, hi) = (b.float(59).unwrap_or(0.0), b.float(60).unwrap_or(0.0));
    let fade = ((20.0 - cam_y) / 10.0).clamp(0.0, 1.0);
    let a = (cos * s + o).clamp(lo.min(hi * fade), (hi * fade).max(lo));
    1.0 - a
}

/// The UV offset of the flowing water: `flow` is the world distance flowed
/// (x at SpeedX, z at the slot-7 speed), `su`/`sv` the UV per world unit.
/// Wrapped to one tile to keep the floats small.
pub fn scroll_uv(su: f32, sv: f32, flow: Vec2) -> Vec2 {
    Vec2::new((su * flow.x).rem_euclid(1.0), (sv * flow.y).rem_euclid(1.0))
}

/// The wave as the original draws it.
pub fn build(setup: &WaveSetup, w: &WaveGlobals, flow: Vec2) -> Mesh {
    let g = Globals::from_wave(setup, w);
    let cols = render_cols(setup, w);
    let knots = &setup.row_knots;
    let rows = render_rows(knots);
    let rest: Vec<f32> = rows.iter().map(|&r| setup.rest.eval(r)).collect();
    let pl = planes(setup);
    let nxg = setup.grid.x_samples;
    let xk = &setup.x_knots;
    let nxk = setup.cols.min(xk.len());
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    let (cam, _) = view();
    let cube = crate::look::water::cube_env();

    let mut positions = Vec::with_capacity(COLS * ROWS);
    let mut normals = Vec::with_capacity(COLS * ROWS);
    let mut colors = Vec::with_capacity(COLS * ROWS);
    let mut peak = 0.0f32;
    for c in 0..COLS {
        let x = cols[c];
        let ring_col = c == 0 || c == COLS - 1;
        let line = match c {
            0 => if g.flip { xhi } else { xlo },
            _ if c == COLS - 1 => if g.flip { xlo } else { xhi },
            _ => surface::breaking_line(setup, &g, x),
        };
        let sec = surface::cross_section(setup, &g, x, line);
        // The x-knot segment holding `line`, and the fraction along it.
        let (mut lo, mut hi) = (0usize, nxk.saturating_sub(1).max(1));
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if xk[mid] < line { lo = mid } else { hi = mid }
        }
        let cf = if nxk >= 2 {
            ((line - xk[lo]) / (xk[lo + 1] - xk[lo])).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut run = f32::MIN;
        for j in 0..ROWS {
            let r = rows[j];
            let ring = ring_col || j == 0 || j == ROWS - 1;
            let (p, n) = if ring {
                ([x, 0.0, rest[j]], Vec3::Y)
            } else {
                let (y, z) = surface::section_point(setup, &sec, r);
                // The row-direction slope, as the game's `(0, Z', -Y')`.
                let e = 1e-3;
                let (ra, rb) = ((r - e).max(knots[0]), (r + e).min(knots[knots.len() - 1]));
                let (ya, za) = surface::section_point(setup, &sec, ra);
                let (yb, zb) = surface::section_point(setup, &sec, rb);
                let n = Vec3::new(0.0, zb - za, -(yb - ya))
                    .try_normalize()
                    .unwrap_or(Vec3::Y);
                run = run.max(z);
                peak = peak.max(run - z);
                ([x, y, z], n)
            };
            let pv = Vec3::from(p);
            let cos = n.dot((cam - pv).normalize_or_zero()).abs();
            let tint = bilerp(
                &pl.tint, pl.nz, nxg, lo, cf, r,
                |t, k| [t[0] * k, t[1] * k, t[2] * k],
                |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]],
                [0.0; 3],
            );
            let mask = bilerp(&pl.mask, pl.nz, nxg, lo, cf, r, |t, k| t * k, |a, b| a + b, 0.0);
            let foam = bilerp(&pl.foam, pl.nz, nxg, lo, cf, r, |t, k| t * k, |a, b| a + b, 0.0);
            let mut c4 = crate::look::water::vertex_color(tint, p[1], foam * FOAM_MAX);
            let m = ramp(setup, cos);
            for k in 0..3 {
                c4[k] *= m[k];
            }
            // The CUBEENV reflection, ADDED to the lit colour with weight
            // `1 - BumpFalloff(cos)` (VISUALS.md section 5; the pixel shader is
            // `(1 - v1.a) * cube + v0`).
            let to_cam = (cam - pv).normalize_or_zero();
            let nf = if n.dot(to_cam) < 0.0 { -n } else { n };
            let w = 1.0 - bump_falloff(setup, cos);
            if let Some(cube) = &cube {
                let refl = 2.0 * nf.dot(to_cam) * nf - to_cam;
                let s = cube.sample(refl);
                for k in 0..3 {
                    // TUNED: the signed-off palettes were matched against the
                    // real frames, which already include the reflection, so the
                    // base gives way to it by the same weight.
                    c4[k] = c4[k] * (1.0 - w * BASE_DIM) + w * s[k] * CUBE_GAIN;
                }
            } else {
                let up = smoothstep(REFLECT_FROM, REFLECT_TO, p[1]);
                let w = (1.0 - cos).powf(REFLECT_POWER) * up * REFLECT;
                for k in 0..3 {
                    c4[k] += (LIP[k] - c4[k]) * w;
                }
            }
            // The flat water in front is see-through; there is nothing lit
            // behind it to blend with, so it darkens by what it lets through.
            // TUNED: against the real front water's depth of colour.
            let alpha = 1.0 - (1.0 - mask) * (1.0 - front_alpha(setup, cos, cam.y));
            let dim = 1.0 - SEE_THROUGH * (1.0 - alpha);
            for k in 0..3 {
                c4[k] *= dim;
            }
            // The foam weight rides in alpha for the FomE overlay, as the game's.
            c4[3] = foam;
            positions.push(p);
            normals.push(n.to_array());
            colors.push(c4);
        }
    }
    LAST_FOLD.store(peak.to_bits(), Ordering::Relaxed);

    // UVs: u along x, v along the row's rest z (the texture wraps round the curl).
    let (tile_u, tile_v) = setup.wavedata.as_ref().map_or((None, None), |d| (d.float(2), d.float(3)));
    let su = tile_u.map_or(1.0 / crate::wave::WATER_TILE, |t| {
        (if g.flip { t } else { -t }) / (xhi - xlo)
    });
    let sv = tile_v.map_or(1.0 / crate::wave::WATER_TILE, |t| t / (setup.zhi - setup.zlo));
    // u: `w.phase` integrates vel / sx with the same signed slope `su` = sx
    // (timeline `speeds`), so su * phase is the engine's offset fx = ∫ vel dt
    // for either break direction. z: the engine's offset integrates vz, which
    // the flip leaves alone, but `flow.y` is built from the shared phase, which
    // the flip negates; undo that here.
    let flow = Vec2::new(flow.x, if g.flip { -flow.y } else { flow.y });
    let scroll = scroll_uv(su, sv, flow);

    // The unflipped breaks carry a negative `su`, which puts the UVs in a
    // mirrored (left-handed) winding, and the generated tangents then leave
    // the normal map with no effect at all: no ripple on the tube-wave, reef and point beaches,
    // alike. Mirroring u whole keeps the pattern's world motion
    // (u -> -u is the same flow seen in a mirror) with the winding the right
    // way round.
    let mirror_u = if su < 0.0 { -1.0 } else { 1.0 };
    let (nx, nz) = crate::engine_mode::pad_to_open_water(&mut positions, &mut colors, COLS, ROWS);
    let mut nrm = Vec::with_capacity(nx * nz);
    let mut uvs = Vec::with_capacity(nx * nz);
    for ix in 0..nx {
        let sx = ix.clamp(1, COLS) - 1;
        for iz in 0..nz {
            let sz = iz.clamp(1, ROWS) - 1;
            nrm.push(if ix == 0 || ix == nx - 1 || iz == 0 || iz == nz - 1 {
                [0.0, 1.0, 0.0]
            } else {
                normals[sx * ROWS + sz]
            });
            let x = positions[ix * nz + iz][0];
            let rz = if iz == 0 {
                rest[0] - crate::engine_mode::OPEN_WATER
            } else if iz == nz - 1 {
                rest[ROWS - 1] + crate::engine_mode::OPEN_WATER
            } else {
                rest[iz - 1]
            };
            uvs.push([mirror_u * (su * x + scroll.x), sv * rz + scroll.y]);
        }
    }
    let vid = |ix: usize, iz: usize| (ix * nz + iz) as u32;
    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    for ix in 0..nx - 1 {
        for iz in 0..nz - 1 {
            let (a, b, c, d) = (vid(ix, iz), vid(ix + 1, iz), vid(ix + 1, iz + 1), vid(ix, iz + 1));
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }
    crate::look::wavemesh::backlight(&positions, &nrm, &mut colors);
    // The game's own tangent: the row direction, which the ripple tilts the
    // normal along (look/ripple.rs). Not `generate_tangents`, which follows
    // the UVs' u axis (the crest) and gives the face-smeared pattern no
    // effect on the steep face and the curl.
    let tangents = crate::look::ripple::row_tangents(&nrm);
    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
    .with_inserted_indices(bevy::mesh::Indices::U32(indices));
    mesh
}

/// Whitewater share in the vertex colour at full foam weight.
// TUNED: against gfx-ref/sebastian real-08, mundaka real-05 (the FomE overlay
// carries the rest).
const FOAM_MAX: f32 = 0.45;

/// The reflected sky on the lip, as a vertex colour (pale aquamarine).
// TUNED: against the real lips (gfx-ref/mundaka real-03, teahupoo real-05).
const LIP: [f32; 3] = [1.3, 3.6, 3.1];
/// Share of the lip colour at full reflection, the fresnel power, and the
/// heights over which the reflection comes in.
// TUNED: see `LIP`.
const REFLECT: f32 = 0.7;
const REFLECT_POWER: f32 = 2.0;
const REFLECT_FROM: f32 = 0.8;
const REFLECT_TO: f32 = 3.5;

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of the colour the front water's see-through share removes.
// TUNED: by eye.
const SEE_THROUGH: f32 = 0.5;

/// Camera position and sun direction, as the look plugin last saw them
/// (the camera at the origin facing up until the first frame).
fn view() -> (Vec3, Vec3) {
    crate::look::wavemesh::view().unwrap_or((Vec3::new(0.0, 10.0, -30.0), Vec3::Y))
}

#[cfg(test)]
mod tests {
    #[test]
    fn scroll_rate_matches_engine() {
        // A left-breaking beach: SpeedX 12, du/dx ~ 0.048 -> ~0.57 UV/s, not 18.
        let (su, speed) = (0.048f32, 12.0f32);
        let at = |t: f32| scroll_uv(su, 0.0, Vec2::new(speed * t, 0.0)).x;
        let d = at(0.5) - at(0.0);
        assert!((d / 0.5 - 0.576).abs() < 0.01, "rate {}", d / 0.5);
    }

    use super::*;

    #[test]
    fn rows_match_the_recorded_table_for_fifteen_rows() {
        let knots: Vec<f32> = (0..15).map(|i| i as f32).collect();
        let want = [
            0.0, 0.7333, 1.2333, 1.6, 1.9667, 2.3333, 2.7, 3.1333, 3.8667, 4.3, 4.6667, 5.0333,
            5.4, 5.7667, 6.2667, 7.0, 7.7333, 8.2333, 8.6, 8.9667, 9.3333, 9.7, 10.0333, 10.2167,
            10.4, 10.5833, 10.7667, 10.95, 12.0667, 13.2667, 14.0,
        ];
        let got = render_rows(&knots);
        assert_eq!(got.len(), 31);
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-3, "{got:?}");
        }
    }
}
