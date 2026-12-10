//! `.WAVE` — the surfable wave, and the `.BEACH` table that selects one.
//!
//! This is the one asset the whole game is about: a deformable control grid
//! whose shape is the wave you ride. The loader is `FUN_005bb1e0`, and it is
//! unusually generous about what it tells us, because it parses the file with
//! `sscanf` against literal format strings that are still in the binary and it
//! writes the result into a fixed-size struct whose every byte is accounted
//! for.
//!
//! ## The file
//!
//! ```text
//! adf654ad, 2                                       magic, version
//! 15, 15                                            z samples, x samples
//! -46.189327, 0.004155, -24.271996, 4, 0, 128, 128, 128, 128
//! ...                                               one line per grid point
//! ```
//!
//! The loader reads the first line with `"%x, %d\n"`, the second with
//! `"%d, %d\n"`, and each remaining line with `"%f, %f, %f, %d, %d, %d, %d,
//! %d, %d\n"` — or, when the version is below 2, with `"%f, %f, %f, %d, %d\n"`
//! and no trailing four. All 27 shipped files are version 2, and the magic
//! `0xadf654ad` is identical in every one: the loader reads it into a local and
//! then never looks at it, so it is a courtesy marker rather than a check.
//!
//! If the first line does not yield two fields the loader falls back to a grid
//! of 16 by 11 and starts reading points from the very first line, with no
//! header at all. Nothing ships that way, but [`Wave::parse`] honours it,
//! because it costs nothing and a format we only half-implement is a format we
//! will mis-trust later.
//!
//! ## Point order, and which axis is which
//!
//! The loader's inner loop runs `z_samples` times at a stride of 0x40 bytes
//! and its outer loop runs `x_samples` times at a stride of 4, so a file's
//! points arrive in columns: the inner loop walks across the wave at a fixed
//! distance along it. The data bears that out. Over all 27 files, x varies by
//! at most 0.0298 within a run of consecutive lines — and by exactly 0 in 14
//! of them — while z varies by 33 to 158 over the same run. Grouping the other
//! way inverts and ruins both figures. So a run of lines is a column at one x,
//! nominally straight, with its vertices nudged a few centimetres sideways.
//!
//! So `z` runs offshore to onshore, the direction the wave travels, and `x`
//! runs along the crest. Neither axis is evenly spaced. Both concentrate their
//! samples in the middle, where the wave pitches: in `JAWS.WAVE` the z samples
//! step 10 units at the offshore edge and 0.6 units through the lip. The
//! heights bear that reading out — a trough at y = -3.19 immediately offshore
//! of a crest at y = +5.53, tapering off toward both ends of the grid, which
//! is the shape of a wave peaking over a reef.
//!
//! ## The five planes, and the struct that holds them
//!
//! The engine does not keep points together. It scatters each field into its
//! own 0x400-byte plane of 16x16 four-byte cells, indexed
//! `4 * x_index + 0x40 * z_index`, which is where the 16x16 ceiling on the
//! grid comes from:
//!
//! | offset | contents |
//! | --- | --- |
//! | `0x0000` | 16x16 records of five floats (20 B): the four trailing values, then the foam weight |
//! | `0x1400` | x |
//! | `0x1800` | y |
//! | `0x1c00` | z |
//! | `0x2000` | [`Point::region`] |
//! | `0x2400` | [`Point::marker`] |
//! | `0x2800` | z sample count |
//! | `0x2804` | x sample count |
//!
//! That totals `0x2808`, which is the per-wave stride the loader uses when it
//! indexes its three slots — and the load-failure path zero-fills exactly
//! `0xa02` dwords, which is the same `0x2808` bytes. The whole struct is
//! accounted for with nothing left over.
//!
//! ## What the loader does to the data
//!
//! Two things, both of which matter for fidelity:
//!
//! 1. It multiplies every y by a per-slot scale factor, which is the `scale`
//!    column of the `.BEACH` file. Jaws ships three waves off one grid at
//!    0.95, 1.0 and 1.05.
//! 2. It records `max(y) - min(y)` over the scaled grid into the slot. That is
//!    the wave's height, and the binary has a `wave_height_meter` debug
//!    readout to display it.
//!
//! [`Wave::height_span`] computes the same quantity so it can be checked.
//!
//! ## What is still unattributed
//!
//! [`Point::region`] takes every value from 0 to 14 and forms contiguous,
//! roughly rectangular patches over the grid — a segmentation of the wave
//! surface into zones, with 4 along the whole offshore edge and 0 across the
//! flat water behind. It is authored per beach: 24 distinct files hold 18
//! distinct region planes, shared only between variants of one break
//! (`BELLS`/`BELLSNIGHT`, the three Teahupoo entries, and four beaches that
//! reused one template). It is the rider's zone plane
//! (`crate::engine::surface::WaveSetup::zones`), and the foam pass reads it
//! too: `FUN_005bc3c0` tests it for 1 or 9 when `FUN_005bbf80` builds the
//! foam weight (WAVEMESH.md section 4).
//!
//! [`Point::marker`] is **no longer unattributed**. `FUN_005bc3e0` opens by
//! walking the marker plane at `+0x2400` in exactly the index order this
//! reader uses — outer over x at stride 4, inner over z at stride 0x40 — and
//! branches on the value:
//!
//! ```text
//! m == 1  collect (x_table[x], z_table[z]) into a point list
//! m == 2  track the min and max x index; record z_table[z]
//! m == 3  track the min and max x index; record z_table[z]
//! ```
//!
//! The marker-1 points are handed to `FUN_004f0b30` together with three
//! output arrays, which is a curve fit through them: they define a **path
//! along the wave** — and that path is now attributed. It is **the rider's
//! line**. `FUN_005c22b0`, the function that computes where the surfer's body
//! is pulled toward each frame, binary-searches this very knot table and
//! Horners this very spline's coefficients, so the line the authors drew
//! through each `.WAVE` is the line a rider is held to. The engine's fit is
//! not [`Wave::marker_spline`], though: its knots are the columns' x knots
//! (x of row 0), its values the **row parameters** of the marker-1 points (not
//! their z), padded out to the first and last x knot (WAVE_QUERY.md,
//! "FUN_005c22b0"; ported in `crate::engine::surface::WaveSetup::ride`). Markers 2 and 3 each delimit a **span of x** by their
//! extreme indices and contribute one z position apiece, and the engine then
//! binary-searches the z table for those positions to turn them back into
//! grid indices. So the two are zone boundaries, distinguished from each
//! other but not yet named.
//!
//! That walk also confirms two things this reader asserts independently: the
//! marker plane really is at `+0x2400`, and x is really the outer axis.
//!
//! [`Point::tint`] defaults to 128 in all four components when a line omits
//! them, and its fourth component is 128 in all 6,075 shipped points while the
//! first three range over 0 to 255. The mesh builder reads them as the bytes
//! of a D3D colour in memory order (WAVEMESH.md section 4): `tint[0..3]` are
//! **B, G, R**, 128 for unity, and the first three are equal in 78% of points.
//! The fourth is not used as authored: `FUN_005bbf80` overwrites it at load
//! with the translucency mask, and writes the foam weight into the record's
//! fifth float (the slot an earlier version of this header called unused).
//!
//! ## Which file a `.BEACH` row loads
//!
//! `FUN_005bb1e0` looks up `<wave>.wave` and, **only if that fails**,
//! `<level name>.wave`, the level name being BEACHDATA column 1
//! (CAMERA.md section 10). If both fail the slot is zeroed and the beach has
//! no wave. A `.BEACH` with no `wave` line gets one `default` registration
//! ([`DEFAULT_WAVE`]). See [`resolve_wave_file`].

