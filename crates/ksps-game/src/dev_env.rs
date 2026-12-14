//! The `KSPS_*` developer switches, read once at startup.
//!
//! Game code reads them through here and never touches `std::env`: the viewer
//! calls [`init`] first thing, and a build with no process environment (the web
//! one) leaves the table empty, which is every switch off. Reads before `init`
//! (tests) fill the table from the environment, so behaviour is the same.
use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::OnceLock;

static TABLE: OnceLock<HashMap<String, OsString>> = OnceLock::new();

fn table() -> &'static HashMap<String, OsString> {
    TABLE.get_or_init(|| std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v))).collect())
}

/// Snapshot the environment. The viewer's `main` calls this before anything else.
pub fn init() {
    table();
}

/// `std::env::var_os`.
pub fn var_os(name: &str) -> Option<OsString> {
    table().get(name).cloned()
}

/// `std::env::var`.
pub fn var(name: &str) -> Result<String, std::env::VarError> {
    match table().get(name) {
        None => Err(std::env::VarError::NotPresent),
        Some(v) => v.clone().into_string().map_err(std::env::VarError::NotUnicode),
    }
}

/// The developer switches that steer game code, parsed once. Game code reads
/// these, not the raw table; a build with no environment has every one off.
#[derive(Debug, Clone, Default)]
pub struct DevFlags {
    /// `KSPS_NO_MIRROR=1`: do not flip the picture.
    pub no_mirror: bool,
    /// `KSPS_CAMLOG`: log the chase camera twice a second.
    pub camlog: bool,
    /// `KSPS_CAMTRACE=<file>`: one CSV row per frame.
    pub camtrace: Option<OsString>,
    /// `KSPS_FRAME_LOG=<file>`: per-frame times.
    pub frame_log: Option<OsString>,
    /// `KSPS_DEMO`: the demo starts playing.
    pub demo: bool,
    /// `KSPS_DEMO_START=<seconds>`.
    pub demo_start: Option<String>,
    /// `KSPS_NO_SECTION_CLAMP=1`.
    pub no_section_clamp: bool,
    /// `KSPS_ORBIT` (any value): the camera starts orbiting, not chasing.
    pub orbit: bool,
    /// `KSPS_NO_OVERLAY=1`: hide the timeline text panel.
    pub no_overlay: bool,
    /// `KSPS_WAVELOG`: log the wave phase and deepest fold twice a second.
    pub wavelog: bool,
}

impl DevFlags {
    pub fn from_env() -> DevFlags {
        let one = |n: &str| var(n).is_ok_and(|v| v.trim() == "1");
        DevFlags {
            no_mirror: one("KSPS_NO_MIRROR"),
            camlog: var_os("KSPS_CAMLOG").is_some(),
            camtrace: var_os("KSPS_CAMTRACE"),
            frame_log: var_os("KSPS_FRAME_LOG"),
            demo: var_os("KSPS_DEMO").is_some(),
            demo_start: var("KSPS_DEMO_START").ok(),
            no_section_clamp: one("KSPS_NO_SECTION_CLAMP"),
            orbit: var_os("KSPS_ORBIT").is_some(),
            no_overlay: one("KSPS_NO_OVERLAY"),
            wavelog: var_os("KSPS_WAVELOG").is_some(),
        }
    }
}

/// [`DevFlags`], read once.
pub fn flags() -> &'static DevFlags {
    static F: OnceLock<DevFlags> = OnceLock::new();
    F.get_or_init(DevFlags::from_env)
}

/// Look-tuning switches (colours and effects tuned by eye), parsed once.
#[derive(Debug, Clone, Default)]
pub struct LookTuning {
    /// `KSPS_RIDER_FLOOR=<rider>,<board>`.
    pub rider_floor: Option<String>,
    /// `KSPS_WATER_DEEP="r,g,b"`.
    pub water_deep: Option<String>,
    /// `KSPS_WATER_ALBEDO`.
    pub water_albedo: Option<f32>,
    /// `KSPS_NOCUBE`: no sky cube.
    pub no_cube: bool,
    /// `KSPS_FRAMETIME`: log frame time.
    pub frametime: bool,
    /// `KSPS_RIPPLE_FADE`, default 1.
    pub ripple_fade: f32,
}

impl LookTuning {
    pub fn from_env() -> LookTuning {
        LookTuning {
            rider_floor: var("KSPS_RIDER_FLOOR").ok(),
            water_deep: var("KSPS_WATER_DEEP").ok(),
            water_albedo: var("KSPS_WATER_ALBEDO").ok().and_then(|v| v.parse().ok()),
            no_cube: var_os("KSPS_NOCUBE").is_some(),
            frametime: var_os("KSPS_FRAMETIME").is_some(),
            ripple_fade: var("KSPS_RIPPLE_FADE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0),
        }
    }
}

/// [`LookTuning`], read once.
pub fn look() -> &'static LookTuning {
    static L: OnceLock<LookTuning> = OnceLock::new();
    L.get_or_init(LookTuning::from_env)
}
