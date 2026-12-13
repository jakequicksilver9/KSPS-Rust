//! The executable's tables the engine reads: the crash table, the trick
//! rows and the trick lists, and nothing else of the image.
//!
//! The byte form is a versioned list of tagged sections, so later work can
//! add sections (and an older reader keeps unknown ones):
//!
//! ```text
//! "KXT1"  u32 version (1)  u32 section count
//! per section: [u8; 4] tag, u32 length, length bytes   (all little-endian)
//! ```
//!
//! Sections in version 1: `CRSH` (the crash table, `CRASH_CODES * 0x4c`
//! bytes), `TROW` (each trick row's first `ROW_USED` bytes, `ROWS` rows) and
//! `TLST` (the trick lists, `LIST_BYTES` each, as many as the image has). A
//! section the image lacks is empty.

use std::collections::BTreeMap;

use super::limits::{CRASH_CODES, CRASH_TABLE_VA};
use super::trick::{LIST_BYTES, LISTS_MAX, LIST_TABLE, ROW_TABLE, ROW_USED, exe_bytes};

const MAGIC: &[u8; 4] = b"KXT1";
const VERSION: u32 = 1;
const CRASH_LEN: usize = CRASH_CODES * 0x4c;
const TAG_CRASH: [u8; 4] = *b"CRSH";
const TAG_ROWS: [u8; 4] = *b"TROW";
const TAG_LISTS: [u8; 4] = *b"TLST";

/// The file name of the byte form in a pack.
pub const PACK_NAME: &str = "shared/TABLES.KXT";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExeTables {
    crash: Vec<u8>,
    rows: Vec<u8>,
    lists: Vec<u8>,
    /// Sections this reader does not know, kept so they survive a round trip.
    extra: BTreeMap<[u8; 4], Vec<u8>>,
}

impl ExeTables {
    /// The tables of a PE image of the expected build; `None` for any other.
    pub fn from_exe(exe: &[u8]) -> Option<ExeTables> {
        let crash = exe_bytes(exe, CRASH_TABLE_VA, CRASH_LEN).map(<[u8]>::to_vec);
        let (row0, stride, nrows) = ROW_TABLE;
        let mut rows = Vec::new();
        for r in 0..nrows {
            match exe_bytes(exe, row0 + r as u32 * stride, ROW_USED) {
                Some(b) => rows.extend_from_slice(b),
                None => {
                    rows.clear();
                    break;
                }
            }
        }
        let (list0, lstride) = LIST_TABLE;
        let mut lists = Vec::new();
        for s in 0..LISTS_MAX {
            let Some(b) = exe_bytes(exe, list0 + s as u32 * lstride, LIST_BYTES) else {
                break;
            };
            lists.extend_from_slice(b);
        }
        // Both tables must be there: an image with only one of them is not
        // the build, and the next executable is tried instead.
        if crash.is_none() || rows.is_empty() {
            return None;
        }
        Some(ExeTables {
            crash: crash.unwrap_or_default(),
            rows,
            lists,
            extra: BTreeMap::new(),
        })
    }

    /// The crash table's bytes, if the image had it.
    pub(crate) fn crash_bytes(&self) -> Option<&[u8]> {
        (!self.crash.is_empty()).then_some(&self.crash[..])
    }

    /// Trick row `r`'s first `ROW_USED` bytes.
    pub(crate) fn trick_row(&self, r: usize) -> Option<&[u8]> {
        self.rows.get(r * ROW_USED..(r + 1) * ROW_USED)
    }

    /// Trick list `s`.
    pub(crate) fn trick_list(&self, s: usize) -> Option<&[u8]> {
        self.lists.get(s * LIST_BYTES..(s + 1) * LIST_BYTES)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut secs: Vec<([u8; 4], &[u8])> = vec![
            (TAG_CRASH, &self.crash),
            (TAG_ROWS, &self.rows),
            (TAG_LISTS, &self.lists),
        ];
        secs.extend(self.extra.iter().map(|(t, d)| (*t, &d[..])));
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(secs.len() as u32).to_le_bytes());
        for (tag, data) in secs {
            out.extend_from_slice(&tag);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    /// `None` for a wrong magic or version, a truncated or malformed
    /// section, or a known section of a wrong size (the crash and trick-row
    /// sections must be there in full: `from_exe` never writes them empty).
    pub fn from_bytes(b: &[u8]) -> Option<ExeTables> {
        let u32_at = |o: usize| {
            b.get(o..o.checked_add(4)?)
                .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        };
        if b.get(0..4)? != MAGIC || u32_at(4)? != VERSION {
            return None;
        }
        let n = u32_at(8)? as usize;
        let mut at: usize = 12;
        let mut t = ExeTables::default();
        for _ in 0..n {
            let tag: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
            let len = u32_at(at + 4)? as usize;
            let end = at.checked_add(8)?.checked_add(len)?;
            let data = b.get(at + 8..end)?.to_vec();
            at = end;
            match tag {
                TAG_CRASH if len == CRASH_LEN => t.crash = data,
                TAG_ROWS if len == ROW_TABLE.2 * ROW_USED => t.rows = data,
                TAG_LISTS if len % LIST_BYTES == 0 && len <= LISTS_MAX * LIST_BYTES => {
                    t.lists = data
                }
                TAG_CRASH | TAG_ROWS | TAG_LISTS => return None,
                _ => {
                    t.extra.insert(tag, data);
                }
            }
        }
        (at == b.len()).then_some(t)
    }
}

#[cfg(test)]
mod tests;
