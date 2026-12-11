//! The rider's body in a wipe-out and WIPEOUT_CAM_2 (WIPEBODY.md).
//!
//! ```text
//! cargo run --release -- [--detail DIR] SNAP...   the check (check_wipebody.py)
//! cargo run --release -- --engine SNAP...          engine::step on the pelvis point
//! cargo run --release -- --roots                   clips whose root moves or turns
//! cargo run --release -- --tree CLIP               a clip's root -> PELVIS keys
//! ```
//!
//! For every wipe-out (a run of `P+0x34 == 3` records) in each snapshot:
//!
//! 1. **The look point.** The view matrix of record N looks along its
//!    column 2. The angle between that and (T - eye) for candidate look
//!    points T: the rider node of record N, and the `BIP01 PELVIS` bone
//!    posed from record N or N-1 (node + R * the clip's root -> PELVIS chain
//!    at the controller's time, the root's translation dropped (or, as a
//!    control, applied), blended node by node from the previous pose, which
//!    may itself be a blend). Inputs from N (and the clip history of earlier
//!    records); the view is the value checked. Without a `timers` region the
//!    controller is built by rule (LIMITS.md 3.6).
//! 2. **The spring's target.** `FUN_004df3e0` is linear, so three
//!    consecutive view eyes give the target of the middle call exactly:
//!    `x[M] = (e[M+1] - (1+p^2) e[M] + p^2 e[M-1]) / k + e[M-1]`, with p, k
//!    from call M+1's rate (1.2, or 1.8 in phases 4/5) and h. This is the
//!    recorded target (it reads record M+1's eye: the value checked, not an
//!    input).
//! 3. **The predicted target** of call M (`FUN_004e3bc0`), from record M
//!    and record M-1's eye only: x/z = the held eye (pushed out to 3.0 from
//!    the pelvis) before phase 4, pelvis + 3.5 * the frozen direction from
//!    phase 4; y = min(water + 1 / water - 0.8, the lowest so far `+0x2e0`).
//!    The water height at record M-1's eye comes from either
//!    - `query`: the ported surface query `surface::solve` as the camera
//!      calls it (cold in phases 4/5, where `+0x51c` is cleared every
//!      update; not on the water, so verified), or
//!    - `drawn`: the highest crossing of the drawn cross-section at the
//!      eye's x (the viewer's `engine_mode::surface_height`).
//! 4. **The chained eye**: the same model on its own eye from the crash
//!    (spring reset at record a-1's eye), scored against the recorded eye;
//!    beside it the viewer's model as of ab01fea.
//! 5. **The node in phase 3**: the pelvis point's height over its solved
//!    point against `FUN_004d7430` (`+0x6c` + the root's y while the clip
//!    plays), with record M-1's controller.
//!
//! Prints at most 40 lines; per-record detail goes to DIR (default
//! `.superpowers/lane/wipebody`).
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ksps_formats::anmx::{Animation, Channel, Stream, Value};
use ksps_formats::engine::limits::Track;
use ksps_formats::engine::surface::{self, Globals, Request, WaveSetup};
use ksps_formats::engine::{WaveGlobals, frame_from};
use ksps_formats::snapshot;

type V = [f32; 3];

// FUN_004e3bc0's constants (kspsOLD.exe).
const RATE_HOLD: f32 = 1.2; // DAT_0066a18c
const RATE_UNDER: f32 = 1.2 * 1.5; // DAT_0066a18c * 1.5 (0x4e3f66)
const BACK: f32 = 3.5; // DAT_0066a188
const DEPTH: f32 = 0.8; // DAT_0066a194
const MIN_H: f32 = 3.0; // DAT_0066a198
const ABOVE: f32 = 1.0; // DAT_0062e2a8

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V) -> f32 {
    dot(a, a).sqrt()
}
fn hdist(a: V, b: V) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn angle_deg(a: V, b: V) -> f32 {
    let c = dot(a, b) / (len(a) * len(b)).max(1e-12);
    c.clamp(-1.0, 1.0).acos().to_degrees()
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn v_at(b: &[u8], o: usize) -> V {
    [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)]
}

/// One record, the fields this check reads.
struct Rec {
    frame: u32,
    h: f32,
    mode: u32,
    phase: u32,
    node: V,
    clip: u16,
    track: Option<Track>,
    eye: V,
    look: V,
    /// `P+0x18d0`.
    floor: f32,
    /// The pelvis point's y (`P+0x18a4`) less the solved y of its query
    /// record (`P+0x15f4`).
    lift: f32,
    /// The controller's `+0x6c` and the clip's root node y at its time.
    root6c: f32,
    root_y: f32,
    stance: u8,
    wave: Option<WaveGlobals>,
    /// The bone posed from this record (None: not posable).
    bone: Option<V>,
    /// The same with the root node's translation applied (the control).
    bone_root: Option<V>,
    /// Whether a blend was running.
    blending: bool,
    /// False while a blend runs whose fading source began before a gap in
    /// the frames (the takeoff files keep only the end of each wipe-out).
    src_ok: bool,
}

/// The view region: projection at +0, the view matrix (row vectors) at
/// +0x40. eye = -t R^T, look = column 2.
fn eye_look(view: &[u8]) -> (V, V) {
    let m = |i: usize, j: usize| f32_at(view, 0x40 + 4 * (4 * i + j));
    let t = [m(3, 0), m(3, 1), m(3, 2)];
    let mut eye = [0.0; 3];
    for (j, e) in eye.iter_mut().enumerate() {
        *e = -(t[0] * m(j, 0) + t[1] * m(j, 1) + t[2] * m(j, 2));
    }
    (eye, [m(0, 2), m(1, 2), m(2, 2)])
}

