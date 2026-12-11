//! The break-segment table at `0x90cce0` (three lists of `0x80` bytes), per
//! record, as the wave tick and the wave draw build it (DUCK.md sections 3-4).
//!
//! ```text
//! cargo run --release -- <out dir> <snap>...
//! ```
//!
//! For each record that has a rider and a `wave2` region it writes one line to
//! `<out dir>/<stem>.tsv`:
//!
//! ```text
//! k frame slot  n0 n1 n2  s/e column pairs  a.x/b.x pairs  lo,hi  (lists 0, 1, 2)  cols
//! ```
//!
//! - `lo`, `hi` of each list (`FUN_005bcb20`, at wave load): the x span of the
//!   grid points whose region (type 0) or marker (type 1) value has its bit
//!   set in the list's mask; list 0 region bit 3, list 1 marker bit 2, list 2
//!   region bit 9. Computed from the recorded wave slot (`wave2 + 0x1a4`,
//!   planes `+0x2000`, `+0x2400`, counts `+0x2800`, `+0x2804`) and the x
//!   knots of the shipped grid (`0x949848`, `setup.x_knots`).
//! - the segments (`FUN_005bcfe0`, wave tick step 9): runs of render columns
//!   `0..49` whose breaking line `0x948dd0[c]` lies in `(lo, hi]`, with the
//!   hysteresis margin `m = (xhi - xlo) * 0.02 * 0.5`.
//! - the segment ends (`FUN_005c07b0`, in the wave draw): `a.x = cols[start]`,
//!   `b.x = cols[end]`, with `cols` the render columns (`wave2 + 8`, 50, then
//!   `xhi`).
//!
//! Inputs: record N's `wave` and `wave2` regions only (render columns, wave
//! globals for the breaking line, the slot planes), the shipped `.WAVE`/
//! `.BEACH` files, constants of kspsOLD.exe written below with their
//! addresses. Nothing from record N+1; nothing fitted.
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use ksps_formats::engine::frame_from;
use ksps_formats::engine::surface::{self, Globals, WaveSetup};
use ksps_formats::snapshot;

/// `0x68453c`: the segment hysteresis, as a share of the wave's x extent.
const MARGIN_SHARE: f32 = 0.02;
/// `0x62e3b4`.
const HALF: f32 = 0.5;
/// `0x6840c4`: render columns the tick scans (`0..N-1`); the draw runs `0..=N`.
const NCOLS: usize = 50;
/// `FUN_005bcb20`'s list kinds: (type, mask). Type 0 tests the region plane,
/// type 1 the marker plane, with `mask & (1 << value)`.
const LISTS: [(u32, u32); 3] = [(0, 8), (1, 4), (0, 0x200)];
/// Offset of the wave slot in `wave2` (SNAPSHOT.md).
const SLOT: usize = 0x1a4;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// `FUN_005bcb20`: `(lo, hi)` of one list, or `None` when no grid point
/// carries the bit (the binary then reads outside the knot table).
fn span(slot: &[u8], xk: &[f32], kind: u32, mask: u32) -> Option<(f32, f32)> {
    let rows = u32_at(slot, 0x2800) as usize;
    let cols = u32_at(slot, 0x2804) as usize;
    let plane = if kind == 0 { 0x2000 } else { 0x2400 };
    let (mut xmin, mut xmax) = (usize::MAX, 0usize);
    let mut any = false;
    for x in 0..cols {
        for r in 0..rows {
            let v = u32_at(slot, plane + 4 * x + 0x40 * r);
            if mask & (1u32 << (v & 31)) != 0 {
                any = true;
                xmin = xmin.min(x);
                xmax = xmax.max(x);
            }
        }
    }
    if !any {
        return None;
    }
    let mid = |a: f32, b: f32| ((a as f64 + b as f64) * HALF as f64) as f32;
    let lo = if xmin == 0 { xk[0] } else { mid(xk[xmin - 1], xk[xmin]) };
    let hi = if xmax == cols - 1 { xk[xmax] } else { mid(xk[xmax + 1], xk[xmax]) };
    Some((lo, hi))
}

