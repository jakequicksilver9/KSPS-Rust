//! Readers for the asset formats of Kelly Slater's Pro Surfer (Aspyr/Beenox,
//! 2003), recovered from the shipped binary by static analysis.
//!
//! The engine's own containers are **memory images**: it reads a file whole and
//! then walks it converting embedded file-relative offsets into pointers in
//! place. Rather than imitate that, these readers borrow the bytes and resolve
//! offsets on access, which gives the same zero-copy behaviour without the
//! mutation. Every "offset" in this crate is therefore a byte offset from the
//! start of the file, exactly as it is on disk.
//!
//! One consequence of the original design needs care in every format: some
//! fields are *runtime slots* the engine overwrites after loading, so their
//! on-disk values are build-machine residue. Each reader documents those and
//! never exposes them as meaningful.
//!
//! The crate is deliberately dependency-free. It is the deterministic core
//! that will later be compared against the original game's behaviour, so it
//! must not depend on anything whose semantics we do not control.

#![forbid(unsafe_code)]
// Field reads are written out in full, including `+ 0x00`, so each one lines up
// with the offset tables in `docs/`. Collapsing them would save a few
// characters and make the readers materially harder to check against the
// format documentation.
#![allow(clippy::identity_op)]

pub mod anmx;
pub mod beachdata;
pub mod breakfile;
pub mod chunk;
pub mod engine;
pub mod install;
pub mod levelobj;
pub mod math;
pub mod name;
pub mod replay;
pub mod rider;
pub mod scene;
pub mod scoring;
pub mod snapshot;
pub mod spline;
pub mod state;
pub mod st2;
pub mod surferdata;
pub mod trickdata;
pub mod wave;
pub mod wavedata;
pub mod wavemode;
pub mod xbmesh;

use core::fmt;

/// Anything that can go wrong reading an asset.
///
/// Readers are strict by choice: a field whose value contradicts what the
/// engine itself requires is an error rather than something to paper over, so
/// a wrong assumption about a format surfaces immediately instead of becoming
/// subtly wrong geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file is shorter than a structure it claims to contain.
    Truncated {
        what: &'static str,
        offset: usize,
        need: usize,
        len: usize,
    },
    /// The leading magic bytes are not the expected ones.
    BadMagic { what: &'static str, found: [u8; 4] },
    /// A version field the engine checks exactly did not match.
    BadVersion {
        what: &'static str,
        found: u32,
        expected: u32,
    },
    /// A structural invariant that holds in every shipped file was violated.
    Invariant {
        what: &'static str,
        detail: &'static str,
    },
    /// A packed name contained a code outside the engine's alphabet.
    BadName { code: u8 },
    /// A text asset did not match the grammar.
    Grammar { detail: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated {
                what,
                offset,
                need,
                len,
            } => write!(
                f,
                "{what}: needs {need} bytes at offset {offset} but the file is {len} bytes"
            ),
            Error::BadMagic { what, found } => {
                write!(f, "{what}: unexpected magic {:02x?}", found)
            }
            Error::BadVersion {
                what,
                found,
                expected,
            } => write!(f, "{what}: version {found:#x}, expected {expected:#x}"),
            Error::Invariant { what, detail } => write!(f, "{what}: {detail}"),
            Error::BadName { code } => write!(f, "packed name contains code {code}"),
            Error::Grammar { detail } => write!(f, "{detail}"),
        }
    }
}

impl core::error::Error for Error {}

pub type Result<T> = core::result::Result<T, Error>;

/// Little-endian primitive reads that fail rather than panic.
///
/// Every multi-byte field in every one of these formats is little-endian; the
/// game shipped on x86 and the Xbox, both of which are.
pub(crate) trait Bytes {
    fn u8_at(&self, off: usize, what: &'static str) -> Result<u8>;
    fn u16_at(&self, off: usize, what: &'static str) -> Result<u16>;
    fn u32_at(&self, off: usize, what: &'static str) -> Result<u32>;
    fn u64_at(&self, off: usize, what: &'static str) -> Result<u64>;
    fn f32_at(&self, off: usize, what: &'static str) -> Result<f32>;
    fn slice_at(&self, off: usize, len: usize, what: &'static str) -> Result<&[u8]>;
}

impl Bytes for [u8] {
    fn u8_at(&self, off: usize, what: &'static str) -> Result<u8> {
        Ok(self.slice_at(off, 1, what)?[0])
    }

    fn u16_at(&self, off: usize, what: &'static str) -> Result<u16> {
        let b = self.slice_at(off, 2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32_at(&self, off: usize, what: &'static str) -> Result<u32> {
        let b = self.slice_at(off, 4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64_at(&self, off: usize, what: &'static str) -> Result<u64> {
        let b = self.slice_at(off, 8, what)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn f32_at(&self, off: usize, what: &'static str) -> Result<f32> {
        Ok(f32::from_bits(self.u32_at(off, what)?))
    }

    fn slice_at(&self, off: usize, len: usize, what: &'static str) -> Result<&[u8]> {
        self.get(
            off..off.checked_add(len).ok_or(Error::Truncated {
                what,
                offset: off,
                need: len,
                len: self.len(),
            })?,
        )
        .ok_or(Error::Truncated {
            what,
            offset: off,
            need: len,
            len: self.len(),
        })
    }
}
