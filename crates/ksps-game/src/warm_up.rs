//! Making the ride's render pipelines before the first engine tick, behind
//! the host's loading screen (the browser build: `ksps-web` inserts
//! [`WarmUp`]; natively nothing does, and every system here is idle).
//!
//! Why: Chrome on D3D12 compiles each render pipeline on the GPU process's
//! main thread, one after another, about a second for each of the PBR
//! variants. Bevy asks for a pipeline the first frame a mesh with a new
//! material and vertex layout is drawn, so the ride's first frames, and
//! later the first wipe-out (the underwater set, the bubbles, the wave seen
//! from below), froze the page for seconds.
//!
//! Not drawn: the viewer's wave overlays (the authored grid in its two
//! colourings, the engine surface, the marker path, the break band), which
//! no ride shows; each would cost a pipeline variant of its own (the grid
//! and the marker path have no UVs, the band no vertex colours), about a
//! second apiece in Chrome.
//!
//! What: from the first frame, with the virtual clock paused (no engine
//! tick, nothing moves), every mesh is drawn: the hidden ones are shown and
//! none is frustum-culled, and two stand-ins draw what does not exist yet
//! (the wave's underside material on the wave's mesh; an additive,
//! unlit, vertex-coloured quad, which is how the spray and the bubbles are
//! drawn once their meshes fill). Once the frames run fast again (the GPU
//! has compiled what they asked for) everything is put back as it was, the
//! game's first frame runs at clock 0, and the clock runs. The input, the
//! pause key and the chase camera wait too, so the ride starts from the same
//! state as without the warm-up; on that first frame every mesh is queued
//! for drawing afresh (`requeue`), so the draw order is the same too.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, VisibilitySystems};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// A frame this long or longer means the GPU is still compiling.
pub const SLOW_FRAME_SECS: f32 = 0.1;
/// Fast frames in a row that end the warm-up.
pub const FAST_FRAMES: u32 = 5;
/// The warm-up draws at least this many frames.
pub const MIN_FRAMES: u32 = 3;
/// It never holds the ride longer than this (real seconds).
pub const MAX_SECS: f32 = 60.0;

/// The warm-up, when a host asks for one (insert before `GamePlugin`).
#[derive(Resource, Debug, Default)]
pub struct WarmUp {
    /// Over: the clock runs and everything is as it was.
    pub done: bool,
    /// Frames drawn so far, and the fast ones in a row at the end.
    pub frames: u32,
    fast: u32,
    secs: f32,
    started: bool,
    /// The clock runs again (the frame after `done`).
    resumed: bool,
    /// Every mesh was queued afresh on the game's first frame.
    requeued: bool,
    /// Hidden meshes shown for the warm-up.
    shown: Vec<Entity>,
    /// Meshes that had no `NoFrustumCulling` before.
    unculled: Vec<Entity>,
    /// The stand-ins.
    proxies: Vec<Entity>,
}

impl WarmUp {
    /// The warm-up holds the virtual clock: from its start until the frame
    /// after it is over, when the clock runs again.
    pub fn holds_clock(&self) -> bool {
        !self.resumed
    }
}

/// Whether the game runs as usual: no warm-up asked for, or it is over.
pub fn idle(w: Option<Res<WarmUp>>) -> bool {
    w.is_none_or(|w| w.done)
}

/// Whether a warm-up is running.
pub fn warming(w: Option<Res<WarmUp>>) -> bool {
    !idle(w)
}

pub struct WarmUpPlugin;

