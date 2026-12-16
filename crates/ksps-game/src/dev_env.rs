//! The developer switches that steer game code, set once by the host.
//!
//! The game reads no environment. The native viewer reads its developer
//! variables at startup and hands them over with [`set`] before it builds the
//! app; a host that never calls it (the browser, a test) gets the defaults,
//! which are today's behaviour with every switch off.
use std::sync::OnceLock;

/// The developer switches that steer game code. Every one is off by default.
#[derive(Debug, Clone, Default)]
pub struct DevFlags {
    /// Do not flip the picture.
    pub no_mirror: bool,
    /// Log the chase camera twice a second.
    pub camlog: bool,
    /// Where the chase camera's per-frame trace goes: one CSV line a call,
    /// the header first ([`crate::chase_cam::trace`]). The host writes it.
    pub camtrace: Option<fn(&str)>,
    /// The demo starts playing.
    pub demo: bool,
    /// Where in the demo playback starts, in seconds (unparsed).
    pub demo_start: Option<String>,
    /// The old rider model's section clamp is off.
    pub no_section_clamp: bool,
    /// The camera starts orbiting, not chasing.
    pub orbit: bool,
    /// Hide the timeline text panel.
    pub no_overlay: bool,
    /// Log the wave phase and deepest fold twice a second.
    pub wavelog: bool,
    /// No controls guide and no hint (the drift guard).
    pub hide_guide: bool,
    /// No touch layer: no touch input, no on-screen buttons (the replay).
    pub hide_touch: bool,
}

impl DevFlags {
    /// The touch layer is not built: asked for, or the guide is hidden (the
    /// drift guard's runs, which set only that).
    pub fn touch_hidden(&self) -> bool {
        self.hide_touch || self.hide_guide
    }
}

/// Look-tuning switches (colours and effects tuned by eye).
#[derive(Debug, Clone)]
pub struct LookTuning {
    /// The rider's and the board's floor (`<rider>,<board>`).
    pub rider_floor: Option<String>,
    /// The deep water colour (`r,g,b`).
    pub water_deep: Option<String>,
    /// The water's albedo.
    pub water_albedo: Option<f32>,
    /// No sky cube.
    pub no_cube: bool,
    /// Log frame time.
    pub frametime: bool,
    /// The ripple fade's distance scale, 1 by default.
    pub ripple_fade: f32,
}

impl Default for LookTuning {
    fn default() -> LookTuning {
        LookTuning {
            rider_floor: None,
            water_deep: None,
            water_albedo: None,
            no_cube: false,
            frametime: false,
            ripple_fade: 1.0,
        }
    }
}

static FLAGS: OnceLock<DevFlags> = OnceLock::new();
static LOOK: OnceLock<LookTuning> = OnceLock::new();

/// Set the switches, before anything reads them. Returns false (and changes
/// nothing) if they were set or read already.
pub fn set(flags: DevFlags, look: LookTuning) -> bool {
    let a = FLAGS.set(flags).is_ok();
    let b = LOOK.set(look).is_ok();
    a && b
}

/// [`DevFlags`]: as set, else the defaults.
pub fn flags() -> &'static DevFlags {
    FLAGS.get_or_init(DevFlags::default)
}

/// [`LookTuning`]: as set, else the defaults.
pub fn look() -> &'static LookTuning {
    LOOK.get_or_init(LookTuning::default)
}
