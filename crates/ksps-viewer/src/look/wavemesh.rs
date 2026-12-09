//! In-session wave mesh.
//! Values set by eye carry `// TUNED:` comments.

use bevy::prelude::*;

/// A column of the wave: one cross-section's `(y, z)` points, in row order.
pub type Column = Vec<(f32, f32)>;

pub struct WaveMeshPlugin;

impl Plugin for WaveMeshPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, track_view);
    }
}

/// Where the sun (direction toward it) and the camera are, for [`backlight`].
/// The mesh builders are not systems, so they read it from here, as the
/// water palette is read.
static VIEW: std::sync::RwLock<Option<(Vec3, Vec3)>> = std::sync::RwLock::new(None);

fn track_view(
    sun: Query<&GlobalTransform, With<DirectionalLight>>,
    cam: Query<&GlobalTransform, With<Camera3d>>,
) {
    if let (Some(s), Some(c)) = (sun.iter().next(), cam.iter().next()) {
        if let Ok(mut v) = VIEW.write() {
            *v = Some((-s.forward().as_vec3(), c.translation()));
        }
    }
}

/// Light the wave through itself. The wave face is thin water; seen with the
/// sun behind it the real game's face glows translucent green, where the
/// plain lit mesh (a low albedo with only ambient light on the shadowed side)
/// goes black, which read as hard dark walls. Lift the vertex colour on the
/// faces turned away from the sun, as seen from the camera.
// TUNED: BACKLIGHT_LIFT against the real faces' bright green on the shaded
// side (gfx-ref/sebastian real-06, gfx-ref/trestles real-11); the 0..0.8
// ramp so a face only edge-on to the sun is not lifted.
pub fn backlight(positions: &[[f32; 3]], normals: &[[f32; 3]], colors: &mut [[f32; 4]]) {
    let Some((sun, cam)) = VIEW.read().ok().and_then(|v| *v) else {
        return;
    };
    for ((p, n), c) in positions.iter().zip(normals).zip(colors.iter_mut()) {
        let n = Vec3::from(*n);
        let to_cam = (cam - Vec3::from(*p)).normalize_or_zero();
        // The side the camera sees.
        let n = if n.dot(to_cam) < 0.0 { -n } else { n };
        let t = smoothstep(0.0, 0.8, -n.dot(sun));
        for (v, w) in c.iter_mut().zip(BACKLIGHT_HUE) {
            *v *= 1.0 + BACKLIGHT_LIFT * w * t;
        }
    }
}

/// How many times brighter a fully backlit face is.
// TUNED: see `backlight`.
const BACKLIGHT_LIFT: f32 = 10.0;

/// Per channel share of the lift: the shaded side's ambient is warm, so the
/// lift favours green and blue to land on the real face's teal rather than mauve.
// TUNED: see `backlight`.
const BACKLIGHT_HUE: [f32; 3] = [0.3, 1.2, 1.0];


// ---------------------------------------------------------------------------
// The fold: where the lip pitches over and the section doubles back in z
// ---------------------------------------------------------------------------

/// How far each point has doubled back in z: the running maximum of z along
/// the section minus this point's z. Zero on the open face (z only grows),
/// positive on the underside of a pitching lip and in the barrel.
pub fn fold_depth(points: &[(f32, f32)]) -> Vec<f32> {
    let mut run = f32::MIN;
    points
        .iter()
        .map(|&(_, z)| {
            run = run.max(z);
            run - z
        })
        .collect()
}