use crate::{Error, Result};

/// The magic in the first line. Identical in all 27 shipped files, and read
/// but never checked by the engine.
pub const MAGIC: u32 = 0xadf6_54ad;

/// The grid dimension the planes can hold, in either axis.
pub const MAX_SAMPLES: usize = 16;

/// The byte size of the engine's in-memory wave slot.
pub const SLOT_SIZE: usize = 0x2808;

/// One control point of the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Position. `x` runs along the crest, `z` offshore to onshore, `y` up.
    /// The `y` here is as authored; the engine scales it (see [`Wave::scaled`]).
    pub pos: [f32; 3],
    /// A surface-zone id, 0 to 14, forming contiguous patches over the grid.
    /// Authored per beach. The rider's zone plane; the foam weight also tests
    /// it for 1 or 9 (`FUN_005bc3c0`).
    pub region: u8,
    /// A per-point annotation of the breaking line, read by `FUN_005bc3e0`.
    /// 0 almost everywhere; 1, 2 and 3 on the rows at the lip. See the
    /// module docs for what the engine does with each value.
    pub marker: u8,
    /// Four values defaulting to 128, which the engine widens to floats: the
    /// B, G and R bytes of the vertex colour (128 = neutral), then a fourth
    /// that is 128 in every shipped point and that `FUN_005bbf80` overwrites
    /// with the translucency mask (WAVEMESH.md section 4).
    pub tint: [u8; 4],
}