/// The solved y of a query record at `base` (`t` at `+4`, the y section's
/// 16 cubic segments at `+0x1c`), as `limits.rs` `record_point`.
fn record_y(pl: &[u8], base: usize) -> f32 {
    let t = f32_at(pl, base + 4);
    let (mut lo, mut hi) = (0usize, 16usize);
    while hi > lo + 1 {
        let mid = (lo + hi) / 2;
        if t > mid as f32 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let u = t - lo as f32;
    let c = |j: usize| f32_at(pl, base + 0x1c + (j * 16 + lo) * 4);
    ((c(0) * u + c(1)) * u + c(2)) * u + c(3)
}

fn pose_time(t: f32, end: f32, looped: bool) -> f32 {
    if looped || t <= end { t.max(0.0) } else { end }
}

/// A clip's chain from the root node to `PELVIS`: each node's position and
/// rotation streams.
struct Clip {
    chain: Vec<(String, Option<Stream>, Option<Stream>)>,
    /// ANMX header `+0x10`, the clip's length.
    end: f32,
}

/// Every clip the replay manifest names, as the chain to `PELVIS`.
struct Clips {
    map: BTreeMap<u16, Clip>,
}

/// One node's local transform.
type Local = (V, [f32; 4]);

impl Clips {
    fn load(game: &Path) -> Clips {
        let mut stashes = Vec::new();
        let mut rpl = None;
        let mut stack = vec![game.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_ascii_uppercase();
                if name.ends_with(".ST2") {
                    stashes.push(path);
                } else if name == "REPLAY8.RPL" {
                    rpl = Some(path);
                }
            }
        }
        stashes.sort();
        let bytes = std::fs::read(rpl.expect("REPLAY8.RPL")).expect("read rpl");
        let replay = ksps_formats::replay::parse(&bytes).expect("rpl");
        let mut want: BTreeMap<String, Vec<u16>> = BTreeMap::new();
        for id in 0..0x400u16 {
            if let Some(n) = replay.clip_name(id) {
                want.entry(n.to_ascii_uppercase()).or_default().push(id);
            }
        }
        let mut map = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for path in &stashes {
            let Ok(data) = std::fs::read(path) else { continue };
            let Ok(stash) = ksps_formats::st2::Stash::parse(&data) else { continue };
            for e in &stash.entries {
                let Ok(name) = e.name() else { continue };
                let name = name.to_ascii_uppercase();
                let Some(stem) = name.strip_suffix(".ANMX") else { continue };
                let Some(ids) = want.get(stem) else { continue };
                if !seen.insert(stem.to_string()) {
                    continue;
                }
                let Ok(body) = stash.payload(e) else { continue };
                let Ok(a) = Animation::parse(body) else { continue };
                let Some(chain) = chain_to(&a, "PELVIS") else { continue };
                for &id in ids {
                    let chain = chain
                        .iter()
                        .map(|&i| {
                            let n = &a.nodes[i];
                            let t = n.track.as_ref();
                            (
                                n.name.clone(),
                                t.and_then(|t| t.stream(Channel::Position)).cloned(),
                                t.and_then(|t| t.stream(Channel::Rotation)).cloned(),
                            )
                        })
                        .collect();
                    map.insert(id, Clip { chain, end: a.duration });
                }
            }
        }
        Clips { map }
    }

    /// The chain's local transforms at `t`; `None` when the clip is unknown.
    /// A node without a position stream stands at its parent (0); without a
    /// rotation stream, unrotated.
    fn locals(&self, id: u16, t: f32) -> Option<Vec<Local>> {
        let c = self.map.get(&id)?;
        Some(
            c.chain
                .iter()
                .map(|(_, p, r)| {
                    let pos = match p.as_ref().and_then(|s| s.sample(t)) {
                        Some(Value::Position(v)) => v,
                        _ => [0.0; 3],
                    };
                    let q = match r.as_ref().and_then(|s| s.sample(t)) {
                        Some(Value::Rotation(q)) => q,
                        _ => [1.0, 0.0, 0.0, 0.0],
                    };
                    (pos, q)
                })
                .collect(),
        )
    }

    /// Rotate `v` by `q`, stored (w, x, y, z) (the identity root key
    /// reads (1, 0, 0, 0)).
    fn rotate(q: [f32; 4], v: V) -> V {
        let (w, u) = (q[0], [q[1], q[2], q[3]]);
        let uv = cross(u, v);
        let uuv = cross(u, uv);
        add(v, add(mul(uv, 2.0 * w), mul(uuv, 2.0)))
    }

    /// Compose root .. PELVIS: the pelvis position local to the rider node,
    /// `pos0 + R0 (pos1 + R1 (...))`. `with_root` false drops node 0's
    /// translation (what the game does, WIPEBODY.md 2).
    fn pelvis(locals: &[Local], with_root: bool) -> V {
        let mut p = [0.0; 3];
        for (i, (pos, q)) in locals.iter().enumerate().rev() {
            let pos = if i == 0 && !with_root { [0.0; 3] } else { *pos };
            p = add(pos, Clips::rotate(*q, p));
        }
        p
    }
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Node indices from the root to the node named `name`.
fn chain_to(a: &Animation, name: &str) -> Option<Vec<usize>> {
    let target = a.find(name)?.index;
    let mut parent = vec![None; a.nodes.len()];
    for n in &a.nodes {
        for c in a.children(n) {
            if c < parent.len() {
                parent[c] = Some(n.index);
            }
        }
    }
    let mut chain = vec![target];
    let mut i = target;
    while let Some(p) = parent[i] {
        chain.push(p);
        i = p;
    }
    chain.reverse();
    Some(chain)
}

fn nlerp(a: [f32; 4], b: [f32; 4], u: f32) -> [f32; 4] {
    let d: f32 = (0..4).map(|i| a[i] * b[i]).sum();
    let s = if d < 0.0 { -1.0 } else { 1.0 };
    let mut o = [0.0; 4];
    for i in 0..4 {
        o[i] = a[i] + (b[i] * s - a[i]) * u;
    }
    let l = o.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-12);
    o.map(|c| c / l)
}

/// What poses the skeleton: one clip, or a clip blending in over whatever
/// posed it before (which may itself be a blend). Every clip keeps playing
/// while it fades.
#[derive(Clone, Debug)]
enum Src {
    Clip { id: u16, time: f32, end: f32, looped: bool },
    Blend { from: Box<Src>, to: Box<Src>, elapsed: f32, blend: f32 },
}

