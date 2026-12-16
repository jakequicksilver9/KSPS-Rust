//! Un-mirror the picture: one reflection at the render boundary.
//!
//! The real game renders with a left-handed projection (`REAL_TAP.md`, "Is the
//! picture mirrored?"): for the same grid coordinates and the same camera, its
//! screen-right is `Y x L` where Bevy's is `L x Y`. So the rebuild's picture is
//! the real game's mirrored left to right.
//!
//! This is fixed on the **finished picture**, not in the world: the 3D camera
//! renders into an offscreen image the size of the window, and a 2D camera
//! ordered after it shows that image full-window through a UI [`ImageNode`]
//! with `flip_x`. No transform, winding, normal, light, physics, telemetry or
//! replay code knows about it. UI drawn on top (the debug text) is not flipped,
//! and the viewer's capture screenshots of the window get the flipped picture.
//!
//! The host's `no_mirror` switch turns it off, for comparing against older captures.

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;

/// The sign that turns a screen-x quantity (a cursor drag, a projected x)
/// into the sense the rendered picture has: `-1.0` when the picture is
/// mirrored, else `1.0`.
pub fn screen_x_sign(mirrored: bool) -> f32 {
    if mirrored {
        -1.0
    } else {
        1.0
    }
}

/// Whether the picture is being flipped, decided once from the `no_mirror` switch.
#[derive(Resource, Clone, Debug)]
pub struct Mirror {
    pub on: bool,
    /// The offscreen image the 3D camera renders into, once set up.
    image: Option<Handle<Image>>,
}

impl Mirror {
    pub fn from_env() -> Self {
        Mirror {
            on: !crate::dev_env::flags().no_mirror,
            image: None,
        }
    }

    /// [`screen_x_sign`] for this run.
    pub fn sign(&self) -> f32 {
        screen_x_sign(self.on)
    }
}

/// The physical size of the window, at least one pixel each way.
fn window_extent(window: &Window) -> Extent3d {
    Extent3d {
        width: window.physical_width().max(1),
        height: window.physical_height().max(1),
        ..default()
    }
}

/// When the 3D camera appears, send it to an offscreen image and show that
/// image flipped on a 2D camera drawn after it.
///
/// Runs every frame but acts only on a newly added [`Camera3d`]; the viewer
/// spawns exactly one. A host's stand-in camera may come first (the
/// browser's, drawing while the data downloads, `warm_up`): the game's
/// camera that replaces it renders into the same image.
pub fn setup_mirror(
    mut commands: Commands,
    mut mirror: ResMut<Mirror>,
    added: Query<Entity, Added<Camera3d>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !mirror.on {
        return;
    }
    let Some(camera) = added.iter().next() else {
        return;
    };
    if let Some(image) = &mirror.image {
        commands.entity(camera).insert(RenderTarget::Image(ImageRenderTarget {
            handle: image.clone(),
            scale_factor: 1.0,
        }));
        return;
    }
    let Ok(window) = window.single() else {
        return;
    };
    let size = window_extent(window);
    let image = images.add(Image::new_target_texture(
        size.width,
        size.height,
        TextureFormat::Bgra8UnormSrgb,
        None,
    ));
    commands
        .entity(camera)
        .insert(RenderTarget::Image(ImageRenderTarget {
            handle: image.clone(),
            scale_factor: 1.0,
        }));
    // The window's only camera, so the UI (the flipped picture and the debug
    // text over it) is drawn by it.
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            ..default()
        },
        IsDefaultUiCamera,
    ));
    commands.spawn((
        ImageNode {
            flip_x: true,
            ..ImageNode::new(image.clone())
        },
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        // Under every other piece of UI, so the debug text is drawn on top
        // of the picture and is not itself mirrored.
        GlobalZIndex(i32::MIN),
    ));
    mirror.image = Some(image);
}

/// Keep the offscreen image at the window's size.
pub fn resize_mirror(
    mirror: Res<Mirror>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(handle) = &mirror.image else {
        return;
    };
    let Ok(window) = window.single() else {
        return;
    };
    let size = window_extent(window);
    let Some(image) = images.get(handle) else {
        return;
    };
    if image.texture_descriptor.size != size
        && let Some(mut image) = images.get_mut(handle)
    {
        image.resize(size);
    }
}

/// The mirror's resource and systems.
pub struct MirrorPlugin;

impl Plugin for MirrorPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Mirror::from_env())
            .add_systems(Update, (setup_mirror, resize_mirror).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, PerspectiveProjection};

    #[test]
    fn sign_flips_when_mirrored() {
        assert_eq!(screen_x_sign(true), -1.0);
        assert_eq!(screen_x_sign(false), 1.0);
    }

    /// A camera on the shore side (`z = -10`) looking toward +z at the origin:
    /// in the real game, world +x is screen-right. Bevy puts it screen-left,
    /// and the mirror's sign puts it back.
    #[test]
    fn projected_plus_x_is_screen_right_when_mirrored() {
        let camera = Transform::from_xyz(0.0, 5.0, -10.0).looking_at(Vec3::ZERO, Vec3::Y);
        let view_from_world = camera.to_matrix().inverse();
        let clip_from_view = PerspectiveProjection::default().get_clip_from_view();
        let clip = clip_from_view * view_from_world * Vec4::new(1.0, 0.0, 0.0, 1.0);
        let ndc_x = clip.x / clip.w;
        assert!(ndc_x < 0.0, "unmirrored ndc x {ndc_x} should be left");
        assert!(
            ndc_x * screen_x_sign(true) > 0.0,
            "mirrored ndc x {} should be right",
            ndc_x * screen_x_sign(true)
        );
    }
}
