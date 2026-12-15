//! Water colour and lighting.
//! Values set by eye carry `// TUNED:` comments.
//!
//! Why the water used to read as washed-out cyan: the viewer's invented sun
//! (32,000 lux) at Bevy's default exposure (about 1/1000) puts a diffuse
//! albedo of 0.26 in green at roughly 2.6 in linear light, so the lit water
//! clipped toward white after tone mapping; the blue-heavy tint
//! (0.06, 0.26, 0.42) hardcoded in two mesh builders then left bright cyan;
//! and reflectance 0.22 at roughness 0.42 added a blue sky/sun specular
//! sheen that dominated the face regardless of albedo. Fix: low albedo, a
//! per-beach hue, a darker trough, and a much weaker specular.

use bevy::prelude::*;

pub struct WaterLookPlugin;

impl Plugin for WaterLookPlugin {
    fn build(&self, _app: &mut App) {}
}

/// One beach's water colour.
#[derive(Clone, Copy, Debug)]
pub struct WaterPalette {
    /// Deep-water colour, linear, before the authored tint modulates it.
    pub deep: [f32; 3],
    /// Multiplier on the deep colour at the trough (y below the still level).
    pub trough: f32,
    /// Overall albedo scale on the material (the "exposure" of the water).
    pub albedo: f32,
    /// Brightening at the crest.
    pub crest: f32,
}

