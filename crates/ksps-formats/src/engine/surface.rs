//! The wave surface query: where the real game puts a point on the wave.
//!
//! A port of the main board-update query (`FUN_005c25d0` and the solve
//! `FUN_005c0cd0` under it) and of the ride-line target (`FUN_005c22b0`), as
//! `tools/compare/WAVE_QUERY.md` describes them, with every operation rounded
//! to `f32` in the binary's own order. The game runs the x87 at 24-bit
//! precision, so the order matters to the last bit: the same formulas in f64
//! miss the recorded breaking line by up to 4e-4.
//!
//! Everything the query reads is rebuilt here from the shipped `.BEACH`,
//! `.WAVE` and `WAVEDATA.DAT` ([`WaveSetup`]) or taken from the recorded wave
//! globals ([`WaveGlobals`]); nothing is copied from the game.

use std::path::{Path, PathBuf};

use super::state::WaveGlobals;
use crate::breakfile::{BreakScript, MODE_PARAMS, MULTIPLIERS};
use crate::beachdata::Beach as BeachRow;
use crate::wave::{BeachWave, Wave, DEFAULT_WAVE};
use crate::install::{DirInstall, Install, st2_paths};
use crate::{Error, Result};

// ---------------------------------------------------------------------------
// The engine's natural cubic, in f32
// ---------------------------------------------------------------------------

/// A natural cubic in the engine's layout: knots and four coefficient arrays
/// (cubic, quadratic, linear, constant), each segment starting at its knot.
#[derive(Debug, Clone, PartialEq)]
pub struct Cubic {
    pub knots: Vec<f32>,
    pub c3: Vec<f32>,
    pub c2: Vec<f32>,
    pub c1: Vec<f32>,
    pub c0: Vec<f32>,
}

/// `FUN_004f0b30` with every operation rounded to f32, in its own order.
///
/// Returns the four coefficient arrays (cubic, quadratic, linear, constant).
/// The slots at index `n-1` are the ones the engine leaves stale; here they
/// hold what the sweep leaves (`c2[n-1] = 0`, `c0[n-1] = y[n-1]`), which no
/// segment search can select.
pub fn fit32(x: &[f32], y: &[f32]) -> [Vec<f32>; 4] {
    let n = x.len();
    assert!(n >= 3 && y.len() == n, "fit32 needs n >= 3 matching knots");
    // b holds h, a holds the slopes, until the back substitution.
    let mut b = vec![0.0f32; n];
    let mut a = vec![0.0f32; n];
    let mut c = vec![0.0f32; n];
    let mut d = vec![0.0f32; n];
    b[0] = x[1] - x[0];
    a[0] = (y[1] - y[0]) / b[0];
    b[1] = x[2] - x[1];
    a[1] = (y[2] - y[1]) / b[1];
    d[0] = 0.0;
    let s = b[1] + b[0];
    let mut g = 1.0 / (s + s);
    c[1] = ((a[1] - a[0]) * 3.0) * g;
    for i in 2..n - 1 {
        b[i] = x[i + 1] - x[i];
        a[i] = (y[i + 1] - y[i]) / b[i];
        let gh = g * b[i - 1];
        d[i - 1] = gh;
        let s = b[i] + b[i - 1];
        g = 1.0 / ((s + s) - gh * b[i - 1]);
        c[i] = ((a[i] - a[i - 1]) * 3.0 - c[i - 1] * b[i - 1]) * g;
    }
    d[n - 2] = 0.0;
    c[n - 1] = 0.0;
    for i in (1..n - 1).rev() {
        let ci = c[i] - d[i] * c[i + 1];
        c[i] = ci;
        d[i] = (c[i + 1] - ci) / (b[i] * 3.0);
        b[i] = a[i] - (((ci + ci) + c[i + 1]) * b[i]) * THIRD;
        a[i] = y[i];
    }
    c[0] = 0.0;
    d[0] = c[1] / (b[0] * 3.0);
    b[0] = a[0] - (c[1] * b[0]) * THIRD;
    a[0] = y[0];
    a[n - 1] = y[n - 1];
    [d, c, b, a]
}

/// `0x62fc24`, the fit's `1/3`.
const THIRD: f32 = 0.333_333_34;

impl Cubic {
    pub fn fit(x: &[f32], y: &[f32]) -> Cubic {
        let [c3, c2, c1, c0] = fit32(x, y);
        Cubic {
            knots: x.to_vec(),
            c3,
            c2,
            c1,
            c0,
        }
    }

    /// The segment the engine's halving search picks: `lo = 0`, `hi = n-1`,
    /// `lo` moves up while `t > knot[mid]`.
    pub fn seg(&self, t: f32) -> usize {
        seg(&self.knots, self.knots.len(), t)
    }

    /// `((c3 u + c2) u + c1) u + c0`.
    pub fn eval(&self, t: f32) -> f32 {
        let i = self.seg(t);
        let u = t - self.knots[i];
        ((self.c3[i] * u + self.c2[i]) * u + self.c1[i]) * u + self.c0[i]
    }

    /// `((u c3) 3 + 2 c2) u + c1`.
    pub fn deriv(&self, t: f32) -> f32 {
        let i = self.seg(t);
        let u = t - self.knots[i];
        let c2 = self.c2[i];
        ((u * self.c3[i]) * 3.0 + (c2 + c2)) * u + self.c1[i]
    }

    /// The last knot.
    pub fn span(&self) -> f32 {
        self.knots[self.knots.len() - 1]
    }
}

