//! The water ripple's tilt, as the game's vertex shader builds it
//! (`tools/compare/WATERSURF.md` section 3).
//!
//! The game builds the perturbed normal as `N' = s*(n.x + n.y)*T + n.z*N`:
//! both of the map's tilt channels lean the normal along the one tangent `T`,
//! the cross-section's direction up and down the face (`(0, Y', Z')/L`), and
//! never along the crest. Bevy's normal mapping is `n.x*T + n.y*B + n.z*N`
//! with `B = N x T`, so the map is rewritten once at load: red carries
//! `n.x + n.y`, green is neutral, blue is kept. With `T` the row direction
//! per vertex ([`row_tangents`]) the standard material then tilts exactly as
//! the game does, and the ripple reads on the steep face and through the curl
//! (the generated tangents ran along the crest, where the face-smeared
//! pattern gives almost no light change).

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Decode one BC1 (DXT1) texel block to RGBA8.
fn bc1_block(b: &[u8]) -> [[u8; 4]; 16] {
    let c = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let (c0, c1) = (c(0), c(2));
    let rgb = |v: u16| {
        let (r, g, bl) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
        [
            ((r << 3) | (r >> 2)) as u32,
            ((g << 2) | (g >> 4)) as u32,
            ((bl << 3) | (bl >> 2)) as u32,
        ]
    };
    let (e0, e1) = (rgb(c0), rgb(c1));
    let mix = |a: [u32; 3], b: [u32; 3], wa: u32, wb: u32, d: u32| {
        [0, 1, 2].map(|k| ((a[k] * wa + b[k] * wb) / d) as u8)
    };
    let pal: [[u8; 4]; 4] = if c0 > c1 {
        let (m0, m1) = (mix(e0, e1, 2, 1, 3), mix(e0, e1, 1, 2, 3));
        [
            [e0[0] as u8, e0[1] as u8, e0[2] as u8, 255],
            [e1[0] as u8, e1[1] as u8, e1[2] as u8, 255],
            [m0[0], m0[1], m0[2], 255],
            [m1[0], m1[1], m1[2], 255],
        ]
    } else {
        let m = mix(e0, e1, 1, 1, 2);
        [
            [e0[0] as u8, e0[1] as u8, e0[2] as u8, 255],
            [e1[0] as u8, e1[1] as u8, e1[2] as u8, 255],
            [m[0], m[1], m[2], 255],
            [0, 0, 0, 0],
        ]
    };
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| pal[((bits >> (2 * i)) & 3) as usize])
}

/// The tilt channel of one texel: `scale * (n.x + n.y)` with `n = 2c - 1`
/// (`scale` the beach's BumpScale), re-encoded into red (clamped to the range
/// a normal map can hold). The game's distance fade is not applied.
pub fn tilt_texel(rgba: [u8; 4], scale: f32) -> [u8; 4] {
    let n = |v: u8| 2.0 * v as f32 / 255.0 - 1.0;
    let t = (scale * (n(rgba[0]) + n(rgba[1]))).clamp(-1.0, 1.0);
    [((t * 0.5 + 0.5) * 255.0).round() as u8, 128, rgba[2], 255]
}

/// Rewrite a BC1 normal-map frame (top mip) as an RGBA8 tilt map, or `None`
/// when it is not a BC1 image with its data.
pub fn tilt_map(src: &Image, scale: f32) -> Option<Image> {
    maps(src, scale).map(|m| m.0)
}

/// The same tilt as a brightness map, for the emissive slot: grey, 0.5 where
/// flat, light where the surface tilts one way and dark the other. See
/// [`GLOW`].
pub fn glow_map(src: &Image, scale: f32) -> Option<Image> {
    maps(src, scale).map(|m| m.1)
}

/// The sky the game reflects through the ripple shows as a brightness
/// change on every part of the face, lit or not; Bevy's sun lighting alone
/// shows the tilt only where the sun happens to graze it (a steep face in
/// shade: none). This is that brightness, as the emissive colour (linear)
/// the tilt map scales.
// TUNED: by eye against gfx-ref pipeline real-05 / sebastian real-04.
pub const GLOW: [f32; 3] = [0.05, 0.09, 0.10];

