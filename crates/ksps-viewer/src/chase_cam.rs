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

/// The unit direction, in world (game) coordinates, from the rider to the
/// `BEACH_CAM` eye, before easing.
///
/// `dir = (-sin yaw, 0, -cos yaw)` with `yaw = -35 deg * hand`. **On a
/// right-breaking beach (BEACHDATA column 7 = 1, `0x4e280d`) the hand is
/// -1**, which puts the
/// eye on the rider's -x, -z side: bearing `atan2(z, x)` = -125 deg. The real
/// camera recorded at Sebastian (flag 1 on every record) sits there: the
/// least-squares rest offset over the 2359 riding records is
/// (-2.96, 0.85, -4.00), bearing -126.5 deg. This port had the hand the other
/// way round (+1 on a right), which put the eye at -55 deg, the x-mirror.
/// A left (column 7 = 0) is the mirror of that, -55 deg; not yet checked against a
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

/// How fast the offset and its length ease, per second. `DAT_0062e328` = 4.0.
pub const CAM_DIR_RATE: f32 = 4.0;

/// The curl branch's blend rate per second (`DAT_00633620`), distance
/// (`DAT_0062e420`) and the most its z may be (`DAT_0063366c`).
const CURL_RATE: f32 = 4.5;
const CURL_DIST: f32 = 6.0;
const CURL_ZMAX: f32 = -0.25;

/// The prone branch: `2.7 V - 3.3 W` (`DAT_0066a148`, `DAT_0066a14c`) at
/// rate 0.8 (`0x3f4ccccd`).
const PRONE_V: f32 = 2.7;
const PRONE_W: f32 = 3.3;
const PRONE_RATE: f32 = 0.8;

/// `DAT_006e6814`, written once by the static initializer at `0x4a9e10`.
const WAVE_X: Vec3 = Vec3::X;

// The tube branch (CAMERA.md 11): the ease `4.5 h` (the double at `0x635280`),
// the flip threshold (`DAT_006322bc`), the look offset's share of the eye's
// height and depth (`DAT_0066a134`) and its spring rate (`0x4e2697`), the
// duck dive's `P+0x1848` threshold (`DAT_0062e408`) and its depth cap.
const TUBE_EASE: f32 = 4.5;
const TUBE_FLIP: f32 = -0.5;
const LOOK_SHARE: f32 = 0.3;
const LOOK_RATE: f32 = 0.7;
/// `P+0x1848` above this, in the duck-dive states, runs the tube branch.
pub const DUCK_MIN: f32 = 0.75;
const DUCK_ZMAX: f32 = -0.25;
/// `DAT_006e91e0`, written once by the static initializer at `0x4a9e70`.
const WAVE_Z: Vec3 = Vec3::Z;

/// The wave markers `FUN_004e2770` reads, as (index, column, row) for
/// `WaveSetup::marker_point`: the two whose x midpoint is "past", and the
/// lip marker whose z `FUN_004da5c0` compares with the board node.
pub const M_MID_A: (usize, f32, f32) = (0x24, 7.0, 9.0);
pub const M_MID_B: (usize, f32, f32) = (0x25, 10.0, 9.0);
pub const M_LIP: (usize, f32, f32) = (0x28, 4.6, 9.0);

/// WIPEOUT_CAM_2 (`FUN_004e3bc0`): the closest the held eye lets the pelvis
/// come (`DAT_0066a198`), the under-water distance (`DAT_0066a188`) and depth
/// (`DAT_0066a194`), and the two spring rates (`DAT_0066a18c` and 1.8).
const WIPE_MIN: f32 = 3.0;
const WIPE_BACK: f32 = 3.5;
const WIPE_DEPTH: f32 = 0.8;
const WIPE_RATE_HOLD: f32 = 1.2;
const WIPE_RATE_UNDER: f32 = 1.8;

/// The camera spring, `FUN_004df3e0(x, h, rate, 1e6)` (CAMERA.md section 5).
///
/// ```text
/// dt  = clamp(h, 0.014, 0.1)
/// p   = 0.36787945 ^ (6.9282 rate dt);  c = cos(4 rate dt)
/// out = (1 - 2 p c + p^2) D + (1 + p^2) y1 - p^2 y2
/// D = x - y1;  y2 = y1;  y1 = out
/// ```
///
/// `D` is the **previous call's** difference (`x[n-1] - y[n-2]`): the
/// instructions read it before replacing it. This port used the one before
/// that, which is 1.6 deg of the old bearing error on its own.
#[derive(Default, Clone, Copy, Debug)]
pub struct Spring {
    y1: Vec3,
    y2: Vec3,
    d: Vec3,
    started: bool,
}

impl Spring {
    /// `FUN_004df3a0`: hold `x` with no motion.
    pub fn reset(&mut self, x: Vec3) {
        *self = Spring { y1: x, y2: x, d: Vec3::ZERO, started: true };
    }