impl Src {
    fn advance(&mut self, h: f32) {
        match self {
            Src::Clip { time, end, looped, .. } => {
                *time += h;
                if *looped && *end > 0.01 {
                    while *time > *end {
                        *time -= *end;
                    }
                }
            }
            Src::Blend { from, to, elapsed, .. } => {
                from.advance(h);
                to.advance(h);
                *elapsed += h;
            }
        }
    }

    /// Per-node local transforms of the chain to PELVIS.
    fn locals(&self, clips: &Clips) -> Option<Vec<Local>> {
        match self {
            Src::Clip { id, time, end, looped } => {
                clips.locals(*id, pose_time(*time, *end, *looped))
            }
            Src::Blend { from, to, elapsed, blend } => {
                let b = to.locals(clips)?;
                if *elapsed >= *blend {
                    return Some(b);
                }
                let a = from.locals(clips)?;
                if a.len() != b.len() {
                    return None;
                }
                let w = elapsed / blend;
                Some(
                    a.iter()
                        .zip(&b)
                        .map(|((pa, qa), (pb, qb))| {
                            ([0, 1, 2].map(|k| pa[k] + (pb[k] - pa[k]) * w), nlerp(*qa, *qb, w))
                        })
                        .collect(),
                )
            }
        }
    }
}

fn load(path: &Path, clips: &Clips) -> (String, bool, Vec<Rec>) {
    let (header, recs) = snapshot::open(path).expect("snapshot");
    let mut out: Vec<Rec> = Vec::new();
    let mut src: Option<Src> = None;
    for r in recs {
        let Some(f) = frame_from(&header, &r) else {
            out.push(Rec::none(r.frame));
            continue;
        };
        let pl = &f.rider.raw_player;
        let (eye, look) = r.region(&header, "view").map_or(([0.0; 3], [0.0; 3]), eye_look);
        let mode = u32_at(pl, 0x34);
        let clip = u16::from_le_bytes([pl[0x210], pl[0x211]]);
        let track = match f.timers.as_deref() {
            Some(t) => Track::read(t),
            None => {
                // No `timers` region: the controller by rule (LIMITS.md 3.6):
                // every clip the wipe-out sets starts at the set with blend 0.3
                // and is advanced once by h in the same frame; wipe clip 1
                // (phase 2) loops. Riding clips (before the crash) are taken
                // as looped; only phase-0 blends read them.
                let phase = u32_at(pl, 0x18c8);
                let looped = mode != 3 || phase == 2;
                let end = clips.map.get(&clip).map_or(0.0, |c| c.end);
                let prev = out.last().filter(|p| p.clip == clip).and_then(|p| p.track);
                Some(match prev {
                    Some(mut t) => {
                        t.elapsed += f.h;
                        t.time += f.h;
                        if t.flags & 4 != 0 && t.end > 0.01 {
                            while t.time > t.end {
                                t.time -= t.end;
                            }
                        }
                        t
                    }
                    None => Track {
                        time: f.h,
                        step: f.h,
                        end,
                        speed: 1.0,
                        blend: 0.3,
                        elapsed: f.h,
                        flags: 0x1a11 | if looped { 4 } else { 0 },
                        laps: -1,
                        root: 0.0,
                        prev: None,
                    },
                })
            }
        };
        // What poses the skeleton. A record whose controller restarted (the
        // clip id changed, or the blend's elapsed went back) set a clip; with
        // a blend it blends in over the previous record's source, advanced.
        let mut blending = false;
        let mut src_ok = false;
        if let Some(t) = track {
            let looped = t.flags & 4 != 0;
            let clip_src = Src::Clip { id: clip, time: t.time, end: t.end, looped };
            let restarted = match out.last() {
                Some(p) => p.track.is_none_or(|pt| p.clip != clip || t.elapsed < pt.elapsed),
                None => true,
            };
            let blends = t.flags & 0x800 != 0 && t.blend > 0.0 && t.elapsed < t.blend;
            src = match (restarted, blends, src.take()) {
                (true, true, Some(mut old)) => {
                    old.advance(f.h);
                    Some(Src::Blend {
                        from: Box::new(old),
                        to: Box::new(clip_src),
                        elapsed: t.elapsed,
                        blend: t.blend,
                    })
                }
                (false, true, Some(Src::Blend { mut from, .. })) => {
                    from.advance(f.h);
                    Some(Src::Blend {
                        from,
                        to: Box::new(clip_src),
                        elapsed: t.elapsed,
                        blend: t.blend,
                    })
                }
                _ => Some(clip_src),
            };
            blending = matches!(src, Some(Src::Blend { .. }));
            let gap = out.last().is_none_or(|p| p.frame + 1 != r.frame);
            src_ok = !blending || (!gap && out.last().is_some_and(|p| p.src_ok));
        } else {
            src = None;
        }
        let ls = src.as_ref().and_then(|s| s.locals(clips));
        let place = |with_root: bool| {
            let local = Clips::pelvis(ls.as_ref()?, with_root);
            let r = f.rider.rot;
            let mut o = f.rider.pos;
            for (k, v) in o.iter_mut().enumerate() {
                *v += local[0] * r[0][k] + local[1] * r[1][k] + local[2] * r[2][k];
            }
            Some(o)
        };
        let (bone, bone_root) = (place(false), place(true));
        let keep_wave = mode == 3;
        out.push(Rec {
            frame: r.frame,
            h: f.h,
            mode,
            phase: u32_at(pl, 0x18c8),
            node: f.rider.pos,
            clip,
            track,
            eye,
            look,
            floor: f32_at(pl, 0x18d0),
            lift: f32_at(pl, 0x18a4) - record_y(pl, 0x15f4),
            root6c: track.map_or(f32::NAN, |t| t.root),
            root_y: track
                .and_then(|t| {
                    let c = clips.map.get(&clip)?;
                    match c.chain.first()?.1.as_ref()?.sample(pose_time(t.time, t.end, t.flags & 4 != 0))? {
                        Value::Position(p) => Some(p[1]),
                        _ => None,
                    }
                })
                .unwrap_or(0.0),
            stance: pl[0x1dc],
            wave: if keep_wave { Some(f.wave.clone()) } else { None },
            bone,
            bone_root,
            blending,
            src_ok,
        });
    }
    let timers = header.regions.iter().any(|r| r.name == "timers");
    (header.beach.to_ascii_uppercase(), timers, out)
}

