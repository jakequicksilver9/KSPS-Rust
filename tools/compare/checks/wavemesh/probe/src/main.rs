//! How much curl does the engine's own section put on screen? (WAVEMESH.md 6)
//!
//! ```text
//! cargo run --release -- <BEACH> [seconds=60] [seed=1] [every=2]
//! ```
//!
//! Runs a `Session` with no input, and every `every` seconds evaluates the
//! section exactly as the render does (FUN_005c0030: `line` from
//! `surface::breaking_line`, `cross_section`, rows 0..n-1) at 51 columns
//! spaced evenly over the x knots. For each column it measures:
//!
//! - `throw`: the largest backward step in z along the rows, i.e. how far the
//!   surface folds back over itself (0 for a height field);
//! - `crest`: the highest y.
//!
//! and prints one line per sample: the wave state, how many columns throw more
//! than 1 and 3 units, the largest throw and crest, and the `line` range.
//! Also, once, the throw of the authored grid's own columns, for comparison.
//! Inputs: the game install only (no recording). Nothing is fitted.
//!
//! ```text
//! cargo run --release -- vertices <dump dir> [detail file]
//! ```
//!
//! Predicts the wave vertex buffer (`0x90e718`, 51 x 31 x 0x4c) and its tables
//! from the dump directory's `wavemesh.snap` record (WAVEMESH.md 2..4) and
//! compares them with the live dump in the same directory (see `vertices`).
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ksps_formats::engine::surface::{self, Globals, WaveSetup};
use ksps_formats::engine::{Inputs, Session, frame_from};
use ksps_formats::snapshot;

fn throw_and_crest(points: &[(f32, f32)]) -> (f32, f32) {
    let mut zmax = f32::MIN;
    let mut throw = 0.0f32;
    let mut crest = f32::MIN;
    for &(y, z) in points {
        zmax = zmax.max(z);
        throw = throw.max(zmax - z);
        crest = crest.max(y);
    }
    (throw, crest)
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("vertices") {
        args.next();
        let dir = PathBuf::from(args.next().expect("vertices <dump dir> [detail]"));
        let detail = args.next().map(PathBuf::from);
        let ok = vertices(&dir, detail.as_deref());
        std::process::exit(if ok { 0 } else { 1 });
    }
    let beach = args.next().unwrap_or_else(|| "TEAHUPOO".into()).to_ascii_uppercase();
    let seconds: f32 = args.next().map_or(60.0, |v| v.parse().expect("seconds"));
    let seed: u32 = args.next().map_or(1, |v| v.parse().expect("seed"));
    let every: f32 = args.next().map_or(2.0, |v| v.parse().expect("every"));
    let game: PathBuf = match ksps_formats::engine::testdata::game() {
        Some(g) if g.exists() => g,
        _ => {
            ksps_formats::engine::testdata::skip("no game install");
            return;
        }
    };
    let mut s = Session::with_seed(&game, &beach, seed).expect("session");
    {
        let setup = s.setup();
        let g = &setup.grid;
        let mut line = String::new();
        for c in 0..g.x_samples {
            let pts: Vec<(f32, f32)> = (0..g.z_samples)
                .filter_map(|r| g.scaled(c, r, setup.row.scale).map(|p| (p[1], p[2])))
                .collect();
            let (t, cr) = throw_and_crest(&pts);
            line += &format!(" {:.1}/{:.1}", t, cr);
        }
        println!(
            "{beach} ({}.WAVE scale {}): authored columns throw/crest:{line}",
            setup.row.wave, setup.row.scale
        );
        println!("   t  stage mode wphase  k     cols>1 cols>3  max_throw max_crest  line range");
    }
    let dt = 1.0 / 30.0;
    let mut next = 0.0f32;
    let mut t = 0.0f32;
    while t <= seconds {
        if t >= next {
            next += every;
            let setup = s.setup();
            let g = Globals::from_wave(setup, s.wave());
            let rows = setup.rows.max(2);
            let (x0, x1) = (setup.x_knots[0], setup.x_knots[setup.cols.max(2) - 1]);
            let (mut n1, mut n3, mut mt, mut mc) = (0, 0, 0.0f32, f32::MIN);
            let (mut lmin, mut lmax) = (f32::MAX, f32::MIN);
            for ix in 0..51 {
                let x = x0 + (x1 - x0) * ix as f32 / 50.0;
                let line = surface::breaking_line(setup, &g, x);
                lmin = lmin.min(line);
                lmax = lmax.max(line);
                let sec = surface::cross_section(setup, &g, x, line);
                let pts: Vec<(f32, f32)> = (0..=(rows - 1) * 8)
                    .map(|i| surface::section_point(setup, &sec, i as f32 / 8.0))
                    .collect();
                let (th, cr) = throw_and_crest(&pts);
                n1 += usize::from(th > 1.0);
                n3 += usize::from(th > 3.0);
                mt = mt.max(th);
                mc = mc.max(cr);
            }
            println!(
                "{t:5.1}  {:>3}  {:>3}  {:>3}  {:5.2}  {n1:>6} {n3:>6}  {mt:9.2} {mc:9.2}  {lmin:.1}..{lmax:.1}",
                g.stage, g.mode, g.wphase, g.wphase_k
            );
        }
        s.tick(Inputs { stick_x: 0.0, stick_y: 0.0, buttons: 0 });
        t += dt;
    }
}