    pub fn step(&mut self, x: Vec3, h: f32, rate: f32) -> Vec3 {
        if !self.started {
            self.reset(x);
            return x;
        }
        let dt = h.clamp(0.014, 0.1);
        let p = 0.367_879_45f32.powf(6.928_2 * rate * dt);
        let c = (4.0 * rate * dt).cos();
        let k = 1.0 - 2.0 * p * c + p * p;
        let out = self.d * k + self.y1 * (1.0 + p * p) - self.y2 * (p * p);
        self.d = x - self.y1;
        self.y2 = self.y1;
        self.y1 = out;
        out
    }

    /// Where the spring is now.
    pub fn at(&self) -> Vec3 {
        self.y1
    }
}

/// The curl test's marker values: the x midpoint of markers `0x24`/`0x25`
/// and marker `0x28`'s z.
#[derive(Clone, Copy, Debug)]
pub struct CurlMarkers {
    pub mid_x: f32,
    pub lip_z: f32,
}

impl CurlMarkers {
    pub fn new(m24: Vec3, m25: Vec3, m28: Vec3) -> CurlMarkers {
        CurlMarkers { mid_x: (m25.x + m24.x) * 0.5, lip_z: m28.z }
    }
}

/// What the camera reads from the player each frame.
#[derive(Clone, Copy, Debug)]
pub struct CamInputs {
    /// The followed object: the rider node (`C+0x1f8`).
    pub rider: Vec3,
    /// `P+0x34`: 4 prone, 3 wiped out, 2 standing.
    pub mode: u32,
    /// `P+0xdb4`, the surface query's zone.
    pub zone: u32,
    /// The board node's z (`*(P+0xe18)` translation z, `FUN_004da5c0`).
    pub node2_z: f32,
    /// `P+0xe00`.
    pub e00: Vec3,
    /// The wave markers; none without a wave (the curl branch is then off).
    pub curl: Option<CurlMarkers>,
    /// `P+0x18c8`, the wipe-out phase.
    pub wipe_phase: u32,
    /// What WIPEOUT_CAM_2 looks at. The game reads the `BIP01_PELVIS` bone;
    /// the viewer passes the rider node (*inference*: close to it).
    pub pelvis: Vec3,
    /// What the tube branch reads of the wave; `None` without a wave (the
    /// branch is then off).
    pub tube: Option<TubeInputs>,
    /// State `0x47`/`0x48` with `P+0x1848 > 0.75`: the duck dive, which runs
    /// the tube branch (CAMERA.md 11.5).
    pub duck_dive: bool,
}

/// The wave's side of `FUN_004e08f0` (CAMERA.md 11.2): the grid's x bounds
/// and WAVEDATA slots 115, 116, 118, 119 and 120, and the rider node's row 0
/// x, which says which way along x the barrel is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TubeInputs {
    pub xlo: f32,
    pub xhi: f32,
    pub s115: f32,
    pub s116: f32,
    pub s118: f32,
    pub s119: f32,
    /// Slot 120: how far ahead of the rider the aim point is, and the eye's
    /// distance at rest.
    pub s120: f32,
    /// `(N + row0).x - N.x` of the rider node.
    pub row0_x: f32,
}

impl TubeInputs {
    /// The point of the barrel's axis the camera aims at (`FUN_004e08f0`).
    pub fn point(&self, rider_x: f32, right: bool) -> Vec3 {
        let lerp = |a: f32, b: f32, t: f32| (1.0 - t) * a + t * b;
        // `FUN_0059a160` of (1, 0, 0): row 0's x is not behind the node's.
        let ahead = rider_x <= rider_x + self.row0_x;
        let x = if ahead { rider_x + self.s120 } else { rider_x - self.s120 };
        if right {
            if x <= self.xlo {
                return Vec3::new(self.xlo, self.s115, self.s116);
            }
            let t = ((x - self.xlo) / (self.xhi - self.xlo)).min(1.0);
            Vec3::new(x, lerp(self.s115, self.s118, t), lerp(self.s116, self.s119, t))
        } else {
            if x >= self.xhi {
                return Vec3::new(self.xhi, self.s118, self.s119);
            }
            let t = ((self.xhi - x) / (self.xhi - self.xlo)).min(1.0);
            Vec3::new(x, lerp(self.s118, self.s115, t), lerp(self.s119, self.s116, t))
        }
    }
}

impl CamInputs {
    /// A standing rider and nothing else known: the default branch only.
    pub fn riding(rider: Vec3) -> CamInputs {
        CamInputs {
            rider,
            mode: 2,
            zone: 0,
            node2_z: rider.z,
            e00: Vec3::ZERO,
            curl: None,
            wipe_phase: 0,
            pelvis: rider,
            tube: None,
            duck_dive: false,
        }
    }
}

/// The beach's camera numbers: the hand (BEACHDATA column 7), the distance
/// scale `col16 * 0.97` and the riding spring rate `col17 * 0.667 * 1.1`.
#[derive(Clone, Copy, Debug)]
pub struct CamBeach {
    pub right: bool,
    pub scale: f32,
    pub rate: f32,
}

/// Which branch of `FUN_004e1620` placed the eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    Prone,
    Default,
    Curl,
    /// The tube, or the duck dive that aims at the same point.
    Tube,
}