impl Rec {
    fn none(frame: u32) -> Rec {
        Rec {
            frame,
            h: 0.0,
            mode: u32::MAX,
            phase: 0,
            node: [0.0; 3],
            clip: 0,
            track: None,
            eye: [0.0; 3],
            look: [0.0; 3],
            floor: 0.0,
            lift: 0.0,
            root6c: 0.0,
            root_y: 0.0,
            stance: 0,
            wave: None,
            bone: None,
            bone_root: None,
            blending: false,
            src_ok: false,
        }
    }
}

/// `FUN_004df3e0(x, h, rate, 1e6)` (CAMERA.md 5).
#[derive(Clone, Copy)]
struct Spring {
    y1: V,
    y2: V,
    d: V,
}

fn pk(h: f32, rate: f32) -> (f32, f32) {
    let dt = h.clamp(0.014, 0.1);
    let p = 0.367_879_45f32.powf(6.928_2 * rate * dt);
    let k = 1.0 - 2.0 * p * (4.0 * rate * dt).cos() + p * p;
    (p, k)
}

impl Spring {
    fn reset(x: V) -> Spring {
        Spring { y1: x, y2: x, d: [0.0; 3] }
    }
    fn step(&mut self, x: V, h: f32, rate: f32) -> V {
        let (p, k) = pk(h, rate);
        let mut out = [0.0; 3];
        for i in 0..3 {
            out[i] = k * self.d[i] + (1.0 + p * p) * self.y1[i] - p * p * self.y2[i];
        }
        self.d = sub(x, self.y1);
        self.y2 = self.y1;
        self.y1 = out;
        out
    }
}

/// The wave build of a record: the slot whose marker points match the
/// record's `wave2` markers (the row word first).
struct Setups {
    game: PathBuf,
    beach: String,
    cache: BTreeMap<u32, Option<WaveSetup>>,
}

impl Setups {
    fn get(&mut self, w: &WaveGlobals) -> Option<&WaveSetup> {
        let word = u32_at(&w.raw, 32);
        let extra = w.extra.as_deref()?;
        let mut order = vec![word];
        order.extend((0..8).filter(|&r| r != word));
        let mut pick = None;
        for rw in order {
            let s = self
                .cache
                .entry(rw)
                .or_insert_with(|| WaveSetup::load(&self.game, &self.beach, rw).ok());
            let Some(s) = s.as_ref() else { continue };
            let g = Globals::from_wave(s, w);
            let ok = [0x24usize, 0x28, 0x30].iter().all(|&k| {
                let base = surface::wave2::MARKERS + 32 * k;
                let (c, row) = (f32_at(extra, base), f32_at(extra, base + 4));
                let got = s.marker_point(c, row, g.flip);
                len(sub(got, v_at(extra, base + 8))) < 1e-3
            });
            if ok {
                pick = Some(rw);
                break;
            }
        }
        self.cache.get(&pick?)?.as_ref()
    }
}

/// The water height FUN_004e3bc0 reads: the ported query, cold, at `p`.
fn query_y(setup: &WaveSetup, w: &WaveGlobals, p: V) -> f32 {
    let g = Globals::from_wave(setup, w);
    let cap = w
        .extra
        .as_deref()
        .map_or(surface::ITER_CAP_START, |e| u32_at(e, surface::wave2::ITER_CAP));
    let req = Request {
        point: p,
        warm: false,
        on_water: false,
        verify: false,
        d1: 1.0,
        d2: 0.0,
        prev: None,
        iter_cap: cap,
    };
    let s = surface::solve(setup, &g, &req);
    if s.on_grid { s.point[1] } else { 0.0 }
}

