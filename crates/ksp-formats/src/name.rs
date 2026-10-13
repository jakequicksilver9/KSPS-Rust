//! The engine's 6-bit packed name encoding.
//!
//! One scheme covers the whole engine: ST2 index keys and ANMX skeleton node
//! names use the same packing and the same alphabet. The encoder is at
//! `0x58b630` in the shipped binary and the decoder at `0x58b710`, which reads
//! six bits at a time starting at bit 58 and stepping down by six, over four
//! 64-bit words.
//!
//! Each word holds up to ten characters at six bits each — character *k* at bit
//! `58 - 6k` — with the number of characters in that word in the low four bits.
//! That is 60 bits of payload plus a 4-bit count, exactly filling the word.
//! Four words give the 40-character limit the engine's file-open path enforces.
//!
//! Codes are 1-based: code `c` means `ALPHABET[c - 1]`, and code 0 is unused
//! padding. The alphabet is uppercase-only, so the encoding is lossless apart
//! from case and lookups are effectively case-insensitive.

use crate::{Error, Result};

/// The alphabet, lifted verbatim from the encoder.
pub const ALPHABET: &[u8; 63] =
    b"1234567890 _:\"'ABCDEFGHIJKLMNOPQRSTUVWXYZ()[]<>=+-*/%&|!#$?.,;\\";

/// Characters per 64-bit word: ten, at six bits each.
pub const CHARS_PER_WORD: usize = 10;

/// The longest name the encoding can hold: four words of ten characters.
pub const MAX_NAME: usize = 4 * CHARS_PER_WORD;

/// A packed name: four little-endian 64-bit words as stored on disk.
pub type Key = [u64; 4];

/// Decode a packed key into its name.
///
/// Decoding stops at the first word whose character count is zero, which is how
/// the engine terminates a short name.
pub fn unpack(key: &Key) -> Result<String> {
    let mut out = String::with_capacity(MAX_NAME);
    for &word in key {
        let count = (word & 0xF) as usize;
        if count == 0 {
            break;
        }
        for k in 0..count {
            let code = ((word >> (58 - 6 * k)) & 0x3F) as u8;
            let index = code.checked_sub(1).ok_or(Error::BadName { code })? as usize;
            let &ch = ALPHABET.get(index).ok_or(Error::BadName { code })?;
            out.push(ch as char);
        }
    }
    Ok(out)
}

/// Encode a name into a packed key. Inverse of [`unpack`], up to case.
///
/// The name is upper-cased first, since the alphabet has no lower case.
pub fn pack(name: &str) -> Result<Key> {
    let upper = name.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() > MAX_NAME {
        return Err(Error::Invariant {
            what: "packed name",
            detail: "longer than 40 characters",
        });
    }
    let mut key = [0u64; 4];
    for (w, chunk) in bytes.chunks(CHARS_PER_WORD).enumerate() {
        let mut word = 0u64;
        for (k, &ch) in chunk.iter().enumerate() {
            let index = ALPHABET
                .iter()
                .position(|&a| a == ch)
                .ok_or(Error::BadName { code: ch })?;
            word |= ((index + 1) as u64) << (58 - 6 * k);
        }
        key[w] = word | chunk.len() as u64;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_real_asset_names() {
        // Names recovered from the shipped ST2 indexes and ANMX node tables.
        for name in [
            "IGO_ICON_TRIANGLE.DDS",
            "KELLYSLATER.XBMESH",
            "LEGAL_TEXT_XBOX_FR.TXT",
            "L_CLAVICLE",
            "PELVIS",
            "KS_BRDBOT.IFL",
        ] {
            let key = pack(name).expect("packs");
            assert_eq!(unpack(&key).expect("unpacks"), name, "round trip {name}");
        }
    }

    #[test]
    fn uses_the_full_forty_characters() {
        let name = "A".repeat(MAX_NAME);
        assert_eq!(unpack(&pack(&name).unwrap()).unwrap(), name);
        assert!(pack(&"A".repeat(MAX_NAME + 1)).is_err());
    }

    #[test]
    fn lower_case_folds_to_upper() {
        assert_eq!(unpack(&pack("kelly").unwrap()).unwrap(), "KELLY");
    }

    #[test]
    fn rejects_a_character_outside_the_alphabet() {
        assert!(pack("tab\there").is_err());
    }

    #[test]
    fn stops_at_the_first_empty_word() {
        // A populated first word followed by junk that a correct decoder never
        // reaches, because word 1's character count is zero.
        let mut key = pack("MAIN").unwrap();
        key[1] = 0;
        key[2] = u64::MAX;
        assert_eq!(unpack(&key).unwrap(), "MAIN");
    }
}