/// BEACH_CAM's state (`FUN_004e1620`, CAMERA.md sections 3 and 4).
#[derive(Clone, Copy, Debug)]
pub struct BeachCam {
    /// `C+0x328`: last frame's unit offset (3-D).
    u: Vec3,
    /// `C+0x334`: its length, eased separately.
    l: f32,
    /// `C+0x2b8`: the eye spring.
    spring: Spring,
    /// `C+0x338 * C+0x344`: the eye after the spring, minus the rider.
    e: Vec3,
    /// `C+0x34c`: the snap byte.
    snap: bool,
    /// The branch the last update took.
    branch: Branch,
    /// `C+0x2e8`: the look offset's spring (CAMERA.md 11.4).
    look: Spring,
    /// `C+0x2a0`, the break-script camera mode. Always 0 here:
    /// `FUN_004e1440`'s inputs (`*DAT_00938748`) are not traced and modes
    /// 1..4 are not ported (CAMERA.md 4.3).
    pub cam_mode: u32,
}

impl Default for BeachCam {
    fn default() -> BeachCam {
        BeachCam {
            u: Vec3::ZERO,
            l: 0.0,
            spring: Spring::default(),
            e: Vec3::ZERO,
            snap: true,
            branch: Branch::Default,
            look: {
                let mut k = Spring::default();
                k.reset(Vec3::ZERO);
                k
            },
            cam_mode: 0,
        }
    }
}

impl BeachCam {
    /// The eye as it stands.
    pub fn eye(&self) -> Vec3 {
        self.spring.at()
    }

    /// Where the camera looks, from the rider: zero outside the tube, 30
    /// percent of the way toward the eye's height and depth inside it.
    pub fn look_offset(&self) -> Vec3 {
        self.look.at()
    }

    /// The tube branch's offset (`0x4e1c47..0x4e1f9a`, CAMERA.md 11.3): the
    /// unit toward the aim point, flipped toward -z, eased against last
    /// frame's unit, scaled by slot 120.
    fn tube_offset(&self, inp: &CamInputs, t: &TubeInputs, h: f32, right: bool) -> Vec3 {
        let d = inp.rider - t.point(inp.rider.x, right);
        let c = if d.length_squared() > 1e-10 { d.normalize() } else { d };
        let mut v = -c;
        let w = if right { -WAVE_X } else { WAVE_X };
        if self.e.dot(w) >= TUBE_FLIP {
            v.z = -v.z.abs();
        }
        let k = TUBE_EASE * h;
        let blended = if self.snap { v } else { v * k + self.u * (1.0 - k) };
        let mut off = blended * t.s120;
        if inp.duck_dive && inp.mode != 7 && off.z > DUCK_ZMAX {
            off.z = DUCK_ZMAX;
        }
        off
    }

    /// The branch the last update took.
    pub fn last_branch(&self) -> Branch {
        self.branch
    }

    /// `FUN_004e0f60` (activation and respawn): set the snap byte and run
    /// the update with `h = 0`.
    pub fn reset(&mut self, inp: &CamInputs, beach: &CamBeach, adjust: impl Fn(Vec3) -> Vec3) {
        self.snap = true;
        self.cam_mode = 0;
        self.update(inp, 0.0, beach, adjust);
    }

    /// `FUN_004e2770` for camera mode 0 with no other object near: the curl
    /// branch, else the default.
    fn want_offset(&self, inp: &CamInputs, h: f32, b: &CamBeach) -> (Vec3, Branch) {
        if let Some(m) = inp.curl {
            let past = if b.right { inp.rider.x > m.mid_x } else { inp.rider.x < m.mid_x };
            let tubeish = inp.zone == 9 && inp.node2_z > m.lip_z;
            let curl = !matches!(self.cam_mode, 2 | 3)
                && ((tubeish && past) || (self.cam_mode == 4 && tubeish));
            if curl {
                let mut v = inp.e00;
                // `W'` is negated on a right only (`0x4e2922`).
                let w = if b.right { -WAVE_X } else { WAVE_X };
                if self.e.dot(w) >= -0.5 {
                    v.z = -v.z.abs();
                }
                if !self.snap {
                    let k = CURL_RATE * h;
                    v = v * k + self.u * (1.0 - k);
                }
                let mut off = v * CURL_DIST;
                if off.z > CURL_ZMAX {
                    off.z = CURL_ZMAX;
                }
                return (off, Branch::Curl);
            }
        }
        // `yaw` is clamped to `[-(45 + 10 (1-r)) m, (45 + 10 r) m]` first;
        // with `m = 1` (camera mode 0) +-35 is inside it.
        let w = beach_cam_dir(b.right);
        // The blend is of last frame's **3-D unit** offset, not renormalised.
        let v = if self.snap {
            w
        } else {
            let k = CAM_DIR_RATE * h;
            w * k + self.u * (1.0 - k)
        };
        (beach_cam_offset(v, b.scale), Branch::Default)
    }