/// Every beach's palette, keyed by the first eight letters of its stash name
/// (`BEACHES/*.ST2`; the level label is the longer beach name, so
/// "SEBASTIAN" finds "SEBASTIA"). The fields are `deep`, `albedo`.
///
/// Each value is tuned so the mean sRGB of the lower-centre water of our
/// capture matches the same region of the real game's frames; see the
/// `// TUNED:` on the row for the reference. Rows marked `UNMATCHED` have no
/// real reference captured yet and borrow a neighbour's value on purpose.
const PALETTES: &[(&str, [f32; 3], f32)] = &[
    // TUNED: ANTARCTI real-game frames (gfx-ref/antarctica, 4 frames): lower-centre water mean sRGB (55, 80, 82), HSV (0.51, 0.34, 0.32); ours (55, 79, 82)
    ("ANTARCTI", [0.441, 0.561, 0.633], 0.060),
    // TUNED: BELLS real-game frames (gfx-ref/bells, 16 frames): lower-centre water mean sRGB (76, 100, 111), HSV (0.55, 0.31, 0.44); ours (74, 99, 110)
    ("BELLS", [0.540, 0.784, 0.737], 0.060),
    // TUNED: BELLSNIG real-game frames (gfx-ref/bells-night, 6 frames): lower-centre water mean sRGB (18, 51, 66), HSV (0.55, 0.73, 0.26); the water mesh changed after the first tune and drew (21, 72, 90) on the flat frame, so deep G and B are scaled by 0.43 (a 0.72 scale gave 22,68,84; now 21,60,74 on the flat frame) (not the CubeEnv add: no sky cube is brighter still)
    ("BELLSNIG", [0.165, 0.130, 0.185], 0.060),
    // TUNED: CORTESBA real-game frames (gfx-ref/cortez-bank, 4 frames): lower-centre water mean sRGB (27, 67, 87), HSV (0.56, 0.69, 0.34); ours (29, 70, 80)
    ("CORTESBA", [1.116, 2.763, 3.000], 0.060),
    // TUNED: COSMOS real-game frames (gfx-ref/cosmos, 4 frames): lower-centre water mean sRGB (26, 31, 59), HSV (0.64, 0.55, 0.23); ours (26, 31, 60)
    ("COSMOS", [0.436, 0.181, 0.287], 0.060),
    // TUNED: CURRENSP real-game frames (gfx-ref/currens-point, 5 frames): lower-centre water mean sRGB (70, 74, 83), HSV (0.61, 0.15, 0.33); ours (66, 68, 73)
    ("CURRENSP", [1.307, 0.965, 0.982], 0.150),
    // TUNED: GLAND real-game frames (gfx-ref/gland, 6 frames): lower-centre water mean sRGB (55, 98, 138), HSV (0.58, 0.60, 0.54); ours (56, 101, 141)
    ("GLAND", [0.307, 0.342, 0.517], 0.060),
    // TUNED: GLAND2 real-game frames (gfx-ref/gland-cloudy, 5 frames): lower-centre water mean sRGB (19, 85, 94), HSV (0.52, 0.79, 0.37); ours (19, 83, 92)
    ("GLAND2", [0.254, 0.273, 0.322], 0.060),
    // TUNED: INDOOR real-game frames (gfx-ref/wavehouse, 16 frames): lower-centre water mean sRGB (51, 125, 143), HSV (0.53, 0.64, 0.56); ours (54, 128, 147)
    ("INDOOR", [0.268, 0.566, 0.592], 0.100),
    // TUNED: JAWS real-game frames (gfx-ref/jaws, 5 frames): lower-centre water mean sRGB (46, 93, 113), HSV (0.55, 0.59, 0.45); ours (47, 91, 111)
    ("JAWS", [0.611, 0.867, 1.192], 0.060),
    // TUNED: no real reference exists for JAWSBIG (never loaded from the map); uses Jaws's tuned palette (gfx-ref/jaws)
    ("JAWSBIG", [0.611, 0.867, 1.192], 0.060),
    // TUNED: JEFFERSO real-game frames (gfx-ref/jbay, 5 frames): lower-centre water mean sRGB (23, 61, 53), HSV (0.47, 0.62, 0.24); ours (21, 57, 50)
    ("JEFFERSO", [0.294, 0.572, 0.468], 0.060),
    // TUNED: KIRRA real-game frames (gfx-ref/kirra-dusk, 5 frames): lower-centre water mean sRGB (67, 75, 65), HSV (0.31, 0.13, 0.30); ours (66, 76, 66)
    ("KIRRA", [0.333, 0.437, 0.533], 0.060),
    // TUNED: KIRRA2 real-game frames (gfx-ref/kirra, 5 frames): lower-centre water mean sRGB (52, 100, 112), HSV (0.53, 0.53, 0.44); ours (53, 99, 111)
    ("KIRRA2", [0.236, 0.419, 0.479], 0.060),
    // TUNED: no real reference exists for MAVBIG (never loaded from the map); uses Mavericks's tuned palette (gfx-ref/mavericks)
    ("MAVBIG", [0.229, 0.259, 0.244], 0.060),
    // TUNED: MAVERICK real-game frames (gfx-ref/mavericks, 5 frames): lower-centre water mean sRGB (29, 44, 45), HSV (0.52, 0.36, 0.18); ours (31, 44, 47)
    ("MAVERICK", [0.229, 0.259, 0.244], 0.060),
    // TUNED: MUNDAKA real-game frames (gfx-ref/mundaka, 4 frames): lower-centre water mean sRGB (41, 99, 110), HSV (0.53, 0.63, 0.43); ours (41, 96, 107)
    ("MUNDAKA", [0.681, 0.970, 1.121], 0.060),
    // TUNED: MUNDAKA2 real-game frames (gfx-ref/mundaka-cloudy, 5 frames): lower-centre water mean sRGB (76, 101, 103), HSV (0.51, 0.26, 0.40); ours (76, 99, 101)
    ("MUNDAKA2", [0.772, 1.226, 1.073], 0.060),
    // TUNED: no real reference exists for OPENSEA (never loaded from the map); uses Sebastian's tuned palette (gfx-ref/sebastian)
    ("OPENSEA", [2.207, 0.390, 0.472], 0.060),
    // TUNED: PIPELINE real-game frames (gfx-ref/pipeline, 6 frames): lower-centre water mean sRGB (48, 98, 124), HSV (0.56, 0.61, 0.49); ours (48, 95, 122)
    ("PIPELINE", [1.187, 1.657, 2.495], 0.060),
    // TUNED: SEBASTIA real-game frames (gfx-ref/sebastian, 14 frames): lower-centre water mean sRGB (39, 86, 102), HSV (0.54, 0.61, 0.40); ours (38, 85, 100)
    ("SEBASTIA", [2.207, 0.390, 0.472], 0.060),
    // TUNED: TEAEVE real-game frames (gfx-ref/teahupoo-evening, 6 frames): lower-centre water mean sRGB (57, 64, 120); the viewer now draws TEAEVE's wave (TEA EVE.WAVE by the level-name fallback), so this is measured on it; ours (63, 61, 119) on the same region of two flat-water frames (the earlier estimate gave (64, 51, 111))
    ("TEAEVE", [0.565, 0.450, 0.750], 0.060),
    // TUNED: TEAHUPOO real-game frames (gfx-ref/teahupoo, 5 frames): lower-centre water mean sRGB (65, 102, 141), HSV (0.58, 0.54, 0.55); ours (65, 101, 139)
    ("TEAHUPOO", [0.858, 0.615, 0.838], 0.060),
    // TUNED: TEANIGHT real-game frames (gfx-ref/teahupoo-bc, 5 frames): lower-centre water mean sRGB (25, 23, 29), HSV (0.71, 0.19, 0.12); ours (26, 24, 29)
    ("TEANIGHT", [0.101, 0.099, 0.111], 0.060),
    // TUNED: TRESTLES real-game frames (gfx-ref/trestles, 18 frames): lower-centre water mean sRGB (119, 135, 125), HSV (0.40, 0.12, 0.53); ours (115, 132, 122)
    ("TRESTLES", [2.874, 1.781, 1.366], 0.060),
];

