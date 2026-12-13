//! ANMX skeletal animation.
//!
//! ```text
//! header (0x20) | node[n] (n x 0x40) | track records and key streams
//! ```
//!
//! A file carries **both the skeleton and the animation**: a first-child /
//! next-sibling tree of named nodes, each with up to three keyframe streams.
//!
//! Node names use the same 6-bit packing as the ST2 index key (see
//! [`crate::name`]) — one encoding covers the whole engine. The loader
//! overwrites each name with a 16-bit hash once loaded, so the packed form is
//! the on-disk meaning and the only one a reader should use.
//!
//! The file carries **no rest pose**. A node with no position channel is not
//! animated on it; the missing translation is the bind pose in the companion
//! `.XBMESH` bone matrices. Which animation node drives which mesh bone is
//! declared in the entity's `.ENT` file, not inferred here.

use crate::{Bytes, Error, Result, name};

pub const MAGIC: &[u8; 4] = b"ANMX";
/// The loader stamps `0x5A` over byte 0 after fixing up, so a re-load is
/// detected. A file on disk never has this.
pub const MAGIC_LOADED: &[u8; 4] = b"ZNMX";
pub const VERSION: u32 = 0x100;

pub const HEADER_SIZE: usize = 0x20;
pub const NODE_SIZE: usize = 0x40;
pub const TRACK_SIZE: usize = 0x14;
pub const STREAM_HEADER: usize = 8;

/// Which quantity a stream animates.
///
/// The order is the order of the three stream offsets in the track record, and
/// matches the engine's own `animation.txt` dumper, whose format strings are
/// `quaternion`, `position` and `scale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Position,
    Rotation,
    Scale,
}

impl Channel {
    pub const ALL: [Channel; 3] = [Channel::Position, Channel::Rotation, Channel::Scale];

    /// Floats per key after the time.
    pub fn components(self) -> usize {
        match self {
            Channel::Position => 3,
            Channel::Rotation => 4,
            Channel::Scale => 1,
        }
    }

    /// Bytes per key: a time plus the components.
    pub fn key_size(self) -> usize {
        4 + 4 * self.components()
    }

    pub fn name(self) -> &'static str {
        match self {
            Channel::Position => "position",
            Channel::Rotation => "rotation",
            Channel::Scale => "scale",
        }
    }
}

/// A sampled channel value: 1, 3 or 4 floats depending on the channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Scale(f32),
    Position([f32; 3]),
    Rotation([f32; 4]),
}

/// One channel's keyframes.
#[derive(Debug, Clone)]
pub struct Stream {
    pub channel: Channel,
    pub offset: usize,
    pub count: usize,
    keys: Vec<(f32, [f32; 4])>,
}

impl Stream {
    fn parse(data: &[u8], off: usize, channel: Channel) -> Result<Self> {
        let w = "animation stream";
        let count = data.u32_at(off, w)? as usize;
        // 0x04 is a runtime cursor the loader points at the key data.
        let mut keys = Vec::with_capacity(count);
        for i in 0..count {
            let ko = off + STREAM_HEADER + i * channel.key_size();
            let time = data.f32_at(ko, w)?;
            let mut v = [0.0f32; 4];
            for (c, slot) in v.iter_mut().take(channel.components()).enumerate() {
                *slot = data.f32_at(ko + 4 + 4 * c, w)?;
            }
            keys.push((time, v));
        }
        Ok(Stream {
            channel,
            offset: off,
            count,
            keys,
        })
    }

    /// A stream from its parts (a stored copy of a parsed one): the offset
    /// it had in its file, and its `(time, components)` keys.
    pub fn from_parts(channel: Channel, offset: usize, keys: Vec<(f32, [f32; 4])>) -> Self {
        Stream {
            channel,
            offset,
            count: keys.len(),
            keys,
        }
    }

    /// The keys as stored: `(time, components)`, unused components zero.
    pub fn raw_keys(&self) -> &[(f32, [f32; 4])] {
        &self.keys
    }

    /// Total bytes this stream occupies, header included.
    pub fn size(&self) -> usize {
        STREAM_HEADER + self.count * self.channel.key_size()
    }

    pub fn key(&self, i: usize) -> Option<(f32, Value)> {
        let &(t, v) = self.keys.get(i)?;
        Some((t, self.value(v)))
    }

    fn value(&self, v: [f32; 4]) -> Value {
        match self.channel {
            Channel::Scale => Value::Scale(v[0]),
            Channel::Position => Value::Position([v[0], v[1], v[2]]),
            Channel::Rotation => Value::Rotation(v),
        }
    }