    /// One update, `FUN_004e1620(h)`. `adjust` maps the spring's target
    /// (the viewer's free look; identity for the game's camera). Returns the
    /// eye; the camera looks at `inp.rider`.
    pub fn update(
        &mut self,
        inp: &CamInputs,
        h: f32,
        b: &CamBeach,
        adjust: impl Fn(Vec3) -> Vec3,
    ) -> (Vec3, Branch) {
        let tube = inp.tube.filter(|_| inp.mode == 7 || inp.duck_dive);
        let (rate, branch) = if inp.mode == 4 {
            let mut off = inp.e00 * PRONE_V - WAVE_Z * PRONE_W;
            off.y = CAM_HEIGHT;
            self.l = off.length();
            self.u = off / self.l;
            (PRONE_RATE, Branch::Prone)
        } else if let Some(t) = tube {
            let off = self.tube_offset(inp, &t, h, b.right);
            let len = off.length();
            self.u = if len > 1e-5 { off / len } else { off };
            // Blended with the eye's own last distance (`C+0x344`), not `L`.
            self.l = if self.snap { len } else { len * h * TUBE_EASE + (1.0 - h * TUBE_EASE) * self.e.length() };
            (0.0, Branch::Tube)
        } else {
            let (off, branch) = self.want_offset(inp, h, b);
            let len = off.length();
            self.u = if len > 1e-5 { off / len } else { off };
            self.l = if self.snap {
                len
            } else {
                len * h * CAM_DIR_RATE + (1.0 - h * CAM_DIR_RATE) * self.l
            };
            (if self.cam_mode == 0 { b.rate } else { 1.0 }, branch)
        };
        let target = adjust(inp.rider + self.u * self.l);
        let eye = if self.snap || branch == Branch::Tube {
            // The tube pins the eye: `FUN_004df3a0` every frame, no lag.
            self.spring.reset(target);
            target
        } else {
            self.spring.step(target, h, rate)
        };
        self.e = eye - inp.rider;
        let k = if branch == Branch::Tube {
            Vec3::new(0.0, LOOK_SHARE * self.e.y, LOOK_SHARE * self.e.z)
        } else {
            Vec3::ZERO
        };
        if self.snap {
            self.look.reset(k);
        } else {
            self.look.step(k, h, LOOK_RATE);
        }
        self.snap = false;
        self.branch = branch;
        (eye, branch)
    }
}

/// WIPEOUT_CAM_2 (`FUN_004e39f0`, update `FUN_004e3bc0`, CAMERA.md 6).
#[derive(Clone, Copy, Debug)]
pub struct WipeCam {
    /// `+0x2e8..0x2f0`: the eye at the crash.
    held: Vec3,
    /// `+0x2e0`: the lowest y so far.
    low_y: f32,
    /// `+0x2f4..0x2fc`: the flat direction from the pelvis to the eye.
    dir: Vec3,
    spring: Spring,
}

