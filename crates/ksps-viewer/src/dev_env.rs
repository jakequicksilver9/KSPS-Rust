//! The `KSPS_*` developer switches, read once at startup.
//!
//! The viewer reads its environment here and nowhere else: [`init`] snapshots
//! it first thing in `main` and hands the game its switches
//! ([`ksps_game::dev_env::set`]); the game itself reads no environment. Reads
//! before `init` (tests) fill the table from the environment, so behaviour
//! is the same.
use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::OnceLock;

pub use ksps_game::dev_env::{DevFlags, LookTuning, flags};

static TABLE: OnceLock<HashMap<String, OsString>> = OnceLock::new();

fn table() -> &'static HashMap<String, OsString> {
    TABLE.get_or_init(|| std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v))).collect())
}

/// Snapshot the environment and set the game's switches from it. The
/// viewer's `main` calls this before anything else.
pub fn init() {
    table();
    ksps_game::dev_env::set(dev_flags(), look_tuning());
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

/// `name` is set to `1`.
fn one(name: &str) -> bool {
    var(name).is_ok_and(|v| v.trim() == "1")
}

/// The game's [`DevFlags`] from the environment.
pub fn dev_flags() -> DevFlags {
    DevFlags {
        no_mirror: one("KSPS_NO_MIRROR"),
        camlog: var_os("KSPS_CAMLOG").is_some(),
        camtrace: var_os("KSPS_CAMTRACE").map(|_| camtrace_line as fn(&str)),
        demo: var_os("KSPS_DEMO").is_some(),
        demo_start: var("KSPS_DEMO_START").ok(),
        no_section_clamp: one("KSPS_NO_SECTION_CLAMP"),
        orbit: var_os("KSPS_ORBIT").is_some(),
        no_overlay: one("KSPS_NO_OVERLAY"),
        wavelog: var_os("KSPS_WAVELOG").is_some(),
        hide_guide: one("KSPS_HIDE_GUIDE"),
        hide_touch: one("KSPS_HIDE_TOUCH"),
    }
}

/// The game's [`LookTuning`] from the environment.
pub fn look_tuning() -> LookTuning {
    LookTuning {
        rider_floor: var("KSPS_RIDER_FLOOR").ok(),
        water_deep: var("KSPS_WATER_DEEP").ok(),
        water_albedo: var("KSPS_WATER_ALBEDO").ok().and_then(|v| v.parse().ok()),
        no_cube: var_os("KSPS_NOCUBE").is_some(),
        frametime: var_os("KSPS_FRAMETIME").is_some(),
        ripple_fade: var("KSPS_RIPPLE_FADE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0),
    }
}

/// `KSPS_CAMTRACE=<file>`: one line of the chase camera's trace, appended to
/// the file (created at the first line).
fn camtrace_line(line: &str) {
    use std::io::Write;
    static OUT: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    let Some(path) = var_os("KSPS_CAMTRACE") else { return };
    let Ok(mut out) = OUT.lock() else { return };
    let file = out.get_or_insert_with(|| std::fs::File::create(&path).expect("KSPS_CAMTRACE file"));
    let _ = writeln!(file, "{line}");
}