/// The halving search used throughout: `lo = 0`, `hi = count - 1`, and `lo`
/// moves up while `t > knot[mid]` (a NaN moves `hi`).
fn seg(knots: &[f32], count: usize, t: f32) -> usize {
    let mut lo = 0usize;
    let mut hi = count.saturating_sub(1);
    while hi > lo + 1 {
        let mid = (lo + hi) / 2;
        if t > knots[mid] {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// `FUN_00607c74`: truncate to an integer; out of range gives the x87
/// "integer indefinite".
fn ftol(v: f32) -> i32 {
    if v.is_finite() && v > -2_147_483_648.0 && v < 2_147_483_648.0 {
        v.trunc() as i32
    } else {
        i32::MIN
    }
}

// ---------------------------------------------------------------------------
// The cross-section buffer
// ---------------------------------------------------------------------------

/// The 512-byte cross-section buffer (`buf`): Y then Z, each as cubic,
/// quadratic, linear and constant arrays of 16, over the row knots.
pub type Section = [f32; 128];

/// Offsets of the eight arrays in a [`Section`].
const Y3: usize = 0;
const Y2: usize = 16;
const Y1: usize = 32;
const Y0: usize = 48;
const Z3: usize = 64;
const Z2: usize = 80;
const Z1: usize = 96;
const Z0: usize = 112;

/// Value of the y (`base` 0) or z (`base` 64) curve of a section at `t`.
fn sec_val(s: &Section, knots: &[f32], n: usize, base: usize, t: f32) -> f32 {
    let i = seg(knots, n, t);
    let u = t - knots[i];
    ((s[base + i] * u + s[base + 16 + i]) * u + s[base + 32 + i]) * u + s[base + 48 + i]
}

/// A section's `(y, z)` at row parameter `t`: the point `FUN_005be520`'s
/// splines give there (for drawing the surface the query solves on).
pub fn section_point(setup: &WaveSetup, s: &Section, t: f32) -> (f32, f32) {
    let (k, n) = (&setup.row_knots, setup.rows);
    (sec_val(s, k, n, Y3, t), sec_val(s, k, n, Z3, t))
}

/// First derivative, `((u c3) 3 + 2 c2) u + c1`.
fn sec_d1(s: &Section, knots: &[f32], n: usize, base: usize, t: f32) -> f32 {
    let i = seg(knots, n, t);
    let u = t - knots[i];
    let c2 = s[base + 16 + i];
    ((u * s[base + i]) * 3.0 + (c2 + c2)) * u + s[base + 32 + i]
}

/// Second derivative, `(u c3) 6 + 2 c2`.
fn sec_d2(s: &Section, knots: &[f32], n: usize, base: usize, t: f32) -> f32 {
    let i = seg(knots, n, t);
    let u = t - knots[i];
    let c2 = s[base + 16 + i];
    (u * s[base + i]) * 6.0 + (c2 + c2)
}

// ---------------------------------------------------------------------------
// Break-mode objects and the ripple
// ---------------------------------------------------------------------------

/// One break-mode object (or the ripple, which has the same shape), as its
/// vtable slot 0 (`0x5c6a60` / `0x5c6f10`) builds it.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeObject {
    /// The curve: knots `+0x1c0`, coefficients `+0x1f0..`.
    pub curve: Cubic,
    /// `+0x250`.
    pub origin: f32,
    /// Tongue only: the second shape, `+0x25c..`.
    pub second: Option<Cubic>,
}

/// Rebuild a mode object's curve from the index-to-x spline: `delta` times
/// the multipliers for knots and values, the last repeated knot raised by
/// `delta`, `origin = v2 - raised`.
fn build_mode_object(
    index: &Cubic,
    samples: [f32; 2],
    second: Option<([f32; 6], [f32; 6])>,
) -> ModeObject {
    let at = |c: f32| index.eval(map_index(&index.knots, c));
    let v1 = at(samples[0]);
    let v2 = at(samples[1]);
    let delta = v2 - v1;
    let mut knots = [0.0f32; 6];
    let mut values = [0.0f32; 6];
    let mut last = 0usize;
    for i in 0..6 {
        let v = delta * MULTIPLIERS[i];
        values[i] = v;
        knots[i] = v;
        if i > 0 && values[i] == values[i - 1] {
            last = i;
        }
    }
    let raised = delta + knots[last];
    knots[last] = raised;
    let origin = v2 - raised;
    let second = second.map(|(a, b)| {
        let k: Vec<f32> = a.iter().map(|&c| at(c)).collect();
        let v: Vec<f32> = b.iter().map(|&c| at(c)).collect();
        Cubic::fit(&k, &v)
    });
    ModeObject {
        curve: Cubic::fit(&knots, &values),
        origin,
        second,
    }
}

/// `FUN_005be270`: linear interpolation of the index knot table.
fn map_index(knots: &[f32], t: f32) -> f32 {
    let i = ftol(t).max(0) as usize;
    let k = |j: usize| knots.get(j).copied().unwrap_or(0.0);
    let f = t - i as f32;
    (1.0 - f) * k(i) + f * k(i + 1)
}

// ---------------------------------------------------------------------------
// WaveSetup
// ---------------------------------------------------------------------------

/// Everything the query reads that the loader builds from the shipped files
/// for one wave of one beach.
#[derive(Debug, Clone)]
pub struct WaveSetup {
    /// The `.BEACH` stem, upper case.
    pub beach: String,
    /// The `.BEACH` row (`rw_wave`).
    pub wave_slot: u32,
    pub row: BeachWave,
    pub grid: Wave,
    /// The `.BREAK` script named by the row, when it could be read.
    pub breaks: Option<BreakScript>,
    pub cols: usize,
    pub rows: usize,
    /// `0x6840b4..0x6840c0`.
    pub xlo: f32,
    pub xhi: f32,
    pub zlo: f32,
    pub zhi: f32,
    /// `0x949848`: x of row 0, each column.
    pub x_knots: Vec<f32>,
    /// `0x951b78`: `0..rows-1`.
    pub row_knots: Vec<f32>,
    /// `0x94ee00`: per row, the cubic in x through that row's (scaled) y.
    pub rows_y: Vec<Cubic>,
    /// `0x94fe00`: per row, the cubic in x through that row's z.
    pub rows_z: Vec<Cubic>,
    /// `0x9496a0`: the rest spline, z of column 0 over the row knots.
    pub rest: Cubic,
    /// `0x9385c8`: column index to x.
    pub index_to_x: Cubic,
    /// `0x949078` / `0x951178`: the marker-1 ride line, x to row parameter.
    pub ride: Cubic,
    /// `0x90e6a4`.
    pub t_star: f32,
    /// Grid x of marker records 15, 17 and 40 (columns 0, 6 and 4.6).
    pub marker_x: [f32; 3],
    /// Marker records 41 and 42: their static `(column, row)` parameters,
    /// [`MARKER_FOAM_BOX`]. The corners of the foam box ([`Self::foam_box`]).
    pub foam_markers: [[f32; 2]; 2],
    /// The `.WAVE` file the grid was read from, as
    /// [`crate::wave::resolve_wave_file`] picked it (`TEA EVE.WAVE` for
    /// TEAEVE). [`WaveSetup::build`] gives `<row.wave>.WAVE`.
    pub wave_file: String,
    /// The slot's zone plane, `[row][col]`.
    pub zones: Vec<u32>,
    /// The scaled y plane, `[row][col]`, as the slot holds it.
    pub plane_y: Vec<f32>,
    /// The ripple object.
    pub ripple: ModeObject,
    /// The six break-mode objects, Rush .. BigTongue.
    pub modes: Vec<ModeObject>,
    /// `WAVEDATA.DAT` slots 10..13: offset amp, offset rate, scale amp, scale rate.
    pub osc: [f32; 4],
    /// Slots 6..9: SpeedX, SpeedZ and their eases.
    pub speeds: [f32; 4],
    /// The beach's `BEACHDATA.DAT` row (SYSTEM.ST2), when [`WaveSetup::load`]
    /// found it: the rider's per-beach constants (`FUN_004add10`) and the
    /// break direction. `None` from [`WaveSetup::build`].
    pub beach_row: Option<crate::beachdata::Beach>,
    /// The beach's row index in the beach table, the session's level word
    /// `[*0x71bff4 + 0x268]`. `None` from [`WaveSetup::build`].
    pub level: Option<u32>,
    /// The crash table `0x66fa38` (codes 0..`0x14`, 19 dwords each) read from
    /// the install's executable by [`WaveSetup::load`] (LIMITS.md section
    /// 3.1). `None` from [`WaveSetup::build`] or when no executable of the
    /// expected build was found.
    pub crash_table: Option<Vec<[u32; 19]>>,
    /// Clip id to clip length (the `.ANMX` header `+0x10` of the animation
    /// manifest 0 of `REPLAY8.RPL` names), read from the install by
    /// [`WaveSetup::load`] (TAKEOFF.md 3.2). `None` from
    /// [`WaveSetup::build`] or when the install has no `REPLAY8.RPL`.
    pub clip_lengths: Option<std::sync::Arc<std::collections::BTreeMap<u16, f32>>>,
    /// Clip id to its root height (the `.ANMX` header `+0xc`, the
    /// controller's `+0x6c`), from the same files.
    pub clip_roots: Option<std::sync::Arc<std::collections::BTreeMap<u16, f32>>>,
    /// Clip id to the pelvis and root position streams
    /// ([`super::takeoff::ClipPose`]), from the same files
    /// (the pelvis bone the wipe-out reads, LIMITS.md 3.5).
    pub clip_pelvis: Option<std::sync::Arc<std::collections::BTreeMap<u16, super::takeoff::ClipPose>>>,
    /// The trick table (TRICK.md 3: the exe's columns and `TRICKDATA.DAT`
    /// from `SYSTEM.ST2`), read from the install by [`WaveSetup::load`].
    pub tricks: Option<std::sync::Arc<super::trick::TrickTable>>,
    /// The score's constants from the install's scoring table (SCORE.md 3),
    /// read by [`WaveSetup::load`]. `None` without a table.
    pub tuning: Option<std::sync::Arc<super::points::Tuning>>,
    /// The row's whole `WAVEDATA.DAT` record, as the wave build copies it
    /// (`wave2 +0x68dc`, slot `i` at `+4i`): the timeline's speeds and grid
    /// scales (WAVE_TIMELINE.md section 2) and the words the rider reads.
    /// `None` from [`WaveSetup::build`].
    pub wavedata: Option<crate::wavedata::Record>,
    /// How many `wave` rows the `.BEACH` has (`[0x952a28]`, the respawn's
    /// wave cycle). [`WaveSetup::build`] gives `wave_slot + 1`.
    pub beach_rows: u32,
}

/// Marker column parameters for records 15, 17 and 40 (WAVE_QUERY.md).
const MARKER_COLUMNS: [f32; 3] = [0.0, 6.0, 4.6];

/// Marker records 41 and 42 as `(index, column, row)`: the static
/// parameters the initialiser stores through `FUN_005b9fd0` (record 41 at
/// `0x952788`, pushed at `0x5b9e71`/`0x5b9e76`: `(3.0, 3.0)`; record 42 at
/// `0x9527a8`, `0x5b9e85`/`0x5b9e8a`: `(7.0, 8.0)`). The foam pass
/// `FUN_005bbf80` truncates them into the grid box of foam mode 1
/// (WAVEMESH.md section 4).
pub const MARKER_FOAM_BOX: [(usize, f32, f32); 2] = [(41, 3.0, 3.0), (42, 7.0, 8.0)];

impl WaveSetup {
    /// Load wave `wave_slot` (the `.BEACH` row) of `beach` from an install.
    /// `game_dir` may be the install root or any directory under it that
    /// holds the `.ST2` stashes.
    pub fn load(game_dir: &Path, beach: &str, wave_slot: u32) -> Result<WaveSetup> {
        WaveSetup::load_in(&DirInstall::new(game_dir), beach, wave_slot)
    }

    /// [`WaveSetup::load`] over any install.
    pub fn load_in(inst: &dyn Install, beach: &str, wave_slot: u32) -> Result<WaveSetup> {
        let want = beach.to_ascii_uppercase().replace(' ', "");
        let mut stashes: Vec<PathBuf> = st2_paths(inst).into_iter().map(PathBuf::from).collect();
        // Visit the beach's own stash and the small top-level ones first.
        stashes.sort_by_key(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_ascii_uppercase())
                .unwrap_or_default();
            let own = !stem.is_empty() && want.starts_with(&stem);
            (!own, p.components().count(), p.clone())
        });
        // Every level file seen, by upper-case base name: which one is this
        // level's needs the level table, which may come from a later stash.
        let mut beach_files: Vec<(String, Vec<u8>)> = Vec::new();
        // The derived tables carry the two system files, so a stash that
        // holds one beach is enough; without them the stashes are scanned.
        let packed = inst.pack_tables();
        let mut wavedata_text: Option<Vec<u8>> = packed
            .and_then(|t| t.wavedata())
            .map(|b| b.to_vec());
        let mut beach_table: Option<Vec<BeachRow>> = packed
            .and_then(|t| t.beachdata())
            .and_then(|b| crate::beachdata::parse(&b).ok());
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for path in &stashes {
            let Some(bytes) = inst.read(&path.to_string_lossy()) else {
                continue;
            };
            let Ok(stash) = crate::st2::Stash::parse(&bytes) else {
                continue;
            };
            for e in &stash.entries {
                let Ok(name) = e.name() else { continue };
                let upper = name.to_ascii_uppercase();
                let base = upper
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&upper)
                    .to_string();
                let keep = base.ends_with(".WAVE") || base.ends_with(".BREAK");
                if base.ends_with(LEVEL_EXT) {
                    if let Ok(p) = stash.payload(e) {
                        beach_files.push((base, p.to_vec()));
                    }
                } else if base == "WAVEDATA.DAT" && wavedata_text.is_none() {
                    wavedata_text = stash.payload(e).ok().map(<[u8]>::to_vec);
                } else if base == "BEACHDATA.DAT" && beach_table.is_none() {
                    beach_table = stash
                        .payload(e)
                        .ok()
                        .and_then(|t| crate::beachdata::parse(t).ok());
                } else if keep {
                    if let Ok(p) = stash.payload(e) {
                        files.push((base, p.to_vec()));
                    }
                }
            }
            if wavedata_text.is_some()
                && beach_table.is_some()
                && pick_beach_file(&beach_files, beach_table.as_deref(), &want).is_some()
            {
                break;
            }
        }
        let beach_row = beach_table
            .as_deref()
            .and_then(|rows| find_beach_row(rows, beach))
            .cloned();
        let beach_text = pick_beach_file(&beach_files, beach_table.as_deref(), &want)
            .ok_or_else(|| Error::Grammar {
                detail: format!("no {want}{LEVEL_EXT} in the install"),
            })?;
        let wavedata_text = wavedata_text.ok_or_else(|| Error::Grammar {
            detail: "no WAVEDATA.DAT in the install".to_string(),
        })?;
        let mut rows = crate::wave::parse_beach(beach_text)?;
        // FUN_005bb0f0: a level file with no `wave` line (one shipped level
        // has them all commented out) registers one default wave instead.
        if rows.is_empty() {
            rows.push(default_beach_wave());
        }
        let row = rows
            .get(wave_slot as usize)
            .cloned()
            .ok_or_else(|| Error::Grammar {
                detail: format!("{want}{LEVEL_EXT} has no wave row {wave_slot}"),
            })?;
        let find = |name: &str| {
            let n = name.to_ascii_uppercase();
            files
                .iter()
                .find(|(b, _)| *b == n)
                .map(|(_, p)| p.as_slice())
        };
        // The level word +0x268: the row's index in the level table.
        let level = beach_table
            .as_deref()
            .and_then(|rows| {
                let r = find_beach_row(rows, beach)?;
                rows.iter().position(|b| std::ptr::eq(b, r))
            })
            .map(|i| i as u32);
        // FUN_005bb1e0: the row's grid, else the level name's (BEACHDATA
        // column 1), else no wave.
        let level_name = beach_row.as_ref().map_or("", |b| b.level_name());
        let wave_file = crate::wave::resolve_wave_file(&row.wave, level_name, |n| {
            find(n).is_some()
        })
        .ok_or_else(|| Error::Grammar {
            detail: format!("no {}.WAVE (nor {level_name}.WAVE)", row.wave),
        })?;
        let grid = Wave::parse(find(&wave_file).expect("resolved"))?;
        let breaks = find(&format!("{}.BREAK", row.brk)).and_then(|b| BreakScript::parse(b).ok());
        let table = crate::wavedata::parse(&wavedata_text)?;
        // FUN_005bdbc0: the row's name, else BEACHDATA column 0 (its retry
        // with `0x6e9840 + 0x214 * level`), else record 0.
        let by_name = |n: &str| crate::wavedata::find(&table, n);
        let rec = by_name(&row.wavedata)
            .or_else(|| by_name(beach_row.as_ref()?.id()))
            .or_else(|| table.first())
            .ok_or_else(|| Error::Grammar {
                detail: format!("no WAVEDATA record {}", row.wavedata),
            })?;
        let f = |s: usize| rec.float(s).unwrap_or(0.0);
        let osc = [f(10), f(11), f(12), f(13)];
        let speeds = [f(6), f(7), f(8), f(9)];
        let mut setup = WaveSetup::build(want, wave_slot, row, grid, breaks, osc, speeds);
        setup.beach_row = beach_row;
        setup.level = level;
        setup.wave_file = wave_file;
        setup.wavedata = Some(rec.clone());
        setup.beach_rows = rows.len() as u32;
        setup.crash_table = super::limits::load_crash_table(inst.exe_tables().as_ref());
        let clips = super::takeoff::load_clips_in(inst);
        setup.clip_lengths = clips.as_deref().map(super::takeoff::clip_lengths_of);
        setup.clip_roots = clips.as_deref().map(super::takeoff::clip_roots_of);
        setup.clip_pelvis = clips.as_deref().map(super::takeoff::clip_pelvis_of);
        setup.tricks = super::trick::load_table_in(inst);
        setup.tuning = super::points::tuning_of(inst);
        Ok(setup)
    }

    /// Build every table from a parsed grid and its `.BEACH` row.
    pub fn build(
        beach: String,
        wave_slot: u32,
        row: BeachWave,
        grid: Wave,
        breaks: Option<BreakScript>,
        osc: [f32; 4],
        speeds: [f32; 4],
    ) -> WaveSetup {
        let cols = grid.x_samples;
        let rows = grid.z_samples;
        let p = |c: usize, r: usize| grid.point(c, r).expect("in range");
        let x_knots: Vec<f32> = (0..cols).map(|c| p(c, 0).pos[0]).collect();
        let row_knots: Vec<f32> = (0..rows).map(|r| r as f32).collect();
        let scale = row.scale;
        let mut plane_y = vec![0.0f32; rows * cols];
        let mut zones = vec![0u32; rows * cols];
        for r in 0..rows {
            for c in 0..cols {
                plane_y[r * cols + c] = p(c, r).pos[1] * scale;
                zones[r * cols + c] = u32::from(p(c, r).region);
            }
        }
        let rows_y = (0..rows)
            .map(|r| Cubic::fit(&x_knots, &plane_y[r * cols..(r + 1) * cols]))
            .collect();
        let rows_z = (0..rows)
            .map(|r| {
                let zs: Vec<f32> = (0..cols).map(|c| p(c, r).pos[2]).collect();
                Cubic::fit(&x_knots, &zs)
            })
            .collect();
        let rest_z: Vec<f32> = (0..rows).map(|r| p(0, r).pos[2]).collect();
        let rest = Cubic::fit(&row_knots, &rest_z);
        let col_knots: Vec<f32> = (0..cols).map(|c| c as f32).collect();
        let index_to_x = Cubic::fit(&col_knots, &x_knots);
        let xlo = x_knots[0];
        let xhi = x_knots[cols - 1];
        let zlo = p(0, 0).pos[2];
        let zhi = p(0, rows - 1).pos[2];

        // The ride line and t_star, walking the marker plane column-major.
        let mut rk = Vec::new();
        let mut rv = Vec::new();
        let mut t_star = None;
        for c in 0..cols {
            for r in 0..rows {
                match p(c, r).marker {
                    1 => {
                        rk.push(x_knots[c]);
                        rv.push(row_knots[r]);
                    }
                    2 | 3 if t_star.is_none() => t_star = Some(row_knots[r]),
                    _ => {}
                }
            }
        }
        let first_col = (0..cols).find(|&c| (0..rows).any(|r| p(c, r).marker == 1));
        if first_col.is_some_and(|c| c != 0) {
            rk.insert(0, xlo);
            rv.insert(0, rv[0]);
        }
        if rk.last().is_some_and(|&k| k != xhi) {
            rk.push(xhi);
            rv.push(*rv.last().unwrap());
        }
        let ride = if rk.len() >= 3 {
            Cubic::fit(&rk, &rv)
        } else {
            Cubic::fit(&[xlo, 0.5 * (xlo + xhi), xhi], &[0.0; 3])
        };

        let marker_x = MARKER_COLUMNS.map(|c| index_to_x.eval(map_index(&col_knots, c)));
        let foam_markers = MARKER_FOAM_BOX.map(|(_, c, r)| [c, r]);
        let wave_file = format!("{}.WAVE", row.wave);
        let ripple = build_mode_object(&index_to_x, crate::wavemode::RIPPLE_SAMPLE_AT, None);
        let modes = MODE_PARAMS
            .iter()
            .map(|m| build_mode_object(&index_to_x, m.sample_at, m.second_shape))
            .collect();
        WaveSetup {
            beach,
            wave_slot,
            row,
            grid,
            breaks,
            cols,
            rows,
            xlo,
            xhi,
            zlo,
            zhi,
            x_knots,
            row_knots,
            rows_y,
            rows_z,
            rest,
            index_to_x,
            ride,
            t_star: t_star.unwrap_or(0.0),
            marker_x,
            foam_markers,
            wave_file,
            zones,
            plane_y,
            ripple,
            modes,
            osc,
            speeds,
            beach_row: None,
            level: None,
            crash_table: None,
            clip_lengths: None,
            clip_roots: None,
            clip_pelvis: None,
            tricks: None,
            tuning: None,
            wavedata: None,
            beach_rows: wave_slot + 1,
        }
    }

    /// The world point of a marker record, as `FUN_005bcda0` builds the
    /// table at `0x952268` when the wave loads (and `FUN_005c2470` hands out
    /// at record `+8`). `column` and `row` are the record's static
    /// parameters (initialiser `0x5b9a00..`). The x is `index_to_x(column)`,
    /// mirrored through `xlo + xhi` when the break flag is set; y and z are
    /// the cross-section at that (unmirrored) grid x, built with the
    /// oscillators off (`FUN_005be520` with flag 0: scale 1, offset
    /// `[0x62e2b0]` = 0), at row parameter `row`.
    pub fn marker_point(&self, column: f32, row: f32, flip: bool) -> [f32; 3] {
        let col_knots: Vec<f32> = (0..self.cols).map(|c| c as f32).collect();
        let x = self.index_to_x.eval(map_index(&col_knots, column));
        let stored = if flip { (self.xhi + self.xlo) - x } else { x };
        let s = section_scaled(self, x, 1.0, 0.0);
        let (k, n) = (&self.row_knots, self.rows);
        [
            stored,
            sec_val(&s, k, n, Y3, row),
            sec_val(&s, k, n, Z3, row),
        ]
    }

    /// Foam mode 1's grid box (WAVEMESH.md section 4): columns
    /// `trunc(marker 41 column) ..= trunc(marker 42 column)` and rows
    /// `trunc(marker 41 row) ..= trunc(marker 42 row)`, as
    /// `([col_lo, row_lo], [col_hi, row_hi])`. `(3, 3)..(7, 8)` on every
    /// beach, the parameters being static.
    pub fn foam_box(&self) -> ([usize; 2], [usize; 2]) {
        let [[c0, r0], [c1, r1]] = self.foam_markers;
        let t = |v: f32| ftol(v).max(0) as usize;
        ([t(c0), t(r0)], [t(c1), t(r1)])
    }

    /// The marker x `FUN_005c2510` returns: the stored x is mirrored at build
    /// when `flip`, and mirrored back on the way out.
    fn marker(&self, i: usize, flip: bool) -> f32 {
        let m = self.marker_x[i];
        if flip {
            let ext = self.xhi + self.xlo;
            ext - (ext - m)
        } else {
            m
        }
    }
}

