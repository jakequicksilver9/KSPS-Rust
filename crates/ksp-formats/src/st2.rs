//! The ST2 "stash" container.
//!
//! Layout is four contiguous regions, with the index **last**:
//!
//! ```text
//! header (64) | stored | temp | index (entries x 64)
//! ```
//!
//! The header field names here are the developers' own: the loader at
//! `0x597c60` opens with a debug block that prints every field by name.
//!
//! Two things are easy to get wrong and both are enforced below. An entry's
//! payload lives in *either* the stored or the temp region, selected by a flag
//! bit — reading everything from `stored` validates perfectly for textures and
//! silently returns garbage for every script and text asset. And the field at
//! entry offset `0x2c` is a runtime pointer slot the loader zeroes, so its
//! on-disk value is build-machine residue and is not exposed.

use crate::{Bytes, Error, Result, name};

pub const HEADER_SIZE: usize = 64;
pub const ENTRY_SIZE: usize = 64;
pub const MAGIC: u16 = 0x5AFE;
pub const REVISION: u16 = 4;
pub const GUARD: u32 = 0xDEAD_F00D;

/// Which region holds an entry's payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Stored,
    Temp,
}

/// Entry flag bits, as read by the lookup at `0x599670`.
pub mod flags {
    /// Set means the payload is in `stored`; clear means `temp`.
    pub const STORED: u8 = 0x02;
    /// "Touched" — set by the engine at lookup time, never on disk.
    pub const TOUCHED: u8 = 0x04;
    /// The offset is absolute rather than region-relative. Unused on PC.
    pub const ABSOLUTE: u8 = 0x08;
}

/// The 64-byte header.
#[derive(Debug, Clone, Copy)]
pub struct Header {
    pub index_offset: u32,
    pub magic: u16,
    pub revision: u16,
    pub index_entries: u32,
    pub index_entry_size: u32,
    pub stored_offset: u32,
    pub stored_size: u32,
    pub aram_offset: u32,
    /// GameCube auxiliary RAM. Zero in every PC file.
    pub aram_size: u32,
    pub temp_offset: u32,
    pub temp_size: u32,
    /// Compression selector. **Zero in every shipped PC file**, which makes all
    /// three of the engine's compression paths dead code for us.
    pub flags: u32,
    pub index_csize: u32,
    pub stored_csize: u32,
    pub temp_csize: u32,
    pub guard0: u32,
    pub guard1: u32,
}

impl Header {
    /// Parse a header from its 64 bytes.
    ///
    /// Public so a caller can read the header and index alone, by seeking,
    /// without loading a whole stash: an index is a few tens of kilobytes
    /// where the file can be tens of megabytes.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let w = "ST2 header";
        Ok(Header {
            index_offset: data.u32_at(0x00, w)?,
            magic: data.u16_at(0x04, w)?,
            revision: data.u16_at(0x06, w)?,
            index_entries: data.u32_at(0x08, w)?,
            index_entry_size: data.u32_at(0x0C, w)?,
            stored_offset: data.u32_at(0x10, w)?,
            stored_size: data.u32_at(0x14, w)?,
            aram_offset: data.u32_at(0x18, w)?,
            aram_size: data.u32_at(0x1C, w)?,
            temp_offset: data.u32_at(0x20, w)?,
            temp_size: data.u32_at(0x24, w)?,
            flags: data.u32_at(0x28, w)?,
            index_csize: data.u32_at(0x2C, w)?,
            stored_csize: data.u32_at(0x30, w)?,
            temp_csize: data.u32_at(0x34, w)?,
            guard0: data.u32_at(0x38, w)?,
            guard1: data.u32_at(0x3C, w)?,
        })
    }
}

/// One 64-byte index record.
#[derive(Debug, Clone)]
pub struct Entry {
    pub index: usize,
    /// The packed asset path. Decode with [`Entry::name`].
    pub key: name::Key,
    /// Offset within the entry's region.
    pub offset: u32,
    pub size: u32,
    /// Asset class. 1 script/text, 3 mesh, 5 animation, 6 texture, 7 scene anim.
    pub kind: u8,
    pub flags: u8,
    /// Purpose not established; see docs/st2-format.md.
    pub unknown_2a: u16,
    /// A second copy of `size`; equal in all 12,761 shipped entries.
    pub size2: u32,
    /// A 12-byte lowercase fragment of the name, for the engine's own debug
    /// output. It matches the decoded name's tail for only 63% of entries, so
    /// it is a hint and never authoritative.
    pub name_hint: String,
}

impl Entry {
    /// Parse one entry from its 64 bytes.
    pub fn parse(index: usize, raw: &[u8]) -> Result<Self> {
        let w = "ST2 index entry";
        let key = [
            raw.u64_at(0x00, w)?,
            raw.u64_at(0x08, w)?,
            raw.u64_at(0x10, w)?,
            raw.u64_at(0x18, w)?,
        ];
        let hint = raw.slice_at(0x34, 12, w)?;
        let end = hint.iter().position(|&b| b == 0).unwrap_or(hint.len());
        Ok(Entry {
            index,
            key,
            offset: raw.u32_at(0x20, w)?,
            size: raw.u32_at(0x24, w)?,
            kind: raw.u8_at(0x28, w)?,
            flags: raw.u8_at(0x29, w)?,
            unknown_2a: raw.u16_at(0x2A, w)?,
            // 0x2c is the runtime pointer slot; deliberately not read.
            size2: raw.u32_at(0x30, w)?,
            name_hint: String::from_utf8_lossy(&hint[..end]).into_owned(),
        })
    }