/// A parsed `.WAVE` control grid.
#[derive(Debug, Clone)]
pub struct Wave {
    /// The first header field. [`MAGIC`] in every shipped file.
    pub magic: u32,
    /// The second header field. 2 in every shipped file; below 2 means each
    /// point line carries five fields instead of nine.
    pub version: u32,
    /// Samples across the wave, offshore to onshore. The loader's inner loop.
    pub z_samples: usize,
    /// Samples along the crest. The loader's outer loop.
    pub x_samples: usize,
    /// `x_samples * z_samples` points in file order, which is column-major:
    /// all the z samples of one x, then the next.
    pub points: Vec<Point>,
}

impl Wave {
    /// Parse a `.WAVE` file.
    pub fn parse(text: &[u8]) -> Result<Wave> {
        // The engine walks the text with `strchr` on newlines, so a point is a
        // line and nothing may be skipped. Carriage returns are tolerated
        // because `sscanf` stops at the first character a conversion rejects.
        let text = core::str::from_utf8(text).map_err(|_| Error::Grammar {
            detail: "wave: not text".into(),
        })?;
        let mut lines = text.lines();

        let first = lines.next().unwrap_or("");
        let header = parse_header(first);

        let (magic, version, z_samples, x_samples, body) = match header {
            Some((magic, version)) => {
                let dims = lines.next().unwrap_or("");
                let mut it = dims.split(',').map(str::trim);
                let z = parse_count(it.next(), "wave: z sample count")?;
                let x = parse_count(it.next(), "wave: x sample count")?;
                (magic, version, z, x, lines.collect::<Vec<_>>())
            }
            // No header: the loader defaults the grid and reads points from the
            // first line, which is why this restarts from `text`.
            None => (0, 0, 16, 11, text.lines().collect::<Vec<_>>()),
        };

        if z_samples == 0 || z_samples > MAX_SAMPLES || x_samples == 0 || x_samples > MAX_SAMPLES {
            return Err(Error::Invariant {
                what: "wave",
                detail: "grid exceeds the 16x16 the engine's planes hold",
            });
        }

        let want = x_samples * z_samples;
        let mut points = Vec::with_capacity(want);
        for line in body {
            if line.trim().is_empty() {
                continue;
            }
            points.push(parse_point(line, version)?);
            if points.len() == want {
                break;
            }
        }
        if points.len() != want {
            return Err(Error::Grammar {
                detail: format!(
                    "wave: {} points for a {x_samples}x{z_samples} grid",
                    points.len()
                ),
            });
        }

        Ok(Wave {
            magic,
            version,
            z_samples,
            x_samples,
            points,
        })
    }

    /// The point at a given position in the grid, or `None` if out of range.
    pub fn point(&self, x_index: usize, z_index: usize) -> Option<&Point> {
        if x_index >= self.x_samples || z_index >= self.z_samples {
            return None;
        }
        self.points.get(x_index * self.z_samples + z_index)
    }

    /// The point's position with `y` scaled the way the loader scales it.
    pub fn scaled(&self, x_index: usize, z_index: usize, scale: f32) -> Option<[f32; 3]> {
        let p = self.point(x_index, z_index)?;
        Some([p.pos[0], p.pos[1] * scale, p.pos[2]])
    }

    /// The marker-1 points, in the order `FUN_005bc3e0` collects them.
    ///
    /// That walk steps the marker plane with x on the outer loop and z on the
    /// inner, which is this reader's own point order, and gathers
    /// `(x_table[x], z_table[z])` for every point whose marker is 1. The pairs
    /// are then handed to the engine's spline fitter, so they are knots and
    /// values of a curve: a path along the crest.
    ///
    /// Each pair is `[x, z]`, with no `y`. The fit really is two-dimensional —
    /// the fitter takes one value array — so this is a path over the water's
    /// plan view, and the height at any point on it has to come from the grid
    /// separately.
    ///
    /// # What the shipped data guarantees
    ///
    /// Measured over all 27 shipped `.WAVE` files: the number of marker-1
    /// points always equals the number of distinct x columns they occupy, and
    /// the x sequence is always *strictly* increasing — 9 to 14 points out of
    /// 15 columns. So there is at most one marker-1 point per column, which is
    /// what makes these usable as spline knots at all. A fit needs ordered,
    /// distinct knots, and the authors supplied them that way in every file.
    pub fn marker_path(&self) -> Vec<[f32; 2]> {
        self.points
            .iter()
            .filter(|p| p.marker == 1)
            .map(|p| [p.pos[0], p.pos[2]])
            .collect()
    }

