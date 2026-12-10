//! The in-ride camera's bearing and offset (`BEACH_CAM`, `FUN_004e2770`).
//!
//! `orbit` in `main.rs` eases and springs these; the pure parts live here so
//! they can be checked against the real camera recorded at Sebastian
//! (`captures/live/camera/sebastian/camera.csv`, `tools/compare/LIVE_NOTES.md`
//! "Camera").

use bevy::prelude::*;

/// How far behind the rider the in-ride camera sits, before the beach's own
/// scale.
///
/// `DAT_006355b0` = 5.8, which `FUN_004e2770` multiplies the smoothed
/// direction by. The beach then scales the whole offset by
/// `col16 * 0.97 * 1.0`, so Bells comes out at 5.63 units.
pub const CAM_BACK: f32 = 5.8;

/// How high above the rider it sits. `FUN_004e0f60` writes `DAT_006e2434`
/// from `DAT_0066a108` = 1.0 on every camera reset. A static initialiser puts
/// 1.6 there first, which the reset overwrites.
pub const CAM_HEIGHT: f32 = 1.0;

/// The yaw the `BEACH_CAM` holds, in degrees, before handedness.
///
/// `DAT_006355c0` = -35.0. It is a **world** yaw, not an offset from the
/// rider's heading: the engine's in-ride camera holds a bearing on the wave
/// and lets the rider move across the frame.
pub const CAM_YAW_DEGREES: f32 = -35.0;

/// How fast the yaw's direction eases, per second. `DAT_0062e328` = 4.0.
pub const CAM_DIR_RATE: f32 = 4.0;