/// Does this beach have its own palette row?
pub fn has_palette(label: &str) -> bool {
    let key: String = label
        .to_ascii_uppercase()
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    PALETTES.iter().any(|r| r.0 == key)
}

/// The palette for a beach, found from the level label (stash name).
pub fn palette_for(label: &str) -> WaterPalette {
    let key: String = label
        .to_ascii_uppercase()
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    let mut p = WaterPalette {
        deep: [0.70, 0.29, 0.38],
        trough: 0.55,
        albedo: 0.06,
        crest: 0.25,
    };
    match PALETTES.iter().find(|r| r.0 == key) {
        Some(&(_, deep, albedo)) => {
            p.deep = deep;
            p.albedo = albedo;
        }
        None if key.is_empty() => {}
        None => warn!("no water palette for beach {label:?}; using the default"),
    }
    // Debug aid for tuning: the `water_deep` ("r,g,b") and `water_albedo` tunings.
    if let Some(v) = &crate::dev_env::look().water_deep {
        let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() == 3 {
            p.deep = [n[0], n[1], n[2]];
        }
    }
    if let Some(a) = crate::dev_env::look().water_albedo {
        p.albedo = a;
    }
    p
}

/// The level label last given to [`set_beach`], for other looks that key on the beach.
static LABEL: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// The beach's stash key (first eight letters of the label, uppercased).
pub fn beach_key() -> String {
    let label = LABEL.read().map(|g| g.clone()).unwrap_or_default();
    label
        .to_ascii_uppercase()
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .take(8)
        .collect()
}

static BEACH: std::sync::RwLock<Option<WaterPalette>> = std::sync::RwLock::new(None);

thread_local! {
    /// The palette of a beach being prepared on this thread
    /// (`beach_switch::preparation`), kept apart from the one on screen.
    static PREPARING: std::cell::Cell<Option<WaterPalette>> = const { std::cell::Cell::new(None) };
}

/// Select the palette for the level being spawned. The mesh builder is not a
/// system, so it reads the choice from here.
pub fn set_beach(label: &str) {
    // A beach being prepared off the main thread must not repaint the one
    // on screen.
    if crate::prepare::recording() {
        PREPARING.with(|p| p.set(Some(palette_for(label))));
        return;
    }
    if let Ok(mut g) = LABEL.write() {
        *g = label.to_string();
    }
    if let Ok(mut g) = BEACH.write() {
        *g = Some(palette_for(label));
    }
}

/// The palette of the beach on screen (or, on a thread preparing a beach,
/// that beach's).
pub(crate) fn current() -> WaterPalette {
    if crate::prepare::recording()
        && let Some(p) = PREPARING.with(std::cell::Cell::get)
    {
        return p;
    }
    BEACH
        .read()
        .ok()
        .and_then(|g| *g)
        .unwrap_or_else(|| palette_for(""))
}

/// The water surface material. White-ish base so vertex colour carries the
/// hue; `wtcnormal` gives the ripple highlights.
pub fn material(normal: Option<Handle<Image>>, glow: Option<Handle<Image>>) -> StandardMaterial {
    let palette = current();
    StandardMaterial {
        base_color: Color::linear_rgb(palette.albedo, palette.albedo, palette.albedo),
        normal_map_texture: normal,
        emissive: if glow.is_some() {
            let g = crate::look::ripple::GLOW;
            LinearRgba::rgb(g[0], g[1], g[2])
        } else {
            LinearRgba::BLACK
        },
        emissive_texture: glow,
        unlit: false,
        // TUNED: roughness decides whether the ripple reads as texture
        // rather than chrome; matched against the real water's soft ripples.
        perceptual_roughness: 0.7,
        reflectance: 0.08,
        double_sided: true,
        cull_mode: None,
        ..default()
    }
}

/// Vertex colour for one water vertex: the authored tint (1.0 = neutral)
/// modulates the deep colour, the trough darkens it, and `foam` (0..1) takes
/// it to pale blue-white. Returns RGBA with the foam amount in alpha.
pub fn vertex_color(tint: [f32; 3], y: f32, foam: f32) -> [f32; 4] {
    vertex_color_in(&current(), tint, y, foam)
}