/// The level-table row a caller's beach name means: column 0 (the id), else
/// column 1 (the level name, which may carry a space or a hyphen), compared
/// upper case with spaces and hyphens dropped.
fn find_beach_row<'a>(rows: &'a [BeachRow], beach: &str) -> Option<&'a BeachRow> {
    let key = |s: &str| {
        s.chars()
            .filter(|c| *c != ' ' && *c != '-')
            .collect::<String>()
            .to_ascii_uppercase()
    };
    let want = key(beach);
    rows.iter()
        .find(|b| key(b.id()) == want)
        .or_else(|| rows.iter().find(|b| key(b.level_name()) == want))
}

/// The level file's extension, upper case as stash names compare.
const LEVEL_EXT: &str = ".BEACH";

/// This level's file among `files` (upper-case base names). The engine opens
/// `<name>` + [`LEVEL_EXT`] (`FUN_004aa730`, `0x4aa7d3`), the name being
/// level-table column 1 in free play (`FUN_0050e050` copies `FUN_0050df30()`
/// to `0x6edf28`), so a hyphen or space in the level name is in the file
/// name too. Career mode takes the name from its own table (`0x668388`),
/// not modelled. A name with no level-table row (a second wave file of a
/// level) falls back to `<want>` + [`LEVEL_EXT`] with spaces dropped.
fn pick_beach_file<'a>(
    files: &'a [(String, Vec<u8>)],
    table: Option<&[BeachRow]>,
    want: &str,
) -> Option<&'a [u8]> {
    let by_level = table
        .and_then(|rows| find_beach_row(rows, want))
        .map(|b| format!("{}{LEVEL_EXT}", b.level_name().to_ascii_uppercase()))
        .and_then(|name| files.iter().find(|(b, _)| *b == name));
    let wanted = format!("{want}{LEVEL_EXT}");
    by_level
        .or_else(|| files.iter().find(|(b, _)| b.replace(' ', "") == wanted))
        .map(|(_, p)| p.as_slice())
}

