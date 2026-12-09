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

/// The palette for a beach, found from the level label (stash name).
pub fn palette_for(label: &str) -> WaterPalette {
    let l = label.to_ascii_uppercase();
    // TUNED: Sebastian real-game frames (gfx-sebastian/real): face mean
    // sRGB about (30, 82, 98).
    let mut p = WaterPalette {
        deep: [0.70, 0.29, 0.38],
        trough: 0.55,
        albedo: 0.06,
        crest: 0.25,
    };
    if l.contains("BELLS") {
        // TUNED: Bells real-game frames (gfx-ref/bells): olive green, face
        // mean sRGB about (59, 86, 79).
        p.deep = [0.22, 0.62, 0.55];
    } else if l.contains("TRESTLES") {
        // TUNED: Trestles real-game frames (gfx-ref/trestles): grey green,
        // face mean sRGB about (69, 94, 86).
        p.deep = [0.70, 0.93, 0.61];
    } else if l.contains("INDOOR") {
        // TUNED: Wave House real-game frames (gfx-ref/wavehouse): bright
        // turquoise pool, face mean sRGB about (80, 155, 177).
        p.deep = [1.0, 0.9, 0.95];
        p.albedo = 0.10;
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