fn f32s(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn u32s(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

/// Max abs difference of two slices.
fn maxd(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

/// The vertex buffer check. Inputs from the dump's snapshot record (record
/// N, the frame the buffer was read at): wave globals, wave2 (render columns,
/// render rows, the slot's plane 0), and the game install. The dumped tables
/// are compared, never used as inputs. One exception: the uv scroll offsets
/// (`0x950e28/2c`) are not recorded, so `u0, v0` are taken from the dumped
/// vertex 0 (ORACLE: from the dump itself); the slopes are predicted.
fn vertices(dir: &Path, detail: Option<&Path>) -> bool {
    let game: PathBuf = match ksps_formats::engine::testdata::game() {
        Some(g) if g.exists() => g,
        _ => {
            ksps_formats::engine::testdata::skip("no game install");
            return true;
        }
    };
    let read = |n: &str| std::fs::read(dir.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
    let vb = read("0x90e718.bin");
    let d_lines = f32s(&read("0x948dd0.bin"));
    let d_cols = f32s(&read("0x951088.bin"));
    let d_rows = f32s(&read("0x950e38.bin"));
    let d_rest = f32s(&read("0x951008.bin"));
    let d_seg = u32s(&read("0x948f88.bin"));
    let snap = dir.join("wavemesh.snap");
    let (header, mut recs) = snapshot::open(&snap).expect("wavemesh.snap");
    let rec = recs.next().expect("one record");
    let cur = frame_from(&header, &rec).expect("rider record");
    let extra = cur.wave.extra.as_deref().expect("wave2");
    let rw_wave = u32::from_le_bytes(cur.wave.raw[32..36].try_into().unwrap());
    let beach = header.beach.to_ascii_uppercase();
    let setup = WaveSetup::load(&game, &beach, rw_wave).expect("setup");
    let g = Globals::from_wave(&setup, &cur.wave);
    let slot = &extra[0x1a4..0x1a4 + 0x2808];
    let pf = |off: usize| f32::from_le_bytes(slot[off..off + 4].try_into().unwrap());
    let mut out = String::new();
    let mut lines_out = Vec::new();
    let mut ok = true;

    // Tables.
    let mut cols = f32s(&extra[0x8..0x8 + 200]);
    cols.push(setup.xhi);
    let (xlo, xhi) = (setup.xlo, setup.xhi);
    let lines: Vec<f32> = (0..51)
        .map(|c| match c {
            0 => if g.flip { xhi } else { xlo },
            50 => if g.flip { xlo } else { xhi },
            _ => surface::breaking_line(&setup, &g, cols[c]),
        })
        .collect();
    let n = setup.rows;
    let knots = &setup.row_knots;
    let mut rows = f32s(&extra[0xd4..0xd4 + 120]);
    rows.push(knots[n - 1]);
    let segs: Vec<usize> = rows
        .iter()
        .map(|&r| {
            let mut i = 0;
            while i + 2 < n + 1 && i + 1 < n && r > knots[i + 1] {
                i += 1;
            }
            i
        })
        .collect();
    let rest: Vec<f32> = rows.iter().map(|&r| setup.rest.eval(r)).collect();
    let segs_ok = segs.iter().zip(&d_seg).filter(|(a, b)| **a as u32 == **b).count();
    let tline = format!(
        "tables: cols max|d| {:.2e}  lines max|d| {:.2e}  rows max|d| {:.2e}  rest max|d| {:.2e}  row segments {segs_ok}/31",
        maxd(&cols, &d_cols),
        maxd(&lines, &d_lines),
        maxd(&rows, &d_rows),
        maxd(&rest, &d_rest)
    );
    lines_out.push(tline);
    for c in 0..51 {
        let _ = writeln!(out, "col {c:2} x {:9.4} / {:9.4}  line {:9.4} / {:9.4}", cols[c], d_cols[c], lines[c], d_lines[c]);
    }

    // Vertices.
    let xk = &setup.x_knots;
    let nxk = setup.cols;
    let (tile_u, tile_v) = setup
        .wavedata
        .as_ref()
        .map_or((f32::NAN, f32::NAN), |w| (w.float(2).unwrap_or(f32::NAN), w.float(3).unwrap_or(f32::NAN)));
    let su = if g.flip { tile_u } else { -tile_u } / (xhi - xlo);
    let sv = tile_v / (setup.zhi - setup.zlo);
    let vert = |c: usize, j: usize| -> Vec<f32> {
        let o = 0x4c * (31 * c + j);
        f32s(&vb[o..o + 0x4c])
    };
    let u0 = vert(0, 0)[7] - su * cols[0];
    let v0 = vert(0, 0)[8] - sv * rest[0];
    let (mut pos_ring, mut pos_in, mut nrm, mut uvd, mut fixed_bad) = (0f32, 0f32, 0f32, 0f32, 0usize);
    let (mut col_exact, mut col_close, mut foam_exact) = (0usize, 0usize, 0usize);
    let mut worst = (0f32, 0usize, 0usize);
    for c in 0..51 {
        let x = cols[c];
        let line = lines[c];
        let sec = surface::cross_section(&setup, &g, x, line);
        // x-knot segment of `line` (FUN_005c0030 0x5c008a) and its fraction.
        let (mut lo, mut hi) = (0usize, nxk - 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if xk[mid] < line { lo = mid } else { hi = mid }
        }
        let cf = (line - xk[lo]) / (xk[lo + 1] - xk[lo]);
        for j in 0..31 {
            let r = rows[j];
            let d = vert(c, j);
            let ring = c == 0 || c == 50 || j == 0 || j == 30;
            let (p, nv) = if ring {
                ([x, 0.0, rest[j]], [0.0, 1.0, 0.0])
            } else {
                let i = segs[j];
                let u = r - knots[i];
                let val = |b: usize| ((sec[b + i] * u + sec[b + 16 + i]) * u + sec[b + 32 + i]) * u + sec[b + 48 + i];
                let der = |b: usize| (sec[b + i] * 3.0 * u + 2.0 * sec[b + 16 + i]) * u + sec[b + 32 + i];
                let (yd, zd) = (der(0), der(64));
                let l = (zd * zd + yd * yd).sqrt();
                ([x, val(0), val(64)], [0.0, zd / l, -yd / l])
            };
            let dp = maxd(&p, &d[0..3]);
            if ring { pos_ring = pos_ring.max(dp) } else { pos_in = pos_in.max(dp) }
            if !ring && dp > worst.0 {
                worst = (dp, c, j);
            }
            nrm = nrm.max(maxd(&nv, &d[3..6]));
            let l2 = (nv[1] * nv[1] + nv[2] * nv[2]).sqrt();
            let tail = [-nv[2] / l2, nv[1] / l2, nv[0], nv[1], nv[2]];
            nrm = nrm.max(maxd(&tail, &d[13..18]));
            if d[9..13] != [1.0, 0.0, 0.0, 0.0] {
                fixed_bad += 1;
            }
            uvd = uvd.max((su * x + u0 - d[7]).abs()).max((sv * rest[j] + v0 - d[8]).abs());
            // Colour and foam: bilinear plane 0.
            let ri = r.trunc() as usize;
            let fr = r - r.trunc();
            // The x87 runs at 24-bit precision under Direct3D, so every step
            // rounds to f32: weights (1-cf)(1-f), (1-cf)f, cf(1-f), cf f
            // (0x5c017a..0x5c0190), then ((w11 P11 + w01 P01) + w10 P10) + w00 P00
            // (0x5c0300..0x5c03c8 for the four colour bytes), then __ftol truncates.
            let omc = 1.0f32 - cf;
            let ofr = 1.0f32 - fr;
            let (w00, w01, w10, w11) = (omc * ofr, omc * fr, ofr * cf, fr * cf);
            let ch = |k: usize| -> f32 {
                let at = |cc: usize, rr: usize| pf(0x140 * cc + 0x14 * rr + k);
                let rr1 = (ri + 1).min(15);
                if k == 0x10 {
                    // the foam channel sums in another order (0x5c03cd..0x5c03fb)
                    ((w11 * at(lo + 1, rr1) + w10 * at(lo + 1, ri)) + w01 * at(lo, rr1)) + w00 * at(lo, ri)
                } else {
                    ((w11 * at(lo + 1, rr1) + w01 * at(lo, rr1)) + w10 * at(lo + 1, ri)) + w00 * at(lo, ri)
                }
            };
            let t = |k: usize| ch(k).trunc() as i64 as u32 & 0xff;
            let pred = (t(0xc) << 24) | (t(8) << 16) | (t(4) << 8) | t(0);
            let got = d[6].to_bits();
            col_exact += usize::from(pred == got);
            let close = (0..4).all(|b| (((pred >> (8 * b)) & 0xff) as i32 - ((got >> (8 * b)) & 0xff) as i32).abs() <= 1);
            col_close += usize::from(close);
            let foam = (ch(0x10).trunc() as i64 as u32) & 0xff;
            let gf = vb[0x4c * (31 * c + j) + 0x48] as u32;
            foam_exact += usize::from(foam == gf);
            if foam != gf {
                let _ = writeln!(out, "foam c{c} j{j}: pred {foam} got {gf} (line {line:.3} seg {lo} cf {cf:.4} r {r:.4} ri {ri})");
            }
            if pred != got {
                let _ = writeln!(out, "colour c{c} j{j}: pred {pred:08x} got {got:08x} (line {line:.3} seg {lo} cf {cf:.4} r {r:.4})");
            }
        }
    }
    lines_out.push(format!(
        "vertices 1581: position max|d| ring {pos_ring:.2e} interior {pos_in:.2e} (worst c{} j{}); normal/basis max|d| {nrm:.2e}; dwords 9..12 != (1,0,0,0): {fixed_bad}",
        worst.1, worst.2
    ));
    lines_out.push(format!(
        "uv: u = {su:.6}*x + u0, v = {sv:.6}*rest + v0 (TileU {tile_u}, TileV {tile_v}; u0, v0 from vertex 0): max|d| {uvd:.2e}"
    ));
    lines_out.push(format!(
        "colour dword exact {col_exact}/1581, within 1 per byte {col_close}/1581; foam byte exact {foam_exact}/1581"
    ));
    ok &= maxd(&cols, &d_cols) < 1e-4 && maxd(&rows, &d_rows) < 1e-4 && segs_ok == 31;
    ok &= pos_ring < 1e-5 && pos_in < 1e-5 && nrm < 1e-5 && uvd < 1e-5;
    ok &= col_exact == 1581 && foam_exact == 1581 && fixed_bad == 0;
    for l in &lines_out {
        println!("{l}");
    }
    println!("RESULT: {}", if ok { "PASS" } else { "FAIL" });
    if let Some(p) = detail {
        let _ = std::fs::write(p, lines_out.join("\n") + "\n" + &out);
    }
    ok
}