/// The wave `FUN_005bb0f0` registers for a level file with no `wave` line,
/// `FUN_005bda70('B', "default", "default", "default", 1.0, 60.0)`: grid,
/// break and wavedata all `default`, scale 1, life 60 (`0x42700000`).
/// `FUN_005c2830` is not called for it, so column 6 stays 0 here.
fn default_beach_wave() -> BeachWave {
    BeachWave {
        score: "B".to_string(),
        wave: DEFAULT_WAVE.to_string(),
        brk: DEFAULT_WAVE.to_string(),
        wavedata: DEFAULT_WAVE.to_string(),
        scale: 1.0,
        duration: 0.0,
        life: 60.0,
        rest: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Wave globals the query reads
// ---------------------------------------------------------------------------

/// The `wave` region words and the `wave2` entries the query uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Globals {
    pub wphase: u32,
    pub wphase_k: f32,
    pub phase: f32,
    pub rate: f32,
    pub wave: u32,
    pub stage: u32,
    pub stage_k: f32,
    pub mode: u32,
    pub flip: bool,
    /// `0x948cac`, the across-wave water speed.
    pub c: f32,
}

impl Globals {
    /// Read from a frame's wave globals. `c` comes from the `wave2` region
    /// when it is there; otherwise it is rebuilt from WAVEDATA and the
    /// current phase (WAVE_QUERY.md "Wave speeds"; the game uses the previous
    /// frame's phase, so this is off by one frame while the wave builds).
    pub fn from_wave(setup: &WaveSetup, w: &WaveGlobals) -> Globals {
        let word = |i: usize| {
            w.raw
                .get(4 * i..4 * i + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let wphase = word(1);
        let wphase_k = f32::from_bits(word(2));
        let c = match w.extra.as_deref().and_then(|e| e.get(0..4)) {
            Some(b) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            None => {
                let (speed_z, ease_z) = (setup.speeds[1], setup.speeds[3]);
                let p = wphase_k;
                match wphase {
                    0 => speed_z * (p * (1.0 + ease_z * (1.0 - p))),
                    2 => speed_z * (1.0 - p),
                    _ => speed_z,
                }
            }
        };
        Globals {
            wphase,
            wphase_k,
            phase: f32::from_bits(word(3)),
            rate: f32::from_bits(word(5)),
            wave: word(8),
            stage: word(9),
            stage_k: f32::from_bits(word(10)),
            mode: word(11),
            flip: word(12) & 0xff != 0,
            c,
        }
    }
}

// ---------------------------------------------------------------------------
// The breaking line, FUN_005be2b0
// ---------------------------------------------------------------------------

/// The span slot 2 reads: through a static pointer that the first caller of
/// each function body sets (`0xcd468c` in `0x5c6df0`, Rush and BigRush;
/// `0xcd4694` in `0x5c6c40`, Surge .. BigTongue). The wave build runs the
/// modes in order, so it is Rush's span for modes 0 and 1 and Surge's for
/// 2..5 (WAVE_TIMELINE.md section 5.3: only that reproduces the recorded
/// BigRush and BigSurge column distributions).
pub fn cached_span(setup: &WaveSetup, mode: u32) -> f32 {
    let first = if mode <= 1 { 0 } else { 2 };
    setup
        .modes
        .get(first)
        .or_else(|| setup.modes.get(mode as usize))
        .map_or(0.0, |o| o.curve.span())
}

/// Slot 2 of a mode object: `(curve(t) + x) - t`, with the cached `span`
/// ([`cached_span`]).
fn slot2(obj: &ModeObject, mode: u32, g: &Globals, x: f32, span: f32) -> f32 {
    let k = g.stage_k;
    let rush = mode <= 1;
    let s = match g.stage {
        1 if rush => 2.0 - k,
        1 => k,
        5 => k + 1.0,
        _ => 1.0,
    };
    let u = (x - obj.origin) + (s - 1.0) * span;
    let t = if u.is_nan() {
        span
    } else if u >= 0.0 {
        if u < span { u } else { span }
    } else {
        0.0
    };
    let i = obj.curve.seg(t);
    let du = t - obj.curve.knots[i];
    let c = &obj.curve;
    (((c.c3[i] * du + c.c2[i]) * du + c.c1[i]) * du + c.c0[i] + x) - t
}

/// Slot 1: the stage blend over slot 2.
fn slot1(obj: &ModeObject, mode: u32, g: &Globals, x: f32, span: f32) -> f32 {
    let k = g.stage_k;
    let slot2 = |obj: &ModeObject, mode: u32, g: &Globals, x: f32| slot2(obj, mode, g, x, span);
    let ease_out = |x: f32| {
        let w = 1.0 - k;
        let c = slot2(obj, mode, g, x);
        ((c - x) * w) * w + x
    };
    match mode {
        0 | 1 => match g.stage {
            1 => {
                let kk = k * k;
                (slot2(obj, mode, g, x) - x) * kk + x
            }
            2..=4 => slot2(obj, mode, g, x),
            5 => ease_out(x),
            _ => x,
        },
        2 | 3 => match g.stage {
            1..=4 => slot2(obj, mode, g, x),
            5 => ease_out(x),
            _ => x,
        },
        _ => {
            let r = obj.second.as_ref().map_or(x, |s| s.eval(x));
            match g.stage {
                1 => (1.0 - k) * x + k * r,
                2 => r,
                3 => slot2(obj, mode, g, x) * k + (1.0 - k) * r,
                4 => slot2(obj, mode, g, x),
                5 => ease_out(x),
                _ => x,
            }
        }
    }
}

/// `FUN_005be2b0`: the breaking line for a query x, in grid space.
pub fn breaking_line(setup: &WaveSetup, g: &Globals, x: f32) -> f32 {
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    let v = if g.flip { (xhi + xlo) - x } else { x };
    let mut cur = v;
    if g.stage != 0 {
        if let Some(obj) = setup.modes.get(g.mode as usize) {
            let m = slot1(obj, g.mode, g, v, cached_span(setup, g.mode));
            cur = if m < xlo {
                xlo
            } else if m > xhi {
                xhi
            } else {
                m
            };
        }
    }
    // The ripple (enabled in the image, `0x684200` = 1).
    let rip = &setup.ripple;
    let period = rip.curve.span();
    let ap = if g.phase < 0.0 { -g.phase } else { g.phase };
    let u = ((xhi - xlo) + ap) + cur;
    let n = ftol(u / period);
    let r = u - (n as f32) * period;
    let i = rip.curve.seg(r);
    let du = r - rip.curve.knots[i];
    let c = &rip.curve;
    let l = (((c.c3[i] * du + c.c2[i]) * du + c.c1[i]) * du + c.c0[i] + cur) - r;
    let k = g.stage_k;
    let blended = match g.stage {
        0 => l,
        1 => (1.0 - k) * l + k * cur,
        5 => (1.0 - k) * cur + k * l,
        _ => cur,
    };
    let w = if blended < xlo {
        xlo
    } else if blended > xhi {
        xhi
    } else {
        blended
    };
    let span = xhi - xlo;
    let s = (w - xlo) / span;
    match g.wphase {
        0 => {
            let s2 = (s + 1.0) - g.wphase_k;
            let s3 = if 1.0 < s2 { 1.0 } else { s2 };
            s3 * span + xlo
        }
        2 => {
            let s2 = s - g.wphase_k;
            if s2 < 0.0 {
                0.0 * span + xlo
            } else {
                s2 * span + xlo
            }
        }
        _ => s * span + xlo,
    }
}

// ---------------------------------------------------------------------------
// The oscillators and the cross-section, FUN_005be520
// ---------------------------------------------------------------------------

/// The sine-table lookup: `trunc(v)` with C remainder by 1000, the negated
/// table for a negative remainder.
fn sine_lookup(v: f32) -> f32 {
    let r = ftol(v) % 1000;
    if r >= 0 {
        crate::wavemode::sine_table(r as usize)
    } else {
        -crate::wavemode::sine_table((-r) as usize)
    }
}

/// `FUN_005be820`: `1 + S(...) * scale_amp`, tapered in the build phase.
pub fn scale_at(setup: &WaveSetup, g: &Globals, x: f32) -> f32 {
    let v = (((g.phase + x) / TAU) * setup.osc[3]) * 1000.0;
    let mut scale = sine_lookup(v) * setup.osc[2] + 1.0;
    if g.wphase == 0 {
        let mut k = (x - setup.xlo) / (setup.xhi - setup.xlo);
        if !g.flip {
            k = 1.0 - k;
        }
        if k > g.wphase_k {
            scale *= (1.0 - k) / (1.0 - g.wphase_k);
        }
    }
    scale
}

/// `FUN_005be8f0`: `S(...) * offset_amp`.
pub fn offset_at(setup: &WaveSetup, g: &Globals, x: f32) -> f32 {
    let v = (((g.phase + x) / TAU) * setup.osc[1]) * 1000.0;
    sine_lookup(v) * setup.osc[0]
}

/// `0x63e1c8`.
const TAU: f32 = 6.283_185_5;

/// `FUN_005be520`: the cross-section at `line`, oscillators keyed by `x`.
pub fn cross_section(setup: &WaveSetup, g: &Globals, x: f32, line: f32) -> Section {
    let scale = scale_at(setup, g, x);
    let offset = offset_at(setup, g, x);
    section_scaled(setup, line, scale, offset)
}

/// The body of `FUN_005be520` once the scale and offset are chosen.
fn section_scaled(setup: &WaveSetup, line: f32, scale: f32, offset: f32) -> Section {
    let col = seg(&setup.x_knots, setup.cols, line);
    let u = line - setup.x_knots[col];
    let n = setup.rows;
    let mut ys = vec![0.0f32; n];
    let mut zs = vec![0.0f32; n];
    for r in 0..n {
        let a = &setup.rows_y[r];
        ys[r] = (((a.c3[col] * u + a.c2[col]) * u + a.c1[col]) * u + a.c0[col]) * scale;
        let b = &setup.rows_z[r];
        zs[r] = (((b.c3[col] * u + b.c2[col]) * u + b.c1[col]) * u + b.c0[col]) + offset;
    }
    let mut s = [0.0f32; 128];
    let [y3, y2, y1, y0] = fit32(&setup.row_knots, &ys);
    let [z3, z2, z1, z0] = fit32(&setup.row_knots, &zs);
    for (base, arr) in [
        (Y3, y3),
        (Y2, y2),
        (Y1, y1),
        (Y0, y0),
        (Z3, z3),
        (Z2, z2),
        (Z1, z1),
        (Z0, z0),
    ] {
        // The fit leaves index n-1 stale in the engine; it is never read.
        s[base..base + n.min(16)].copy_from_slice(&arr[..n.min(16)]);
    }
    s
}

// ---------------------------------------------------------------------------
// The solve and the outputs
// ---------------------------------------------------------------------------

/// What the query hands back to the board update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceHit {
    /// `M+0xa88`: the ride-line target `(x, Y(t_ride), Z(t_ride))`. Off the
    /// grid the game does not compute it; this then holds `(P.x, 0, P.z)`.
    pub surface_point: [f32; 3],
    /// `M+0x9f4`.
    pub normal: [f32; 3],
    /// `M+0x9e8`.
    pub water_velocity: [f32; 3],
    /// `M+0xa48`, before the board update's zone-16 veto.
    pub zone: u32,
}

/// The previous main record the warm start reads (`M+0x338`): its `t` and
/// its cross-section buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct PrevRecord {
    pub t: f32,
    pub section: Section,
}

/// What the warm start takes from the previous main record: its `t`, and
/// the previous surface's z slope, y and z there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarmStart {
    pub t0: f32,
    /// `Zprev'(t0)`.
    pub zp0: f32,
    /// `Yprev(t0)` (used on the water; off it the solve takes `P.y`).
    pub y0: f32,
    /// `Zprev(t0)`.
    pub z0: f32,
}

