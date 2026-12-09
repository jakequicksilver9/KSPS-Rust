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
    // TUNED: BELLSNIG real-game frames (gfx-ref/bells-night, 6 frames): lower-centre water mean sRGB (18, 51, 66), HSV (0.55, 0.73, 0.26); ours (16, 55, 71)
    ("BELLSNIG", [0.165, 0.303, 0.423], 0.060),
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
    // TUNED: TEAEVE real-game frames (gfx-ref/teahupoo-evening): lower-centre water mean sRGB (57, 64, 120); ESTIMATED from Teahupoo's tuned palette scaled by the two beaches' real colour ratio, because the viewer cannot draw TEAEVE's wave (TEAEVE.BEACH names TEAEVE.WAVE, not in its stash) so there is nothing to measure
    ("TEAEVE", [0.649, 0.230, 0.589], 0.060),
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
    // Debug aid for tuning: KSPS_WATER_DEEP="r,g,b" and KSPS_WATER_ALBEDO.
    if let Ok(v) = std::env::var("KSPS_WATER_DEEP") {
        let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() == 3 {
            p.deep = [n[0], n[1], n[2]];
        }
    }
    if let Some(a) = std::env::var("KSPS_WATER_ALBEDO").ok().and_then(|v| v.parse().ok()) {
        p.albedo = a;
    }
    p
}

static BEACH: std::sync::RwLock<Option<WaterPalette>> = std::sync::RwLock::new(None);

/// Select the palette for the level being spawned. The mesh builder is not a
/// system, so it reads the choice from here.
pub fn set_beach(label: &str) {
    if let Ok(mut g) = BEACH.write() {
        *g = Some(palette_for(label));
    }
}

fn current() -> WaterPalette {
    BEACH
        .read()
        .ok()
        .and_then(|g| *g)
        .unwrap_or_else(|| palette_for(""))
}

/// The water surface material. White-ish base so vertex colour carries the
/// hue; `wtcnormal` gives the ripple highlights.
pub fn material(normal: Option<Handle<Image>>) -> StandardMaterial {
    let palette = current();
    StandardMaterial {
        base_color: Color::linear_rgb(palette.albedo, palette.albedo, palette.albedo),
        normal_map_texture: normal,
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

/// How much whitewater one vertex carries.
///
/// `zone`/`weight` are the column's break band (zones 3 and 1 break; the
/// rest do not), `y` the vertex height and `crest` the highest point of its
/// column. Foam sits only near the top of a breaking column: it fades in over
/// the top quarter of the column's height and is zero below that and on any
/// column lower than one unit, so a breaking column no longer paints a
/// stripe down the face and across the flat water.
// TUNED: the top-quarter band and the 1-unit floor, against the real game's
// whitewater sitting at the lip (captures/compare/gfx-ref/*).
pub fn foam_weight(zone: u8, weight: f32, y: f32, crest: f32) -> f32 {
    let base = match zone {
        3 => 0.55 + 0.45 * weight,
        1 => 0.35 + 0.45 * weight,
        _ => 0.0,
    };
    if base == 0.0 || crest < 1.0 {
        return 0.0;
    }
    let start = 0.75 * crest;
    let t = ((y - start) / (crest - start)).clamp(0.0, 1.0);
    (base * t * t * (3.0 - 2.0 * t)).clamp(0.0, 1.0)
}

/// Vertex colour for one water vertex: the authored tint (1.0 = neutral)
/// modulates the deep colour, the trough darkens it, and `foam` (0..1) takes
/// it to white. Returns RGBA with the foam amount in alpha.
pub fn vertex_color(tint: [f32; 3], y: f32, foam: f32) -> [f32; 4] {
    let palette = &current();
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
    [
        w[0] + (1.0 - w[0]) * foam,
        w[1] + (1.0 - w[1]) * foam,
        w[2] + (1.0 - w[2]) * foam,
        foam,
    ]
}

#[cfg(test)]
mod foam_tests {
    use super::foam_weight;

    #[test]
    fn breaking_column_has_no_foam_on_flat_water_or_low_face() {
        assert_eq!(foam_weight(3, 1.0, 0.0, 6.0), 0.0);
        assert_eq!(foam_weight(3, 1.0, 4.0, 6.0), 0.0);
    }

    #[test]
    fn breaking_column_foams_at_the_crest() {
        assert!((foam_weight(3, 1.0, 6.0, 6.0) - 1.0).abs() < 1e-6);
        assert!(foam_weight(1, 0.0, 6.0, 6.0) > 0.3);
    }

    #[test]
    fn unbroken_or_flat_columns_never_foam() {
        assert_eq!(foam_weight(2, 1.0, 6.0, 6.0), 0.0);
        assert_eq!(foam_weight(3, 1.0, 0.5, 0.5), 0.0);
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