/// The deepest fold in a column.
pub fn fold_peak(points: &[(f32, f32)]) -> f32 {
    fold_depth(points).into_iter().fold(0.0, f32::max)
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Columns either side the shoulder is blended over.
const SHOULDER: usize = 3;

/// Take the hard shoulder out of the wave: where the fold appears or goes
/// within a few columns (the lip's curl starts and ends in a step a few units
/// wide in the engine's data), blend each column with its neighbours, twice
/// over a 1-2-3-2-1 kernel. Columns where the fold does not change are left
/// exactly as the engine's section gives them, so the rider's surface and the
/// drawn one agree away from the shoulders.
// TUNED: one fold unit of change within SHOULDER columns blends fully; set
// against the gfx-water2 sheet's hard walls (JAWS, PIPELINE, MUNDAKA, ANTARCTI).
pub fn soften_shoulders(cols: &mut [Column]) {
    let n = cols.len();
    if n < 3 {
        return;
    }
    const K: [f32; 5] = [1.0, 2.0, 3.0, 2.0, 1.0];
    for _ in 0..2 {
        let peak: Vec<f32> = cols.iter().map(|c| fold_peak(c)).collect();
        let src: Vec<Column> = cols.to_vec();
        for ix in 0..n {
            let (lo, hi) = (ix.saturating_sub(SHOULDER), (ix + SHOULDER).min(n - 1));
            let (mut mn, mut mx) = (f32::MAX, f32::MIN);
            for &p in &peak[lo..=hi] {
                mn = mn.min(p);
                mx = mx.max(p);
            }
            let b = smoothstep(0.0, 1.0, mx - mn);
            if b <= 0.0 {
                continue;
            }
            for iz in 0..cols[ix].len() {
                let (mut y, mut z, mut w) = (0.0, 0.0, 0.0);
                for (k, wk) in K.iter().enumerate() {
                    let j = (ix + k).saturating_sub(2).min(n - 1);
                    if let Some(&(py, pz)) = src[j].get(iz) {
                        y += py * wk;
                        z += pz * wk;
                        w += wk;
                    }
                }
                let (sy, sz) = src[ix][iz];
                cols[ix][iz] = (sy + (y / w - sy) * b, sz + (z / w - sz) * b);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Whitewater and the translucent lip
// ---------------------------------------------------------------------------

/// The most foam any vertex carries: the real barrel is green with white
/// swirls on it, not a white sheet.
// TUNED: against gfx-ref/mundaka real-03, real-05 and gfx-ref/teahupoo real-03.
const FOAM_MAX: f32 = 0.45;

/// Per-vertex whitewater (0..1) for each column. Foam sits only where the
/// section has doubled back: the underside of the pitching lip and the barrel
/// where it falls. The open face and the outer lip carry none, so no stripe
/// can cross the face. A column's foam strength follows its (softened) fold
/// peak, so it comes and goes with the curl rather than in a hard band.
// TUNED: depth 0.05..0.8 units of doubling back ramps the foam in, and a
// 0.4..2.0 peak ramps the column in; against gfx-ref/sebastian real-06, -08
// and gfx-ref/mundaka real-03, real-05 (whitewater under the lip and in the
// barrel, none on the face).
pub fn foam(cols: &[Column]) -> Vec<Vec<f32>> {
    cols.iter()
        .map(|c| {
            let depth = fold_depth(c);
            let peak = depth.iter().cloned().fold(0.0, f32::max);
            let amp = smoothstep(0.6, 2.5, peak);
            depth
                .iter()
                .map(|&d| {
                    // A thin band just under the lip's tip, gone by the time
                    // the lip hangs deep, so green shows through.
                    let band = smoothstep(0.15, 0.5, d) * (1.0 - smoothstep(0.9, 1.8, d));
                    band * amp * FOAM_MAX
                })
                .collect()
        })
        .collect()
}

/// How much light passes through each vertex (0..1), which the renderer
/// shows as a lighter, more translucent green. The whole fold (the lip
/// hanging over the face) brightens toward its edge so it reads as a thin
/// see-through lip; the upper face glows a little everywhere, as the real
/// game's faces do toward the top.
// TUNED: gfx-ref/sebastian real-01, real-06, gfx-ref/mundaka real-03,
// gfx-ref/teahupoo real-05: the lip is the brightest green in the frame and
// the face brightens toward the top.
pub fn lip_glow(cols: &[Column]) -> Vec<Vec<f32>> {
    cols.iter()
        .map(|c| {
            let depth = fold_depth(c);
            let peak = depth.iter().cloned().fold(0.0, f32::max);
            let amp = smoothstep(0.2, 1.5, peak);
            let (lo, hi) = c
                .iter()
                .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.0), h.max(p.0)));
            let tip = depth.iter().position(|&d| d > 1e-3).unwrap_or(c.len());
            c.iter()
                .enumerate()
                .map(|(i, &(y, _))| {
                    let face = smoothstep(lo + 0.3 * (hi - lo), hi, y) * FACE_GLOW;
                    let fold = if depth[i] > 0.0 {
                        (0.45 + 0.55 * smoothstep(0.0, peak.max(1e-3), depth[i])) * amp
                    } else if i + 1 >= tip && tip < c.len() {
                        smoothstep(lo + 0.6 * (hi - lo), hi, y) * amp
                    } else {
                        0.0
                    };
                    fold.max(face)
                })
                .collect()
        })
        .collect()
}

/// Glow on the upper open face. TUNED: see `lip_glow`.
const FACE_GLOW: f32 = 0.6;

/// Lighten a vertex colour toward the lip's translucent green.
pub fn glow_color(c: [f32; 4], glow: f32) -> [f32; 4] {
    // TUNED: pale aquamarine, against the real lip's colour (gfx-ref/mundaka real-03).
    const LIP: [f32; 3] = [1.3, 3.6, 3.1];
    let k = glow * 0.8;
    [
        c[0] + (LIP[0] - c[0]) * k,
        c[1] + (LIP[1] - c[1]) * k,
        c[2] + (LIP[2] - c[2]) * k,
        c[3],
    ]
}

/// The texture's v coordinate (world units, as z would give) for every grid
/// vertex, column-major. On the open face it is z. Where the section has
/// doubled back, z stalls or runs backwards and a texture keyed to z stretches
/// into vertical streaks down the underside, so there v advances by the
/// distance along the section instead, and keeps that offset beyond.
pub fn texture_z(cols: &[Column]) -> Vec<f32> {
    let mut out = Vec::new();
    for c in cols {
        let depth = fold_depth(c);
        let mut v = c.first().map_or(0.0, |p| p.1);
        for (i, &(y, z)) in c.iter().enumerate() {
            if i > 0 {
                let (py, pz) = c[i - 1];
                v += if depth[i] > 0.0 || depth[i - 1] > 0.0 {
                    (y - py).hypot(z - pz)
                } else {
                    z - pz
                };
            }
            out.push(v);
        }
    }
    out
}

/// UVs for the padded mesh (`ncol` x `nz`, column-major, one skirt vertex all
/// round the `ncol - 2` x `nz - 2` grid): world x and z scrolled by `flow`,
/// with the grid's own z replaced by [`texture_z`].
pub fn uvs(
    positions: &[[f32; 3]],
    ncol: usize,
    nz: usize,
    tz: &[f32],
    flow: Vec2,
    tile: f32,
) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(positions.len());
    for ix in 0..ncol {
        for iz in 0..nz {
            let p = positions[ix * nz + iz];
            let inside = ix >= 1 && ix + 1 < ncol && iz >= 1 && iz + 1 < nz;
            let z = if inside {
                tz[(ix - 1) * (nz - 2) + (iz - 1)]
            } else {
                p[2]
            };
            out.push([(p[0] + flow.x) / tile, (z + flow.y) / tile]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A section: the face rises in z; when `fold` > 0 the lip then doubles
    /// back by that much before going on.
    fn section(fold: f32) -> Column {
        let mut v = Vec::new();
        for i in 0..6 {
            v.push((i as f32 * 0.3, i as f32));
        }
        v.push((1.5, 5.0 + 1.0));
        v.push((0.8, 6.0 - fold));
        v.push((0.0, 6.0 - fold + 1.0));
        v.push((-0.5, 8.0));
        v
    }

    #[test]
    fn texture_follows_z_on_the_face_and_keeps_moving_under_the_lip() {
        let c = section(2.0);
        let v = texture_z(&[c.clone()]);
        for i in 0..7 {
            assert!((v[i] - c[i].1).abs() < 1e-5);
        }
        assert!(v.windows(2).all(|w| w[1] > w[0]), "{v:?}");
    }

    #[test]
    fn open_face_has_no_foam_and_no_glow() {
        let cols = vec![section(0.0); 4];
        assert!(foam(&cols).iter().flatten().all(|&f| f == 0.0));
        assert!(lip_glow(&cols).iter().flatten().all(|&f| f <= FACE_GLOW + 1e-6));
    }

    #[test]
    fn foam_is_only_under_the_lip() {
        let cols = vec![section(1.2); 3];
        let f = foam(&cols);
        // The face, rows 0..=6, is clean; the doubled-back point has a thin band.
        assert!(f[1][..7].iter().all(|&v| v == 0.0), "{:?}", f[1]);
        assert!(f[1][7] > 0.01 && f[1][7] <= FOAM_MAX, "{:?}", f[1]);
    }

    #[test]
    fn lip_glows_outside_not_on_the_low_face() {
        let cols = vec![section(2.0); 3];
        let g = lip_glow(&cols);
        assert_eq!(g[1][0], 0.0);
        assert!(g[1][5] > 0.0 || g[1][6] > 0.0, "{:?}", g[1]);
    }

    #[test]
    fn shoulder_step_is_softened_and_flat_columns_untouched() {
        let mut cols: Vec<Column> = (0..12)
            .map(|i| if i < 6 { section(3.0) } else { section(0.0) })
            .collect();
        let before: Vec<f32> = cols.iter().map(|c| fold_peak(c)).collect();
        let jump = |p: &[f32]| p.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        soften_shoulders(&mut cols);
        let after: Vec<f32> = cols.iter().map(|c| fold_peak(c)).collect();
        assert!(jump(&after) < 0.6 * jump(&before), "{before:?} {after:?}");
        let mut flat = vec![section(1.5); 8];
        soften_shoulders(&mut flat);
        assert!(flat.iter().all(|c| *c == section(1.5)));
    }
}
