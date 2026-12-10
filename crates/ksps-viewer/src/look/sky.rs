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

/// The cloud dome's texture scroll, in u per second.
#[derive(Component)]
struct ScrollUv(f32);

/// The rate is on the order of 0.02..0.07 u/s (material +0xd8/+0xdc, which the
/// format reader does not expose).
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

fn fix_sky(
    mut commands: Commands,
    mut seen: Local<HashMap<String, usize>>,
    pieces: Query<(Entity, &crate::Piece, &MeshMaterial3d<StandardMaterial>), Added<crate::Piece>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    index: Option<ResMut<crate::AssetIndex>>,
) {
    let mut index = index;
    for (entity, piece, handle) in &pieces {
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
                // Vertex alpha fades the dome towards the horizon.
                if matches!(mat.alpha_mode, AlphaMode::Mask(_)) {
                    mat.alpha_mode = AlphaMode::Blend;
                }
                commands.entity(entity).insert(ScrollUv(CLOUD_SCROLL));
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
            m.uv_transform = bevy::math::Affine2::from_translation(Vec2::new(s.0 * time.elapsed_secs(), 0.0));
        }
    }
}

/// Load the beach's `CUBEENV.DDS` once the asset index exists, for the water
/// reflection (`water::set_cube_env`).
fn load_cube_env(index: Option<ResMut<crate::AssetIndex>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(mut index) = index else { return };
    *done = true;
    if std::env::var_os("KSPS_NOCUBE").is_some() { return; }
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
    fn non_16_bit_dds_is_left_to_the_generic_decoder() {
        let mut d = dds16(1, 1, &[0], [0; 4]);
        d[88] = 32;
        assert!(decode_dds16(&d).is_none());
    }
}
