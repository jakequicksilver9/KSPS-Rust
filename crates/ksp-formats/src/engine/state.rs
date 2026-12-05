//! State types for the rider core, read from snapshot records by the names in
//! the embedded field map.

use std::sync::OnceLock;

use crate::snapshot::{Header, Record, NO_RIDER};

/// The field map, a copy of `tools/compare/field_map.json`.
pub const FIELD_MAP_JSON: &str = include_str!("field_map.json");

#[derive(Debug, Clone, PartialEq)]
pub struct RiderState {
    pub pos: [f32; 3],
    pub rot: [[f32; 3]; 3],
    pub momentum: [f32; 3],
    pub mass: f32,
    pub state: u32,
    pub airborne: bool,
    pub body_pos: [f32; 3],
    pub velocity: [f32; 3],
    pub step_h: f32,
    pub raw_player: Vec<u8>,
    pub raw_body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaveQuery {
    pub zone: u32,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaveGlobals {
    pub clock: f32,
    pub phase: f32,
    pub rate: f32,
    pub stage: u32,
    pub break_right: bool,
    pub raw: Vec<u8>,
    /// The `wave2` region (SNAPSHOT.md): the tables and globals the surface
    /// query reads beyond the 13 `wave` words. `None` for files recorded
    /// before the region existed.
    pub extra: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inputs {
    pub stick_x: f32,
    pub stick_y: f32,
    pub buttons: u32,
}

/// One record's worth of state. `inputs`, `h` and `dt` are those of the step
/// that produced this record (the one from the previous record to this one),
/// not of the step that leaves it: the real game's step from record N to N+1
/// is driven by the inputs and `h` recorded in N+1.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub rider: RiderState,
    pub query: WaveQuery,
    pub wave: WaveGlobals,
    pub inputs: Inputs,
    pub dt: f32,
    pub h: f32,
    pub frame: u32,
    pub flags: u32,
    /// The `timers` region (SNAPSHOT.md, TAKEOFF.md): the rider node's and the
    /// board object's animation track 0, whose time gates the stand-up, the
    /// respawn and the other clip-timed exits. `None` for files recorded
    /// before the region existed.
    pub timers: Option<Vec<u8>>,
}

/// One entry of the field map: where a named word lives.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub region: String,
    pub offset: usize,
    pub ty: String,
    pub name: String,
}

/// A minimal parser for the field map: an array of flat objects whose values
/// are strings or non-negative integers (the crate has no dependencies).
fn parse_map(text: &str) -> Vec<Field> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let mut cur: Option<[Option<String>; 4]> = None;
    let mut key = String::new();
    let mut expect_key = true;
    while i < b.len() {
        match b[i] {
            b'{' => {
                cur = Some([None, None, None, None]);
                expect_key = true;
                i += 1;
            }
            b'}' => {
                if let Some([Some(r), Some(o), Some(t), Some(n)]) = cur.take() {
                    out.push(Field {
                        region: r,
                        offset: o.parse().unwrap_or(0),
                        ty: t,
                        name: n,
                    });
                }
                i += 1;
            }
            b'"' => {
                i += 1;
                let mut s = String::new();
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                        match b.get(i) {
                            Some(b'n') => s.push('\n'),
                            Some(b't') => s.push('\t'),
                            Some(b'u') => {
                                let h = text.get(i + 1..i + 5).unwrap_or("0");
                                s.push(
                                    u32::from_str_radix(h, 16)
                                        .ok()
                                        .and_then(char::from_u32)
                                        .unwrap_or('?'),
                                );
                                i += 4;
                            }
                            Some(&c) => s.push(c as char),
                            None => {}
                        }
                        i += 1;
                    } else {
                        let ch = text[i..].chars().next().unwrap();
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
                i += 1;
                if let Some(c) = cur.as_mut() {
                    if expect_key {
                        key = s;
                    } else {
                        set_field(c, &key, s);
                    }
                }
            }
            b':' => {
                expect_key = false;
                i += 1;
            }
            b',' => {
                expect_key = true;
                i += 1;
            }
            b'0'..=b'9' => {
                let st = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if let Some(c) = cur.as_mut() {
                    set_field(c, &key, text[st..i].to_string());
                }
            }
            _ => i += 1,
        }
    }
    out
}