/// `FUN_005bcfe0` for one list: the `(start, end)` column pairs, in order.
/// More than two overflow into the next fields in the binary; they are kept
/// here and counted by the caller.
fn segments(lines: &[f32], lo: f32, hi: f32, xlo: f32, xhi: f32) -> Vec<(i64, i64)> {
    let m = ((xhi - xlo) as f64 * MARGIN_SHARE as f64 * HALF as f64) as f64;
    let a = (m + lo as f64) as f32; // enter above
    let b = (hi as f64 - m) as f32; // enter at or below
    let c = (lo as f64 - m) as f32; // leave at or below
    let d = (m + hi as f64) as f32; // leave above
    let mut out = Vec::new();
    let (mut inseg, mut inflag, mut outflag) = (false, false, false);
    let (mut start_c, mut end_c) = (-1i64, -1i64);
    let mut cur_start = -1i64;
    for (col, &l) in lines.iter().enumerate().take(NCOLS) {
        let col = col as i64;
        if !inseg {
            if l <= lo || l > hi {
                inflag = false;
            } else if !inflag {
                start_c = col;
                inflag = true;
            }
            if l > a && l <= b {
                inseg = true;
                inflag = false;
                cur_start = start_c;
            }
        } else {
            if l <= lo || l > hi {
                if !outflag {
                    end_c = col;
                    outflag = true;
                }
            } else {
                outflag = false;
            }
            if l <= c || l > d {
                out.push((cur_start, end_c));
                inseg = false;
                outflag = false;
            }
        }
    }
    if inseg {
        out.push((cur_start, NCOLS as i64));
    }
    out
}

type Table = [(Vec<(i64, i64)>, Option<(f32, f32)>); 3];

/// The three lists for one wave state: `FUN_005bffb0`'s lines at `cols`,
/// then `FUN_005bcfe0` against each list's span.
fn table(setup: &WaveSetup, g: &Globals, cols: &[f32], slot: &[u8]) -> Table {
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    // FUN_005bffb0: the end columns are the wave's ends.
    let lines: Vec<f32> = (0..=NCOLS)
        .map(|c| match c {
            0 => if g.flip { xhi } else { xlo },
            NCOLS => if g.flip { xlo } else { xhi },
            _ => surface::breaking_line(setup, g, cols[c]),
        })
        .collect();
    let one = |i: usize| {
        let (kind, mask) = LISTS[i];
        match span(slot, &setup.x_knots, kind, mask) {
            Some((lo, hi)) => (segments(&lines, lo, hi, xlo, xhi), Some((lo, hi))),
            None => (Vec::new(), None),
        }
    };
    [one(0), one(1), one(2)]
}