    /// The asset's full path, decoded from the key. Uppercase.
    pub fn name(&self) -> Result<String> {
        name::unpack(&self.key)
    }

    /// Which region holds this entry's payload.
    pub fn region(&self) -> Region {
        if self.flags & flags::STORED != 0 {
            Region::Stored
        } else {
            Region::Temp
        }
    }

    /// Where this entry's payload starts in the file, and how long it is.
    ///
    /// Lets a caller seek straight to one asset instead of holding the whole
    /// stash in memory.
    pub fn payload_range(&self, header: &Header) -> (u64, usize) {
        let base = if self.flags & flags::ABSOLUTE != 0 {
            0
        } else {
            match self.region() {
                Region::Stored => header.stored_offset,
                Region::Temp => header.temp_offset,
            }
        };
        (u64::from(base) + u64::from(self.offset), self.size as usize)
    }

    /// A label for the asset class, inferred from the extensions that cluster
    /// under each value rather than from any symbol in the binary.
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            1 => "script/text",
            3 => "mesh",
            5 => "animation",
            6 => "texture",
            7 => "scene-anim",
            _ => "unknown",
        }
    }
}

/// An ST2 container borrowed from its bytes.
#[derive(Debug)]
pub struct Stash<'a> {
    data: &'a [u8],
    pub header: Header,
    pub entries: Vec<Entry>,
}

impl<'a> Stash<'a> {
    /// Parse a stash, checking the invariants the engine itself relies on.
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        let header = Header::parse(data)?;
        if header.magic != MAGIC {
            return Err(Error::BadMagic {
                what: "ST2",
                found: [
                    (header.magic & 0xFF) as u8,
                    (header.magic >> 8) as u8,
                    (header.revision & 0xFF) as u8,
                    (header.revision >> 8) as u8,
                ],
            });
        }
        if header.revision != u32::from(REVISION) as u16 {
            return Err(Error::BadVersion {
                what: "ST2",
                found: header.revision.into(),
                expected: REVISION.into(),
            });
        }
        if header.guard0 != GUARD || header.guard1 != GUARD {
            return Err(Error::Invariant {
                what: "ST2",
                detail: "guard words are not 0xDEADF00D",
            });
        }
        if header.index_entry_size as usize != ENTRY_SIZE {
            return Err(Error::Invariant {
                what: "ST2",
                detail: "index entry size is not 64",
            });
        }
        if header.stored_offset as usize != HEADER_SIZE {
            return Err(Error::Invariant {
                what: "ST2",
                detail: "stored region does not start at 64",
            });
        }
        let count = header.index_entries as usize;
        let index = data.slice_at(
            header.index_offset as usize,
            count * ENTRY_SIZE,
            "ST2 index",
        )?;
        let entries = (0..count)
            .map(|i| Entry::parse(i, &index[i * ENTRY_SIZE..(i + 1) * ENTRY_SIZE]))
            .collect::<Result<Vec<_>>>()?;
        Ok(Stash {
            data,
            header,
            entries,
        })
    }

    /// An entry's payload, read from whichever region owns it.
    pub fn payload(&self, entry: &Entry) -> Result<&'a [u8]> {
        let base = if entry.flags & flags::ABSOLUTE != 0 {
            0
        } else {
            match entry.region() {
                Region::Stored => self.header.stored_offset,
                Region::Temp => self.header.temp_offset,
            }
        };
        self.data.slice_at(
            base as usize + entry.offset as usize,
            entry.size as usize,
            "ST2 payload",
        )
    }

    /// Find an entry by asset path, case-insensitively.
    pub fn find(&self, path: &str) -> Option<&Entry> {
        let key = name::pack(path).ok()?;
        self.entries.iter().find(|e| e.key == key)
    }

    /// Every structural violation in this stash. Empty means fully conformant.
    pub fn problems(&self) -> Vec<String> {
        let h = &self.header;
        let mut bad = Vec::new();
        if h.index_offset as usize + self.entries.len() * ENTRY_SIZE != self.data.len() {
            bad.push("index does not end at EOF".to_string());
        }
        if h.stored_offset + h.stored_size != h.temp_offset {
            bad.push("temp region does not follow stored".to_string());
        }
        if h.temp_offset + h.temp_size != h.index_offset {
            bad.push("index does not follow temp".to_string());
        }
        if h.aram_size != 0 {
            bad.push(format!("aram_size {} is not 0", h.aram_size));
        }
        if h.flags != 0 {
            bad.push(format!("flags {:#x} is not 0 (compressed?)", h.flags));
        }
        for e in &self.entries {
            let limit = match e.region() {
                Region::Stored => h.stored_size,
                Region::Temp => h.temp_size,
            };
            if e.offset + e.size > limit {
                bad.push(format!("entry {} runs past its region", e.index));
            }
            if e.size != e.size2 {
                bad.push(format!("entry {} size != size2", e.index));
            }
            if e.name().is_err() {
                bad.push(format!("entry {} key does not decode", e.index));
            }
        }
        // Within a region, payloads must not overlap.
        for region in [Region::Stored, Region::Temp] {
            let mut spans: Vec<_> = self
                .entries
                .iter()
                .filter(|e| e.region() == region)
                .map(|e| (e.offset, e.size))
                .collect();
            spans.sort_unstable();
            let mut end = 0;
            for (off, size) in spans {
                if off < end {
                    bad.push(format!("overlapping payloads in {region:?} at {off}"));
                    break;
                }
                end = off + size;
            }
        }
        bad
    }
}
