//! Snapshot files written by the `tools/compare` recorder: one record per
//! frame of the real game (inputs plus raw rider memory regions). The layout
//! is documented in `tools/compare/SNAPSHOT.md`.
//!
//! The header is JSON. This crate has no dependencies, so a minimal reader
//! handles exactly the fields the recorder writes; unknown fields are skipped.

use core::fmt;
use std::path::Path;

/// `pe_timestamp` of the game build the regions were located in.
pub const EXPECTED_PE_TIMESTAMP: u32 = 0x3f40_da1b;

/// No rider this frame: the record carries no region bytes.
pub const NO_RIDER: u32 = 1;
/// A replay is playing.
pub const DEMO: u32 = 2;
pub const PAUSED: u32 = 4;
/// The recorder wrote to game memory since the previous record.
pub const WRITTEN: u32 = 8;

const MAGIC: &[u8; 8] = b"KSPSNAP1";
const FIXED_LEN: usize = 28;

#[derive(Debug)]
pub enum SnapshotError {
    Io(std::io::Error),
    /// The file does not start with `KSPSNAP1`.
    Magic,
    /// The file ends inside the header.
    Truncated,
    /// The header is not the JSON this format defines.
    Header(String),
    /// Recorded from a different game build.
    Build { found: u32 },
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SnapshotError::Io(e) => write!(f, "snapshot: {e}"),
            SnapshotError::Magic => write!(f, "snapshot: bad magic"),
            SnapshotError::Truncated => write!(f, "snapshot: truncated header"),
            SnapshotError::Header(d) => write!(f, "snapshot header: {d}"),
            SnapshotError::Build { found } => write!(
                f,
                "snapshot: pe_timestamp {found:#x}, expected {EXPECTED_PE_TIMESTAMP:#x}"
            ),
        }
    }
}

impl core::error::Error for SnapshotError {}

#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub name: String,
    pub size: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub pe_timestamp: u32,
    pub beach: String,
    pub fixed_step: bool,
    pub regions: Vec<Region>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub frame: u32,
    pub clock: f32,
    pub dt: f32,
    pub flags: u32,
    pub stick_x: f32,
    pub stick_y: f32,
    pub buttons: u32,
    /// One entry per header region, in order; empty for a `NO_RIDER` record.
    pub regions: Vec<Vec<u8>>,
}

impl Record {
    /// The bytes of the named region, or `None` if absent or the record has no rider.
    pub fn region(&self, header: &Header, name: &str) -> Option<&[u8]> {
        let i = header.regions.iter().position(|r| r.name == name)?;
        self.regions.get(i).map(Vec::as_slice)
    }
}

/// Open a snapshot. A trailing partial record is ignored.
pub fn open(path: &Path) -> Result<(Header, impl Iterator<Item = Record>), SnapshotError> {
    let data = std::fs::read(path).map_err(SnapshotError::Io)?;
    if data.len() < 8 || &data[..8] != MAGIC {
        return Err(SnapshotError::Magic);
    }
    let hlen = data
        .get(8..12)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or(SnapshotError::Truncated)?;
    let end = 12usize.checked_add(hlen).ok_or(SnapshotError::Truncated)?;
    let text = data.get(12..end).ok_or(SnapshotError::Truncated)?;
    let text = core::str::from_utf8(text).map_err(|_| SnapshotError::Header("not UTF-8".into()))?;
    let header = parse_header(text).map_err(SnapshotError::Header)?;
    if header.pe_timestamp != EXPECTED_PE_TIMESTAMP {
        return Err(SnapshotError::Build {
            found: header.pe_timestamp,
        });
    }
    let sizes = header.regions.iter().map(|r| r.size).collect();
    Ok((
        header,
        Records {
            data,
            pos: end,
            sizes,
        },
    ))
}

struct Records {
    data: Vec<u8>,
    pos: usize,
    sizes: Vec<usize>,
}

impl Iterator for Records {
    type Item = Record;

    fn next(&mut self) -> Option<Record> {
        let d = &self.data;
        let fixed = d.get(self.pos..self.pos + FIXED_LEN)?;
        let u = |o: usize| u32::from_le_bytes([fixed[o], fixed[o + 1], fixed[o + 2], fixed[o + 3]]);
        let f = |o: usize| f32::from_bits(u(o));
        let flags = u(12);
        let mut p = self.pos + FIXED_LEN;
        let mut regions = Vec::new();
        if flags & NO_RIDER == 0 {
            for &size in &self.sizes {
                regions.push(d.get(p..p.checked_add(size)?)?.to_vec());
                p += size;
            }
        }
        self.pos = p;
        Some(Record {
            frame: u(0),
            clock: f(4),
            dt: f(8),
            flags,
            stick_x: f(16),
            stick_y: f(20),
            buttons: u(24),
            regions,
        })
    }
}

