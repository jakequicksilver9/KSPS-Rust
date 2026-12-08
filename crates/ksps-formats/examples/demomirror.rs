//! Which x-to-column mapping puts the recordings' riders on the wave's face.
//!
//! `demozones` reports every replay, on every beach and either mirror, sitting
//! in zones 3, 6, 0x0b and 0x0e -- the shoulder columns 9..13 -- with zone 1,
//! the band under the lip, never appearing once and zone 9, the pocket face,
//! under 2%. A KSPS ride is spent on the face and under the lip, so it is the
//! mapping, not the riding, that puts them out on the flats.
//!
//! The suspect is the mirror. `demozones` reflects about the midpoint of the
//! grid's x extent, `x -> (x0 + xlast) - x`, but the authored columns are
//! wildly non-uniform -- Bells runs -36, -30, -20, -12, -7, 1, 3, 5, 8, 12,
//! 19, 35, 70, 107, 140 -- so that midpoint is 52, out in the flats, and
//! reflecting about it is not a mirror of anything. A mirror of the wave is a
//! reversal of its column order.
//!
//! So this scores four mappings by where they say the riders were. The face
//! and lip zones are 9, 1, 2, 8 and 7; the shoulder is 3, 6, 0x0b, 5, 12, 13,
//! and 0x0e is the boundary.
//!
//! Usage: `cargo run --example demomirror -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::wavemode::{Oscillators, Surface};
use ksps_formats::{replay, st2, wave, wavedata};

/// Zones 9, 1, 2, 8, 7: the pocket face, the band under the lip, the lip's
/// tip and its top. Where surfing happens.
const FACE: [u8; 5] = [9, 1, 2, 8, 7];

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let root = Path::new(&root);
    let career = career_names(root);
    let table = find_wavedata(root).expect("WAVEDATA.DAT");
    let dir = root.join("DEMOS");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("DEMOS")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpl")))
        .collect();
    paths.sort();

    let names = [
        "column_of(x)                as recorded",
        "column_of(x0 + xlast - x)   reflect about the extent midpoint",
        "last - column_of(x)         reverse the column order",
        "column_of(-x)               reflect about x = 0",
    ];
    let mut totals = [[0usize; 32]; 4];
    let mut all_resid: [Vec<f32>; 4] = Default::default();

    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bytes = fs::read(&path).expect("read replay");
        let demo = replay::parse(&bytes).expect(&name);
        let Some(id) = career
            .iter()
            .find(|(display, _)| display.eq_ignore_ascii_case(&demo.level))
            .map(|(_, id)| id.to_ascii_uppercase().replace(' ', ""))
        else {
            continue;
        };
        let Some(candidates) = find_wave(root, &id) else {
            continue;
        };
        let Some((grid, row)) = candidates.first() else {
            continue;
        };
        let surface = Surface::build(grid, row.scale).expect("surface");
        let osc = wavedata::find(&table, &row.wavedata).and_then(Oscillators::from_record);
        let rows = (surface.z_samples - 1) as f32;
        let last = (surface.x_samples - 1) as f32;
        let x0 = surface.index_to_x.eval(0.0);
        let xlast = surface.index_to_x.eval(last);

        println!("============================================================");
        println!("{name}  {} -> {}", demo.level, row.wave);
        println!(
            "  grid x {x0:.0} .. {xlast:.0}, face columns 2..8 at x {:.0} .. {:.0}",
            surface.index_to_x.eval(2.0),
            surface.index_to_x.eval(8.0)
        );

        let mut seen = [[0usize; 32]; 4];
        let mut resid: [Vec<f32>; 4] = Default::default();
        let mut missed = [0usize; 4];
        let mut xs: Vec<f32> = Vec::new();
        let mut rs: Vec<f32> = Vec::new();
        for (i, s) in demo.samples.iter().enumerate() {
            let frame = i * replay::SAMPLE_EVERY as usize;
            let Some(key) = demo.track.get(frame) else {
                continue;
            };
            let (scale, offset) =
                osc.map_or((1.0, 0.0), |o| (o.scale(key.value), o.offset(key.value)));
            let [x, y, z] = s.position_b;
            // The row solve is the one `demozones` and `rideprobe` already
            // use, and it is not what is in question here: it runs on the
            // cross-section at the recorded x, which the mirror does not
            // move. Only the column the zone is read from is in question.
            let profile = surface.profile(x, scale, offset);
            let (z0, z1) = (profile.at(0.0).1, profile.at(rows).1);
            let (lo, hi) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
            if z < lo || z > hi {
                continue;
            }
            let rising = z1 > z0;
            let (mut a, mut b) = (0.0f32, rows);
            for _ in 0..24 {
                let mid = 0.5 * (a + b);
                if (profile.at(mid).1 < z) == rising {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            let r = 0.5 * (a + b);
            // Airs are in no zone: the engine runs no surface solve there.
            if y - profile.at(r).0 > 1.0 {
                continue;
            }
            xs.push(x);
            rs.push(r);
            let columns = [
                surface.column_of(x),
                surface.column_of(x0 + xlast - x),
                last - surface.column_of(x),
                surface.column_of(-x),
            ];
            for (k, c) in columns.iter().enumerate() {
                let zone = surface.zone(*c, r).min(31) as usize;
                seen[k][zone] += 1;
                totals[k][zone] += 1;
                // **The test that is not circular.** Scoring a mapping by how
                // much face it finds assumes the answer: any transform that
                // lands these samples in columns 2..8 scores well, because
                // that is where the face is authored. So instead solve the
                // ride again on the cross-section the mapping actually
                // claims, and ask whether the recorded height fits it. A
                // rider's y sits on the water, so the frame he was recorded
                // in is the one whose surface passes through his position.
                let cx = surface.index_to_x.eval(*c);
                let prof = surface.profile(cx, scale, offset);
                let (c0, c1) = (prof.at(0.0).1, prof.at(rows).1);
                let (clo, chi) = if c0 <= c1 { (c0, c1) } else { (c1, c0) };
                if z < clo || z > chi {
                    missed[k] += 1;
                    continue;
                }
                let up = c1 > c0;
                let (mut p, mut q) = (0.0f32, rows);
                for _ in 0..24 {
                    let mid = 0.5 * (p + q);
                    if (prof.at(mid).1 < z) == up {
                        p = mid;
                    } else {
                        q = mid;
                    }
                }
                let dy = (y - prof.at(0.5 * (p + q)).0).abs();
                resid[k].push(dy);
                all_resid[k].push(dy);
            }
        }
        xs.sort_by(f32::total_cmp);
        rs.sort_by(f32::total_cmp);
        if xs.is_empty() {
            continue;
        }
        let q = |v: &Vec<f32>, p: f32| v[((v.len() - 1) as f32 * p) as usize];
        println!(
            "  recorded x   min {:.1}  p10 {:.1}  p50 {:.1}  p90 {:.1}  max {:.1}",
            xs[0],
            q(&xs, 0.1),
            q(&xs, 0.5),
            q(&xs, 0.9),
            xs[xs.len() - 1]
        );
        println!(
            "  solved row   min {:.1}  p50 {:.1}  max {:.1}",
            rs[0],
            q(&rs, 0.5),
            rs[rs.len() - 1]
        );
        for (k, n) in names.iter().enumerate() {
            report(n, &seen[k]);
            height(&mut resid[k], missed[k]);
        }
    }
    println!("============================================================");
    println!("ALL REPLAYS TOGETHER");
    for (k, n) in names.iter().enumerate() {
        report(n, &totals[k]);
        height(&mut all_resid[k], 0);
    }
}