impl Plugin for WarmUpPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, hold_clock.run_if(warming))
            .add_systems(Update, requeue.run_if(resource_exists::<WarmUp>))
            .add_systems(
                PostUpdate,
                warm.run_if(resource_exists::<WarmUp>).before(VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// The first frame's clock is paused before it is read (`Startup` runs
/// before `First`), so no tick runs while the warm-up draws.
fn hold_clock(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

#[derive(Component)]
struct Proxy;

/// The viewer's wave overlays: hidden in a ride, so not drawn here.
type Overlay = Or<(
    With<crate::wave::WaveSurface>,
    With<crate::wave::EngineSurface>,
    With<crate::wave::MarkerOverlay>,
    With<crate::wave::BreakBand>,
)>;

/// On the game's first frame every mesh is queued for drawing again, as on
/// a run's first frame without a warm-up: Bevy keeps a blended mesh's place
/// in the draw order from the frame it was queued (its centre then), and
/// the warm-up's frames, drawn with the camera not yet placed, must not be
/// that frame.
fn requeue(mut w: ResMut<WarmUp>, mut meshes: Query<&mut Mesh3d>) {
    if w.done && !w.requeued {
        w.requeued = true;
        for mut m in &mut meshes {
            m.set_changed();
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn warm(
    mut commands: Commands,
    mut w: ResMut<WarmUp>,
    real: Res<Time<Real>>,
    mut time: ResMut<Time<Virtual>>,
    mut meshes_q: Query<(Entity, &mut Visibility, Option<Ref<NoFrustumCulling>>), (With<Mesh3d>, Without<Proxy>)>,
    overlays: Query<(), Overlay>,
    water: Query<(&Mesh3d, &crate::viewer_types::Piece), With<crate::wave::WarpedSurface>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // Over: the game's first frame (the camera's first placement, the
    // input) ran with the clock still at 0, as a run without a warm-up
    // starts; from the next frame the clock runs.
    if w.done {
        if !w.resumed {
            w.resumed = true;
            time.unpause();
        }
        return;
    }
    // The clock stays paused, whatever the pause key did.
    if !time.is_paused() {
        time.pause();
    }
    // Wait for the beach: the wave's warped surface is the last thing the
    // first load spawns that the stand-ins need.
    let surface = water.iter().find(|(_, p)| !p.0.ends_with("(foam)")).map(|(m, _)| m.0.clone());
    if !w.started {
        let Some(surface) = surface else { return };
        w.started = true;
        let underside = materials.add(crate::underwater::underside_material());
        let white = images.add(Image::new_fill(
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            TextureDimension::D2,
            &[255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ));
        let additive = materials.add(StandardMaterial {
            base_color_texture: Some(white),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        });
        let quad = meshes.add(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(
                    Mesh::ATTRIBUTE_POSITION,
                    vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; 4])
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32, 1.0, 1.0, 1.0]; 4])
                .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3])),
        );
        for (mesh, material) in [(surface, underside), (quad, additive)] {
            let e = commands
                .spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::IDENTITY, Visibility::Visible, NoFrustumCulling, Proxy))
                .id();
            w.proxies.push(e);
        }
    }
    // Every mesh drawn, wherever it is (meshes spawned since are caught
    // the next frame).
    for (e, mut vis, unculled) in &mut meshes_q {
        if overlays.contains(e) {
            continue;
        }
        if *vis == Visibility::Hidden {
            *vis = Visibility::Visible;
            if !w.shown.contains(&e) {
                w.shown.push(e);
            }
        }
        if unculled.is_none() && !w.unculled.contains(&e) {
            commands.entity(e).insert(NoFrustumCulling);
            w.unculled.push(e);
        }
    }
    w.frames += 1;
    let dt = real.delta_secs();
    w.secs += dt;
    // The first frame's delta is the load's, not a draw's.
    w.fast = if w.frames > 1 && dt < SLOW_FRAME_SECS { w.fast + 1 } else { 0 };
    if (w.frames >= MIN_FRAMES && w.fast >= FAST_FRAMES) || w.secs > MAX_SECS {
        for e in std::mem::take(&mut w.shown) {
            if let Ok((_, mut vis, _)) = meshes_q.get_mut(e)
                && *vis == Visibility::Visible
            {
                *vis = Visibility::Hidden;
            }
        }
        // Only where the warm-up's own insert is still the last one: a
        // piece the game marked itself since (the underwater set is marked
        // when the engine first runs, after the warm-up saw it) keeps it.
        for e in std::mem::take(&mut w.unculled) {
            let ours = meshes_q
                .get(e)
                .is_ok_and(|(_, _, c)| c.is_some_and(|c| c.last_changed() == c.added()));
            if ours && let Ok(mut ec) = commands.get_entity(e) {
                ec.remove::<NoFrustumCulling>();
            }
        }
        for e in std::mem::take(&mut w.proxies) {
            commands.entity(e).despawn();
        }
        w.done = true;
        info!("warm-up: {} frames, {:.1} s", w.frames, w.secs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_without_a_warm_up_or_after_it() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        assert!(world.run_system_once(idle).unwrap());
        world.insert_resource(WarmUp::default());
        assert!(world.run_system_once(warming).unwrap());
        world.resource_mut::<WarmUp>().done = true;
        assert!(world.run_system_once(idle).unwrap());
    }
}