    /// Fit the engine's spline through [`Wave::marker_path`] — **the rider's
    /// line**.
    ///
    /// `FUN_005c22b0` computes the point the rider's body is constrained
    /// toward each frame, and it does so by binary-searching the marker-1 knot
    /// table (`DAT_00949078`, count `DAT_0092c654`) and Horner-ing the
    /// marker-1 spline's coefficients (`0x951178`, `0x9511b8`, `0x9511f8`,
    /// `0x951238` — the same tables `0x5bc72b` fits). So this curve is what
    /// holds a surfer on the wave.
    ///
    /// **This fit is not the engine's.** `FUN_005bc3e0` fits the column's x
    /// knot against the point's *row parameter* (`0..n-1`, since `0x68421c`
    /// is 0), not its own `(x, z)`, and pads the ends out to the first and
    /// last x knot (WAVE_QUERY.md, "FUN_005c22b0"). The engine's ride line is
    /// `crate::engine::surface::WaveSetup::ride`, which reproduces the
    /// recorded tables bit for bit. This curve is kept as a plan-view path.
    ///
    /// The corpus test `the_marker_path_is_a_line_on_the_wave` checks the
    /// prediction that follows: across all 27 shipped waves, the fitted z at
    /// any crest position lands inside the face at that position. A ride line
    /// off the wave would be meaningless, so that is a reading this data could
    /// have refuted.
    ///
    /// Returns `None` when a file has fewer than three marker-1 points, which
    /// no shipped file does. Knots are de-duplicated first, the way the
    /// engine's own fit sites do, although the shipped corpus never needs it.
    pub fn marker_spline(&self) -> Option<crate::spline::Spline> {
        let path = self.marker_path();
        if path.len() < 3 {
            return None;
        }
        let xs: Vec<f32> = path.iter().map(|p| p[0]).collect();
        let zs: Vec<f32> = path.iter().map(|p| p[1]).collect();
        crate::spline::Spline::fit(&crate::spline::Spline::dedup_knots(&xs), &zs).ok()
    }

    /// The points carrying marker `m`, as grid indices paired with position.
    ///
    /// Markers 2 and 3 are read differently from marker 1: the engine tracks
    /// only the lowest and highest x *index* at which each appears, plus the z
    /// position, which it binary-searches back into a z index. So each one
    /// delimits a span of the crest rather than tracing a curve. They are
    /// distinguished from one another but not named by anything in the loader.
    ///
    /// Every shipped file carries exactly 5 marker-2 points and exactly 2
    /// marker-3 points — rigid counts across all 27, so the structure is
    /// authored deliberately rather than incidental.
    pub fn marker_points(&self, m: u8) -> Vec<(usize, usize, [f32; 3])> {
        let mut out = Vec::new();
        for xi in 0..self.x_samples {
            for zi in 0..self.z_samples {
                if let Some(p) = self.point(xi, zi).filter(|p| p.marker == m) {
                    out.push((xi, zi, p.pos));
                }
            }
        }
        out
    }

    /// The four crest positions that band the wave into zones.
    ///
    /// `FUN_005c0030` compares the breaking line against four thresholds and
    /// writes a **zone id and a blend weight** per column into a second array
    /// at `DAT_0090cec0` — a "how broken is this column" signal, separate
    /// from the geometry. It is **not** the zone the surface query writes
    /// (`M+0xa48`): that is the authored region value at the solved, rounded
    /// grid cell, plus the zone-15/16 override (WAVE_QUERY.md; ported in
    /// `crate::engine::surface`).
    ///
    /// The thresholds come from the marker planes, and the shipped data makes
    /// that plain: **every one of the 27 waves** puts marker 2 on columns 2 to
    /// 6 and marker 3 on columns 7 to 8. Identical in column terms across the
    /// whole corpus, so they are structure rather than per-beach tuning, and
    /// the four x coordinates at those columns are the bands.
    ///
    /// Returns `None` if either marker is missing.
    pub fn zone_thresholds(&self) -> Option<[f32; 4]> {
        let (a0, a1) = self.marker_span(2)?;
        let (b0, b1) = self.marker_span(3)?;
        let x = |i: usize| self.point(i, 0).map(|p| p.pos[0]);
        Some([x(a0)?, x(a1)?, x(b0)?, x(b1)?])
    }