fn set_field(c: &mut [Option<String>; 4], key: &str, v: String) {
    match key {
        "region" => c[0] = Some(v),
        "offset" => c[1] = Some(v),
        "type" => c[2] = Some(v),
        "name" => c[3] = Some(v),
        _ => {}
    }
}

fn field_map() -> &'static [Field] {
    static MAP: OnceLock<Vec<Field>> = OnceLock::new();
    MAP.get_or_init(|| parse_map(FIELD_MAP_JSON))
}

/// Look a field up by name (first entry of that name).
pub fn field(name: &str) -> Option<&'static Field> {
    field_map().iter().find(|f| f.name == name)
}

fn off(name: &str) -> usize {
    field(name)
        .unwrap_or_else(|| panic!("field map has no entry {name}"))
        .offset
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4)
        .map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn vec3_at(b: &[u8], o: usize) -> [f32; 3] {
    [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)]
}

fn mat3_at(b: &[u8], o: usize) -> [[f32; 3]; 3] {
    [vec3_at(b, o), vec3_at(b, o + 16), vec3_at(b, o + 32)]
}

// The `wave` region: 13 four-byte globals (SNAPSHOT.md order). They are not in
// the field map, so the indices live here.
const W_CLOCK: usize = 0;
const W_PHASE: usize = 3;
const W_RATE: usize = 5;
const W_STAGE: usize = 9;
const W_BREAK: usize = 12;

/// Build the frame for one record; `None` for a record with no rider.
pub fn frame_from(header: &Header, record: &Record) -> Option<Frame> {
    if record.flags & NO_RIDER != 0 {
        return None;
    }
    let player = record.region(header, "player")?;
    let node = record.region(header, "node")?;
    let body = record.region(header, "body")?;
    let wave = record.region(header, "wave")?;

    let rider = RiderState {
        pos: vec3_at(node, off("node_position")),
        rot: mat3_at(node, off("node_orientation")),
        momentum: vec3_at(body, off("momentum")),
        mass: f32_at(body, off("mass")),
        state: u32_at(player, off("state")),
        airborne: player.get(off("airborne")).is_some_and(|&v| v != 0),
        body_pos: vec3_at(body, off("position")),
        velocity: vec3_at(body, off("velocity")),
        step_h: f32_at(body, off("step")),
        raw_player: player.to_vec(),
        raw_body: body.to_vec(),
    };

    // The wave-query output block: from `zone` through the end of
    // `surface_point` (the last query-output entry), `zone_prev` between.
    let q0 = off("zone");
    let q1 = off("surface_point") + 12;
    let query = WaveQuery {
        zone: u32_at(player, q0),
        raw: player.get(q0..q1).map(<[u8]>::to_vec).unwrap_or_default(),
    };

    let w = |i: usize| u32_at(wave, 4 * i);
    let wave = WaveGlobals {
        clock: f32::from_bits(w(W_CLOCK)),
        phase: f32::from_bits(w(W_PHASE)),
        rate: f32::from_bits(w(W_RATE)),
        stage: w(W_STAGE),
        break_right: w(W_BREAK) == 1,
        raw: wave.to_vec(),
        extra: record.region(header, "wave2").map(<[u8]>::to_vec),
    };

    Some(Frame {
        h: rider.step_h,
        rider,
        query,
        wave,
        inputs: Inputs {
            stick_x: record.stick_x,
            stick_y: record.stick_y,
            buttons: record.buttons,
        },
        dt: record.dt,
        frame: record.frame,
        flags: record.flags,
        timers: record.region(header, "timers").map(<[u8]>::to_vec),
    })
}

impl RiderState {
    /// A named f32 word of the `player` or `body` region, by field-map name.
    /// `None` for an unknown name, a non-f32 entry or another region.
    pub fn get_f32(&self, name: &str) -> Option<f32> {
        let f = field(name)?;
        if f.ty != "f32" {
            return None;
        }
        let raw = match f.region.as_str() {
            "player" => &self.raw_player,
            "body" => &self.raw_body,
            _ => return None,
        };
        raw.get(f.offset..f.offset + 4)?;
        Some(f32_at(raw, f.offset))
    }

