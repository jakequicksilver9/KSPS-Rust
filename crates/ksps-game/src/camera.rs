//! The player's chase camera: the right stick's free look and the engine's
//! own camera (`chase_cam`) placed on the camera each frame. The viewer's
//! orbit about a model (mouse drag, zoom, spin) is the viewer's own and runs
//! after this, in the same [`ViewSystems::Orbit`](crate::viewer_types::ViewSystems) set.

use bevy::prelude::*;

use crate::engine_res::Engine;
use crate::game_types::Board;
use crate::viewer_types::{Orbit, View};
use crate::{chase_cam, demo, input as pad, ride, underwater};

/// The right stick's look rates, in radians a second at full deflection
/// (yaw, pitch). The viewer's orbit turns at the same rates.
pub const LOOK_RATE: Vec2 = Vec2::new(2.5, 1.5);

/// Chase the board when the view chases and there is a board: the right
/// stick swings the camera about the rider, and the engine's camera places it.
#[allow(clippy::too_many_arguments)]
pub fn chase_camera(
    time: Res<Time>,
    board: Query<&Transform, (With<Board>, Without<Orbit>)>,
    demo: Option<Res<demo::Demo>>,
    pads: Query<&bevy::input::gamepad::Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
    mut view: ResMut<View>,
    engine: Option<NonSend<Engine>>,
    mut camera: Query<&mut Transform, With<Orbit>>,
    bones: Option<Res<underwater::UnderBones>>,
    fixed: Res<Time<Fixed>>,
    mut stepped: Local<chase_cam::Lockstep>,
) {
    // The right stick swings the camera, the same way dragging does.
    let controls = pad::read(&pads, &keys);
    if controls.look != Vec2::ZERO && view.chase {
        let dt = time.delta_secs();
        view.chase_look = chase_cam::free_look(
            view.chase_look,
            Vec2::new(controls.look.x * LOOK_RATE.x * dt, controls.look.y * LOOK_RATE.y * dt),
        );
    }
    // Chase the board when there is one. Dragging still steers the camera:
    // yaw and pitch swing it around the rider rather than around the wave.
    if view.chase && let Ok(target) = board.single() {
        // **The engine's player camera** (`tools/compare/CAMERA.md`):
        // BEACH_CAM (`FUN_004e1620` / `FUN_004e2770`) while riding, with its
        // default branch (a world bearing, -125 deg on a right, eased as a
        // 3-D unit offset with its length eased apart), the curl branch near
        // the break at speed, the prone branch, the spring `FUN_004df3e0`;
        // WIPEOUT_CAM_2 from the crash to the respawn, then a snapped
        // BEACH_CAM. Cinematic cameras (fly-by, buoy, photo) never drive it.
        //
        // In engine mode the camera follows the rider node, as the game's
        // does (`C+0x1f8`), and reads the player's mode, zone, `P+0xe00`,
        // board node and wipe-out phase and the wave markers from the
        // session. Otherwise (the old model, a demo) it follows the board
        // with the default branch only.
        let engine = engine.filter(|_| !demo.as_ref().is_some_and(|d| d.playing));
        let mut inp = match &engine {
            Some(e) => ride::cam_inputs(e),
            None => chase_cam::CamInputs::riding(target.translation),
        };
        // WIPEOUT_CAM_2 aims at the `BIP01 PELVIS` bone (UNDERWATER.md 2).
        if engine.is_some()
            && let Some(p) = bones.as_ref().and_then(|b| b.pelvis)
        {
            inp.pelvis = p;
        }
        let (scale, rate) = view.cam_columns;
        let beach = chase_cam::CamBeach { right: view.cam_breaks_right, scale, rate };
        // The player's step is clamped at 0.1 s; the camera gets the same.
        let h = time.delta_secs().min(0.1);
        let look_free = view.chase_look;
        let rider_at = inp.rider;
        // In engine mode the camera steps once per engine tick, at the
        // game's own 1/60 (CAMERA.md 3: `h` was 1/60 on every record), not
        // once per rendered frame at the frame's length: the rider moves in
        // whole ticks, so a frame that ran two ticks (or none) while the
        // camera took the frame's own `h` made the spring's lag, which is
        // rider speed times a time, wobble from frame to frame.
        let steps = engine
            .is_some()
            .then(|| stepped.steps((fixed.elapsed().as_secs_f64() * ride::TICK_HZ).round() as u64));
        let h = if steps.is_some() { (1.0 / ride::TICK_HZ) as f32 } else { h };
        let mut step = |h: f32| {
            view.cam.frame(
                &inp,
                h,
                &beach,
                // The camera's own water: the session's cold query at the eye,
                // 0 off the wave (UNDERWATER.md 1.1, WIPEBODY.md 4).
                |p| engine.as_ref().map_or(0.0, |e| underwater::query_water(e, p)),
                // The player's own free look applies on top (zero unless dragged
                // or the right stick is used).
                |t| chase_cam::eye_want(rider_at, t - rider_at, look_free),
            )
        };
        let mut placed = None;
        for _ in 0..steps.unwrap_or(1) {
            placed = Some(step(h));
        }
        // No tick this frame: the eye stays where the last tick put it.
        let (eye, look) = match (placed, stepped.last) {
            (Some(p), _) | (None, Some(p)) => p,
            (None, None) => step(h),
        };
        if steps.is_some() {
            stepped.last = Some((eye, look));
        }
        for mut transform in &mut camera {
            transform.translation = eye;
            transform.look_at(look, Vec3::Y);
            chase_cam::log(time.elapsed_secs(), rider_at, eye, look);
            chase_cam::trace(time.elapsed_secs(), h, steps.unwrap_or(9), view.cam.beach.last_branch(), rider_at, eye);
        }
    }
}