    /// Which zone a breaking-line value falls in, and how far through it.
    ///
    /// Reproduces the classification in `FUN_005c0030`:
    ///
    /// ```text
    /// line <= t0        -> zone 0   (outside the bands)
    /// t0 < line <= t1   -> zone 2
    /// t1 < line <  t2   -> zone 3, weight 1 - (line - t1) / (t2 - t1)
    /// t2 < line <  t3   -> zone 1, weight 1 - (line - t2) / (t3 - t2)
    /// line >= t3        -> zone 0
    /// ```
    ///
    /// The outer test in the original reads
    /// `line <= t0 || (line < t1) == (line == t1)`, and that second clause is
    /// Ghidra's idiom for `line > t1` — so zone 2 is the band *between* the
    /// first two thresholds, not everything above the last. Reading it as
    /// "above the top threshold" puts two thirds of the crest permanently in
    /// foam.
    ///
    /// The weight runs 1 down to 0 across each band, which is what makes the
    /// boundary a gradient rather than a hard edge.
    pub fn zone_at(&self, line: f32, thresholds: [f32; 4]) -> (u8, f32) {
        let [t0, t1, t2, t3] = thresholds;
        if line <= t0 {
            return (0, 0.0);
        }
        if line <= t1 {
            return (2, 0.0);
        }
        if line > t1 && line < t2 {
            let span = t2 - t1;
            let w = if span.abs() > f32::EPSILON {
                1.0 - (line - t1) / span
            } else {
                0.0
            };
            (3, w.clamp(0.0, 1.0))
        } else if line > t2 && line < t3 {
            let span = t3 - t2;
            let w = if span.abs() > f32::EPSILON {
                1.0 - (line - t2) / span
            } else {
                0.0
            };
            (1, w.clamp(0.0, 1.0))
        } else {
            (0, 0.0)
        }
    }

    /// The span of x indices over which marker `m` appears, as the engine
    /// records it, or `None` if it appears nowhere.
    pub fn marker_span(&self, m: u8) -> Option<(usize, usize)> {
        let pts = self.marker_points(m);
        let lo = pts.iter().map(|p| p.0).min()?;
        let hi = pts.iter().map(|p| p.0).max()?;
        Some((lo, hi))
    }

    /// The part of the grid the wave actually occupies, as `(min, max)`.
    ///
    /// A `.WAVE` grid is mostly flat water: Jaws spans 210 units along the
    /// crest and 60 offshore, but carries its whole 8.7 units of height in
    /// about 9 units of z, and its first and last columns are **identically
    /// zero**. Framing a camera on the full grid therefore shows a flat sheet
    /// with a bump, while framing on this box shows a wave.
    ///
    /// The box covers every point whose height is at least `fraction` of the
    /// grid's peak deviation from the still-water line, padded by one grid
    /// step so the surrounding flat water still reads.
    pub fn active_bounds(&self, scale: f32, fraction: f32) -> ([f32; 3], [f32; 3]) {
        let peak = self
            .points
            .iter()
            .fold(0.0f32, |m, p| m.max((p.pos[1] * scale).abs()));
        let cut = peak * fraction;
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut found = false;
        for p in &self.points {
            if (p.pos[1] * scale).abs() < cut {
                continue;
            }
            found = true;
            for i in 0..3 {
                let v = if i == 1 { p.pos[i] * scale } else { p.pos[i] };
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
            }
        }
        if !found {
            // A flat beach such as OPEN SEA: fall back to the whole grid.
            for p in &self.points {
                for i in 0..3 {
                    let v = if i == 1 { p.pos[i] * scale } else { p.pos[i] };
                    lo[i] = lo[i].min(v);
                    hi[i] = hi[i].max(v);
                }
            }
        }
        // One grid step of padding on each axis in the plane.
        for i in [0usize, 2] {
            let pad = (hi[i] - lo[i]) * 0.1;
            lo[i] -= pad;
            hi[i] += pad;
        }
        (lo, hi)
    }