    /// Sample at `time`. Rotation uses nlerp along the shortest arc; the other
    /// channels interpolate linearly. Clamps at both ends.
    pub fn sample(&self, time: f32) -> Option<Value> {
        let first = *self.keys.first()?;
        if self.keys.len() == 1 || time <= first.0 {
            return Some(self.value(first.1));
        }
        let mut prev = first;
        for &(t1, v1) in &self.keys[1..] {
            if time <= t1 {
                let span = t1 - prev.0;
                let u = if span <= 0.0 {
                    0.0
                } else {
                    (time - prev.0) / span
                };
                let (a, mut b) = (prev.1, v1);
                if self.channel == Channel::Rotation {
                    let dot: f32 = (0..4).map(|k| a[k] * b[k]).sum();
                    if dot < 0.0 {
                        b = [-b[0], -b[1], -b[2], -b[3]];
                    }
                }
                let mut out = [0.0f32; 4];
                for k in 0..4 {
                    out[k] = a[k] + (b[k] - a[k]) * u;
                }
                if self.channel == Channel::Rotation {
                    let len = (out.iter().map(|c| c * c).sum::<f32>()).sqrt();
                    if len > 0.0 {
                        for c in out.iter_mut() {
                            *c /= len;
                        }
                    }
                }
                return Some(self.value(out));
            }
            prev = (t1, v1);
        }
        Some(self.value(prev.1))
    }
}

/// A node's 20-byte track record.
#[derive(Debug, Clone)]
pub struct Track {
    pub offset: usize,
    pub duration: f32,
    /// `1` on node 0's track and `0` on every other, in all 2,359 files, so it
    /// marks the root rather than carrying per-track state.
    pub is_root: bool,
    pub streams: [Option<Stream>; 3],
}

impl Track {
    fn parse(data: &[u8], off: usize) -> Result<Self> {
        let w = "animation track";
        let mut streams = [None, None, None];
        for (i, channel) in Channel::ALL.into_iter().enumerate() {
            let so = data.u32_at(off + 8 + 4 * i, w)? as usize;
            if so != 0 {
                streams[i] = Some(Stream::parse(data, so, channel)?);
            }
        }
        Ok(Track {
            offset: off,
            duration: data.f32_at(off, w)?,
            is_root: data.u32_at(off + 4, w)? != 0,
            streams,
        })
    }

    pub fn stream(&self, channel: Channel) -> Option<&Stream> {
        self.streams[channel as usize].as_ref()
    }
}

/// A 64-byte skeleton node.
#[derive(Debug, Clone)]
pub struct Node {
    pub index: usize,
    pub name: String,
    /// Node **index**, or `None`. Index 0 can mean "none" because node 0 is
    /// always the root.
    pub first_child: Option<usize>,
    pub next_sibling: Option<usize>,
    pub track: Option<Track>,
    /// A second record kind the loader handles and nothing uses: zero in all
    /// 108,254 shipped nodes.
    pub second_offset: u32,
}

/// A parsed `.ANMX` file.
#[derive(Debug)]
pub struct Animation {
    pub version: u32,
    /// Unattributed; `0.619215` in 2,046 of 2,359 files, so per-rig rather than
    /// per-animation. "Floor offset" is a candidate reading, unconfirmed.
    pub field_0c: f32,
    pub duration: f32,
    /// Skeleton identity, checked by the engine's "Animation ID mismatch".
    /// Only 18 distinct values across the whole corpus.
    pub rig_id: u32,
    pub anim_id: u32,
    pub nodes: Vec<Node>,
    nodes_end: usize,
    len: usize,
}