/// The viewer's water height (`engine_mode::surface_height`): the highest
/// crossing of the drawn cross-section at `p.x`.
fn drawn_y(setup: &WaveSetup, w: &WaveGlobals, p: V) -> f32 {
    if p[0] < setup.xlo || p[0] > setup.xhi {
        return 0.0;
    }
    let g = Globals::from_wave(setup, w);
    let line = surface::breaking_line(setup, &g, p[0]);
    let sec = surface::cross_section(setup, &g, p[0], line);
    let (t0, t1) = match (setup.row_knots.first(), setup.row_knots.last()) {
        (Some(a), Some(b)) => (*a, *b),
        _ => return 0.0,
    };
    const STEPS: usize = 96;
    let mut best: Option<f32> = None;
    let mut prev = surface::section_point(setup, &sec, t0);
    for i in 1..=STEPS {
        let t = t0 + (t1 - t0) * i as f32 / STEPS as f32;
        let cur = surface::section_point(setup, &sec, t);
        let (za, zb) = (prev.1, cur.1);
        if (za - p[2]) * (zb - p[2]) <= 0.0 && za != zb {
            let k = (p[2] - za) / (zb - za);
            let y = prev.0 + (cur.0 - prev.0) * k;
            best = Some(best.map_or(y, |b: f32| b.max(y)));
        }
        prev = cur;
    }
    best.unwrap_or(0.0)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Water {
    /// The ported surface query, as FUN_004e3bc0 calls it.
    Query,
    /// The viewer's highest crossing of the drawn section.
    Drawn,
}

/// WIPEOUT_CAM_2's state (`+0x2e0`, `+0x2e8..0x2f0`, `+0x2f4..0x2fc`).
#[derive(Clone, Copy)]
struct Cam {
    held: V,
    low: f32,
    dir: V,
}

impl Cam {
    /// FUN_004e3a60: the current eye held, its y the lowest so far, the
    /// flat direction from the rider node.
    fn begin(eye: V, node: V) -> Cam {
        let mut d = sub(eye, node);
        d[1] = 0.0;
        let l = len(d);
        if l > 1e-5 {
            d = mul(d, 1.0 / l);
        }
        Cam { held: eye, low: eye[1], dir: d }
    }

    /// FUN_004e3bc0's target and rate: the camera's matrix at `eprev`, the
    /// pelvis bone at `pelvis`, the water height `water` at `eprev`.
    fn target(&mut self, eprev: V, pelvis: V, phase: u32, water: f32) -> (V, f32) {
        let (mut t, rate) = if matches!(phase, 4 | 5) {
            let t = add(pelvis, mul(self.dir, BACK));
            ([t[0], water - DEPTH, t[2]], RATE_UNDER)
        } else {
            let mut t = [self.held[0], water + ABOVE, self.held[2]];
            // 0x4e3e58: the direction from the pelvis to the camera's own
            // matrix (the previous eye), not to the held eye.
            let mut d = sub(eprev, pelvis);
            d[1] = 0.0;
            let l = len(d);
            if l > 0.0 {
                d = mul(d, 1.0 / l);
                self.dir = d;
                if l < MIN_H {
                    t[0] = pelvis[0] + MIN_H * d[0];
                    t[2] = pelvis[2] + MIN_H * d[2];
                }
            }
            (t, RATE_HOLD)
        };
        // 0x4e3f8b..: the lowest y so far, in every phase.
        if self.low <= t[1] {
            t[1] = self.low;
        } else {
            self.low = t[1];
        }
        (t, rate)
    }
}

/// The viewer's WipeCam as of ab01fea (`chase_cam.rs`), the control: the
/// rider node for the pelvis, the drawn surface for the water, the held eye
/// for the direction, and the water held from the first frame under water
/// with no lowest-so-far clamp there.
#[derive(Clone, Copy)]
struct ViewerCam {
    held: V,
    low: f32,
    dir: V,
    under: Option<f32>,
}

impl ViewerCam {
    fn begin(eye: V, node: V) -> ViewerCam {
        let c = Cam::begin(eye, node);
        ViewerCam { held: eye, low: eye[1], dir: c.dir, under: None }
    }

    fn target(&mut self, pelvis: V, phase: u32, water: f32) -> (V, f32) {
        if matches!(phase, 4 | 5) {
            let w = *self.under.get_or_insert(water);
            let t = add(pelvis, mul(self.dir, BACK));
            ([t[0], w - DEPTH, t[2]], RATE_UNDER)
        } else {
            let mut d = sub(self.held, pelvis);
            d[1] = 0.0;
            let n = len(d);
            if n > 1e-5 {
                self.dir = mul(d, 1.0 / n);
            }
            let mut t = self.held;
            if n < MIN_H {
                t[0] = pelvis[0] + self.dir[0] * MIN_H;
                t[2] = pelvis[2] + self.dir[2] * MIN_H;
            }
            self.low = self.low.min(water + ABOVE);
            t[1] = self.low;
            (t, RATE_HOLD)
        }
    }
}

/// Clips whose root node translates (`--roots` on the shipped ANMX files:
/// 5 of 885; no root rotates); the check of the root's translation reads
/// these.
const ROOT_MOVES: [u16; 5] = [0x14b, 0x14e, 0x15a, 0x161, 0x162];

fn rate_of(phase: u32) -> f32 {
    if matches!(phase, 4 | 5) { RATE_UNDER } else { RATE_HOLD }
}

fn pct(v: &[f32], q: f32) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[((s.len() - 1) as f32 * q).round() as usize]
}

fn stats(v: &[f32]) -> String {
    format!("n={:<5} p50 {:7.3} p90 {:7.3} max {:7.3}", v.len(), pct(v, 0.5), pct(v, 0.9), pct(v, 1.0))
}