impl WarmStart {
    /// Evaluate a previous record's section at its own `t`.
    pub fn from_record(setup: &WaveSetup, prev: &PrevRecord) -> WarmStart {
        let (k, n, t0) = (&setup.row_knots, setup.rows, prev.t);
        WarmStart {
            t0,
            zp0: sec_d1(&prev.section, k, n, Z3, t0),
            y0: sec_val(&prev.section, k, n, Y3, t0),
            z0: sec_val(&prev.section, k, n, Z3, t0),
        }
    }
}

/// The request block and flag arguments of one query call.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// `P`, block `+0..+8`.
    pub point: [f32; 3],
    /// Argument 2: the previous update's result byte.
    pub warm: bool,
    /// Argument 3.
    pub on_water: bool,
    /// Argument 4 (flag `0x10`); 1 for the main call.
    pub verify: bool,
    /// Block `+0x1c`, `+0x20`.
    pub d1: f32,
    pub d2: f32,
    /// Used when `warm`; a warm request without it starts cold.
    pub prev: Option<WarmStart>,
    /// The global iteration cap `0x68455c` before the call (25 or 37).
    pub iter_cap: u32,
}

impl Request {
    /// A cold main-call request at `point`, on the water.
    pub fn cold(point: [f32; 3]) -> Request {
        Request {
            point,
            warm: false,
            on_water: true,
            verify: true,
            d1: 1.0,
            d2: 0.0,
            prev: None,
            iter_cap: ITER_CAP_START,
        }
    }
}

/// `0x68455c` in the image.
pub const ITER_CAP_START: u32 = 25;

thread_local! {
    static LAST_CAP: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// The global iteration cap `0x68455c` as the last [`solve`] on this thread
/// left it (`None` when no solve ran since the last call), then reset. The
/// rider step reads the cap from the previous frame's `wave2`
/// (`World::prev_wave`); a session carries it forward with this.
pub fn take_iter_cap() -> Option<u32> {
    LAST_CAP.with(|c| c.take())
}

fn put_iter_cap(cap: u32) {
    LAST_CAP.with(|c| c.set(Some(cap)));
}

/// Everything one call writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Solved {
    pub hit: SurfaceHit,
    /// The return value (`M+0x98d`). False off the grid.
    pub ok: bool,
    /// False when the gate sent the point off the grid.
    pub on_grid: bool,
    /// Record `+4`, `+8`, `+0xc`, `+0x10`.
    pub t: f32,
    pub line: f32,
    pub cell_a: u32,
    pub cell_b: u32,
    pub section: Section,
    /// The block's point afterwards (`query_point`).
    pub point: [f32; 3],
    /// The ride-line parameter `t_ride`.
    pub t_ride: f32,
    /// The global iteration cap after the call.
    pub iter_cap: u32,
    /// Step-1 evaluations.
    pub evaluations: u32,
}

/// The surface query at `point`, from a cold start on the water.
pub fn query(setup: &WaveSetup, wave: &WaveGlobals, point: [f32; 3]) -> SurfaceHit {
    let g = Globals::from_wave(setup, wave);
    solve(setup, &g, &Request::cold(point)).hit
}

/// `0x63d18c * 0x637534`: the bisection step.
fn bisect_step() -> f32 {
    14.0f32 * 0.04f32
}

/// `ceil(log2(step) - log2(0.0002)) + 25`, the cap set at the first bisection.
pub fn bisect_cap() -> u32 {
    let l2 = |v: f32| v.ln() * core::f32::consts::LOG2_E;
    let d = l2(bisect_step()) - l2(TOL_STEP);
    (f64::from(d).ceil() as i64 + 25) as u32
}

/// `0x63d188`.
const TOL_STEP: f32 = 0.000_2;

/// The full query (`FUN_005c25d0` with the record, normal, velocity and zone
/// pointers set), then `FUN_005c22b0`.
pub fn solve(setup: &WaveSetup, g: &Globals, req: &Request) -> Solved {
    solve_in(setup, g, req, None)
}

/// [`solve`] with the row window (argument 5, flag `0x100`): the interval
/// `[t_lo, t_hi]` is `window` (two marker records' row parameters,
/// `0x5c0d9b..0x5c0dbb`) in place of the first and last row knot.
pub fn solve_in(setup: &WaveSetup, g: &Globals, req: &Request, window: Option<(f32, f32)>) -> Solved {
    let p = req.point;
    let mut cap = req.iter_cap;
    // The gate.
    let inside = |v: f32, lo: f32, hi: f32| v < hi && v > lo;
    if !(inside(p[0], setup.xlo, setup.xhi) && inside(p[2], setup.zlo, setup.zhi)) {
        put_iter_cap(cap);
        return Solved {
            hit: SurfaceHit {
                surface_point: [p[0], 0.0, p[2]],
                normal: [0.0, 1.0, 0.0],
                water_velocity: [-g.rate, 0.0, -g.c],
                zone: 4,
            },
            ok: false,
            on_grid: false,
            t: f32::NAN,
            line: f32::NAN,
            cell_a: 0,
            cell_b: 0,
            section: [0.0; 128],
            point: [p[0], 0.0, p[2]],
            t_ride: f32::NAN,
            iter_cap: cap,
            evaluations: 0,
        };
    }

    let knots = &setup.row_knots;
    let n = setup.rows;
    let on_water = req.on_water;
    let warm = req.warm && req.prev.is_some();
    let verify = req.verify || !on_water;
    let x = p[0];
    let line = breaking_line(setup, g, x);
    let buf = cross_section(setup, g, x, line);
    let (t_lo, t_hi) = window.unwrap_or((knots[0], knots[n - 1]));
    let tol2 = if on_water {
        if verify { req.d1 * req.d1 } else { 0.0 }
    } else {
        f32::from_bits(0x38d1_b717)
    };
    let slack = req.d2 * req.d2;
    let mut moved_first = -1.0e10f32;
    let mut moved = -1.0e10f32;
    let mut ym = 1.0e10f32;
    let mut zm = 1.0e10f32;
    let (mut t, zp0) = match (&req.prev, warm) {
        (Some(w), true) => {
            ym = if on_water { w.y0 } else { p[1] };
            zm = w.z0;
            (w.t0, w.zp0)
        }
        _ => (t_lo, 0.0),
    };
    let t_start = t;
    let step0 = bisect_step();
    let cap37 = bisect_cap();
    let mut step = step0;
    let mut bisect = false;
    let mut sign = 0.0f32;
    let mut reversed = 0.0f32;
    let mut at_lo = t == t_lo;
    let mut at_hi = t == t_hi;
    let mut it: u32 = 0;
    let mut stuck = false;
    let mut check = false;
    let mut first = true;
    let mut ok = true;
    let mut y_t = 0.0f32;
    let mut dy = 0.0f32;
    let mut z_t;
    let mut y1 = 0.0f32;
    let mut y2 = 0.0f32;
    let mut z1;
    let mut evaluations = 0u32;

    enum Next {
        Again,
        Reject,
        Fail,
        Done,
    }
    loop {
        // Step 1: evaluate at t.
        evaluations += 1;
        if on_water {
            y_t = sec_val(&buf, knots, n, Y3, t);
            dy = y_t - p[1];
        }
        z_t = sec_val(&buf, knots, n, Z3, t);
        let dz = z_t - p[2];
        let d = dz * dz + dy * dy;
        z1 = sec_d1(&buf, knots, n, Z3, t);
        if first && warm {
            let a = if on_water { y_t - ym } else { 0.0 };
            let b = z_t - zm;
            first = false;
            let m = b * b + a * a;
            moved_first = m;
            moved = m;
        }
        let next = if check {
            check = false;
            if d < tol2 {
                if !warm || !on_water {
                    Next::Done
                } else {
                    let q = ((z1.abs() + zp0.abs()) * (t - t_start).abs()) * 0.5;
                    if moved + slack > q * q {
                        Next::Done
                    } else {
                        Next::Reject
                    }
                }
            } else {
                Next::Reject
            }
        } else {
            // Step 3.
            if on_water {
                y1 = sec_d1(&buf, knots, n, Y3, t);
                y2 = sec_d2(&buf, knots, n, Y3, t);
            }
            let gr = (z1 * dz + y1 * dy) * 2.0;
            let z2 = sec_d2(&buf, knots, n, Z3, t);
            let h = ((((z2 * dz) + z1 * z1) + y1 * y1) + y2 * dy) * 2.0;
            let delta = if bisect {
                let s = if gr > 0.0 { 1.0f32 } else { -1.0 };
                if s * sign < 0.0 {
                    reversed = 1.0;
                    step *= 0.5;
                } else if reversed != 0.0 {
                    step *= 0.5;
                }
                sign = s;
                -(sign * step)
            } else if h == 0.0 {
                0.1
            } else {
                -(gr / h)
            };
            t += delta;
            if t < t_lo {
                t = t_lo;
                if at_lo {
                    stuck = true;
                }
                at_lo = true;
            } else if t > t_hi {
                t = t_hi;
                if at_hi {
                    stuck = true;
                }
                at_hi = true;
            }
            let old = it;
            it += 1;
            if old == cap || stuck {
                Next::Fail
            } else if !(delta.abs() < TOL_STEP) {
                Next::Again
            } else if !verify {
                Next::Done
            } else {
                check = true;
                Next::Again
            }
        };
        let fail = match next {
            Next::Again => continue,
            Next::Done => break,
            Next::Reject => false,
            Next::Fail => true,
        };
        // Reject / Fail: retry from the other end, then bisect.
        let mut done = false;
        if (warm && on_water) || (at_lo && at_hi) {
            if bisect {
                ok = false;
                if !fail {
                    break;
                }
                done = true;
            } else {
                t = t_start;
                bisect = true;
                at_lo = t == t_lo;
                at_hi = t == t_hi;
                cap = cap37;
                moved = moved_first;
            }
        } else if !at_lo {
            t = t_lo;
            at_lo = true;
            moved = 0.0;
        } else {
            t = t_hi;
            at_hi = true;
            moved = 0.0;
        }
        it = 0;
        stuck = false;
        if bisect {
            sign = 0.0;
            step = step0;
            reversed = 0.0;
        }
        if done {
            break;
        }
    }

    // The record.
    let cell_b = seg(knots, n, t) as u32;
    let cell_a = seg(&setup.x_knots, setup.cols, line) as u32;
    // The point.
    if !on_water {
        y_t = sec_val(&buf, knots, n, Y3, t);
    }
    let point = [x, y_t, z_t];
    // The normal, afresh at t.
    let yp = sec_d1(&buf, knots, n, Y3, t);
    let zp = sec_d1(&buf, knots, n, Z3, t);
    let mut normal = [0.0f32, zp, -yp];
    let len2 = (normal[0] * normal[0] + normal[1] * normal[1]) + normal[2] * normal[2];
    let thr = 1.0e-5f32 * 1.0e-5f32;
    if len2 > thr {
        let inv = 1.0 / len2.sqrt();
        normal = normal.map(|v| inv * v);
    }
    // The water velocity.
    if !on_water {
        y1 = sec_d1(&buf, knots, n, Y3, t);
    }
    let sp = setup.rest.deriv(t);
    let kk = (-1.0 / sp) * g.c;
    let water_velocity = [-g.rate, y1 * kk, kk * z1];
    // The zone.
    let mut c = cell_a as usize;
    if c <= setup.cols {
        let xk = |i: usize| setup.x_knots.get(i).copied().unwrap_or(0.0);
        if (xk(c + 1) - line) < (line - xk(c)) {
            c += 1;
        }
    }
    let mut r = cell_b as usize;
    if r <= n {
        let rk = |i: usize| knots.get(i).copied().unwrap_or(0.0);
        if (rk(r + 1) - t) < (t - rk(r)) {
            r += 1;
        }
    }
    let mut zone = if r < n && c < setup.cols {
        setup.zones[r * setup.cols + c]
    } else {
        0
    };
    let (x15, x17, x40) = (
        setup.marker(0, g.flip),
        setup.marker(1, g.flip),
        setup.marker(2, g.flip),
    );
    if x15 < line && !(x17 <= line) && !x17.is_nan() {
        let ys = sec_val(&buf, knots, n, Y3, setup.t_star);
        let zs = sec_val(&buf, knots, n, Z3, setup.t_star);
        if (point[1] - ys).abs() < 2.0 && (point[2] - zs).abs() < 1.0 {
            zone = if x40 < line { 16 } else { 15 };
        }
    }

    // FUN_005c22b0: the ride-line target.
    let rc = setup.ride.knots.len();
    let i = seg(&setup.ride.knots, rc, line);
    let du = line - setup.ride.knots[i];
    let rd = &setup.ride;
    let t_ride = ((rd.c3[i] * du + rd.c2[i]) * du + rd.c1[i]) * du + rd.c0[i];
    let surface_point = [
        x,
        sec_val(&buf, knots, n, Y3, t_ride),
        sec_val(&buf, knots, n, Z3, t_ride),
    ];
    put_iter_cap(cap);

    Solved {
        hit: SurfaceHit {
            surface_point,
            normal,
            water_velocity,
            zone,
        },
        ok,
        on_grid: true,
        t,
        line,
        cell_a,
        cell_b,
        section: buf,
        point,
        t_ride,
        iter_cap: cap,
        evaluations,
    }
}