impl Animation {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let magic = data.slice_at(0, 4, "ANMX magic")?;
        if magic != MAGIC {
            return Err(Error::BadMagic {
                what: "ANMX",
                found: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let w = "ANMX header";
        let version = data.u32_at(0x04, w)?;
        if version != VERSION {
            return Err(Error::BadVersion {
                what: "ANMX",
                found: version,
                expected: VERSION,
            });
        }
        let count = data.u32_at(0x14, w)? as usize;
        let mut nodes = Vec::with_capacity(count);
        for i in 0..count {
            let off = HEADER_SIZE + i * NODE_SIZE;
            let n = "ANMX node";
            let key: name::Key = [
                data.u64_at(off, n)?,
                data.u64_at(off + 0x08, n)?,
                data.u64_at(off + 0x10, n)?,
                data.u64_at(off + 0x18, n)?,
            ];
            let track_offset = data.u32_at(off + 0x28, n)? as usize;
            let index_or_none = |v: u32| (v != 0).then_some(v as usize);
            nodes.push(Node {
                index: i,
                name: name::unpack(&key)?,
                first_child: index_or_none(data.u32_at(off + 0x20, n)?),
                next_sibling: index_or_none(data.u32_at(off + 0x24, n)?),
                track: if track_offset != 0 {
                    Some(Track::parse(data, track_offset)?)
                } else {
                    None
                },
                second_offset: data.u32_at(off + 0x2C, n)?,
            });
        }
        Ok(Animation {
            version,
            field_0c: data.f32_at(0x0C, w)?,
            duration: data.f32_at(0x10, w)?,
            rig_id: data.u32_at(0x18, w)?,
            anim_id: data.u32_at(0x1C, w)?,
            nodes,
            nodes_end: HEADER_SIZE + count * NODE_SIZE,
            len: data.len(),
        })
    }

    pub fn find(&self, name: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|n| n.name.eq_ignore_ascii_case(name))
    }

    /// A node's children, by walking the first-child / next-sibling chain.
    pub fn children(&self, node: &Node) -> Vec<usize> {
        let mut out = Vec::new();
        let mut next = node.first_child;
        while let Some(i) = next {
            out.push(i);
            next = self.nodes.get(i).and_then(|n| n.next_sibling);
        }
        out
    }

    /// Depth-first `(index, depth)` over the tree from the root.
    pub fn walk(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut stack = vec![(0usize, 0usize)];
        while let Some((i, depth)) = stack.pop() {
            let Some(node) = self.nodes.get(i) else {
                continue;
            };
            out.push((i, depth));
            let mut kids = self.children(node);
            kids.reverse();
            for k in kids {
                stack.push((k, depth + 1));
            }
        }
        out
    }

    /// Sample every node at `time`, local to its parent.
    pub fn pose(&self, time: f32) -> Vec<[Option<Value>; 3]> {
        self.nodes
            .iter()
            .map(|n| match &n.track {
                None => [None, None, None],
                Some(t) => [
                    t.stream(Channel::Position).and_then(|s| s.sample(time)),
                    t.stream(Channel::Rotation).and_then(|s| s.sample(time)),
                    t.stream(Channel::Scale).and_then(|s| s.sample(time)),
                ],
            })
            .collect()
    }

    /// Every structural violation. Empty means fully conformant.
    pub fn problems(&self) -> Vec<String> {
        let mut bad = Vec::new();
        let n = self.nodes.len();
        if n == 0 {
            bad.push("no nodes".to_string());
            return bad;
        }
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for node in &self.nodes {
            if node.second_offset != 0 {
                bad.push(format!("node {} uses the second track record", node.index));
            }
            for link in [node.first_child, node.next_sibling] {
                if link.is_some_and(|i| i >= n) {
                    bad.push(format!("node {} link out of range", node.index));
                }
            }
            let Some(track) = &node.track else { continue };
            if track.is_root != (node.index == 0) {
                bad.push(format!("node {} root flag is wrong", node.index));
            }
            spans.push((track.offset, TRACK_SIZE));
            for stream in track.streams.iter().flatten() {
                spans.push((stream.offset, stream.size()));
                let mut previous = f32::NEG_INFINITY;
                for i in 0..stream.count {
                    let Some((time, value)) = stream.key(i) else {
                        continue;
                    };
                    if !time.is_finite() || time < previous - 1e-6 {
                        bad.push(format!(
                            "node {} {} key {i} time out of order",
                            node.index,
                            stream.channel.name()
                        ));
                        break;
                    }
                    previous = time;
                    if let Value::Rotation(q) = value {
                        let len = (q.iter().map(|c| c * c).sum::<f32>()).sqrt();
                        if !(0.99..1.01).contains(&len) {
                            bad.push(format!(
                                "node {} rotation key {i} has length {len}",
                                node.index
                            ));
                        }
                    }
                }
                if stream.count > 0 {
                    let start = stream.key(0).map(|(t, _)| t).unwrap_or(f32::NAN);
                    if start != 0.0 {
                        bad.push(format!(
                            "node {} {} does not start at time 0",
                            node.index,
                            stream.channel.name()
                        ));
                    }
                    let last = stream
                        .key(stream.count - 1)
                        .map(|(t, _)| t)
                        .unwrap_or(f32::NAN);
                    if (last - track.duration).abs() > 1e-4 * track.duration.max(1.0) {
                        bad.push(format!(
                            "node {} {} ends at {last}, duration {}",
                            node.index,
                            stream.channel.name(),
                            track.duration
                        ));
                    }
                }
            }
        }
        // Records must tile the file from the node array to EOF.
        spans.sort_unstable();
        let mut cursor = self.nodes_end;
        let mut overlapped = false;
        for (off, size) in spans {
            if off < cursor {
                bad.push(format!("record at {off} overlaps the previous one"));
                overlapped = true;
                break;
            }
            cursor = off + size;
        }
        if !overlapped && self.len.saturating_sub(cursor) > 8 {
            bad.push(format!("{} bytes after the last stream", self.len - cursor));
        }
        // The tree must reach every node exactly once.
        let reached = self.walk();
        if reached.len() != n {
            bad.push(format!("tree reaches {} of {n} nodes", reached.len()));
        }
        let mut seen = vec![false; n];
        for (i, _) in reached {
            if seen[i] {
                bad.push(format!("node {i} is reachable twice"));
                break;
            }
            seen[i] = true;
        }
        bad
    }
}
