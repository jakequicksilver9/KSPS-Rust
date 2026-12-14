//! Sky, fog and distance.
//! Values set by eye carry `// TUNED:` comments.
//!
//! The scene loader (`level.rs`) draws every sky mesh with one generic
//! material rule. This pass runs once for each sky piece it spawns and gives
//! it the material the original uses (VISUALS.md section 4):
//!
//! * `SKYCLOUDS`: an opaque dome behind everything (material 0x9812, blend 0).
//!   Where a beach's `SKY.DDS` is a 16-bit texture, which the generic decoder
//!   does not read, the dome used to fall back to flat grey (COSMOS); the
//!   texture is decoded here.
//! * `ANIMCLOUDS`: a second dome whose texture scrolls (material flag
//!   0x200000) and whose vertex alpha fades it out towards the horizon, drawn
//!   blended. The generic rule masked it at 0.5, which cut the cloud and
//!   squiggle textures into hard black-on-grey branches.
//! * The night `STARFIELD` squiggles layer, which is drawn faintly.
//!
//! Fog applies only to sections whose material has flag 0x40000 (the
//! `<BEACH>R` plane at y = -625, which the loader does not draw), so nothing
//! else is fogged here.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

pub struct SkyLookPlugin;

impl Plugin for SkyLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (fix_sky, scroll_clouds, load_cube_env));
    }
}

/// What a sky piece's mesh material said (flags, first slot's blend op, uv
/// scroll rate), attached by the level loader.
#[derive(Component, Clone, Debug)]
pub struct SectionInfo {
    pub texture: String,
    pub flags: u32,
    pub blend_op: u32,
    pub uv_scroll: [f32; 2],
}

/// A material's texture scroll, in uv per second (material +0xd8/+0xdc).
#[derive(Component)]
pub struct ScrollUv(pub Vec2);

/// The scroll rate when a dome has no material record to read it from.
// TUNED: by eye, slow enough to read as drifting cloud.
const CLOUD_SCROLL: f32 = 0.03;

/// The brightness of the night squiggle layer, which the original blends with
/// an op this viewer has not identified.
// TUNED: the full-strength layer drew white branches across the night sky,
// which neither real night frame has.
const SQUIGGLE_LEVEL: f32 = 0.012;

fn repeat_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    })
}