    /// A named vec3 of the `player` or `body` region, by field-map name.
    /// `None` for an unknown name, a non-vec3 entry or another region.
    pub fn get_vec3(&self, name: &str) -> Option<[f32; 3]> {
        let f = field(name)?;
        if f.ty != "vec3" {
            return None;
        }
        let raw = match f.region.as_str() {
            "player" => &self.raw_player,
            "body" => &self.raw_body,
            _ => return None,
        };
        raw.get(f.offset..f.offset + 12)?;
        Some(vec3_at(raw, f.offset))
    }

    /// Momentum magnitude over mass (0 for a non-positive mass).
    pub fn speed(&self) -> f32 {
        if self.mass <= 0.0 {
            return 0.0;
        }
        let m = self.momentum;
        (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt() / self.mass
    }

    /// The tap's heading: the nose is minus row 0 of the node matrix.
    pub fn yaw(&self) -> f32 {
        (-self.rot[0][2]).atan2(-self.rot[0][0])
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::snapshot::{Record, Region};

    fn put(buf: &mut [u8], off: usize, v: &[f32]) {
        for (i, x) in v.iter().enumerate() {
            buf[off + 4 * i..off + 4 * i + 4].copy_from_slice(&x.to_le_bytes());
        }
    }

    pub(crate) fn header() -> Header {
        let r = |n: &str, s: usize| Region {
            name: n.into(),
            size: s,
        };
        Header {
            pe_timestamp: crate::snapshot::EXPECTED_PE_TIMESTAMP,
            beach: "TEST".into(),
            fixed_step: true,
            regions: vec![
                r("player", 0x2000),
                r("node", 0x40),
                r("node2", 0x40),
                r("body", 0x100),
                r("wave", 52),
            ],
        }
    }

    pub(crate) fn record(flags: u32) -> Record {
        if flags & NO_RIDER != 0 {
            return Record {
                frame: 7,
                clock: 0.0,
                dt: 0.0,
                flags,
                stick_x: 0.0,
                stick_y: 0.0,
                buttons: 0,
                regions: vec![],
            };
        }
        let mut player = vec![0u8; 0x2000];
        let mut node = vec![0u8; 0x40];
        let node2 = vec![0u8; 0x40];
        let mut body = vec![0u8; 0x100];
        let mut wave = vec![0u8; 52];
        put(&mut node, 0x30, &[1.5, 2.5, -3.5]);
        put(&mut node, 0x0, &[0.0, 0.0, -1.0]);
        player[0x2c..0x30].copy_from_slice(&0x4au32.to_le_bytes());
        player[0x454] = 1;
        player[0xdb4..0xdb8].copy_from_slice(&3u32.to_le_bytes());
        put(&mut body, 0x0, &[1.0]);
        put(&mut body, 0x6c, &[4.0, 0.0, -2.0]);
        put(&mut body, 0x20, &[10.0, 20.0, 30.0]);
        put(&mut body, 0x14, &[0.5, 0.25, -1.0]);
        put(&mut body, 0x80, &[0.0214]);
        put(&mut wave, 0, &[12.5]);
        put(&mut wave, 12, &[0.75]);
        put(&mut wave, 20, &[-6.0]);
        wave[36..40].copy_from_slice(&2u32.to_le_bytes());
        wave[48..52].copy_from_slice(&1u32.to_le_bytes());
        Record {
            frame: 7,
            clock: 1.0,
            dt: 1.0 / 60.0,
            flags,
            stick_x: 0.5,
            stick_y: -0.5,
            buttons: 9,
            regions: vec![player, node, node2, body, wave],
        }
    }

    pub(crate) fn sample_frame() -> Frame {
        frame_from(&header(), &record(0)).unwrap()
    }

    #[test]
    fn frame_from_reads_named_fields() {
        let f = sample_frame();
        assert_eq!(f.rider.pos, [1.5, 2.5, -3.5]);
        assert_eq!(f.rider.rot[0], [0.0, 0.0, -1.0]);
        assert_eq!(f.rider.state, 0x4a);
        assert!(f.rider.airborne);
        assert_eq!(f.rider.momentum, [4.0, 0.0, -2.0]);
        assert_eq!(f.rider.mass, 1.0);
        assert_eq!(f.rider.body_pos, [10.0, 20.0, 30.0]);
        assert_eq!(f.rider.velocity, [0.5, 0.25, -1.0]);
        assert_eq!(f.rider.step_h, 0.0214);
        assert_eq!(f.h, 0.0214);
        assert_eq!(f.query.zone, 3);
        assert_eq!(f.wave.clock, 12.5);
        assert_eq!(f.wave.phase, 0.75);
        assert_eq!(f.wave.rate, -6.0);
        assert_eq!(f.wave.stage, 2);
        assert!(f.wave.break_right);
        assert_eq!(f.wave.raw.len(), 52);
        assert_eq!(
            (f.inputs.stick_x, f.inputs.stick_y, f.inputs.buttons),
            (0.5, -0.5, 9)
        );
        assert_eq!((f.frame, f.flags), (7, 0));
        assert_eq!(f.rider.raw_player.len(), 0x2000);
        assert_eq!(f.rider.raw_body.len(), 0x100);
        assert_eq!(f.rider.get_f32("mass"), Some(1.0));
        assert_eq!(f.rider.get_f32("step"), Some(0.0214));
        assert_eq!(f.rider.get_f32("state"), None);
        assert_eq!(f.rider.get_f32("no_such_field"), None);
        assert_eq!(f.rider.get_vec3("position"), Some([10.0, 20.0, 30.0]));
        assert_eq!(f.rider.get_vec3("momentum"), Some([4.0, 0.0, -2.0]));
        assert_eq!(f.rider.get_vec3("mass"), None);
        assert_eq!(f.rider.get_vec3("no_such_field"), None);
    }

    #[test]
    fn old_wave_region_still_reads() {
        // A file recorded before `wave2` existed: same globals, no extra.
        let f = sample_frame();
        assert_eq!(f.wave.extra, None);
        let mut h = header();
        h.regions.push(Region {
            name: "wave2".into(),
            size: 6,
        });
        let mut r = record(0);
        r.regions.push(vec![1, 2, 3, 4, 5, 6]);
        let g = frame_from(&h, &r).unwrap();
        assert_eq!(g.wave.extra.as_deref(), Some(&[1u8, 2, 3, 4, 5, 6][..]));
        let without = WaveGlobals {
            extra: None,
            ..g.wave.clone()
        };
        assert_eq!(without, f.wave);
    }

    #[test]
    fn old_files_have_no_timers() {
        // A file recorded before `timers` existed reads with `timers` None;
        // one with the region carries its bytes, and nothing else changes.
        let f = sample_frame();
        assert_eq!(f.timers, None);
        let mut h = header();
        h.regions.push(Region {
            name: "timers".into(),
            size: 4,
        });
        let mut r = record(0);
        r.regions.push(vec![9, 8, 7, 6]);
        let g = frame_from(&h, &r).unwrap();
        assert_eq!(g.timers.as_deref(), Some(&[9u8, 8, 7, 6][..]));
        assert_eq!(Frame { timers: None, ..g }, f);
    }

    #[test]
    fn no_rider_gives_none() {
        assert!(frame_from(&header(), &record(NO_RIDER)).is_none());
    }

    #[test]
    fn yaw_matches_tap_definition() {
        let mut f = sample_frame();
        f.rider.rot[0] = [-1.0, 0.0, 0.0];
        assert!(f.rider.yaw().abs() < 1e-6);
        f.rider.rot[0] = [0.0, 0.0, -1.0];
        assert!((f.rider.yaw() - core::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn speed_is_momentum_over_mass() {
        let f = sample_frame();
        assert!((f.rider.speed() - 20f32.sqrt()).abs() < 1e-6);
    }

    #[test]
    fn embedded_field_map_matches_tools_copy() {
        let tools = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/compare/field_map.json"
        ))
        .unwrap();
        assert_eq!(
            FIELD_MAP_JSON.replace("\r\n", "\n"),
            tools.replace("\r\n", "\n")
        );
    }

    #[test]
    fn real_recorder_file_first_rider_record() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/compare/snap");
        let Some(path) = ["fm_coast.snap", "fm_ride.snap", "fm_demo.snap"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.exists())
        else {
            eprintln!("SKIP: no recorder file in captures/compare/snap (captures are not tracked)");
            return;
        };
        let (h, recs) = crate::snapshot::open(&path).unwrap();
        let f = recs
            .filter_map(|r| frame_from(&h, &r))
            .next()
            .expect("a rider record");
        assert!(
            f.rider.pos.iter().all(|v| v.is_finite()),
            "{:?}",
            f.rider.pos
        );
        assert!(
            (f.rider.state as usize) < crate::state::IDS,
            "state {:#x}",
            f.rider.state
        );
    }
}
