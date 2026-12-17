//! The ripple's distance fade (`tools/compare/WATERSURF.md` section 3).
//!
//! The game's vertex shader scales the bump basis by
//! `s = BumpScale * clamp(30/d - 0.15, 0, 1)`, `d = |eye - P|` (3-D, eye to
//! vertex): full strength within 26 units, none at 200. `BumpScale` is already
//! in the tilt map; this carries the clamp term. Only the bump basis carries
//! `s`: the reflection weight and colour ramp do not, so the fade touches the
//! tilt (normal map) and the glow that stands in for the reflected sky's
//! brightness change, nothing else.
//!
//! Done in the fragment shader (`ripple_fade.wesl`) as an `ExtendedMaterial`:
//! the tangent's length is the tilt size in Bevy's normal mapping (the
//! mikktspace TBN is not normalised), so the tangent is scaled by the fade,
//! the same as the game scales its basis; the emissive glow is pulled toward
//! its flat value by the same factor. The fade is evaluated per pixel from
//! the same 3-D distance rather than per vertex and interpolated; the mesh is
//! dense, the difference is below what shows.

use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::{Shader, ShaderRef};
use std::sync::OnceLock;

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, RippleFade>;

/// Extension data: the emissive the glow map has where the surface is flat.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct RippleFade {
    #[uniform(100)]
    pub flat_glow: Vec4,
}

static SHADER: OnceLock<Handle<Shader>> = OnceLock::new();
static PLAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Draw the water with the standard fragment shader, not `ripple_fade.wesl`
/// (no distance fade): a host's switch for finding which shader a browser
/// refuses (the page's `?plainwater=1`). Call before the app is built.
pub fn set_plain(plain: bool) {
    PLAIN.store(plain, std::sync::atomic::Ordering::Relaxed);
}

impl MaterialExtension for RippleFade {
    fn fragment_shader() -> ShaderRef {
        SHADER
            .get()
            .map_or(ShaderRef::Default, |h| ShaderRef::Handle(h.clone()))
    }
}

/// The engine's fade factor for a distance (the shader's twin, for tests).
pub fn fade(d: f32) -> f32 {
    (30.0 / d.max(1e-3) - 0.15).clamp(0.0, 1.0)
}

pub struct RippleFadePlugin;

impl Plugin for RippleFadePlugin {
    fn build(&self, app: &mut App) {
        if PLAIN.load(std::sync::atomic::Ordering::Relaxed) {
            info!("water: the standard fragment shader (no ripple fade)");
        } else {
            let shader = Shader::from_wesl(include_str!("ripple_fade.wesl"), "ripple_fade.wesl");
            let handle = app.world_mut().resource_mut::<Assets<Shader>>().add(shader);
            let _ = SHADER.set(handle);
        }
        app.add_plugins(MaterialPlugin::<WaterMaterial>::default());
        if crate::dev_env::look().frametime {
            app.add_systems(Update, log_frame_time);
        }
    }
}

/// The `frametime` tuning switch: the mean frame time over each 300 frames, after a
/// 300-frame warm-up, logged for A/B timing (a `ripple_fade` of 0 is the
/// fade off).
fn log_frame_time(time: Res<Time>, mut n: Local<(u32, f32)>) {
    n.0 += 1;
    if n.0 > 300 {
        n.1 += time.delta_secs();
    }
    if n.0 > 300 && (n.0 - 300) % 300 == 0 {
        info!("frametime: {:.3} ms mean over 300 frames", n.1 / 300.0 * 1000.0);
        n.1 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_matches_the_engine() {
        assert_eq!(fade(10.0), 1.0);
        assert_eq!(fade(26.0), 1.0);
        assert!((fade(30.0 / 0.65) - 0.5).abs() < 1e-4); // d = 46.15 -> 0.65-0.15
        assert_eq!(fade(200.0), 0.0);
        assert_eq!(fade(500.0), 0.0);
    }
}
