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

/// Rewrite a normal-map frame (top mip; BC1, or RGBA8 where the GPU takes
/// no BC textures) as an RGBA8 tilt map, or `None` when it is neither, or
/// has no data.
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
// TUNED: by eye against two real reference frames.
pub const GLOW: [f32; 3] = [0.05, 0.09, 0.10];

/// Share of the tilt the sun's lighting sees. The game has no diffuse sun on
/// the water (only the reflection), so at full strength a low sun turns the
/// ripple into black bands (on one beach); the brightness map above carries the
/// ripple at full size.
// TUNED: by eye against a real reference frame.
pub const LIT: f32 = 0.5;

fn maps(src: &Image, scale: f32) -> Option<(Image, Image)> {
    use TextureFormat::{Bc1RgbaUnorm, Bc1RgbaUnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
    let (w, h) = (src.width() as usize, src.height() as usize);
    let data = src.data.as_ref()?;
    let mut out = vec![0u8; w * h * 4];
    let mut glow = vec![255u8; w * h * 4];
    let mut put = |x: usize, y: usize, p: [u8; 4]| {
        let at = (y * w + x) * 4;
        let t = tilt_texel(p, scale);
        out[at..at + 4].copy_from_slice(&t);
        glow[at..at + 3].fill(t[0]);
    };
    match src.texture_descriptor.format {
        Bc1RgbaUnorm | Bc1RgbaUnormSrgb => {
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            if w < 4 || h < 4 || data.len() < bw * bh * 8 {
                return None;
            }
            for by in 0..bh {
                for bx in 0..bw {
                    let o = (by * bw + bx) * 8;
                    let px = bc1_block(&data[o..o + 8]);
                    for (i, p) in px.iter().enumerate() {
                        let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                        if x < w && y < h {
                            put(x, y, *p);
                        }
                    }
                }
            }
        }
        // A GPU with no BC textures: the frame came decoded
        // (`textures::decode_bc_to_rgba`), the top mip first.
        Rgba8Unorm | Rgba8UnormSrgb => {
            if w < 4 || h < 4 || data.len() < w * h * 4 {
                return None;
            }
            for (i, p) in data[..w * h * 4].chunks_exact(4).enumerate() {
                put(i % w, i / w, [p[0], p[1], p[2], p[3]]);
            }
        }
        _ => return None,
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

    /// A GPU with no BC textures gets the normal map decoded to RGBA8: the
    /// tilt and glow maps come out as from the BC1 bytes (a GPU decode's
    /// rounding apart), so the ripple shows there too.
    #[test]
    fn rgba_frames_make_the_same_maps_as_bc1() {
        let mut bytes = vec![0u8; 0x80];
        bytes[..4].copy_from_slice(b"DDS ");
        bytes[0x04..0x08].copy_from_slice(&124u32.to_le_bytes());
        bytes[0x08..0x0C].copy_from_slice(&0x1007u32.to_le_bytes());
        bytes[0x4C..0x50].copy_from_slice(&32u32.to_le_bytes());
        bytes[0x6C..0x70].copy_from_slice(&0x1000u32.to_le_bytes());
        bytes[0x0C..0x10].copy_from_slice(&8u32.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&8u32.to_le_bytes());
        bytes[0x50..0x54].copy_from_slice(&4u32.to_le_bytes());
        bytes[0x54..0x58].copy_from_slice(b"DXT1");
        // Four blocks of normal-map-like endpoints, mixed indices.
        for (c0, c1, bits) in [(0x8410u16, 0x6B4Du16, 0x1B1B_E4E4u32), (0x9CD3, 0x7BEF, 0xFF00_AA55), (0x8C51, 0x8410, 0x0123_4567), (0xA514, 0x630C, 0x89AB_CDEF)] {
            bytes.extend_from_slice(&c0.to_le_bytes());
            bytes.extend_from_slice(&c1.to_le_bytes());
            bytes.extend_from_slice(&bits.to_le_bytes());
        }
        let bc = crate::textures::decode_bytes_for(&bytes, "wtcnormal.dds", true).unwrap();
        let rgba = crate::textures::decode_bytes_for(&bytes, "wtcnormal.dds", false).unwrap();
        assert_ne!(bc.texture_descriptor.format, rgba.texture_descriptor.format);
        for (a, b) in [(tilt_map(&bc, 1.3), tilt_map(&rgba, 1.3)), (glow_map(&bc, 1.3), glow_map(&rgba, 1.3))] {
            let (a, b) = (a.expect("from BC1"), b.expect("from RGBA8"));
            let (a, b) = (a.data.unwrap(), b.data.unwrap());
            assert_eq!(a.len(), b.len());
            let worst = a.iter().zip(&b).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap();
            assert!(worst <= 4, "worst channel difference {worst}");
        }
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
