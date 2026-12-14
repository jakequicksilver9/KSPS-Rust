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