/// [`vertex_color`] in a given palette rather than the current beach's.
pub(crate) fn vertex_color_in(palette: &WaterPalette, tint: [f32; 3], y: f32, foam: f32) -> [f32; 4] {
    // Height above the still level, 0 at rest, ~1 at the crest.
    let up = (y / 6.0).clamp(-1.0, 1.0);
    // Darker in the trough, up to full colour at and above the still level.
    let shade = if up < 0.0 {
        1.0 + (palette.trough - 1.0) * (-up)
    } else {
        1.0 + palette.crest * up
    };
    let w = [
        palette.deep[0] * tint[0] * shade,
        palette.deep[1] * tint[1] * shade,
        palette.deep[2] * tint[2] * shade,
    ];
    // Whitewater is white to pale blue, not neutral white (the neutral foam
    // read pinkish under the warm sun). The albedo scales every vertex colour,
    // so the foam target scales with it to stay the same brightness.
    // TUNED: pale blue-white, against the real game's whitewater
    // (captures/compare/gfx-ref/sebastian real-08, mundaka real-05).
    let f = FOAM.map(|c| c * 0.06 / palette.albedo);
    [
        w[0] + (f[0] - w[0]) * foam,
        w[1] + (f[1] - w[1]) * foam,
        w[2] + (f[2] - w[2]) * foam,
        foam,
    ]
}

/// The whitewater colour at the reference albedo (0.06), linear.
// TUNED: see `vertex_color`.
const FOAM: [f32; 3] = [4.3, 4.7, 5.0];

/// The beach's `CUBEENV.DDS`: six 128^2 faces (D3D order +X -X +Y -Y +Z -Z),
/// decoded to linear RGB on the CPU. The wave's vertex colours sample it
/// (VISUALS.md section 5: the reflection is added to the lit water colour).
pub struct CubeEnv {
    pub size: usize,
    faces: Vec<Vec<[f32; 3]>>,
}