    /// `max(y) - min(y)` over the scaled grid: the wave's height, exactly as
    /// the loader records it.
    pub fn height_span(&self, scale: f32) -> f32 {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for p in &self.points {
            let y = p.pos[1] * scale;
            lo = lo.min(y);
            hi = hi.max(y);
        }
        hi - lo
    }
}

/// `"%x, %d"` over the first line. `None` when it would not yield two fields,
/// which sends the loader down its headerless path.
fn parse_header(line: &str) -> Option<(u32, u32)> {
    let mut it = line.split(',').map(str::trim);
    let magic = u32::from_str_radix(it.next()?, 16).ok()?;
    let version = it.next()?.parse::<u32>().ok()?;
    Some((magic, version))
}

fn parse_count(field: Option<&str>, what: &'static str) -> Result<usize> {
    field
        .and_then(|f| f.parse::<usize>().ok())
        .ok_or(Error::Invariant {
            what,
            detail: "not a count",
        })
}

fn parse_point(line: &str, version: u32) -> Result<Point> {
    let mut it = line.split(',').map(str::trim);
    let bad = || Error::Grammar {
        detail: format!("wave: cannot read point from {line:?}"),
    };
    let mut next_f32 = || -> Result<f32> {
        it.next()
            .ok_or_else(bad)?
            .parse::<f32>()
            .map_err(|_| bad())
    };
    let pos = [next_f32()?, next_f32()?, next_f32()?];
    let mut next_u8 = || -> Result<u8> {
        let v = it
            .next()
            .ok_or_else(bad)?
            .parse::<i32>()
            .map_err(|_| bad())?;
        u8::try_from(v).map_err(|_| bad())
    };
    let region = next_u8()?;
    let marker = next_u8()?;
    // Below version 2 the line stops here and the engine keeps its defaults.
    let tint = if version < 2 {
        [128; 4]
    } else {
        [next_u8()?, next_u8()?, next_u8()?, next_u8()?]
    };
    Ok(Point {
        pos,
        region,
        marker,
        tint,
    })
}

/// One row of a `.BEACH` file: a wave the player can be given.
///
/// The columns are named by the file's own header comment:
/// `wave <score> <.wave> <.break> <wavedata> <scale> <duration>`, followed by
/// one more number the comment does not name.
#[derive(Debug, Clone)]
pub struct BeachWave {
    /// `A`, `B` or `C`. The front end calls these "(Bonus) Wave A" and so on.
    pub score: String,
    /// The `.WAVE` grid to load.
    pub wave: String,
    /// The `.BREAK` script that drives it.
    pub brk: String,
    /// The `wavedata` set to use.
    pub wavedata: String,
    /// The factor the loader multiplies every y by.
    pub scale: f32,
    /// Column 6. The file's header comment calls this seconds, but it is
    /// **not** the wave's life: the parser at `0x4aa730` sends it to
    /// `FUN_005c2830(counter, value)`, indexed by a per-`wave`-line counter,
    /// and what that does is unresolved. Values run 0.3 to 1.4, which could
    /// not be a ride length in seconds anyway.
    pub duration: f32,
    /// Column 7, which the header comment does not name: the wave's **life in
    /// seconds**.
    ///
    /// This is the value the parser passes to `FUN_005bda70` as `param_6`,
    /// which stores it to field 0 of the wave slot — the quantity
    /// `FUN_005bdd10` reads as the wave's end time. It is **1000** in every
    /// shipped row, so in practice a sentinel meaning the wave never expires:
    /// the phase layout comes out 5 seconds building, ~990 standing, and a
    /// closing sweep that never runs.
    ///
    /// The 15-second floor `_DAT_006840e8` therefore never binds on shipped
    /// data.
    pub life: f32,
    /// Any further trailing columns.
    pub rest: Vec<String>,
}