/// `FUN_005c07b0`'s ends, `a.x = cols[start]`, `b.x = cols[end]`, per list.
fn fmt_x(t: &Table, cols: &[f32]) -> [String; 3] {
    let at = |j: i64| if (0..=NCOLS as i64).contains(&j) { cols[j as usize] } else { f32::NAN };
    let f = |i: usize| {
        let x: Vec<String> = t[i].0.iter().map(|&(s, e)| format!("{:.9e}:{:.9e}", at(s), at(e))).collect();
        if x.is_empty() { "-".to_string() } else { x.join(",") }
    };
    [f(0), f(1), f(2)]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out_dir = PathBuf::from(args.next().expect("<out dir> <snap>..."));
    std::fs::create_dir_all(&out_dir).expect("out dir");
    let game: PathBuf = match ksps_formats::engine::testdata::game() {
        Some(g) if g.exists() => g,
        _ => {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
    };
    for snap in args {
        let snap = PathBuf::from(snap);
        let stem = snap.file_stem().unwrap().to_string_lossy().into_owned();
        let (header, recs) = match snapshot::open(&snap) {
            Ok(v) => v,
            Err(e) => {
                println!("{stem}: {e:?}");
                continue;
            }
        };
        let beach = header.beach.to_ascii_uppercase();
        let mut setups: HashMap<u32, WaveSetup> = HashMap::new();
        let mut text = String::from("k\tframe\tslot\tn0\tn1\tn2\tcols0\tcols1\tcols2\tx0\tx1\tx2\tspan0\tspan1\tspan2\trender_cols\tlate0\tlate1\tlate2\n");
        let (mut rows, mut over, mut mism, mut wdmism) = (0usize, 0usize, 0usize, 0usize);
        let mut prev: Option<(usize, u32, ksps_formats::engine::WaveGlobals)> = None;
        for (k, rec) in recs.enumerate() {
            let Some(fr) = frame_from(&header, &rec) else { continue };
            let Some(extra) = fr.wave.extra.as_deref() else { continue };
            if extra.len() < SLOT + 0x2808 {
                continue;
            }
            let rw = u32::from_le_bytes(fr.wave.raw[32..36].try_into().unwrap());
            let setup = match setups.get(&rw) {
                Some(s) => s,
                None => match WaveSetup::load(&game, &beach, rw) {
                    Ok(s) => setups.entry(rw).or_insert(s),
                    Err(_) => continue,
                },
            };
            let g = Globals::from_wave(setup, &fr.wave);
            let xhi = setup.xhi;
            let mut cols: Vec<f32> = extra[8..8 + 200]
                .chunks(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            cols.push(xhi);
            let slot = &extra[SLOT..SLOT + 0x2808];
            // The recorded slot and the shipped grid must agree on the zone plane.
            let ncol = u32_at(slot, 0x2804) as usize;
            let nrow = u32_at(slot, 0x2800) as usize;
            if ncol != setup.cols || nrow != setup.rows {
                mism += 1;
            } else {
                for r in 0..nrow {
                    for c in 0..ncol {
                        if u32_at(slot, 0x2000 + 4 * c + 0x40 * r) != setup.zones[r * ncol + c] {
                            mism += 1;
                        }
                    }
                }
            }
            // The two WAVEDATA words the momentum reads (wave2 +0x68dc, slots
            // 0x74 and 0x77) against the shipped record.
            for off in [0x1d0usize, 0x1dc] {
                let rec_v = f32::from_le_bytes(extra[0x68dc + off..0x68dc + off + 4].try_into().unwrap());
                let file_v = setup.wavedata.as_ref().and_then(|w| w.float(off / 4));
                if file_v != Some(rec_v) {
                    wdmism += 1;
                }
            }
            let t = table(setup, &g, &cols, slot);
            // The no-wave2 port's ends for the step k-1 -> k: the previous
            // record's globals with this record's columns (render_cols of the
            // previous record's words and body x).
            let late = match &prev {
                Some((pk, prw, pw)) if *pk + 1 == k && *prw == rw => {
                    let pg = Globals::from_wave(setup, pw);
                    fmt_x(&table(setup, &pg, &cols, slot), &cols)
                }
                _ => ["-".to_string(), "-".to_string(), "-".to_string()],
            };
            let mut ns = [0usize; 3];
            let mut cs = [String::new(), String::new(), String::new()];
            let mut sp = [String::new(), String::new(), String::new()];
            for (i, (segs, span)) in t.iter().enumerate() {
                let Some((lo, hi)) = span else {
                    sp[i] = "-".into();
                    cs[i] = "-".into();
                    continue;
                };
                sp[i] = format!("{lo:.6},{hi:.6}");
                ns[i] = segs.len();
                if segs.len() > 2 {
                    over += 1;
                }
                let c: Vec<String> = segs.iter().map(|(s, e)| format!("{s}:{e}")).collect();
                cs[i] = if c.is_empty() { "-".into() } else { c.join(",") };
            }
            let xs = fmt_x(&t, &cols);
            let _ = writeln!(
                text,
                "{k}\t{}\t{rw}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                rec.frame, ns[0], ns[1], ns[2], cs[0], cs[1], cs[2], xs[0], xs[1], xs[2], sp[0], sp[1], sp[2],
                cols.iter().map(|v| format!("{v:.9e}")).collect::<Vec<_>>().join(","),
                late[0], late[1], late[2]
            );
            prev = Some((k, rw, fr.wave.clone()));
            rows += 1;
        }
        let path = out_dir.join(format!("{stem}.tsv"));
        if rows > 0 {
            std::fs::write(&path, text).expect("write");
        }
        println!(
            "{stem}: {rows} records with wave2; lists over 2 segments: {over}; zone-plane mismatches: {mism}; WAVEDATA 0x1d0/0x1dc mismatches: {wdmism}"
        );
    }
}