fn rgb565(c: u16) -> [f32; 3] {
    let f = |v: u16, max: f32| v as f32 / max;
    [f((c >> 11) & 31, 31.0), f((c >> 5) & 63, 63.0), f(c & 31, 31.0)]
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

impl CubeEnv {
    /// DXT1 or DXT3 cube DDS; the top mip of each face is read.
    pub fn from_dds(b: &[u8]) -> Option<Self> {
        if b.len() < 128 || &b[..4] != b"DDS " {
            return None;
        }
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let (h, w, mips) = (u(12), u(16), u(28).max(1));
        if u(112) & 0x200 == 0 || w != h || w < 4 {
            return None;
        }
        let block = match &b[84..88] {
            b"DXT1" => 8,
            b"DXT3" => 16,
            _ => return None,
        };
        let mut face_bytes = 0;
        for m in 0..mips {
            let s = (w >> m).max(1);
            face_bytes += s.div_ceil(4).max(1) * s.div_ceil(4).max(1) * block;
        }
        if b.len() < 128 + 6 * face_bytes {
            return None;
        }
        let mut faces = Vec::new();
        for f in 0..6 {
            let base = 128 + f * face_bytes;
            let mut px = vec![[0.0f32; 3]; w * w];
            for by in 0..w / 4 {
                for bx in 0..w / 4 {
                    let o = base + (by * (w / 4) + bx) * block + (block - 8);
                    let c0 = u16::from_le_bytes([b[o], b[o + 1]]);
                    let c1 = u16::from_le_bytes([b[o + 2], b[o + 3]]);
                    let (e0, e1) = (rgb565(c0), rgb565(c1));
                    let mix = |a: f32, bb: f32, t: f32| a + (bb - a) * t;
                    let pal: [[f32; 3]; 4] = if c0 > c1 || block == 16 {
                        [e0, e1, std::array::from_fn(|k| mix(e0[k], e1[k], 1.0 / 3.0)), std::array::from_fn(|k| mix(e0[k], e1[k], 2.0 / 3.0))]
                    } else {
                        [e0, e1, std::array::from_fn(|k| mix(e0[k], e1[k], 0.5)), [0.0; 3]]
                    };
                    let bits = u32::from_le_bytes(b[o + 4..o + 8].try_into().unwrap());
                    for i in 0..16 {
                        let c = pal[((bits >> (2 * i)) & 3) as usize];
                        px[(by * 4 + i / 4) * w + bx * 4 + i % 4] = c.map(srgb_to_linear);
                    }
                }
            }
            faces.push(px);
        }
        Some(Self { size: w, faces })
    }

    /// Nearest-texel sample along `d` (D3D cube convention, left-handed).
    pub fn sample(&self, d: Vec3) -> [f32; 3] {
        let a = d.abs();
        let (face, ma, uc, vc) = if a.x >= a.y && a.x >= a.z {
            if d.x > 0.0 { (0, a.x, -d.z, -d.y) } else { (1, a.x, d.z, -d.y) }
        } else if a.y >= a.z {
            if d.y > 0.0 { (2, a.y, d.x, d.z) } else { (3, a.y, d.x, -d.z) }
        } else if d.z > 0.0 {
            (4, a.z, d.x, -d.y)
        } else {
            (5, a.z, -d.x, -d.y)
        };
        let n = self.size;
        let s = ((uc / ma.max(1e-6) + 1.0) * 0.5 * n as f32).clamp(0.0, n as f32 - 1.0) as usize;
        let t = ((vc / ma.max(1e-6) + 1.0) * 0.5 * n as f32).clamp(0.0, n as f32 - 1.0) as usize;
        self.faces[face][t * n + s]
    }
}

static CUBE_ENV: std::sync::RwLock<Option<std::sync::Arc<CubeEnv>>> = std::sync::RwLock::new(None);

/// Set (or clear) the beach's cube map.
pub fn set_cube_env(c: Option<CubeEnv>) {
    if let Ok(mut g) = CUBE_ENV.write() {
        *g = c.map(std::sync::Arc::new);
    }
}

/// The beach's cube map, if one loaded.
pub fn cube_env() -> Option<std::sync::Arc<CubeEnv>> {
    CUBE_ENV.read().ok().and_then(|g| g.clone())
}

#[cfg(test)]
mod cube_tests {
    use super::*;

    #[test]
    fn dxt1_cube_faces_sample_by_major_axis() {
        // Six faces of one solid colour each: red, green, blue, white, black, grey.
        let cols: [u16; 6] = [0xF800, 0x07E0, 0x001F, 0xFFFF, 0x0000, 0x8410];
        let mut b = vec![0u8; 128];
        b[..4].copy_from_slice(b"DDS ");
        b[12..16].copy_from_slice(&8u32.to_le_bytes());
        b[16..20].copy_from_slice(&8u32.to_le_bytes());
        b[84..88].copy_from_slice(b"DXT1");
        b[112..116].copy_from_slice(&0x200u32.to_le_bytes());
        for c in cols {
            for _ in 0..4 {
                b.extend_from_slice(&c.to_le_bytes());
                b.extend_from_slice(&c.to_le_bytes());
                b.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
        let cube = CubeEnv::from_dds(&b).unwrap();
        assert_eq!(cube.sample(Vec3::X)[0], 1.0);
        assert_eq!(cube.sample(Vec3::NEG_X)[1], 1.0);
        assert_eq!(cube.sample(Vec3::Y)[2], 1.0);
        assert_eq!(cube.sample(Vec3::NEG_Y), [1.0; 3]);
        assert_eq!(cube.sample(Vec3::Z), [0.0; 3]);
        assert!(cube.sample(Vec3::NEG_Z)[0] > 0.1);
    }

    #[test]
    fn a_non_cube_dds_is_refused() {
        let mut b = vec![0u8; 128 + 64];
        b[..4].copy_from_slice(b"DDS ");
        b[12..16].copy_from_slice(&8u32.to_le_bytes());
        b[16..20].copy_from_slice(&8u32.to_le_bytes());
        b[84..88].copy_from_slice(b"DXT1");
        assert!(CubeEnv::from_dds(&b).is_none());
    }
}

#[cfg(test)]
mod palette_tests {
    use super::*;

    #[test]
    fn every_beach_has_its_own_row_and_names_match_long_labels() {
        for k in [
            "ANTARCTI", "BELLS", "BELLSNIG", "CORTESBA", "COSMOS", "CURRENSP", "GLAND", "GLAND2",
            "INDOOR", "JAWS", "JAWSBIG", "JEFFERSO", "KIRRA", "KIRRA2", "MAVBIG", "MAVERICK",
            "MUNDAKA", "MUNDAKA2", "OPENSEA", "PIPELINE", "SEBASTIA", "TEAEVE", "TEAHUPOO",
            "TEANIGHT", "TRESTLES",
        ] {
            assert!(has_palette(k), "{k}");
        }
        assert_eq!(PALETTES.len(), 25);
        assert!(has_palette("SEBASTIAN") && has_palette("BELLSNIGHT") && has_palette("JEFFERSONBAY"));
        assert!(has_palette("BELLS.WAVE B") && has_palette("MUNDAKA2.WAVE"));
        assert!(!has_palette("NOWHERE"));
    }
}