/// Decode an uncompressed 16-bit DDS (R5G6B5, A1R5G5B5 or A4R4G4B4), which
/// Bevy's DDS reader refuses.
pub fn decode_dds16(bytes: &[u8]) -> Option<Image> {
    if bytes.len() < 128 || &bytes[..4] != b"DDS " {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let (h, w) = (u(12) as usize, u(16) as usize);
    let (bits, rm, gm, bm, am) = (u(88), u(92), u(96), u(100), u(104));
    if bits != 16 || w == 0 || h == 0 || bytes.len() < 128 + w * h * 2 {
        return None;
    }
    let ch = |v: u32, m: u32| -> u8 {
        if m == 0 {
            return 255;
        }
        let sh = m.trailing_zeros();
        let max = m >> sh;
        (((v & m) >> sh) * 255 / max) as u8
    };
    let mut out = Vec::with_capacity(w * h * 4);
    for px in bytes[128..128 + w * h * 2].chunks_exact(2) {
        let v = u16::from_le_bytes([px[0], px[1]]) as u32;
        out.extend_from_slice(&[ch(v, rm), ch(v, gm), ch(v, bm), ch(v, am)]);
    }
    let mut image = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        out,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = repeat_sampler();
    Some(image)
}

/// The mean colour of the first rows of an uncompressed 16- or 32-bit
/// `SKY.DDS`: the painted horizon, which is what distance haze fades to.
/// Linear-ish sRGB 0..1, or `None` for a format this does not read.
fn horizon_colour(bytes: &[u8]) -> Option<[f32; 3]> {
    if bytes.len() < 128 || &bytes[..4] != b"DDS " {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let (h, w, bits) = (u(12) as usize, u(16) as usize, u(88) as usize);
    let (rm, gm, bm) = (u(92), u(96), u(100));
    let bpp = bits / 8;
    if !(bits == 16 || bits == 32) || w == 0 || h < HORIZON_ROWS || bytes.len() < 128 + w * h * bpp {
        return None;
    }
    let ch = |v: u32, m: u32| -> f32 {
        let sh = m.trailing_zeros();
        ((v & m) >> sh) as f32 / (m >> sh) as f32
    };
    let mut sum = [0.0f32; 3];
    for px in bytes[128..128 + w * HORIZON_ROWS * bpp].chunks_exact(bpp) {
        let v = if bpp == 2 { u16::from_le_bytes([px[0], px[1]]) as u32 } else { u32::from_le_bytes([px[0], px[1], px[2], px[3]]) };
        sum[0] += ch(v, rm);
        sum[1] += ch(v, gm);
        sum[2] += ch(v, bm);
    }
    let n = (w * HORIZON_ROWS) as f32;
    Some([sum[0] / n, sum[1] / n, sum[2] / n])
}

/// How many rows of the sky texture are read as the horizon colour.
// TUNED: row 0 of SKY.DDS is its palest band on the beaches measured
// (Sebastian, Bells); eight rows average out the painted cloud.
const HORIZON_ROWS: usize = 8;

fn fix_sky(
    mut commands: Commands,
    mut seen: Local<HashMap<String, usize>>,
    pieces: Query<
        (Entity, &crate::viewer_types::Piece, &MeshMaterial3d<StandardMaterial>, Option<&SectionInfo>),
        Added<crate::viewer_types::Piece>,
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    index: Option<ResMut<crate::viewer_types::AssetIndex>>,
    beach_gen: Option<Res<crate::viewer_types::BeachGen>>,
) {
    use ksps_formats::xbmesh::material_flags as mf;
    // A new beach counts its pieces from zero.
    if beach_gen.is_some_and(|g| g.is_changed()) {
        seen.clear();
    }
    let mut index = index;
    for (entity, piece, handle, info) in &pieces {
        let (kind, mesh) = piece.0.split_once(' ').unwrap_or((&piece.0, ""));
        let kind = kind.to_ascii_uppercase();
        // Sections of one mesh spawn in file order, so the n-th STARFIELD
        // piece is the n-th section.
        let ordinal = {
            let n = seen.entry(format!("{kind}{mesh}")).or_insert(0);
            *n += 1;
            *n - 1
        };
        let Some(mut mat) = materials.get(&handle.0).cloned() else { continue };
        match kind.as_str() {
            "SKYCLOUDS" => {
                if mat.base_color_texture.is_none()
                    && let Some(index) = index.as_mut()
                    && let Some((bytes, _)) = index.0.resolve("sky")
                    && let Some(img) = decode_dds16(&bytes)
                {
                    mat.base_color_texture = Some(images.add(img));
                    mat.base_color = Color::WHITE;
                }
                // Blend 0: opaque, behind everything.
                if matches!(mat.alpha_mode, AlphaMode::Blend | AlphaMode::Mask(_)) {
                    mat.alpha_mode = AlphaMode::Opaque;
                }
            }
            "ANIMCLOUDS" => {
                // The scroll rate is the material's own (+0xd8/+0xdc) when its
                // flag 0x200000 is set. A dome with no record scrolls at the
                // fallback rate.
                let scroll = match info {
                    Some(i) if i.flags & mf::UV_SCROLL != 0 => Vec2::from(i.uv_scroll),
                    Some(_) => Vec2::ZERO,
                    None => Vec2::new(CLOUD_SCROLL, 0.0),
                };
                if scroll != Vec2::ZERO {
                    commands.entity(entity).insert(ScrollUv(scroll));
                }
                match info {
                    // The night squiggles: the same faint layer as STARFIELD's.
                    Some(i) if i.texture.eq_ignore_ascii_case("squiggles") => {
                        mat.alpha_mode = AlphaMode::Add;
                        mat.base_color = Color::linear_rgb(SQUIGGLE_LEVEL, SQUIGGLE_LEVEL, SQUIGGLE_LEVEL);
                    }
                    // Blend op 3 adds, op 2 blends; vertex alpha fades the
                    // dome towards the horizon either way.
                    Some(i) if i.blend_op == 3 => mat.alpha_mode = AlphaMode::Add,
                    _ => mat.alpha_mode = AlphaMode::Blend,
                }
            }
            "BEACH" if matches!(mat.alpha_mode, AlphaMode::Add) => {
                mat.cull_mode = None;
                mat.double_sided = true;
            }
            // `<BEACH>R`, the far sea plane (material 0x49010). Fog applies to
            // it alone (flag 0x40000). The renderer's defaults put the fog
            // range at 1..1000 with full strength beyond; the plane's visible
            // part (past the end of the water) is always farther than that,
            // so it is drawn fully fogged: the horizon colour, flat. The real
            // fog colour is set by script and was never found.
            // TUNED: fog colour = the first rows of SKY.DDS.
            "REGION" if info.is_some_and(|i| i.flags & mf::FOG != 0) => {
                let fog = index
                    .as_mut()
                    .and_then(|i| i.0.resolve("sky"))
                    .and_then(|(b, _)| horizon_colour(&b))
                    .unwrap_or([0.5, 0.55, 0.6]);
                mat.base_color_texture = None;
                mat.base_color = Color::srgb(fog[0], fog[1], fog[2]);
                mat.alpha_mode = AlphaMode::Opaque;
                mat.unlit = true;
                mat.cull_mode = None;
                mat.double_sided = true;
            }
            "STARFIELD" if ordinal >= 1 => {
                mat.alpha_mode = AlphaMode::Add;
                mat.base_color = Color::linear_rgb(SQUIGGLE_LEVEL, SQUIGGLE_LEVEL, SQUIGGLE_LEVEL);
            }
            _ => continue,
        }
        commands.entity(entity).insert(MeshMaterial3d(materials.add(mat)));
    }
}

fn scroll_clouds(
    time: Res<Time>,
    q: Query<(&ScrollUv, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (s, h) in &q {
        if let Some(mut m) = materials.get_mut(&h.0) {
            m.uv_transform = bevy::math::Affine2::from_translation(s.0 * time.elapsed_secs());
        }
    }
}

/// Load the beach's `CUBEENV.DDS` once the asset index exists, for the water
/// reflection (`water::set_cube_env`).
fn load_cube_env(
    index: Option<ResMut<crate::viewer_types::AssetIndex>>,
    beach_gen: Option<Res<crate::viewer_types::BeachGen>>,
    mut done: Local<bool>,
) {
    if beach_gen.is_some_and(|g| g.is_changed()) {
        *done = false;
    }
    if *done {
        return;
    }
    let Some(mut index) = index else { return };
    *done = true;
    if crate::dev_env::look().no_cube { return; }
    match index.0.exact("CUBEENV.DDS").and_then(|b| crate::look::water::CubeEnv::from_dds(&b)) {
        Some(c) => {
            info!("CubeEnv: {}^2 faces loaded", c.size);
            crate::look::water::set_cube_env(Some(c));
        }
        None => {
            warn!("CubeEnv: none readable for this beach");
            crate::look::water::set_cube_env(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dds16(w: u32, h: u32, px: &[u16], masks: [u32; 4]) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[..4].copy_from_slice(b"DDS ");
        b[12..16].copy_from_slice(&h.to_le_bytes());
        b[16..20].copy_from_slice(&w.to_le_bytes());
        b[88..92].copy_from_slice(&16u32.to_le_bytes());
        for (i, m) in masks.iter().enumerate() {
            b[92 + 4 * i..96 + 4 * i].copy_from_slice(&m.to_le_bytes());
        }
        for p in px {
            b.extend_from_slice(&p.to_le_bytes());
        }
        b
    }

    #[test]
    fn rgb565_decodes_to_full_range_channels() {
        let d = dds16(2, 1, &[0xF800, 0x001F], [0xF800, 0x07E0, 0x001F, 0]);
        let img = decode_dds16(&d).unwrap();
        let data = img.data.as_ref().unwrap();
        assert_eq!(&data[..4], &[255, 0, 0, 255]);
        assert_eq!(&data[4..8], &[0, 0, 255, 255]);
    }

    #[test]
    fn the_horizon_colour_is_the_mean_of_the_first_rows() {
        // 2 x 8 BGRA: every texel (r, g, b) = (100, 150, 200) in the first rows.
        let mut d = dds16(2, 8, &[], [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000]);
        d[88..92].copy_from_slice(&32u32.to_le_bytes());
        for _ in 0..16 {
            d.extend_from_slice(&[200, 150, 100, 255]);
        }
        let c = horizon_colour(&d).unwrap();
        assert!((c[0] - 100.0 / 255.0).abs() < 1e-4 && (c[2] - 200.0 / 255.0).abs() < 1e-4);
    }

    #[test]
    fn non_16_bit_dds_is_left_to_the_generic_decoder() {
        let mut d = dds16(1, 1, &[0], [0; 4]);
        d[88] = 32;
        assert!(decode_dds16(&d).is_none());
    }
}