/// The unit direction, in world (game) coordinates, from the rider to the
/// `BEACH_CAM` eye, before easing.
///
/// `dir = (-sin yaw, 0, -cos yaw)` with `yaw = -35 deg * hand`. **On a
/// right-breaking wave (`DAT_00952a20` = 1) the hand is -1**, which puts the
/// eye on the rider's -x, -z side: bearing `atan2(z, x)` = -125 deg. The real
/// camera recorded at Sebastian (flag 1 on every record) sits there: the
/// least-squares rest offset over the 2359 riding records is
/// (-2.96, 0.85, -4.00), bearing -126.5 deg. This port had the hand the other
/// way round (+1 on a right), which put the eye at -55 deg, the x-mirror.
/// A left (flag 0) is the mirror of that, -55 deg; not yet checked against a
/// recording.
pub fn beach_cam_dir(breaks_right: bool) -> Vec3 {
    let hand = if breaks_right { -1.0 } else { 1.0 };
    let yaw = (CAM_YAW_DEGREES * hand).to_radians();
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

/// The eye's offset from the rider for an eased direction `dir` and the
/// beach's distance scale (`col16 * 0.97`).
pub fn beach_cam_offset(dir: Vec3, dist_scale: f32) -> Vec3 {
    Vec3::new(
        dir.x * CAM_BACK * dist_scale,
        CAM_HEIGHT * dist_scale,
        dir.z * CAM_BACK * dist_scale,
    )
}

/// One easing step of the direction (`DAT_0062e328` per second, linear).
pub fn ease_dir(prev: Vec3, want: Vec3, dt: f32) -> Vec3 {
    if prev.length_squared() < 0.1 {
        return want;
    }
    let k = (CAM_DIR_RATE * dt).min(1.0);
    (prev * (1.0 - k) + want * k).normalize_or(want)
}

/// Add a free-look step (yaw, pitch) to the chase camera's free look.
pub fn free_look(look: Vec2, step: Vec2) -> Vec2 {
    Vec2::new(look.x + step.x, (look.y + step.y).clamp(-0.4, 1.2))
}

/// Where the eye wants to be: the rider, the `BEACH_CAM` offset swung by the
/// player's free look (`look.x` turns it about the rider, `look.y` lifts it),
/// and the wipe-out lift. With no free look and no lift this is exactly
/// `rider + offset`, the real camera's placement.
pub fn eye_want(rider: Vec3, offset: Vec3, look: Vec2, lift: f32) -> Vec3 {
    rider
        + Vec3::Y * (lift * 2.0)
        + Quat::from_rotation_y(look.x * 0.35) * offset
        + Vec3::Y * (look.y.clamp(-0.4, 1.2) * 3.0)
}

/// `KSPS_CAMLOG=1`: twice a second, log the rider, eye, look and the eye's
/// bearing from the rider, in the same world frame as `camera.csv`.
pub fn log(t: f32, rider: Vec3, eye: Vec3, look: Vec3) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    if !*ON.get_or_init(|| std::env::var_os("KSPS_CAMLOG").is_some()) {
        return;
    }
    let slot = (t * 2.0) as u32;
    if LAST.swap(slot, Ordering::Relaxed) == slot {
        return;
    }
    let d = eye - rider;
    let l = (look - eye).normalize_or_zero();
    info!(
        "camlog t {t:6.2} rider ({:7.2} {:6.2} {:7.2}) eye ({:7.2} {:6.2} {:7.2}) look ({:+.2} {:+.2} {:+.2}) bearing {:7.1} dist_h {:5.2}",
        rider.x, rider.y, rider.z, eye.x, eye.y, eye.z, l.x, l.y, l.z,
        d.z.atan2(d.x).to_degrees(),
        Vec2::new(d.x, d.z).length()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Smoothed;

    /// `atan2(dz, dx)` in degrees, the bearing `camera.csv` tabulates.
    fn bearing_deg(d: Vec3) -> f32 {
        d.z.atan2(d.x).to_degrees()
    }

    #[test]
    fn rest_bearing_on_a_right_is_minus_125() {
        // camera.csv, frames with the rider nearly stopped: -125..-131 deg.
        let b = bearing_deg(beach_cam_dir(true));
        assert!((b + 125.0).abs() < 0.01, "{b}");
        let b = bearing_deg(beach_cam_dir(false));
        assert!((b + 55.0).abs() < 0.01, "{b}");
    }

    /// Steady state of what `orbit` builds with a fresh viewer's free look,
    /// for one break direction: (eye bearing from the rider in degrees, the
    /// x component of the game's screen-right).
    fn steady(breaks_right: bool) -> (f32, f32) {
        let look0 = crate::View::default().chase_look;
        let rider = Vec3::new(20.0, 0.0, 5.0);
        let eye = eye_want(rider, beach_cam_offset(beach_cam_dir(breaks_right), 0.873), look0, 0.0);
        let d = eye - rider;
        // The game projects left-handed: screen right = Y x L
        // (`tools/compare/REAL_TAP.md`, "Is the picture mirrored?"), and the
        // viewer's flipped picture shows the same (`mirror.rs` tests).
        let l = (rider - eye).with_y(0.0).normalize();
        let right = Vec3::Y.cross(l);
        (bearing_deg(d), right.x)
    }

    /// Sebastian (flag 1): eye at -125 deg (camera.csv rest frames, e.g.
    /// 1087201 at -131), eye 0.87 above, and +x (where the right's curl is,
    /// rider x 42..64 near it) on screen right, as in shots/f1086901.
    #[test]
    fn right_break_puts_the_eye_at_minus_125_and_the_curl_on_screen_right() {
        let (b, rx) = steady(true);
        assert!((b + 125.0).abs() < 0.5, "bearing {b}");
        assert!(rx > 0.5, "screen right x {rx}");
        let look0 = crate::View::default().chase_look;
        let up = eye_want(Vec3::ZERO, beach_cam_offset(beach_cam_dir(true), 0.873), look0, 0.0).y;
        assert!((up - 0.873).abs() < 0.01, "eye height {up}");
    }

    /// A left (flag 0) is the x-mirror: eye at -55 deg, -x (the left's curl)
    /// on screen left, as the real Mundaka and Teahupoo captures show.
    #[test]
    fn left_break_is_the_mirror() {
        let (b, rx) = steady(false);
        assert!((b + 55.0).abs() < 0.5, "bearing {b}");
        assert!(rx > 0.5, "screen right x {rx}: -x must be screen left");
    }

    struct Row {
        frame: u32,
        state: u32,
        air: bool,
        rider: Vec3,
        vel: Vec3,
        eye: Vec3,
    }

    fn load_rows() -> Option<Vec<Row>> {
        let path = ksps_formats::engine::testdata::captures()
            .join("live/camera/sebastian/camera.csv");
        let text = std::fs::read_to_string(&path).ok()?;
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next()?.split(',').collect();
        let col = |n: &str| head.iter().position(|h| *h == n).expect(n);
        let c = [
            "frame", "state", "air", "rx", "ry", "rz", "vx", "vy", "vz", "ex", "ey", "ez",
        ]
        .map(col);
        Some(
            lines
                .map(|l| {
                    let f: Vec<&str> = l.split(',').collect();
                    let g = |i: usize| f[c[i]].parse::<f32>().unwrap();
                    Row {
                        frame: f[c[0]].parse().unwrap(),
                        state: f[c[1]].parse().unwrap(),
                        air: f[c[2]] != "0",
                        rider: Vec3::new(g(3), g(4), g(5)),
                        vel: Vec3::new(g(6), g(7), g(8)),
                        eye: Vec3::new(g(9), g(10), g(11)),
                    }
                })
                .collect(),
        )
    }

    /// Sebastian's camera columns, scaled as `main.rs` scales them.
    fn sebastian_columns() -> Option<(f32, f32)> {
        let root = crate::data_root();
        let c = crate::beach_camera(&root, "SEBASTIA.ST2")?;
        Some((c[0] * 0.97, c[1] * 0.667 * 1.1))
    }

    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    }

    /// Drive the port from the recorded rider (target = rider node, as the
    /// real camera's look is) and compare its eye with the recorded eye, on
    /// riding records, split by direction of travel.
    #[test]
    fn replay_matches_the_recorded_sebastian_camera() {
        let require = ksps_formats::engine::testdata::require_data();
        let Some(rows) = load_rows() else {
            ksps_formats::engine::testdata::skip_with(require, "no camera.csv");
            return;
        };
        let Some((scale, spring)) = sebastian_columns() else {
            ksps_formats::engine::testdata::skip_with(require, "no BEACHDATA");
            return;
        };
        eprintln!("Sebastian: distance scale {scale:.3}, spring {spring:.3}");
        eprintln!("old hand (eye at -55 deg on a right):");
        let (old, _) = replay(&rows, beach_cam_dir(false), scale, spring);
        eprintln!("this port:");
        let (worst, p90) = replay(&rows, beach_cam_dir(true), scale, spring);
        // Old hand: medians off by 66-70 deg (+x -73.9 vs -140.1, -x -42.5 vs
        // -109.5, rest -56.5 vs -126.3). This port: within 0.4 deg, and the
        // spring's lag reproduces the travel-dependent swing (frame 1084200,
        // +x: -142.5 vs -142.6; frame 1084500, -x: -108.0 vs -107.3; frame
        // 1085400, rest: -127.6 vs -127.6).
        assert!(old > 40.0, "the x-mirrored bearing should be far off: {old}");
        assert!(worst < 2.0, "median bearing off by {worst} deg");
        assert!(p90 < 3.0, "90th percentile bearing error {p90} deg");
    }

    /// Replay and print the table; returns the worst median bearing error
    /// (by travel class) and the 90th percentile per-frame error, in degrees.
    /// Also checks the median horizontal distance and height per class.
    fn replay(rows: &[Row], want: Vec3, scale: f32, spring: f32) -> (f32, f32) {
        let dt = 1.0 / 60.0;
        let look0 = crate::View::default().chase_look;
        let mut dir = Vec3::ZERO;
        let mut pos = Smoothed::default();
        // (label, ours, real) bearing / dist_h / dy per class.
        let mut table: Vec<(&str, f32, f32, f32, f32, f32, f32)> = Vec::new();
        let mut last = None;
        let mut errs = Vec::new();
        for r in rows {
            // A respawn teleports the rider: snap, as `orbit` does at 40 units.
            if last.is_some_and(|p: Vec3| p.distance(r.rider) > 40.0) {
                pos = Smoothed::default();
            }
            last = Some(r.rider);
            dir = ease_dir(dir, want, dt);
            // Through the same function `orbit` uses, with the free look a
            // fresh viewer starts with (so a default that swings the eye, as
            // the orbit framing's yaw 2.50 did, fails here).
            let want_eye = eye_want(r.rider, beach_cam_offset(dir, scale), look0, 0.0);
            let eye = pos.step(want_eye, dt, spring);
            let riding = matches!(r.state, 0x4a | 0x1c | 0x3d | 0x32) && !r.air;
            if !riding {
                continue;
            }
            let label = if r.vel.x > 3.0 {
                "+x"
            } else if r.vel.x < -3.0 {
                "-x"
            } else if r.vel.length() < 3.0 {
                "rest"
            } else {
                continue;
            };
            let (o, e) = (eye - r.rider, r.eye - r.rider);
            let h = |d: Vec3| Vec2::new(d.x, d.z).length();
            table.push((label, bearing_deg(o), bearing_deg(e), h(o), h(e), o.y, e.y));
            errs.push(((bearing_deg(o) - bearing_deg(e) + 540.0) % 360.0 - 180.0).abs());
            if r.frame % 300 == 0 {
                eprintln!(
                    "  frame {} {label:>4}: bearing ours {:7.1} real {:7.1}, dist_h {:5.2} / {:5.2}",
                    r.frame,
                    bearing_deg(o),
                    bearing_deg(e),
                    h(o),
                    h(e)
                );
            }
        }
        errs.sort_by(|a, b| a.total_cmp(b));
        eprintln!(
            "  per-frame |bearing error| 50/90/99 %: {:.1} {:.1} {:.1} deg",
            errs[errs.len() / 2],
            errs[errs.len() * 9 / 10],
            errs[errs.len() * 99 / 100]
        );
        let (mut worst, mut dist_worst, mut dy_worst) = (0.0f32, 0.0f32, 0.0f32);
        for label in ["+x", "-x", "rest"] {
            let sel: Vec<_> = table.iter().filter(|t| t.0 == label).collect();
            if sel.is_empty() {
                continue;
            }
            let m = |f: &dyn Fn(&&(&str, f32, f32, f32, f32, f32, f32)) -> f32| {
                median(sel.iter().map(f).collect())
            };
            let (ob, rb) = (m(&|t| t.1), m(&|t| t.2));
            eprintln!(
                "{label:>4} n={:4}  bearing ours {ob:7.1} real {rb:7.1}  dist_h ours {:5.2} real {:5.2}  dy ours {:5.2} real {:5.2}",
                sel.len(),
                m(&|t| t.3),
                m(&|t| t.4),
                m(&|t| t.5),
                m(&|t| t.6),
            );
            worst = worst.max((ob - rb).abs());
            dist_worst = dist_worst.max((m(&|t| t.3) - m(&|t| t.4)).abs());
            dy_worst = dy_worst.max((m(&|t| t.5) - m(&|t| t.6)).abs());
        }
        if worst < 2.0 {
            assert!(dist_worst < 0.2, "median dist_h off by {dist_worst}");
            assert!(dy_worst < 0.15, "median height off by {dy_worst}");
        }
        (worst, errs[errs.len() * 9 / 10])
    }
}