// ---- minimal JSON reader ------------------------------------------------

#[derive(Debug)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while matches!(self.s.get(self.i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", c as char, self.i))
        }
    }

    fn lit(&mut self, word: &str, v: Json) -> Result<Json, String> {
        if self.s[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(v)
        } else {
            Err(format!("bad literal at byte {}", self.i))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.ws();
        match self.s.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                let mut out = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(out));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.eat(b':')?;
                    out.push((k, self.value()?));
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Json::Obj(out));
                        }
                        _ => return Err(format!("expected ',' or '}}' at byte {}", self.i)),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut out = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Json::Arr(out));
                }
                loop {
                    out.push(self.value()?);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Json::Arr(out));
                        }
                        _ => return Err(format!("expected ',' or ']' at byte {}", self.i)),
                    }
                }
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => self.lit("true", Json::Bool(true)),
            Some(b'f') => self.lit("false", Json::Bool(false)),
            Some(b'n') => self.lit("null", Json::Null),
            Some(_) => {
                let start = self.i;
                while matches!(
                    self.s.get(self.i),
                    Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                ) {
                    self.i += 1;
                }
                core::str::from_utf8(&self.s[start..self.i])
                    .ok()
                    .and_then(|t| t.parse().ok())
                    .map(Json::Num)
                    .ok_or_else(|| format!("bad value at byte {start}"))
            }
            None => Err("unexpected end".into()),
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let t = self
            .s
            .get(self.i..self.i + 4)
            .and_then(|b| core::str::from_utf8(b).ok())
            .and_then(|t| u32::from_str_radix(t, 16).ok())
            .ok_or_else(|| format!("bad \\u escape at byte {}", self.i))?;
        self.i += 4;
        Ok(t)
    }

    fn string(&mut self) -> Result<String, String> {
        self.eat(b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.s.get(self.i).ok_or("unterminated string")?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|_| "string not UTF-8".into()),
                b'\\' => {
                    let e = *self.s.get(self.i).ok_or("unterminated escape")?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut cp = self.hex4()?;
                            if (0xd800..0xdc00).contains(&cp)
                                && self.s.get(self.i..self.i + 2) == Some(b"\\u")
                            {
                                self.i += 2;
                                let lo = self.hex4()?;
                                cp = 0x10000 + ((cp - 0xd800) << 10) + lo.wrapping_sub(0xdc00);
                            }
                            char::from_u32(cp).unwrap_or('\u{fffd}')
                        }
                        _ => return Err(format!("bad escape at byte {}", self.i)),
                    };
                    let mut buf = [0u8; 4];
                    out.extend(ch.encode_utf8(&mut buf).as_bytes());
                }
                _ => out.push(c),
            }
        }
    }
}

fn field<'a>(obj: &'a [(String, Json)], name: &str) -> Result<&'a Json, String> {
    obj.iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
        .ok_or_else(|| format!("missing field '{name}'"))
}

fn uint(v: &Json, what: &str) -> Result<u64, String> {
    match v {
        Json::Num(n) if *n >= 0.0 && n.fract() == 0.0 && *n <= u32::MAX as f64 => Ok(*n as u64),
        _ => Err(format!("'{what}' is not a non-negative 32-bit integer")),
    }
}