/// Parse a `.BEACH` wave table. `//` starts a comment; blank lines and lines
/// whose first token is not `wave` are skipped.
///
/// Those skipped lines are not noise. A `.BEACH` may also carry `spawn` and
/// `billboard` commands in the same vocabulary as a `.BREAK` -- `SEBASTIAN`
/// builds its whole pier that way, eleven `spawn static_entity` lines placing
/// `SEBASTIAN_PIER`, `_EXTRA`, `_MIDDLE` and `_END` sections along z. That
/// also accounts for the only four `animid` values in the entity corpus that
/// never resolved to an animation node: `PIER`, `PIER_EXTRA`, `PIER_MIDDLE`
/// and `PIER_END` are the suffixes of those runtime spawn names, so they are
/// matched against something constructed at load time rather than shipped.
/// Reading those commands is a separate job from the wave table, and this
/// function does not attempt it.
pub fn parse_beach(text: &[u8]) -> Result<Vec<BeachWave>> {
    let text = core::str::from_utf8(text).map_err(|_| Error::Grammar {
        detail: "beach: not text".into(),
    })?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("").trim();
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.first() != Some(&"wave") {
            continue;
        }
        if f.len() < 7 {
            return Err(Error::Grammar {
                detail: format!("beach: {} columns in {line:?}", f.len()),
            });
        }
        let num = |s: &str| -> Result<f32> {
            s.parse::<f32>().map_err(|_| Error::Grammar {
                detail: format!("beach: {s:?} is not a number"),
            })
        };
        out.push(BeachWave {
            score: f[1].to_string(),
            wave: f[2].to_string(),
            brk: f[3].to_string(),
            wavedata: f[4].to_string(),
            scale: num(f[5])?,
            duration: num(f[6])?,
            life: f.get(7).and_then(|v| v.parse().ok()).unwrap_or(0.0),
            rest: f[7..].iter().map(|s| s.to_string()).collect(),
        });
    }
    Ok(out)
}

/// The grid name `FUN_005bb0f0` registers for a `.BEACH` with no `wave` line
/// (CAMERA.md section 10). No stash ships `default.wave`, so such a beach
/// always takes the level-name fallback of [`resolve_wave_file`].
pub const DEFAULT_WAVE: &str = "default";

/// The two `.WAVE` names `FUN_005bb1e0` tries for grid name `wave`, in its
/// order: `<wave>.WAVE` (`0x5bb26f`, looked up at `0x5bb2bd`), then
/// `<level_name>.WAVE` (`0x5bb288`, looked up at `0x5bb2d4` only if the first
/// fails). `wave` is the `.BEACH` row's wave column, or [`DEFAULT_WAVE`] when
/// the beach has none; `level_name` is BEACHDATA column 1
/// ([`crate::beachdata::Beach::level_name`]). The engine appends `.wave`;
/// stash lookup is case-insensitive, so the upper-case suffix here names the
/// same entry.
pub fn wave_file_candidates(wave: &str, level_name: &str) -> [String; 2] {
    [format!("{wave}.WAVE"), format!("{level_name}.WAVE")]
}

/// The `.WAVE` file `FUN_005bb1e0` loads for grid name `wave` on the level
/// named `level_name`, given a lookup `exists` (case-insensitive, as the
/// stash's is): the first of [`wave_file_candidates`] that exists, else
/// `None` (the engine zeroes the slot: no wave).
///
/// TEAEVE: its `.BEACH` names `teaeve`, no stash holds `TEAEVE.WAVE`, and
/// column 1 is `TEA EVE`, so it loads `TEA EVE.WAVE`. OPENSEA has no `wave`
/// line: `default.WAVE` misses and `OPEN SEA.WAVE` loads.
pub fn resolve_wave_file(
    wave: &str,
    level_name: &str,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    wave_file_candidates(wave, level_name)
        .into_iter()
        .find(|name| exists(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_column_wins_and_the_level_name_is_the_fallback() {
        let stash = ["TEA EVE.WAVE", "TEAHUPOO.WAVE", "OPEN SEA.WAVE"];
        let exists = |n: &str| stash.iter().any(|s| s.eq_ignore_ascii_case(n));
        assert_eq!(
            resolve_wave_file("teahupoo", "TEA EVE", exists).as_deref(),
            Some("teahupoo.WAVE")
        );
        assert_eq!(
            resolve_wave_file("teaeve", "TEA EVE", exists).as_deref(),
            Some("TEA EVE.WAVE")
        );
        assert_eq!(
            resolve_wave_file(DEFAULT_WAVE, "OPEN SEA", exists).as_deref(),
            Some("OPEN SEA.WAVE")
        );
        assert_eq!(resolve_wave_file("nowhere", "NOWHERE", exists), None);
    }
}