/// Figures per group: `T` wipe-outs recorded whole with the controller
/// (`timers`), `R` recorded whole without it (the controller built by rule),
/// `P` partial (look test only).
#[derive(Default)]
struct Acc {
    m: BTreeMap<(char, &'static str), Vec<f32>>,
    group: char,
    whole: usize,
    t_whole: usize,
    partial: usize,
}

impl Acc {
    fn push(&mut self, k: &'static str, v: f32) {
        if v.is_finite() {
            self.m.entry((self.group, k)).or_default().push(v);
        }
    }
    fn get(&self, g: char, k: &str) -> &[f32] {
        self.m
            .iter()
            .find(|((gg, kk), _)| *gg == g && *kk == k)
            .map_or(&[], |(_, v)| v.as_slice())
    }
}

fn analyse(name: &str, timers: bool, recs: &[Rec], setups: &mut Setups, acc: &mut Acc, detail: &mut String) {
    let n = recs.len();
    let mut a = 1;
    while a < n {
        if recs[a].mode != 3 || recs[a - 1].mode == 3 {
            a += 1;
            continue;
        }
        let mut b = a;
        while b + 1 < n && recs[b + 1].mode == 3 {
            b += 1;
        }
        let whole = (a..=b).all(|i| recs[i].frame == recs[i - 1].frame + 1) && recs[a].phase == 0;
        if whole {
            acc.whole += 1;
            acc.t_whole += usize::from(timers);
            acc.group = if timers { 'T' } else { 'R' };
        } else {
            acc.partial += 1;
            acc.group = 'P';
        }
        let _ = writeln!(
            detail,
            "# {name} wipe-out records {a}..{b} (frames {}..{}), stance {}, {}",
            recs[a].frame,
            recs[b].frame,
            recs[a].stance,
            if whole { "whole" } else { "partial: look test only" }
        );
        let mut runs: Vec<((u32, u16, bool), usize)> = Vec::new();
        for r in &recs[a..=b] {
            let key = (r.phase, r.clip, r.blending);
            match runs.last_mut() {
                Some((k, c)) if *k == key => *c += 1,
                _ => runs.push((key, 1)),
            }
        }
        let txt: Vec<String> = runs
            .iter()
            .map(|((ph, c, bl), k)| format!("[{ph} {c:#x}{} x{k}]", if *bl { " blend" } else { "" }))
            .collect();
        let _ = writeln!(detail, "# runs {}", txt.join(" "));
        let _ = writeln!(
            detail,
            "rec,frame,phase,clip,blend,node_y,floor,bone_x,bone_y,bone_z,look_bone,look_bone_root,look_bone_prev,look_node,eye_y,tgt_rec_y,tgt_query_y,tgt_drawn_y,water_query,water_drawn,chain_err,chain_drawn_err,viewer_err"
        );

        // 1. The look point (records whose pose is known).
        for i in a..=b {
            let (r, p) = (&recs[i], &recs[i - 1]);
            if !r.src_ok {
                continue;
            }
            let under = matches!(r.phase, 4 | 5);
            let ang = |t: Option<V>| t.map_or(f32::NAN, |t| angle_deg(r.look, sub(t, r.eye)));
            let pick = |u: &'static str, o: &'static str| if under { u } else { o };
            acc.push(pick("look bone N 4/5", "look bone N 0-3"), ang(r.bone));
            acc.push(pick("look bone+root 4/5", "look bone+root 0-3"), ang(r.bone_root));
            acc.push(pick("look bone N-1 4/5", "look bone N-1 0-3"), ang(p.bone));
            acc.push(pick("look node 4/5", "look node 0-3"), ang(Some(r.node)));
            if !r.blending && ROOT_MOVES.contains(&r.clip) {
                acc.push("look root clips, dropped", ang(r.bone));
                acc.push("look root clips, applied", ang(r.bone_root));
            }
        }
        if !whole {
            a = b + 1;
            continue;
        }

        // 2-4. Targets, chains and the control.
        let pre = &recs[a - 1];
        let mut one = [Cam::begin(pre.eye, pre.node); 2];
        let mut own = [Cam::begin(pre.eye, pre.node); 2];
        let mut spring = [Spring::reset(pre.eye); 2];
        let mut eye = [pre.eye; 2];
        let mut vcam = ViewerCam::begin(pre.eye, pre.node);
        let mut vspring = Spring::reset(pre.eye);
        let mut veye = pre.eye;
        for m in a..=b {
            let r = &recs[m];
            let (Some(w), Some(bone)) = (r.wave.as_ref(), r.bone) else { continue };
            let Some(setup) = setups.get(w) else { continue };
            let under = matches!(r.phase, 4 | 5);
            let eprev = recs[m - 1].eye;
            let (wq, wd) = (query_y(setup, w, eprev), drawn_y(setup, w, eprev));
            let tq = one[0].target(eprev, bone, r.phase, wq).0;
            let td = one[1].target(eprev, bone, r.phase, wd).0;
            // The recorded target of call m, from record m+1's eye.
            let mut rec_y = f32::NAN;
            if m < b {
                let nx = &recs[m + 1];
                let (p, k) = pk(nx.h, rate_of(nx.phase));
                let x: V = [0, 1, 2].map(|i| {
                    (nx.eye[i] - (1.0 + p * p) * r.eye[i] + p * p * eprev[i]) / k + eprev[i]
                });
                rec_y = x[1];
                let pick = |u: &'static str, o: &'static str| if under { u } else { o };
                acc.push(pick("target y query 4/5", "target y query 0-3"), (tq[1] - x[1]).abs());
                acc.push(pick("target y drawn 4/5", "target y drawn 0-3"), (td[1] - x[1]).abs());
                acc.push(pick("target xz 4/5", "target xz 0-3"), hdist(tq, x));
            }
            // The chains on their own eye.
            let mut err = [0.0f32; 2];
            for (j, water) in [Water::Query, Water::Drawn].into_iter().enumerate() {
                let wy = match water {
                    Water::Query => query_y(setup, w, eye[j]),
                    Water::Drawn => drawn_y(setup, w, eye[j]),
                };
                let (t, rate) = own[j].target(eye[j], bone, r.phase, wy);
                eye[j] = spring[j].step(t, r.h, rate);
                err[j] = len(sub(eye[j], r.eye));
            }
            let (vt, vrate) = vcam.target(r.node, r.phase, drawn_y(setup, w, veye));
            veye = vspring.step(vt, r.h, vrate);
            let verr = len(sub(veye, r.eye));
            if under {
                acc.push("chain query 4/5", err[0]);
                acc.push("chain drawn 4/5", err[1]);
                acc.push("viewer 4/5", verr);
                acc.push("viewer dy 4/5", (veye[1] - r.eye[1]).abs());
                // The body: the node against the water at it, the bone below it.
                let wn = query_y(setup, w, r.node);
                acc.push("node y - floor 4/5", r.node[1] - r.floor);
                acc.push("node y - water 4/5", r.node[1] - wn);
                acc.push("bone y - node y 4/5", bone[1] - r.node[1]);
            } else {
                if r.phase == 3 && recs[m - 1].phase == 3 && timers {
                    // FUN_004d7430 with record M-1's controller (the one frame
                    // M's player update reads).
                    let p = &recs[m - 1];
                    if let Some(t) = p.track {
                        let playing = if t.flags & 4 != 0 && (t.laps == -1 || t.laps > 0) {
                            true
                        } else if t.flags & 2 == 0 {
                            t.time < t.end
                        } else {
                            t.time > 0.0
                        };
                        let rule = if playing && t.root > 0.0 { t.root + p.root_y } else { 0.0 };
                        let engine = if !t.finished() && t.root > 0.0 { t.root } else { 0.0 };
                        acc.push("lift rule", (r.lift - rule).abs());
                        acc.push("lift engine", (r.lift - engine).abs());
                        if ROOT_MOVES.contains(&p.clip) {
                            acc.push("lift rule root clips", (r.lift - rule).abs());
                        }
                    }
                }
                acc.push("chain query 0-3", err[0]);
                acc.push("chain drawn 0-3", err[1]);
                acc.push("viewer 0-3", verr);
            }
            let ang = |t: Option<V>| t.map_or(f32::NAN, |t| angle_deg(r.look, sub(t, r.eye)));
            let _ = writeln!(
                detail,
                "{m},{},{},{:#x},{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.3},{:.3},{:.3},{:.3},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}",
                r.frame,
                r.phase,
                r.clip,
                u8::from(r.blending),
                r.node[1],
                r.floor,
                bone[0],
                bone[1],
                bone[2],
                ang(r.bone),
                ang(r.bone_root),
                ang(recs[m - 1].bone),
                ang(Some(r.node)),
                r.eye[1],
                rec_y,
                tq[1],
                td[1],
                wq,
                wd,
                err[0],
                err[1],
                verr
            );
        }
        a = b + 1;
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut detail_dir = PathBuf::from(".superpowers/lane/wipebody");
    let mut snaps = Vec::new();
    let mut tree: Option<u16> = None;
    let mut roots = false;
    let mut engine = false;
    while let Some(a) = args.next() {
        if a == "--engine" {
            engine = true;
        } else if a == "--roots" {
            roots = true;
        } else if a == "--tree" {
            tree = args.next().and_then(|v| u16::from_str_radix(v.trim_start_matches("0x"), 16).ok());
        } else if a == "--detail" {
            detail_dir = PathBuf::from(args.next().expect("--detail DIR"));
        } else {
            snaps.push(PathBuf::from(a));
        }
    }
    let Some(game) = ksps_formats::engine::testdata::game() else {
        ksps_formats::engine::testdata::skip("no game install (KSPS_GAME)");
        return;
    };
    let clips = Clips::load(&game);
    if let Some(id) = tree {
        let c = clips.map.get(&id).expect("clip");
        println!("clip {id:#x}: length {:.4}", c.end);
        for (n, p, r) in &c.chain {
            println!("node {n:?}");
            for (lbl, st) in [("pos", p), ("rot", r)] {
                if let Some(st) = st {
                    let k = st.count;
                    let keys: Vec<String> = (0..k)
                        .step_by((k / 6).max(1))
                        .filter_map(|i| st.key(i))
                        .map(|(t, v)| format!("{t:.3}:{v:?}"))
                        .collect();
                    println!("   {lbl} n={k} {}", keys.join(" "));
                }
            }
        }
        return;
    }
    if engine {
        for snap in &snaps {
            engine_tp(snap, &game);
        }
        return;
    }
    if roots {
        // Clips whose root node (node 0) has a translation key off zero, or
        // a rotation key off the identity (w, x, y, z) = (1, 0, 0, 0).
        let (mut moves, mut turns) = (Vec::new(), Vec::new());
        for (id, c) in &clips.map {
            let Some((_, p, r)) = c.chain.first() else { continue };
            let off = |s: &Option<Stream>, f: &dyn Fn(Value) -> bool| {
                s.as_ref().is_some_and(|s| (0..s.count).any(|i| s.key(i).is_some_and(|(_, v)| f(v))))
            };
            if off(p, &|v| matches!(v, Value::Position(p) if p.iter().any(|c| c.abs() > 1e-6))) {
                moves.push(*id);
            }
            if off(r, &|v| matches!(v, Value::Rotation(q) if (q[0].abs() - 1.0).abs() > 1e-6)) {
                turns.push(*id);
            }
        }
        println!("{} clips; root translates in {}: {moves:x?}", clips.map.len(), moves.len());
        println!("root rotates in {}: {turns:x?}", turns.len());
        return;
    }
    std::fs::create_dir_all(&detail_dir).expect("detail dir");
    let mut acc = Acc::default();
    let mut files = Vec::new();
    for snap in &snaps {
        let (beach, timers, recs) = load(snap, &clips);
        let name = snap.file_stem().unwrap().to_string_lossy().to_string();
        let (w0, p0) = (acc.whole, acc.partial);
        let mut setups = Setups { game: game.clone(), beach, cache: BTreeMap::new() };
        let mut detail = String::new();
        analyse(&name, timers, &recs, &mut setups, &mut acc, &mut detail);
        std::fs::write(detail_dir.join(format!("{name}.csv")), detail).expect("write detail");
        let (w, p) = (acc.whole - w0, acc.partial - p0);
        if w + p > 0 {
            files.push(format!("{name} {w}+{p}"));
        }
    }
    println!(
        "wipebody: {} files, wipe-outs {} whole ({} with the controller recorded) + {} partial",
        snaps.len(),
        acc.whole,
        acc.t_whole,
        acc.partial
    );
    for chunk in files.chunks(4) {
        println!("  {}", chunk.join(", "));
    }
    let show = |label: &str, g: char, k: &str| {
        println!("  {g} {label:36} {}", stats(acc.get(g, k)));
    };
    println!("look: angle (deg), view column 2 vs (T - eye); T = controller recorded, R = by rule, P = partial");
    show("BIP01 PELVIS posed from N, 4/5", 'T', "look bone N 4/5");
    show("BIP01 PELVIS posed from N, 4/5", 'R', "look bone N 4/5");
    show("BIP01 PELVIS posed from N, 4/5", 'P', "look bone N 4/5");
    show("BIP01 PELVIS posed from N, 0-3", 'T', "look bone N 0-3");
    show("BIP01 PELVIS posed from N, 0-3", 'R', "look bone N 0-3");
    show("root-moving clips, root dropped", 'T', "look root clips, dropped");
    show("root-moving clips, root applied", 'T', "look root clips, applied");
    show("bone posed from N-1, 4/5", 'T', "look bone N-1 4/5");
    show("rider node N (the viewer), 4/5", 'T', "look node 4/5");
    println!("target of call M vs the target recovered from the eyes of M-1, M, M+1");
    show("y, ported query at eye M-1, 4/5", 'T', "target y query 4/5");
    show("y, ported query at eye M-1, 4/5", 'R', "target y query 4/5");
    show("y, ported query at eye M-1, 0-3", 'R', "target y query 0-3");
    show("y, drawn surface (viewer), 4/5", 'R', "target y drawn 4/5");
    show("x/z, bone + 3.5 dir, 4/5", 'T', "target xz 4/5");
    show("x/z, bone + 3.5 dir, 4/5", 'R', "target xz 4/5");
    println!("chained eye from the crash on its own state, |eye - recorded eye|");
    show("game model, query water, 4/5", 'T', "chain query 4/5");
    show("game model, query water, 4/5", 'R', "chain query 4/5");
    show("game model, drawn water, 4/5", 'R', "chain drawn 4/5");
    show("viewer ab01fea model, 4/5", 'T', "viewer 4/5");
    show("viewer ab01fea model, 4/5", 'R', "viewer 4/5");
    println!("the body in phases 4/5 (T and R)");
    for (label, k) in [
        ("node y - floor P+0x18d0", "node y - floor 4/5"),
        ("node y - query water at the node", "node y - water 4/5"),
        ("bone y - node y", "bone y - node y 4/5"),
    ] {
        let mut v = acc.get('T', k).to_vec();
        v.extend_from_slice(acc.get('R', k));
        println!("  * {label:36} {}", stats(&v));
    }
    println!("phase 3: |node y - solved y - FUN_004d7430|, controller of record M-1");
    show("+0x6c + root y while the clip plays", 'T', "lift rule");
    show("  same, root-moving clips only", 'T', "lift rule root clips");
    show("engine anim_offset (+0x6c, unfinished)", 'T', "lift engine");
    let max = |g: char, k: &str| pct(acc.get(g, k), 1.0);
    let ok = max('T', "look bone N 4/5") < 0.1
        && max('T', "target y query 4/5") < 0.01
        && max('R', "target y query 4/5") < 0.01
        && max('T', "chain query 4/5") < 0.01
        && pct(acc.get('R', "chain query 4/5"), 0.9) < 0.01
        && max('T', "lift rule") < 0.01
        && acc.t_whole > 0;
    println!(
        "{}: T look 4/5 max {:.3} deg, target y 4/5 max {:.4}, chained eye 4/5 T max {:.4} R p90 {:.4} (viewer model T max {:.2})",
        if ok { "PASS" } else { "FAIL" },
        max('T', "look bone N 4/5"),
        max('T', "target y query 4/5").max(max('R', "target y query 4/5")),
        max('T', "chain query 4/5"),
        pct(acc.get('R', "chain query 4/5"), 0.9),
        max('T', "viewer 4/5")
    );
    if !ok {
        std::process::exit(1);
    }
}


/// `--engine`: the ported step (`engine::step`, no oracle, record N's
/// controller) from every wiped record N to N+1, scored on the pelvis point
/// (`P+0x18a0`, the rider node's translation while wiped) by phase.
fn engine_tp(snap: &Path, game: &Path) {
    use ksps_formats::engine::{World, step};
    let (header, recs) = snapshot::open(snap).expect("snapshot");
    let frames: Vec<_> = recs.map(|r| frame_from(&header, &r)).collect();
    let mut setups = Setups {
        game: game.to_path_buf(),
        beach: header.beach.to_ascii_uppercase(),
        cache: BTreeMap::new(),
    };
    let mut err: BTreeMap<(u32, &'static str), Vec<f32>> = BTreeMap::new();
    for w in frames.windows(2) {
        let (Some(a), Some(b)) = (&w[0], &w[1]) else { continue };
        if b.frame != a.frame + 1 || u32_at(&a.rider.raw_player, 0x34) != 3 || u32_at(&b.rider.raw_player, 0x34) != 3 {
            continue;
        }
        let Some(setup) = setups.get(&b.wave) else { continue };
        let world = World {
            setup: Some(setup),
            wave: &b.wave,
            oracle: None,
            prev_buttons: a.inputs.buttons,
            prev_wave: Some(&a.wave),
            timers: a.timers.as_deref(),
        };
        let out = step(&a.rider, &b.inputs, b.h, &world);
        let ph = u32_at(&b.rider.raw_player, 0x18c8);
        let got = v_at(&out.raw_player, 0x18a0);
        let want = v_at(&b.rider.raw_player, 0x18a0);
        err.entry((ph, "y")).or_default().push(got[1] - want[1]);
        err.entry((ph, "xz")).or_default().push(hdist(got, want));
    }
    // Chained: each wipe-out from its first record on the engine's own state
    // and controller (step_with_timers), no oracle: the rider node's y in
    // phases 4/5 against the recording.
    let mut chain: BTreeMap<u32, Vec<f32>> = BTreeMap::new();
    let mut i = 1;
    while i < frames.len() {
        let wiped = |k: usize| frames[k].as_ref().is_some_and(|f| u32_at(&f.rider.raw_player, 0x34) == 3);
        if !wiped(i) || wiped(i - 1) {
            i += 1;
            continue;
        }
        let a = frames[i].as_ref().unwrap();
        let mut state = a.rider.clone();
        let mut timers = a.timers.clone();
        let mut j = i;
        while j + 1 < frames.len() && wiped(j + 1) {
            let (Some(n), Some(m)) = (&frames[j], &frames[j + 1]) else { break };
            if m.frame != n.frame + 1 {
                break;
            }
            let Some(setup) = setups.get(&m.wave) else { break };
            let world = World {
                setup: Some(setup),
                wave: &m.wave,
                oracle: None,
                prev_buttons: n.inputs.buttons,
                prev_wave: Some(&n.wave),
                timers: timers.as_deref(),
            };
            let (out, t) = ksps_formats::engine::step_with_timers(&state, &m.inputs, m.h, &world);
            state = out;
            timers = t;
            let ph = u32_at(&m.rider.raw_player, 0x18c8);
            if u32_at(&state.raw_player, 0x18c8) == ph {
                chain.entry(ph).or_default().push(state.pos[1] - m.rider.pos[1]);
            }
            j += 1;
        }
        i = j + 1;
    }
    println!("{}: engine chain from the crash, rider node y - recorded, by phase", snap.display());
    for (ph, v) in &chain {
        let a: Vec<f32> = v.iter().map(|x| x.abs()).collect();
        println!("  phase {ph} {}  signed p50 {:.3}", stats(&a), pct(v, 0.5));
    }
    println!("{}: engine::step pelvis point vs record N+1 (no oracle)", snap.display());
    for ((ph, k), v) in &err {
        let a: Vec<f32> = v.iter().map(|x| x.abs()).collect();
        println!("  phase {ph} {k:2} {}  signed p50 {:.3}", stats(&a), pct(v, 0.5));
    }
}