// ---------------------------------------------------------------------------
// Checking against a recording
// ---------------------------------------------------------------------------

/// `wave2` offsets (SNAPSHOT.md).
pub mod wave2 {
    pub const C: usize = 0x0;
    pub const ITER_CAP: usize = 0x4;
    pub const GRID_BOX: usize = 0x190;
    pub const SLOT: usize = 0x1a4;
    pub const X_KNOTS: usize = 0x29ac;
    pub const ROW_KNOTS: usize = 0x29ec;
    pub const ROW_CUBICS: usize = 0x2a2c;
    pub const REST: usize = 0x4a2c;
    pub const INDEX: usize = 0x4b2c;
    pub const RIDE_KNOTS: usize = 0x4c2c;
    pub const RIDE_COUNT: usize = 0x4c6c;
    pub const RIDE_COEFFS: usize = 0x4c70;
    pub const T_STAR: usize = 0x4d70;
    pub const MARKERS: usize = 0x4d74;
    pub const RIPPLE: usize = 0x54b4;
    pub const MODES: usize = 0x5724;
    pub const MODE_SIZE: usize = 0x2f0;
    pub const WAVE_INDEX: usize = 0x150;
    pub const REQUEST: usize = 0x6b28;
    pub const VETO_FLAG: usize = 0x6b24;
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4)
        .map_or(f32::NAN, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// The query tap's copy of one main call (the `request` entry of `wave2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tap {
    pub point: [f32; 3],
    pub d1: f32,
    pub d2: f32,
    pub warm: bool,
    pub on_water: bool,
    /// Main query calls since the tap went in.
    pub count: u32,
}

impl Tap {
    pub fn read(extra: &[u8]) -> Option<Tap> {
        let b = extra.get(wave2::REQUEST..wave2::REQUEST + 0x50)?;
        Some(Tap {
            point: [f32_at(b, 0), f32_at(b, 4), f32_at(b, 8)],
            d1: f32_at(b, 0x1c),
            d2: f32_at(b, 0x20),
            warm: b[0x44] != 0,
            on_water: b[0x48] != 0,
            count: u32_at(b, 0x4c),
        })
    }
}

/// Offset of the main record (`M+0x338`) in the player region.
const RECORD: usize = 0x6a4;

/// Read a recorded main record's `t` and cross-section.
pub fn record_of(player: &[u8]) -> PrevRecord {
    let mut section = [0.0f32; 128];
    for (i, v) in section.iter_mut().enumerate() {
        *v = f32_at(player, RECORD + 0x1c + 4 * i);
    }
    PrevRecord {
        t: f32_at(player, RECORD + 4),
        section,
    }
}

/// Why a record was not checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Skip {
    /// The record's file was made at another beach than the setup's.
    BeachMismatch,
    /// The record has no `wave2` region.
    NoWave2,
    /// The record's wave (`rw_wave`) is not the setup's.
    WaveMismatch,
    /// No previous record of the frame before (the warm start needs it).
    NotConsecutive,
    /// The main query did not run exactly once since the previous record
    /// (airborne, off the grid, or a frame the tap did not see).
    NoFreshQuery,
}

/// One checked record: the port's outputs against the recorded ones.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub zone_recorded: u32,
    pub zone_computed: u32,
    /// The computed zone was 16, and the recorded zone kept its old value
    /// with `tube_refused` set: the board update's veto, not the query.
    pub vetoed: bool,
    /// The computed zone was 0 and the recorded zone is the pre-query zone
    /// (`zone_prev`): `FUN_004b1ed0`, called by the board update after the
    /// query (`0x4b2cdc`), puts a rider it repositions in zone 0 back in his
    /// previous zone (`0x4b222c..0x4b223c`). Not the query either.
    pub restored: bool,
    /// The computed zone equals the recorded one, or differs only by the
    /// veto or the restore above.
    pub zone_agrees: bool,
    pub surface_point_err: f32,
    pub normal_deg: f32,
    pub water_velocity_err: f32,
    pub t_err: f32,
    pub line_err: f32,
    pub query_point_err: f32,
    pub ok_recorded: bool,
    pub ok_computed: bool,
    pub stage: u32,
    pub wphase: u32,
    pub on_grid: bool,
    /// The tap's `P.x` is bit-equal to the recorded `query_x`.
    pub px_matches_query_x: bool,
    /// Largest component of `|P - (body + 0.2 row2)|`.
    pub p_vs_body: f32,
    pub solved: Solved,
}

/// Check one record against the port. `prev` is the record before it in the
/// file. `header_beach` is the file header's beach, which must be the
/// setup's.
pub fn check_frame(
    setup: &WaveSetup,
    header_beach: &str,
    prev: Option<&super::Frame>,
    cur: &super::Frame,
) -> std::result::Result<Check, Skip> {
    let norm = |s: &str| s.to_ascii_uppercase().replace(' ', "");
    if norm(header_beach) != norm(&setup.beach) {
        return Err(Skip::BeachMismatch);
    }
    let extra = cur.wave.extra.as_deref().ok_or(Skip::NoWave2)?;
    let g = Globals::from_wave(setup, &cur.wave);
    if g.wave != setup.wave_slot {
        return Err(Skip::WaveMismatch);
    }
    let prev = prev
        .filter(|p| p.frame.wrapping_add(1) == cur.frame)
        .ok_or(Skip::NotConsecutive)?;
    let pextra = prev.wave.extra.as_deref().ok_or(Skip::NotConsecutive)?;
    let tap = Tap::read(extra).ok_or(Skip::NoWave2)?;
    let ptap = Tap::read(pextra).ok_or(Skip::NoWave2)?;
    if tap.count != ptap.count.wrapping_add(1) {
        return Err(Skip::NoFreshQuery);
    }
    let req = Request {
        point: tap.point,
        warm: tap.warm,
        on_water: tap.on_water,
        verify: true,
        d1: tap.d1,
        d2: tap.d2,
        prev: Some(WarmStart::from_record(
            setup,
            &record_of(&prev.rider.raw_player),
        )),
        iter_cap: u32_at(pextra, wave2::ITER_CAP),
    };
    let solved = solve(setup, &g, &req);
    let r = &cur.rider;
    let v = |n: &str| r.get_vec3(n).unwrap_or([f32::NAN; 3]);
    let dist = |a: [f32; 3], b: [f32; 3]| {
        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    let sp = v("surface_point");
    let nr = v("surface_normal");
    let wv = v("water_velocity");
    let qp = v("query_point");
    let normal_deg = angle_deg(solved.hit.normal, nr);
    let zone_recorded = cur.query.zone;
    let tube_refused = super::state::field("tube_refused")
        .and_then(|f| r.raw_player.get(f.offset))
        .is_some_and(|&b| b != 0);
    let vetoed = solved.hit.zone == 16 && zone_recorded != 16 && tube_refused;
    let zone_prev =
        super::state::field("zone_prev").map_or(u32::MAX, |f| u32_at(&r.raw_player, f.offset));
    let restored = solved.hit.zone == 0 && zone_recorded != 0 && zone_recorded == zone_prev;
    let zone_agrees = solved.hit.zone == zone_recorded || vetoed || restored;
    let ok_recorded = super::state::field("query_ok_flags")
        .and_then(|f| r.raw_player.get(f.offset + 1))
        .is_some_and(|&b| b != 0);
    let body = r.body_pos;
    let row2 = super::state::field("orientation")
        .map(|f| {
            let o = f.offset + 32;
            [
                f32_at(&r.raw_body, o),
                f32_at(&r.raw_body, o + 4),
                f32_at(&r.raw_body, o + 8),
            ]
        })
        .unwrap_or([f32::NAN; 3]);
    let p_vs_body = (0..3)
        .map(|i| (tap.point[i] - (body[i] + 0.2 * row2[i])).abs())
        .fold(0.0f32, f32::max);
    let query_x = f32_at(&r.raw_player, RECORD);
    Ok(Check {
        zone_recorded,
        zone_computed: solved.hit.zone,
        vetoed,
        restored,
        zone_agrees,
        surface_point_err: dist(solved.hit.surface_point, sp),
        normal_deg,
        water_velocity_err: dist(solved.hit.water_velocity, wv),
        t_err: (solved.t - f32_at(&r.raw_player, RECORD + 4)).abs(),
        line_err: (solved.line - f32_at(&r.raw_player, RECORD + 8)).abs(),
        query_point_err: dist(solved.point, qp),
        ok_recorded,
        ok_computed: solved.ok,
        stage: g.stage,
        wphase: g.wphase,
        on_grid: solved.on_grid,
        px_matches_query_x: tap.point[0].to_bits() == query_x.to_bits(),
        p_vs_body,
        solved,
    })
}

/// The angle between two vectors in degrees, `atan2(|a x b|, a . b)` in f64
/// (exactly 0 for equal vectors).
pub fn angle_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
    let a = a.map(f64::from);
    let b = b.map(f64::from);
    let cx = a[1] * b[2] - a[2] * b[1];
    let cy = a[2] * b[0] - a[0] * b[2];
    let cz = a[0] * b[1] - a[1] * b[0];
    let cross = (cx * cx + cy * cy + cz * cz).sqrt();
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    cross.atan2(dot).to_degrees() as f32
}