/// How far the recorded height sits from the water the mapping claims.
fn height(resid: &mut Vec<f32>, missed: usize) {
    if resid.is_empty() {
        println!("                     height: nothing solved");
        return;
    }
    resid.sort_by(f32::total_cmp);
    let q = |p: f32| resid[((resid.len() - 1) as f32 * p) as usize];
    let near = resid.iter().filter(|d| **d < 1.0).count();
    println!(
        "                     height off the water by p50 {:.2}  p90 {:.2}; within 1.0 for {:.0}% ({} missed the section)",
        q(0.5),
        q(0.9),
        100.0 * near as f32 / resid.len() as f32,
        missed
    );
}

fn report(name: &str, seen: &[usize; 32]) {
    let total: usize = seen.iter().sum();
    if total == 0 {
        println!("    {name}: nothing");
        return;
    }
    let face: usize = FACE.iter().map(|z| seen[*z as usize]).sum();
    let mut top: Vec<(usize, usize)> = seen
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, n)| *n > 0)
        .collect();
    top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let listed: Vec<String> = top
        .iter()
        .take(5)
        .map(|(z, n)| format!("{z:#04x} {:.0}%", 100.0 * *n as f32 / total as f32))
        .collect();
    println!(
        "    face+lip {:>5.1}%   {name}\n                     {}",
        100.0 * face as f32 / total as f32,
        listed.join("  ")
    );
}

fn find_wavedata(root: &Path) -> Option<Vec<wavedata::Record>> {
    for path in stashes(root) {
        let bytes = fs::read(&path).ok()?;
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            if e.name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("WAVEDATA.DAT"))
            {
                return wavedata::parse(stash.payload(e).ok()?).ok();
            }
        }
    }
    None
}

/// Every one of the beach's waves with its `.BEACH` row.
///
/// All of them, because which one a demo rode is not recorded and the rows
/// differ in scale, so the fit itself has to say.
fn find_wave(root: &Path, id: &str) -> Option<Vec<(wave::Wave, wave::BeachWave)>> {
    for path in stashes(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            let Ok(n) = e.name() else { continue };
            let upper = n.to_ascii_uppercase();
            if !upper.ends_with(".BEACH") {
                continue;
            }
            let stem = upper
                .rsplit(['\\', '/'])
                .next()
                .unwrap()
                .trim_end_matches(".BEACH")
                .replace(' ', "");
            if stem != id {
                continue;
            }
            let rows = wave::parse_beach(stash.payload(e).ok()?).ok()?;
            let mut out = Vec::new();
            for row in rows {
                let wanted = format!("{}.WAVE", row.wave.to_ascii_uppercase());
                let Some(entry) = stash.find(&wanted) else {
                    continue;
                };
                let Ok(payload) = stash.payload(entry) else {
                    continue;
                };
                let Ok(grid) = wave::Wave::parse(payload) else {
                    continue;
                };
                out.push((grid, row));
            }
            return Some(out);
        }
    }
    None
}

fn career_names(root: &Path) -> Vec<(String, String)> {
    for path in stashes(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(stash) = st2::Stash::parse(&bytes) else {
            continue;
        };
        for e in &stash.entries {
            if !e
                .name()
                .is_ok_and(|n| n.to_ascii_uppercase().ends_with("CAREERDATA.DAT"))
            {
                continue;
            }
            let Ok(text) = stash.payload(e) else { continue };
            let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            let mut out = Vec::new();
            for line in String::from_utf8_lossy(&text[..end]).lines() {
                let cells: Vec<&str> = line.split(',').map(str::trim).collect();
                if cells.len() > 2 && !cells[0].is_empty() {
                    out.push((cells[1].to_string(), cells[0].to_string()));
                }
            }
            return out;
        }
    }
    Vec::new()
}

fn stashes(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("st2")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}