/// Share of the tilt the sun's lighting sees. The game has no diffuse sun on
/// the water (only the reflection), so at full strength a low sun turns the
/// ripple into black bands (Sebastian); the brightness map above carries the
/// ripple at full size.
// TUNED: by eye against gfx-ref sebastian real-04.
pub const LIT: f32 = 0.5;

fn maps(src: &Image, scale: f32) -> Option<(Image, Image)> {
    use TextureFormat::{Bc1RgbaUnorm, Bc1RgbaUnormSrgb};
    if !matches!(src.texture_descriptor.format, Bc1RgbaUnorm | Bc1RgbaUnormSrgb) {
        return None;
    }
    let (w, h) = (src.width() as usize, src.height() as usize);
    let data = src.data.as_ref()?;
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if w < 4 || h < 4 || data.len() < bw * bh * 8 {
        return None;
    }
    let mut out = vec![0u8; w * h * 4];
    let mut glow = vec![255u8; w * h * 4];
    for by in 0..bh {
        for bx in 0..bw {
            let o = (by * bw + bx) * 8;
            let px = bc1_block(&data[o..o + 8]);
            for (i, p) in px.iter().enumerate() {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < w && y < h {
                    let at = (y * w + x) * 4;
                    let t = tilt_texel(*p, scale);
                    out[at..at + 4].copy_from_slice(&t);
                    glow[at..at + 3].fill(t[0]);
                }
            }
        }
    }
    let make = |data: Vec<u8>| {
        let mut img = Image::new(
            Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.sampler = src.sampler.clone();
        img
    };
    Some((make(out), make(glow)))
}

/// The game's per-vertex tangent `T = (0, Y', Z')/L` (unit, along increasing
/// row) from its normal `N = (0, Z', -Y')`: `T = (0, -N.z, N.y)`. The ring and
/// the padding, whose normal is straight up, get `(0, 0, 1)` as the game's do.
/// The fourth component is the handedness Bevy multiplies `N x T` by; the map
/// has no green tilt, so it does not matter.
pub fn row_tangents(normals: &[[f32; 3]]) -> Vec<[f32; 4]> {
    normals
        .iter()
        .map(|n| {
            let t = Vec3::new(0.0, -n[2], n[1]).try_normalize().unwrap_or(Vec3::Z);
            [t.x, t.y, t.z, 1.0]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_texel_is_neutral() {
        // (128, 128, 255): no tilt.
        let t = tilt_texel([128, 128, 255, 255], 1.0);
        assert!((t[0] as i32 - 128).abs() <= 1 && t[1] == 128 && t[2] == 255);
    }

    #[test]
    fn both_channels_add_into_one_tilt() {
        // n.x = n.y = +0.2 -> tilt 0.4 -> red 0.7.
        let v = (0.6 * 255.0f32).round() as u8;
        let t = tilt_texel([v, v, 200, 255], 1.0);
        let want = (0.7 * 255.0f32).round() as i32;
        assert!((t[0] as i32 - want).abs() <= 2, "{t:?}");
        // and a tilt past the range clamps rather than wrapping.
        assert_eq!(tilt_texel([255, 255, 200, 255], 1.0)[0], 255);
        assert_eq!(tilt_texel([0, 0, 200, 255], 1.0)[0], 0);
    }

    #[test]
    fn bump_scale_scales_the_tilt() {
        let v = (0.6 * 255.0f32).round() as u8; // tilt 0.4
        let t = tilt_texel([v, v, 200, 255], 0.5); // -> 0.2 -> red 0.6
        let want = (0.6 * 255.0f32).round() as i32;
        assert!((t[0] as i32 - want).abs() <= 2, "{t:?}");
    }

    #[test]
    fn tangent_follows_the_row_through_a_fold() {
        // Flat: N up, T along +z. Steep face (N toward +z, Y' up): T up.
        // Folded back over (N down): T runs along -z.
        let t = row_tangents(&[[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]);
        assert_eq!(&t[0][..3], &[0.0, 0.0, 1.0]);
        assert_eq!(&t[1][..3], &[0.0, -1.0, 0.0]);
        assert_eq!(&t[2][..3], &[0.0, 0.0, -1.0]);
        // N = (0, Z', -Y') so Y' = -N.z: the second normal is a face falling.
    }
}