fn parse_header(text: &str) -> Result<Header, String> {
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
    };
    let Json::Obj(obj) = p.value()? else {
        return Err("header is not an object".into());
    };
    let pe_timestamp = uint(field(&obj, "pe_timestamp")?, "pe_timestamp")? as u32;
    let Json::Str(beach) = field(&obj, "beach")? else {
        return Err("'beach' is not a string".into());
    };
    let Json::Bool(fixed_step) = *field(&obj, "fixed_step")? else {
        return Err("'fixed_step' is not a bool".into());
    };
    let Json::Arr(list) = field(&obj, "regions")? else {
        return Err("'regions' is not an array".into());
    };
    let mut regions = Vec::new();
    for r in list {
        let Json::Obj(o) = r else {
            return Err("region is not an object".into());
        };
        let Json::Str(name) = field(o, "name")? else {
            return Err("region 'name' is not a string".into());
        };
        regions.push(Region {
            name: name.clone(),
            size: uint(field(o, "size")?, "size")? as usize,
        });
    }
    Ok(Header {
        pe_timestamp,
        beach: beach.clone(),
        fixed_step,
        regions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_json(ts: u32) -> String {
        format!(
            "{{\"pe_timestamp\": {ts}, \"beach\": \"T\", \"fixed_step\": true, \"regions\": [{{\"name\": \"a\", \"size\": 4}}, {{\"name\": \"b\", \"size\": 2}}], \"notes\": \"\"}}"
        )
    }

    fn file(magic: &[u8; 8], ts: u32, tail: &[u8]) -> Vec<u8> {
        let h = header_json(ts);
        let mut v = magic.to_vec();
        v.extend((h.len() as u32).to_le_bytes());
        v.extend(h.as_bytes());
        v.extend(tail);
        v
    }

    fn record(frame: u32, flags: u32, regions: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(frame.to_le_bytes());
        v.extend(1.5f32.to_le_bytes());
        v.extend(0.25f32.to_le_bytes());
        v.extend(flags.to_le_bytes());
        v.extend((-0.5f32).to_le_bytes());
        v.extend(1.0f32.to_le_bytes());
        v.extend(7u32.to_le_bytes());
        v.extend(regions);
        v
    }

    fn open_bytes(bytes: &[u8]) -> Result<(Header, Vec<Record>), SnapshotError> {
        let dir = std::env::temp_dir().join(format!(
            "ksps-snap-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.snap");
        std::fs::write(&p, bytes).unwrap();
        let r = open(&p).map(|(h, it)| (h, it.collect()));
        std::fs::remove_dir_all(&dir).ok();
        r
    }

    #[test]
    fn roundtrip_matches_python_layout() {
        let mut tail = record(0, WRITTEN, b"AAAABB");
        tail.extend(record(1, 0, b"CCCCDD"));
        let (h, recs) = open_bytes(&file(b"KSPSNAP1", EXPECTED_PE_TIMESTAMP, &tail)).unwrap();
        assert_eq!(h.pe_timestamp, EXPECTED_PE_TIMESTAMP);
        assert_eq!(h.beach, "T");
        assert!(h.fixed_step);
        assert_eq!(h.regions.len(), 2);
        assert_eq!((h.regions[0].name.as_str(), h.regions[0].size), ("a", 4));
        assert_eq!(recs.len(), 2);
        let r = &recs[1];
        assert_eq!((r.frame, r.clock, r.dt, r.flags), (1, 1.5, 0.25, 0));
        assert_eq!((r.stick_x, r.stick_y, r.buttons), (-0.5, 1.0, 7));
        assert_eq!(r.region(&h, "a"), Some(&b"CCCC"[..]));
        assert_eq!(r.region(&h, "b"), Some(&b"DD"[..]));
        assert_eq!(r.region(&h, "zz"), None);
    }

    #[test]
    fn no_rider_record_has_no_regions() {
        let mut tail = record(0, NO_RIDER, b"");
        tail.extend(record(1, DEMO | PAUSED, b"AAAABB"));
        let (h, recs) = open_bytes(&file(b"KSPSNAP1", EXPECTED_PE_TIMESTAMP, &tail)).unwrap();
        assert_eq!(recs.len(), 2);
        assert!(recs[0].regions.is_empty());
        assert_eq!(recs[0].region(&h, "a"), None);
        assert_eq!(recs[1].region(&h, "a"), Some(&b"AAAA"[..]));
    }

    #[test]
    fn truncated_tail_is_ignored() {
        let mut tail = record(0, 0, b"AAAABB");
        tail.extend(record(1, 0, b"CCCCDD"));
        tail.truncate(tail.len() - 3);
        let (_, recs) = open_bytes(&file(b"KSPSNAP1", EXPECTED_PE_TIMESTAMP, &tail)).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].frame, 0);
    }

    #[test]
    fn rejects_wrong_magic_and_build() {
        let e = open_bytes(&file(b"KSPSNAP2", EXPECTED_PE_TIMESTAMP, b"")).unwrap_err();
        assert!(matches!(e, SnapshotError::Magic));
        let e = open_bytes(&file(b"KSPSNAP1", 0x1234, b"")).unwrap_err();
        assert!(matches!(e, SnapshotError::Build { found: 0x1234 }));
    }
}