impl WipeCam {
    /// `FUN_004e3a60`: hold the current eye, its spring reset there, the
    /// direction (eye - rider node) with y zeroed.
    pub fn begin(eye: Vec3, rider: Vec3) -> WipeCam {
        let mut spring = Spring::default();
        spring.reset(eye);
        WipeCam {
            held: eye,
            low_y: eye.y,
            dir: (eye - rider).with_y(0.0).normalize_or(Vec3::NEG_Z),
            spring,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.spring.at()
    }

    /// One update. `water` is the water height under the current eye
    /// (`FUN_005c25d0`). Returns (eye, look point).
    pub fn update(&mut self, pelvis: Vec3, phase: u32, water: f32, h: f32) -> (Vec3, Vec3) {
        let (target, rate) = if matches!(phase, 4 | 5) {
            // Under water (UNDERWATER.md 2, WIPEBODY.md 5): behind the pelvis
            // along the frozen direction, y the water at the previous eye
            // less 0.8, and never higher than before (`+0x2e0` clamps in
            // every phase), looking at the pelvis. No FOV change.
            self.low_y = self.low_y.min(water - WIPE_DEPTH);
            let t = pelvis + self.dir * WIPE_BACK;
            (t.with_y(self.low_y), WIPE_RATE_UNDER)
        } else {
            // The direction and the distance test come from the previous
            // eye, not the held one (WIPEBODY.md 5).
            let d = (self.spring.at() - pelvis).with_y(0.0);
            let n = d.length();
            if n > 1e-5 {
                self.dir = d / n;
            }
            let mut t = self.held;
            if n < WIPE_MIN {
                let p = pelvis + self.dir * WIPE_MIN;
                t.x = p.x;
                t.z = p.z;
            }
            self.low_y = self.low_y.min(water + 1.0);
            (t.with_y(self.low_y), WIPE_RATE_HOLD)
        };
        (self.spring.step(target, h, rate), pelvis)
    }
}

/// The player's camera: BEACH_CAM while riding, WIPEOUT_CAM_2 from the crash
/// to the respawn, BEACH_CAM reset (snapped) on the way back.
#[derive(Default, Clone, Copy, Debug)]
pub struct ChaseCam {
    pub beach: BeachCam,
    pub wipe: Option<WipeCam>,
    started: bool,
    last_rider: Option<Vec3>,
    prev_mode: u32,
}

impl ChaseCam {
    /// One frame. `water(p)` gives the water height under `p` (used during
    /// a wipe-out only); `adjust` is the free look. Returns (eye, look).
    pub fn frame(
        &mut self,
        inp: &CamInputs,
        h: f32,
        b: &CamBeach,
        water: impl Fn(Vec3) -> f32,
        adjust: impl Fn(Vec3) -> Vec3,
    ) -> (Vec3, Vec3) {
        let jumped = self.last_rider.is_some_and(|p| p.distance(inp.rider) > 40.0);
        self.last_rider = Some(inp.rider);
        let was_wiped = std::mem::replace(&mut self.prev_mode, inp.mode) == 3;
        if inp.mode == 3 && self.started {
            // The crash hands the manager WIPEOUT_CAM_2; BEACH_CAM is not
            // updated again until the respawn.
            let beach = self.beach;
            let w = self
                .wipe
                .get_or_insert_with(|| WipeCam::begin(beach.eye(), inp.rider));
            let at = water(w.eye());
            return w.update(inp.pelvis, inp.wipe_phase, at, h);
        }
        // The respawn (or the first frame, or a teleport) resets BEACH_CAM:
        // snapped, then updated as usual in the same frame.
        if !self.started || was_wiped || self.wipe.is_some() || jumped {
            self.wipe = None;
            self.started = true;
            self.beach.reset(inp, b, &adjust);
        }
        let (eye, _) = self.beach.update(inp, h, b, &adjust);
        (eye, inp.rider + self.beach.look_offset())
    }
}

/// Which engine tick the camera last stepped on, and where it put the eye:
/// the viewer's camera runs once per engine tick (see `orbit`).
#[derive(Default)]
pub struct Lockstep {
    tick: Option<u64>,
    pub last: Option<(Vec3, Vec3)>,
}

impl Lockstep {
    /// How many ticks have run since the last call: at most four, as the
    /// engine's own catch-up is capped; 1 on the first call; 0 when none has.
    pub fn steps(&mut self, tick: u64) -> u32 {
        let n = self.tick.map_or(1, |t| tick.saturating_sub(t).min(4) as u32);
        self.tick = Some(tick);
        n
    }
}

/// Add a free-look step (yaw, pitch) to the chase camera's free look.
pub fn free_look(look: Vec2, step: Vec2) -> Vec2 {
    Vec2::new(look.x + step.x, (look.y + step.y).clamp(-0.4, 1.2))
}

/// The free look applied to the spring's target: `look.x` turns the
/// offset about the rider, `look.y` lifts it. With no free look this is
/// exactly `rider + offset`, the real camera's placement.
pub fn eye_want(rider: Vec3, offset: Vec3, look: Vec2) -> Vec3 {
    rider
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

/// `KSPS_CAMTRACE=<file>`: one CSV row per frame (time, branch, rider, eye),
/// for measuring the camera's frame-to-frame jitter..
pub fn trace(t: f32, h: f32, steps: u32, branch: Branch, rider: Vec3, eye: Vec3) {
    use std::io::Write;
    static OUT: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    let Some(path) = std::env::var_os("KSPS_CAMTRACE") else { return };
    let Ok(mut out) = OUT.lock() else { return };
    let file = out.get_or_insert_with(|| {
        let mut f = std::fs::File::create(&path).expect("KSPS_CAMTRACE file");
        let _ = writeln!(f, "t,h,steps,branch,rx,ry,rz,ex,ey,ez");
        f
    });
    let _ = writeln!(
        file,
        "{t:.4},{h:.5},{steps},{branch:?},{},{},{},{},{},{}",
        rider.x, rider.y, rider.z, eye.x, eye.y, eye.z
    );
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let eye = eye_want(rider, beach_cam_offset(beach_cam_dir(breaks_right), 0.873), look0);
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
        let up = eye_want(Vec3::ZERO, beach_cam_offset(beach_cam_dir(true), 0.873), look0).y;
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

    /// The game's spring reads the previous call's difference: a step in
    /// the target moves the output only from the second call after it.
    #[test]
    fn lockstep_counts_engine_ticks_not_frames() {
        let mut l = Lockstep::default();
        assert_eq!(l.steps(10), 1);
        assert_eq!(l.steps(10), 0);
        assert_eq!(l.steps(12), 2);
        assert_eq!(l.steps(30), 4);
    }

    #[test]
    fn spring_difference_term_is_the_previous_calls() {
        let mut s = Spring::default();
        s.reset(Vec3::ZERO);
        let a = s.step(Vec3::X, 1.0 / 60.0, 1.0);
        assert_eq!(a, Vec3::ZERO, "D was 0 when the step arrived");
        let b = s.step(Vec3::X, 1.0 / 60.0, 1.0);
        assert!(b.x > 0.0);
    }

    /// The wipe-out camera holds the crash eye's x/z until phase 4/5, then
    /// goes 3.5 behind the pelvis along the frozen direction, 0.8 under the
    /// water, looking at the pelvis.
    #[test]
    fn wipe_out_holds_then_goes_under() {
        let rider = Vec3::new(40.0, 1.0, 5.0);
        let eye = rider + Vec3::new(-4.0, 1.0, -4.0);
        let mut w = WipeCam::begin(eye, rider);
        let pelvis = rider + Vec3::new(3.0, -0.5, 0.0);
        for _ in 0..30 {
            let (e, l) = w.update(pelvis, 2, 0.0, 1.0 / 60.0);
            assert!((e.x - eye.x).abs() < 1e-4 && (e.z - eye.z).abs() < 1e-4);
            assert_eq!(l, pelvis);
        }
        let dir = (eye - pelvis).with_y(0.0).normalize();
        let mut e = Vec3::ZERO;
        for _ in 0..600 {
            e = w.update(pelvis, 4, 0.2, 1.0 / 60.0).0;
        }
        let want = (pelvis + dir * 3.5).with_y(0.2 - 0.8);
        assert!(e.distance(want) < 1e-3, "{e} vs {want}");
    }

    /// Under water the target is the water at the previous eye less 0.8,
    /// clamped to the lowest so far: rising water never lifts the eye.
    #[test]
    fn under_water_the_eye_never_rises() {
        let rider = Vec3::new(40.0, 1.0, 5.0);
        let mut w = WipeCam::begin(rider + Vec3::new(-4.0, 1.0, -4.0), rider);
        let mut e = Vec3::ZERO;
        for _ in 0..600 {
            e = w.update(rider, 4, -1.0, 1.0 / 60.0).0;
        }
        assert!((e.y + 1.8).abs() < 1e-3, "{e}");
        for _ in 0..600 {
            e = w.update(rider, 4, 2.0, 1.0 / 60.0).0;
        }
        assert!((e.y + 1.8).abs() < 1e-3, "rose to {e}");
    }

    /// The curl branch's sign rule on a left: `W'` is not negated, so the
    /// z-flip test is `E.x >= -0.5`; the eye goes 6 units along `V` with z
    /// at most -0.25 and no beach scale.
    #[test]
    fn curl_branch_takes_v_unscaled() {
        let b = CamBeach { right: true, scale: 0.873, rate: 1.17 };
        let rider = Vec3::new(40.0, 0.5, 5.0);
        let inp = CamInputs {
            zone: 9,
            node2_z: 6.0,
            e00: Vec3::new(-0.999, 0.0, 0.0419),
            curl: Some(CurlMarkers { mid_x: 31.6, lip_z: 2.4 }),
            ..CamInputs::riding(rider)
        };
        let mut c = BeachCam::default();
        c.reset(&inp, &b, |t| t);
        let (_, br) = c.update(&inp, 1.0 / 60.0, &b, |t| t);
        assert_eq!(br, Branch::Curl);
        let off = c.u * c.l;
        assert!((off.length() - 6.0).abs() < 0.01 && off.z <= -0.25, "{off}");
        // Short of the midpoint: the default branch.
        let short = CamInputs { rider: Vec3::new(20.0, 0.5, 5.0), ..inp };
        assert_eq!(c.update(&short, 1.0 / 60.0, &b, |t| t).1, Branch::Default);
    }

    struct Row {
        state: u32,
        air: bool,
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
        let c = ["state", "air", "vx", "vy", "vz", "ex", "ey", "ez"].map(col);
        Some(
            lines
                .map(|l| {
                    let f: Vec<&str> = l.split(',').collect();
                    let g = |i: usize| f[c[i]].parse::<f32>().unwrap();
                    Row {
                        state: f[c[0]].parse().unwrap(),
                        air: f[c[1]] != "0",
                        vel: Vec3::new(g(2), g(3), g(4)),
                        eye: Vec3::new(g(5), g(6), g(7)),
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

    fn wrap(a: f32) -> f32 {
        (a + 540.0) % 360.0 - 180.0
    }

    fn f32_at(b: &[u8], o: usize) -> f32 {
        f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
    }

    /// Replay the Sebastian recording through the viewer's own camera
    /// (`ChaseCam::frame`, the code `orbit` runs), inputs from record N
    /// only: the rider node, `h`, the player fields through
    /// `engine_mode::rider_cam_inputs`, the markers from the record's
    /// `wave2` (checked against the viewer's own `marker_point` build), the
    /// water from the session's surface query. Scored on the eye's bearing
    /// from the rider against the recorded view eye (CAMERA.md section 9:
    /// the account's chain reaches 0.411 deg max; the old viewer model 40.6).
    #[test]
    fn replay_matches_the_recorded_sebastian_camera() {
        use ksps_formats::engine::{state, testdata};
        let require = testdata::require_data();
        let Some(rows) = load_rows() else {
            testdata::skip_with(require, "no camera.csv");
            return;
        };
        let Some((scale, rate)) = sebastian_columns() else {
            testdata::skip_with(require, "no BEACHDATA");
            return;
        };
        let snap = testdata::captures().join("live/camera/sebastian/plan8_camera_seb.snap");
        let Ok((header, records)) = ksps_formats::snapshot::open(&snap) else {
            testdata::skip_with(require, "no camera snapshot");
            return;
        };
        let root = testdata::game().unwrap_or_default().join("Game/Data");
        let Ok(session) = ksps_formats::engine::session::Session::with_seed(&root, "SEBASTIAN", 1)
        else {
            testdata::skip_with(require, "no game install");
            return;
        };
        let setup = session.setup();
        let flip = session.timeline().flip & 0xff != 0;
        let beach = CamBeach { right: true, scale, rate };
        let mut cam = ChaseCam::default();
        let mut errs: Vec<(f32, Branch, bool, f32)> = Vec::new();
        let mut marker_err = 0.0f32;
        let mut node2_err = 0.0f32;
        let mut node2_other = std::collections::BTreeMap::new();
        // Wipe-outs: (records, worst x/z drift from the crash eye before
        // phase 4/5, bearing errors under water).
        let (mut wipe_hold, mut wipe_under) = (0.0f32, Vec::new());
        let mut wipe_dy = Vec::new();
        let mut crash_eye: Option<Vec3> = None;
        let mut prev_mode = 0;
        for (i, rec) in records.enumerate() {
            let r = &rows[i];
            let frame = state::frame_from(&header, &rec).expect("rider record");
            let w2 = rec.region(&header, "wave2").expect("wave2");
            let n2 = rec.region(&header, "node2").expect("node2");
            let mk = |(k, _, _): (usize, f32, f32)| {
                let o = 0x4d74 + 8 + 32 * k;
                Vec3::new(f32_at(w2, o), f32_at(w2, o + 4), f32_at(w2, o + 8))
            };
            let rec_m = [mk(M_MID_A), mk(M_MID_B), mk(M_LIP)];
            if i == 0 {
                for (m, idx) in rec_m.iter().zip([M_MID_A, M_MID_B, M_LIP]) {
                    let ours = Vec3::from(setup.marker_point(idx.1, idx.2, flip));
                    marker_err = marker_err.max(ours.distance(*m));
                }
            }
            let mut inp = crate::engine_mode::rider_cam_inputs(&frame.rider, None);
            let n2_err = (inp.node2_z - f32_at(n2, 0x38)).abs();
            if inp.mode == 2 {
                node2_err = node2_err.max(n2_err);
            } else if n2_err > 1e-3 {
                *node2_other.entry(inp.mode).or_insert(0usize) += 1;
            }

            inp.curl = Some(CurlMarkers::new(rec_m[0], rec_m[1], rec_m[2]));
            let wave = frame.wave.clone();
            let (eye, _) = cam.frame(
                &inp,
                rec.dt,
                &beach,
                |p| crate::engine_mode::surface_height(setup, &wave, p),
                |t| t,
            );
            let o = eye - inp.rider;
            let e = r.eye - inp.rider;
            let err = wrap(bearing_deg(o) - bearing_deg(e)).abs();
            if inp.mode == 3 {
                if prev_mode != 3 {
                    crash_eye = Some(eye);
                }
                if let Some(c) = crash_eye {
                    if matches!(inp.wipe_phase, 4 | 5) {
                        wipe_under.push(err);
                        wipe_dy.push((eye.y - r.eye.y).abs());
                    } else if i > 0 {
                        let d = Vec2::new(r.eye.x - c.x, r.eye.z - c.z).length();
                        wipe_hold = wipe_hold.max(d);
                    }
                }
            } else {
                let riding = matches!(r.state, 0x4a | 0x1c | 0x3d | 0x32) && !r.air;
                errs.push((err, cam.beach.last_branch(), riding, r.vel.x));
            }
            prev_mode = inp.mode;
        }
        let pct = |mut v: Vec<f32>, q: f32| {
            v.sort_by(|a, b| a.total_cmp(b));
            if v.is_empty() { f32::NAN } else { v[((v.len() - 1) as f32 * q) as usize] }
        };
        let all: Vec<f32> = errs.iter().map(|e| e.0).collect();
        let sel = |f: &dyn Fn(&(f32, Branch, bool, f32)) -> bool| -> Vec<f32> {
            errs.iter().filter(|e| f(e)).map(|e| e.0).collect()
        };
        let max = |v: &[f32]| v.iter().copied().fold(0.0f32, f32::max);
        let curl = sel(&|e| e.1 == Branch::Curl);
        let fast = sel(&|e| e.2 && e.3 > 18.0);
        eprintln!(
            "Sebastian chain through ChaseCam: {} records, bearing error 50/90/99/max {:.3} {:.3} {:.3} {:.3} deg",
            all.len(),
            pct(all.clone(), 0.5),
            pct(all.clone(), 0.9),
            pct(all.clone(), 0.99),
            max(&all)
        );
        eprintln!(
            "  curl n={} max {:.3}; riding vx>18 n={} max {:.3}; markers vs marker_point {:.2e}; board node z {:.2e}",
            curl.len(),
            max(&curl),
            fast.len(),
            max(&fast),
            marker_err,
            node2_err
        );
        eprintln!("  board node z off by > 1e-3 outside mode 2 (records by mode): {node2_other:?}");
        eprintln!(
            "  wipe-out: recorded eye x/z drift from our crash eye before phase 4/5 max {:.3}; under water n={} bearing err p50 {:.1} max {:.1}, eye height err p50 {:.2} max {:.2} (pelvis = rider node, *inference*)",
            wipe_hold,
            wipe_under.len(),
            pct(wipe_under.clone(), 0.5),
            max(&wipe_under),
            pct(wipe_dy.clone(), 0.5),
            max(&wipe_dy)
        );
        assert!(marker_err < 1e-3, "marker constants: {marker_err}");
        assert!(node2_err < 1e-3, "board node z: {node2_err}");
        assert!(curl.len() > 150, "curl branch taken {} times", curl.len());
        assert!(max(&all) < 1.0, "bearing error max {}", max(&all));
        assert!(wipe_hold < 0.1, "crash eye not held: {wipe_hold}");
    }

    /// The recorded eye of a snapshot record: `-t R^T` of the view matrix
    /// (the region's rows at `+0x40`), and the look direction, its column 2.
    fn view_eye_look(view: &[u8]) -> (Vec3, Vec3) {
        let m = |i: usize, j: usize| f32_at(view, 0x40 + 4 * (4 * i + j));
        let t = [m(3, 0), m(3, 1), m(3, 2)];
        let eye = Vec3::new(
            -(t[0] * m(0, 0) + t[1] * m(0, 1) + t[2] * m(0, 2)),
            -(t[0] * m(1, 0) + t[1] * m(1, 1) + t[2] * m(1, 2)),
            -(t[0] * m(2, 0) + t[1] * m(2, 1) + t[2] * m(2, 2)),
        );
        (eye, Vec3::new(m(0, 2), m(1, 2), m(2, 2)))
    }

    /// CAMERA.md 11: the tube. The Sebastian free-surf snapshot is replayed
    /// through `ChaseCam::frame`, the code the live camera runs, with the
    /// inputs `engine_mode::rider_cam_inputs` builds from the record's rider
    /// and the session's wave. Scored on the tube records (`P+0x34 == 7`):
    /// the eye against the recorded view's eye and the look against its
    /// column 2. The tube inputs the session builds are checked against the
    /// record's own `wave2` first.
    #[test]
    fn replay_matches_the_recorded_tube_camera() {
        use ksps_formats::engine::{state, testdata};
        let require = testdata::require_data();
        let path = testdata::snap_dir().join("query_sebastian_1.snap");
        let Ok((header, records)) = ksps_formats::snapshot::open(&path) else {
            testdata::skip_with(require, "no query_sebastian_1 snapshot");
            return;
        };
        let Some((scale, rate)) = sebastian_columns() else {
            testdata::skip_with(require, "no BEACHDATA");
            return;
        };
        let root = testdata::game().unwrap_or_default().join("Game/Data");
        let Ok(session) = ksps_formats::engine::session::Session::with_seed(&root, "SEBASTIAN", 1)
        else {
            testdata::skip_with(require, "no game install");
            return;
        };
        let setup = session.setup();
        let flip = session.timeline().flip & 0xff != 0;
        let beach = CamBeach { right: true, scale, rate };
        let mut cam = ChaseCam::default();
        let (mut eye_err, mut look_err, mut input_err) = (Vec::new(), Vec::new(), 0.0f32);
        for rec in records {
            let frame = state::frame_from(&header, &rec).expect("rider record");
            let inp = crate::engine_mode::rider_cam_inputs(&frame.rider, Some((setup, flip)));
            let wave = frame.wave.clone();
            let (eye, look) = cam.frame(
                &inp,
                rec.dt,
                &beach,
                |p| crate::engine_mode::surface_height(setup, &wave, p),
                |t| t,
            );
            if inp.mode != 7 {
                continue;
            }
            let (Some(w2), Some(view)) = (rec.region(&header, "wave2"), rec.region(&header, "view")) else {
                continue;
            };
            let t = inp.tube.expect("a wave with WAVEDATA gives the tube inputs");
            for (ours, o) in [
                (t.xlo, 0x190),
                (t.xhi, 0x194),
                (t.s115, 0x68dc + 4 * 115),
                (t.s116, 0x68dc + 4 * 116),
                (t.s118, 0x68dc + 4 * 118),
                (t.s119, 0x68dc + 4 * 119),
                (t.s120, 0x68dc + 4 * 120),
            ] {
                input_err = input_err.max((ours - f32_at(w2, o)).abs());
            }
            let (rec_eye, rec_look) = view_eye_look(view);
            eye_err.push(eye.distance(rec_eye));
            let want = (inp.rider + cam.beach.look_offset() - eye).normalize();
            let _ = look;
            look_err.push(want.angle_between(rec_look).to_degrees());
        }
        let pct = |v: &[f32], q: f32| {
            let mut v = v.to_vec();
            v.sort_by(|a, b| a.total_cmp(b));
            v[((v.len() - 1) as f32 * q) as usize]
        };
        assert!(eye_err.len() > 20, "only {} tube records", eye_err.len());
        eprintln!(
            "tube replay: {} records, eye error p50 {:.4} p90 {:.4} max {:.4}; look vs recorded column 2 p50 {:.3} max {:.3} deg; tube inputs vs wave2 {:.2e}",
            eye_err.len(),
            pct(&eye_err, 0.5),
            pct(&eye_err, 0.9),
            pct(&eye_err, 1.0),
            pct(&look_err, 0.5),
            pct(&look_err, 1.0),
            input_err
        );
        assert!(input_err < 1e-6, "tube inputs differ from the record's wave2: {input_err}");
        assert!(pct(&eye_err, 1.0) < 1e-3, "eye max {}", pct(&eye_err, 1.0));
        assert!(pct(&look_err, 1.0) < 0.1, "look max {}", pct(&look_err, 1.0));
    }
}
