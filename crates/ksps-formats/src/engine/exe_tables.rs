//! The executable's tables the engine reads (the crash table, the trick
//! rows and lists).
//!
//! E1 stub: holds the whole executable image. A later task slims it to the
//! ranges the engine reads and adds a byte form; `from_exe` keeps its
//! signature.

use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct ExeTables {
    exe: Arc<[u8]>,
}

impl ExeTables {
    /// The tables of a PE image of the expected build; `None` for any other.
    pub fn from_exe(exe: &[u8]) -> Option<ExeTables> {
        let ok = super::limits::crash_table_from_exe(exe).is_some()
            || super::trick::is_expected_build(exe);
        ok.then(|| ExeTables { exe: exe.into() })
    }

    pub(crate) fn exe(&self) -> &[u8] {
        &self.exe
    }
}