/// Compare the rebuilt tables with a recorded `wave2` region: for each table,
/// the number of words compared, how many differ in any bit, and the largest
/// absolute difference.
pub fn compare_tables(setup: &WaveSetup, extra: &[u8]) -> Vec<(String, usize, usize, f32)> {
    let mut out = Vec::new();
    let mut cmp = |name: &str, ours: &[f32], base: usize, stride: usize| {
        let mut bad = 0;
        let mut worst = 0.0f32;
        for (i, &v) in ours.iter().enumerate() {
            let r = f32_at(extra, base + stride * i);
            if r.to_bits() != v.to_bits() {
                bad += 1;
                let d = (r - v).abs();
                if !(d <= worst) {
                    worst = d;
                }
            }
        }
        out.push((name.to_string(), ours.len(), bad, worst));
    };
    let (n, c) = (setup.rows, setup.cols);
    cmp(
        "grid box",
        &[setup.xlo, setup.xhi, setup.zlo, setup.zhi],
        wave2::GRID_BOX,
        4,
    );
    cmp("x knots", &setup.x_knots, wave2::X_KNOTS, 4);
    cmp("row knots", &setup.row_knots, wave2::ROW_KNOTS, 4);
    let mut yp = Vec::new();
    let mut zp = Vec::new();
    let mut slot_y = Vec::new();
    let mut slot_zone = Vec::new();
    for r in 0..n {
        for col in 0..c {
            yp.push(setup.plane_y[r * c + col]);
            slot_y.push(wave2::SLOT + 0x1800 + r * 0x40 + col * 4);
            zp.push(f32::from_bits(setup.zones[r * c + col]));
            slot_zone.push(wave2::SLOT + 0x2000 + r * 0x40 + col * 4);
        }
    }
    let mut cmp_at = |name: &str, ours: &[f32], at: &[usize]| {
        let mut bad = 0;
        let mut worst = 0.0f32;
        for (&v, &o) in ours.iter().zip(at) {
            let r = f32_at(extra, o);
            if r.to_bits() != v.to_bits() {
                bad += 1;
                worst = worst.max((r - v).abs());
            }
        }
        out.push((name.to_string(), ours.len(), bad, worst));
    };
    cmp_at("slot y plane", &yp, &slot_y);
    cmp_at("slot zone plane", &zp, &slot_zone);
    // Per-row cubics: segments 0..cols-2 of each array.
    let mut ours = Vec::new();
    let mut at = Vec::new();
    for r in 0..n {
        for (half, cub) in [(0usize, &setup.rows_y[r]), (0x1000, &setup.rows_z[r])] {
            for (k, arr) in [&cub.c3, &cub.c2, &cub.c1, &cub.c0].into_iter().enumerate() {
                for i in 0..c - 1 {
                    ours.push(arr[i]);
                    at.push(wave2::ROW_CUBICS + half + r * 0x100 + k * 0x40 + i * 4);
                }
            }
        }
    }
    cmp_at("row cubics", &ours, &at);
    let cubic = |name: &str, cub: &Cubic, base: usize, knots_at: Option<usize>, stride: usize| {
        let m = cub.knots.len();
        let mut ours = Vec::new();
        let mut at = Vec::new();
        for (k, arr) in [&cub.c3, &cub.c2, &cub.c1, &cub.c0].into_iter().enumerate() {
            for i in 0..m - 1 {
                ours.push(arr[i]);
                at.push(base + k * stride + i * 4);
            }
        }
        if let Some(kb) = knots_at {
            for i in 0..m {
                ours.push(cub.knots[i]);
                at.push(kb + i * 4);
            }
        }
        let mut bad = 0;
        let mut worst = 0.0f32;
        for (&v, &o) in ours.iter().zip(&at) {
            let r = f32_at(extra, o);
            if r.to_bits() != v.to_bits() {
                bad += 1;
                worst = worst.max((r - v).abs());
            }
        }
        (name.to_string(), ours.len(), bad, worst)
    };
    out.push(cubic("rest spline", &setup.rest, wave2::REST, None, 0x40));
    out.push(cubic(
        "index spline",
        &setup.index_to_x,
        wave2::INDEX,
        None,
        0x40,
    ));
    out.push(cubic(
        "ride line",
        &setup.ride,
        wave2::RIDE_COEFFS,
        Some(wave2::RIDE_KNOTS),
        0x40,
    ));
    out.push(cubic(
        "ripple",
        &setup.ripple.curve,
        wave2::RIPPLE + 0x1f0,
        Some(wave2::RIPPLE + 0x1c0),
        0x18,
    ));
    for (m, obj) in setup.modes.iter().enumerate() {
        let base = wave2::MODES + m * wave2::MODE_SIZE;
        out.push(cubic(
            &format!("mode {m} curve"),
            &obj.curve,
            base + 0x1f0,
            Some(base + 0x1c0),
            0x18,
        ));
        if let Some(sec) = &obj.second {
            out.push(cubic(
                &format!("mode {m} second"),
                sec,
                base + 0x28c,
                Some(base + 0x25c),
                0x18,
            ));
        }
    }
    let rc = u32_at(extra, wave2::RIDE_COUNT) as usize;
    out.push((
        "ride count".into(),
        1,
        usize::from(rc != setup.ride.knots.len()),
        (rc as f32 - setup.ride.knots.len() as f32).abs(),
    ));
    let mut scalars = vec![
        ("t_star", setup.t_star, wave2::T_STAR),
        ("ripple origin", setup.ripple.origin, wave2::RIPPLE + 0x250),
    ];
    for (m, obj) in setup.modes.iter().enumerate() {
        scalars.push((
            [
                "mode 0 origin",
                "mode 1 origin",
                "mode 2 origin",
                "mode 3 origin",
                "mode 4 origin",
                "mode 5 origin",
            ][m],
            obj.origin,
            wave2::MODES + m * wave2::MODE_SIZE + 0x250,
        ));
    }
    for (i, rec) in [15usize, 17, 40].into_iter().enumerate() {
        // The stored marker x is mirrored when rw_flip was set at load.
        let ext = setup.xhi + setup.xlo;
        let stored = f32_at(extra, wave2::MARKERS + 32 * rec + 8);
        let ours = setup.marker_x[i];
        let d = (stored - ours).abs().min((stored - (ext - ours)).abs());
        out.push((
            format!("marker {rec} x (either mirror)"),
            1,
            usize::from(d != 0.0),
            d,
        ));
    }
    for (name, v, o) in scalars {
        let r = f32_at(extra, o);
        out.push((
            name.to_string(),
            1,
            usize::from(r.to_bits() != v.to_bits()),
            (r - v).abs(),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install() -> Option<PathBuf> {
        crate::engine::testdata::game()
    }

    /// A small synthetic wave: 15 columns (the ripple samples column 8.7), 6 rows, a ramp to a crest
    /// at row 3, marker 1 along row 3, marker 2 at (2, 2).
    fn synthetic() -> WaveSetup {
        let mut text = String::from("adf654ad, 2\n6, 15\n");
        for c in 0..15 {
            for r in 0..6 {
                let x = c as f32 * 5.0 - 35.0;
                let y = [-0.5f32, 0.0, 1.0, 2.5, 1.0, 0.0][r] * (1.0 + 0.05 * c as f32);
                let z = r as f32 * 4.0 - 10.0 + 0.1 * c as f32;
                let marker = if r == 3 {
                    1
                } else if (c, r) == (2, 2) {
                    2
                } else {
                    0
                };
                let region = if r == 0 { 4 } else { 3 + r as u32 };
                text.push_str(&format!(
                    "{x}, {y}, {z}, {region}, {marker}, 128, 128, 128, 128\n"
                ));
            }
        }
        let grid = Wave::parse(text.as_bytes()).unwrap();
        let row = crate::wave::parse_beach(b"wave A test test test 1 .5 1000\n")
            .unwrap()
            .remove(0);
        WaveSetup::build(
            "TEST".into(),
            0,
            row,
            grid,
            None,
            [0.1, 0.5, 0.05, 0.3],
            [12.0, -5.0, 0.5, 2.9],
        )
    }

    fn globals(words: [u32; 13], c: f32) -> WaveGlobals {
        let raw: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let f = |i: usize| f32::from_bits(words[i]);
        WaveGlobals {
            clock: f(0),
            phase: f(3),
            rate: f(5),
            stage: words[9],
            break_right: words[12] == 1,
            raw,
            extra: Some(c.to_le_bytes().to_vec()),
        }
    }

    #[test]
    fn bisect_cap_is_37() {
        assert_eq!(bisect_cap(), 37);
    }

    #[test]
    fn fit32_interpolates_and_is_natural() {
        let x = [0.0f32, 1.0, 2.5, 4.0, 6.0, 9.0];
        let y = [0.0f32, 2.0, -1.0, 3.0, 0.5, 1.0];
        let c = Cubic::fit(&x, &y);
        for i in 0..x.len() - 1 {
            assert!((c.eval(x[i]) - y[i]).abs() < 1e-5);
        }
        assert_eq!(c.c2[0], 0.0);
        // Agrees with the f64-sweep fit in spline.rs to f32 rounding.
        let s = crate::spline::Spline::fit(&x, &y).unwrap();
        for i in 0..x.len() - 1 {
            assert!((s.d[i] - c.c3[i]).abs() < 1e-5 && (s.b[i] - c.c1[i]).abs() < 1e-5);
        }
    }

    /// WAVE_QUERY.md's four worked examples (fm_ride.snap, Sebastian row A):
    /// inputs and the recorded outputs as literals. `P` is the document's
    /// rebuild from the body (the recording has no tap), the warm start is
    /// the previous record's section evaluated at its `t`, `0x948cac = -5`.
    #[test]
    fn worked_examples_match() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let setup = WaveSetup::load(&dir, "SEBASTIAN", 0).unwrap();
        struct Ex {
            frame: u32,
            p: [f32; 3],
            d1: f32,
            warm: WarmStart,
            wave: [u32; 13],
            sp: [f32; 3],
            n: [f32; 3],
            wv: [f32; 3],
            zone: u32,
            t: f32,
            line: f32,
            qp: [f32; 3],
        }
        let w = |t0, zp0, y0, z0| WarmStart { t0, zp0, y0, z0 };
        let examples = [
            Ex {
                frame: 66936,
                p: [-2.573012, -0.259699, 3.095746],
                d1: 1.072467,
                warm: w(2.5513926, 2.9794042, -0.26004645, 3.0373497),
                wave: [
                    0x4188cc9e, 1, 0x3c483f56, 0xc52a4be2, 0xc5396a23, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 0, 0x3e11eb53, 0, 1,
                ],
                sp: [-2.5730114, 1.3398623, 7.9400616],
                n: [0.0, 0.99948114, -0.03220743],
                wv: [5.5000005, 0.14159115, 4.39395],
                zone: 6,
                t: 2.5675852,
                line: 41.982002,
                qp: [-2.5730114, -0.25964132, 3.095744],
            },
            Ex {
                frame: 68279,
                p: [65.326102, 0.319665, 6.902391],
                d1: 1.081206,
                warm: w(10.031753, 1.6439985, 0.33442733, 6.9814157),
                wave: [
                    0x421dee7e, 1, 0x3d0eab2d, 0xc531fb2b, 0xc540670e, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 0, 0x3ea875dc, 0, 1,
                ],
                sp: [65.3261, 0.41976708, 7.3889575],
                n: [0.0, 0.9608968, -0.27690688],
                wv: [5.5000005, 10.178564, 35.32077],
                zone: 7,
                t: 9.994425,
                line: -25.657978,
                qp: [65.3261, 0.31966522, 6.9023914],
            },
            Ex {
                frame: 62553,
                p: [40.631834, -0.518687, 1.729991],
                d1: 1.110545,
                warm: w(2.2845097, 3.6586435, -0.5170466, 1.6944486),
                wave: [
                    0x41aa21d2, 1, 0x3c8699ee, 0xc5135dff, 0xc522b0ab, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 0, 0x3e9b8ca3, 0, 1,
                ],
                sp: [40.631836, 2.1456165, 6.864371],
                n: [0.0, 0.9996905, 0.024877958],
                wv: [5.5000005, -0.094654135, 3.8010573],
                zone: 16,
                t: 2.29014,
                line: -1.3055687,
                qp: [40.631836, -0.5188066, 1.7299881],
            },
            // Rush, stage 2: the mode curve with slot 2's `- t`.
            Ex {
                frame: 57955,
                p: [28.262912, -0.423102, -0.392707],
                d1: 1.210106,
                warm: w(1.8978151, 6.9135804, -0.43866283, -0.10525179),
                wave: [
                    0x424cee4f, 1, 0x3d3f4835, 0xc4f6570f, 0xc50ad8d0, 0xc0b00001, 0xbf126f63,
                    0x447a0000, 0, 2, 0x3efc7633, 0, 1,
                ],
                sp: [28.262913, 2.246608, 7.1666303],
                n: [0.0, 0.9985901, 0.053083647],
                wv: [5.5000005, -0.2476473, 4.6585493],
                zone: 9,
                t: 1.8560884,
                line: 0.24393845,
                qp: [28.262913, -0.42310065, -0.39270687],
            },
        ];
        let close = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4);
        for e in &examples {
            let wave = globals(e.wave, -5.0);
            let g = Globals::from_wave(&setup, &wave);
            let req = Request {
                point: e.p,
                warm: true,
                on_water: true,
                verify: true,
                d1: e.d1,
                d2: e.d1,
                prev: Some(e.warm),
                iter_cap: ITER_CAP_START,
            };
            let s = solve(&setup, &g, &req);
            let f = e.frame;
            assert!(s.ok, "{f}: ok");
            assert!(
                (s.line - e.line).abs() < 1e-4,
                "{f}: line {} vs {}",
                s.line,
                e.line
            );
            assert!((s.t - e.t).abs() < 1e-4, "{f}: t {} vs {}", s.t, e.t);
            assert!(
                close(s.point, e.qp),
                "{f}: query_point {:?} vs {:?}",
                s.point,
                e.qp
            );
            assert!(
                close(s.hit.surface_point, e.sp),
                "{f}: surface_point {:?} vs {:?}",
                s.hit.surface_point,
                e.sp
            );
            assert!(
                close(s.hit.normal, e.n),
                "{f}: normal {:?} vs {:?}",
                s.hit.normal,
                e.n
            );
            assert!(
                close(s.hit.water_velocity, e.wv),
                "{f}: water_velocity {:?} vs {:?}",
                s.hit.water_velocity,
                e.wv
            );
            assert_eq!(s.hit.zone, e.zone, "{f}: zone");
        }
    }

    fn finite(h: &SurfaceHit) -> bool {
        h.surface_point
            .iter()
            .chain(&h.normal)
            .chain(&h.water_velocity)
            .all(|v| v.is_finite())
    }

    /// Off the grid the gate answers (WAVE_QUERY.md, Edges): y 0, normal up,
    /// water velocity `(-rw_rate, 0, -c)`, zone 4. Inside the box but behind
    /// the crest or in the flat, the solve clamps `t` and stays finite.
    #[test]
    fn off_grid_points_do_not_panic() {
        let mut setups = vec![synthetic()];
        if let Some(dir) = install() {
            setups.push(WaveSetup::load(&dir, "SEBASTIAN", 0).unwrap());
        }
        let wave = globals(
            [0, 1, 0, 0xc4f6570f, 0, 0xc0b00000, 0, 0, 0, 0, 0, 0, 1],
            -5.0,
        );
        for setup in &setups {
            let (xlo, xhi, zlo, zhi) = (setup.xlo, setup.xhi, setup.zlo, setup.zhi);
            let zm = 0.5 * (zlo + zhi);
            let xm = 0.5 * (xlo + xhi);
            for p in [
                [xlo - 1000.0, 0.0, zm],
                [xhi + 1000.0, 0.0, zm],
                [xm, 0.0, zlo - 1000.0],
                [xm, 0.0, zhi + 1000.0],
            ] {
                let h = query(setup, &wave, p);
                assert_eq!(h.zone, 4, "{}: {p:?}", setup.beach);
                assert_eq!(h.normal, [0.0, 1.0, 0.0]);
                assert_eq!(h.water_velocity, [5.5, 0.0, 5.0]);
                assert_eq!(h.surface_point, [p[0], 0.0, p[2]]);
            }
            let g = Globals::from_wave(setup, &wave);
            let span = zhi - zlo;
            for p in [
                // Behind the crest, high above the last row.
                [xm, 50.0, zhi - 0.01 * span],
                // In the flat in front, on the water.
                [xm, 0.0, zlo + 0.01 * span],
                // Just inside each end of the crest.
                [xlo + 0.01, 0.0, zm],
                [xhi - 0.01, 0.0, zm],
            ] {
                let s = solve(setup, &g, &Request::cold(p));
                assert!(s.on_grid, "{}: {p:?}", setup.beach);
                assert!(finite(&s.hit), "{}: {p:?} {:?}", setup.beach, s.hit);
                let (lo, hi) = (setup.row_knots[0], setup.row_knots[setup.rows - 1]);
                assert!(
                    s.t >= lo && s.t <= hi,
                    "{}: t {} for {p:?}",
                    setup.beach,
                    s.t
                );
                assert!(s.hit.zone < 17);
            }
        }
    }

    #[test]
    fn refuses_beach_mismatch() {
        let setup = synthetic();
        let mut frame = crate::engine::state::tests::sample_frame();
        frame.wave.extra = Some(vec![0u8; 0x6b78]);
        assert_eq!(
            check_frame(&setup, "TRESTLES", None, &frame).unwrap_err(),
            Skip::BeachMismatch
        );
        // The same record under the setup's own beach gets past that check.
        assert_ne!(
            check_frame(&setup, "test", None, &frame).unwrap_err(),
            Skip::BeachMismatch
        );
    }

    /// CAMERA.md section 10: TEAEVE's `.BEACH` names `teaeve`, which no stash
    /// holds; `FUN_005bb1e0` falls back to BEACHDATA column 1, `TEA EVE`,
    /// and loads `TEA EVE.WAVE` (byte-identical to `TEAHUPOO.WAVE`).
    #[test]
    fn teaeve_loads_the_tea_eve_wave() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let eve = WaveSetup::load(&dir, "TEAEVE", 0).unwrap();
        assert!(eve.row.wave.eq_ignore_ascii_case("teaeve"), "{}", eve.row.wave);
        assert_eq!(eve.wave_file, "TEA EVE.WAVE");
        assert_eq!(eve.beach_row.as_ref().map(|b| b.level_name()), Some("TEA EVE"));
        let tea = WaveSetup::load(&dir, "TEAHUPOO", 0).unwrap();
        assert!(tea.wave_file.eq_ignore_ascii_case("TEAHUPOO.WAVE"), "{}", tea.wave_file);
        assert_eq!(eve.grid.points, tea.grid.points);
    }

    /// WAVEMESH.md section 4: foam mode 1's box is `(3,3)..(7,8)`.
    #[test]
    fn markers_41_and_42_give_the_foam_box() {
        let Some(dir) = install() else {
            crate::engine::testdata::skip("no game install");
            return;
        };
        let setup = WaveSetup::load(&dir, "SEBASTIAN", 0).unwrap();
        assert_eq!(setup.foam_markers, [[3.0, 3.0], [7.0, 8.0]]);
        assert_eq!(setup.foam_box(), ([3, 3], [7, 8]));
        // 30 grid points, the count WAVEMESH.md gives for Sebastian.
        let ([c0, r0], [c1, r1]) = setup.foam_box();
        assert_eq!((c1 - c0 + 1) * (r1 - r0 + 1), 30);
        assert_eq!(synthetic().foam_box(), ([3, 3], [7, 8]));
    }
}
