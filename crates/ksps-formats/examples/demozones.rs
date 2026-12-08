//! Which zones a real rider actually occupies.
//!
//! The zone is the engine's own notion of where a rider is on a wave, and it
//! selects which force regime applies -- so a reimplementation whose rider
//! sits in different zones from the recordings' is running different physics
//! whatever its other numbers say. This prints the distribution.
//!
//! It is the same alignment `rideprobe` uses: the per-frame wave phase out of
//! the track, the rider's recorded position, the crest mirrored where the
//! beach's flag says so, and z inverted to a fractional row by bisection on
//! the cross-section. The only addition is the x-to-column inverse, which the
//! zone lookup needs and which `Surface::column_of` supplies.
//!
//! Usage: `cargo run --example demozones -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::wavemode::{Oscillators, Surface};
use ksps_formats::{replay, st2, wave, wavedata};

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
        // The best-scoring candidate only: rideprobe already settled which
        // wave and which scale each demo is, and which way it is mirrored.
        let Some((grid, row)) = candidates.first() else {
            continue;
        };
        let surface = Surface::build(grid, row.scale).expect("surface");
        let osc = wavedata::find(&table, &row.wavedata).and_then(Oscillators::from_record);
        let rows = (surface.z_samples - 1) as f32;
        let extent = (
            surface.index_to_x.eval(0.0),
            surface.index_to_x.eval((surface.x_samples - 1) as f32),
        );
        // Bells and Mundaka read as mirrored, Pipeline as recorded; see
        // `rideprobe` for the burial counts that say so.
        for mirrored in [!demo.level.eq_ignore_ascii_case("Pipeline 2"), demo.level.eq_ignore_ascii_case("Pipeline 2")] {
        let mut seen = [0usize; 32];
        let mut off = 0usize;
        let mut short = 0usize;
        // Speed split by whether the rider is on the water or clear of it.
        // Our rebuild peaks at 18.3 where these reach 30, and it is almost
        // never airborne, so the question is whether their fast frames are
        // the airborne ones.
        let mut v_air: Vec<f32> = Vec::new();
        let mut v_water: Vec<f32> = Vec::new();
        let mut v_rel: Vec<f32> = Vec::new();
        let speed_x = wavedata::find(&table, &row.wavedata)
            .and_then(|r| r.float(wavedata::SPEED_X_SLOT))
            .unwrap_or(0.0);
        let step = replay::SAMPLE_EVERY as f32 / 60.0;
        let mut above = 0usize;
        for (i, s) in demo.samples.iter().enumerate() {
            let frame = i * replay::SAMPLE_EVERY as usize;
            let Some(key) = demo.track.get(frame) else {
                continue;
            };
            let (scale, offset) = osc.map_or((1.0, 0.0), |o| (o.scale(key.value), o.offset(key.value)));
            let [mut x, y, z] = s.position_b;
            if mirrored {
                x = (extent.0 + extent.1) - x;
            }
            let profile = surface.profile(x, scale, offset);
            let (z0, z1) = (profile.at(0.0).1, profile.at(rows).1);
            let (lo, hi) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
            if z < lo || z > hi {
                off += 1;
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
            // Well clear of the water is an air, and the engine does no
            // surface solve there, so it is not in any zone.
            // Speed from the step between consecutive samples.
            if let Some(prev) = demo.samples.get(i.wrapping_sub(1)) {
                let [px, py, pz] = prev.position_b;
                let d = ((x - if mirrored { (extent.0 + extent.1) - px } else { px }).powi(2)
                    + (y - py).powi(2)
                    + (z - pz).powi(2))
                .sqrt();
                let v = d / step;
                // And the same speed measured **relative to the wave**. The
                // recordings are world positions, so they carry whatever
                // motion the wave gives the rider; our own figure is a
                // velocity across a wave this project holds still. SpeedX is
                // what the wave travels at, so taking it off the x component
                // puts both in the same frame.
                let dx = x - if mirrored { (extent.0 + extent.1) - px } else { px };
                let rel = ((dx / step - speed_x).powi(2)
                    + ((y - py) / step).powi(2)
                    + ((z - pz) / step).powi(2))
                .sqrt();
                if rel < 60.0 {
                    v_rel.push(rel);
                }
                if v < 60.0 {
                    if y - profile.at(r).0 > 1.0 {
                        v_air.push(v);
                    } else {
                        v_water.push(v);
                    }
                }
            }
            if y - profile.at(r).0 > 1.0 {
                above += 1;
                continue;
            }
            seen[surface.zone(surface.column_of(x), r).min(31) as usize] += 1;
            // The viewer's "off the face" test, applied to the recordings:
            // the tallest water anywhere in the cross-section at the rider's
            // x, against the same 0.6 threshold. If real riders fail it too,
            // it measures "the wave is short here" and not "he has left it".
            let mut top = f32::MIN;
            let mut rr = 0.0;
            while rr <= rows {
                top = top.max(profile.at(rr).0);
                rr += 1.0;
            }
            if top < 0.6 {
                short += 1;
            }
        }

        let total: usize = seen.iter().sum();
        println!("{}", "=".repeat(60));
        println!(
            "{name}  {} -> {id}{}",
            demo.level,
            if mirrored { ", mirrored" } else { "" }
        );
        println!(
            "  {total} samples on the surface, {above} clear of it, {off} off the cross-section"
        );
        println!(
            "  the viewer's off-the-face test would call {short} of them off the wave ({:.1}%)",
            100.0 * short as f32 / total.max(1) as f32
        );
        // How fast the wave's own accumulator advances. The replay saves it
        // once per frame (`FUN_004eba40`), and it is the integral of the
        // eased `SpeedX` in world units -- the quantity that moves the
        // oscillator phase and the breaking-line warp through a grid that
        // does not itself move. So this is the rate at which the wave's shape
        // travels past a stationary rider, which is the thing that decides
        // how fast his row changes when he is not steering.
        let mut rates: Vec<f32> = Vec::new();
        for w in demo.track.windows(2) {
            let d = (w[1].value - w[0].value) / (1.0 / 60.0);
            if d.is_finite() && d.abs() < 500.0 {
                rates.push(d.abs());
            }
        }
        {
            let mut r = rates.clone();
            r.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if !r.is_empty() {
                println!(
                    "  wave accumulator advances at p10 {:.2}  p50 {:.2}  p90 {:.2}  max {:.2} units/s  (SpeedX {speed_x})",
                    r[r.len() / 10],
                    r[r.len() / 2],
                    r[r.len() * 9 / 10],
                    r[r.len() - 1],
                );
            }
        }
        let pct = |v: &mut Vec<f32>, p: f32| -> f32 {
            if v.is_empty() { return 0.0; }
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v[(((v.len() - 1) as f32) * p).round() as usize]
        };
        println!(
            "  speed on the water  n={:<5} p50 {:6.2}  p90 {:6.2}  max {:6.2}",
            v_water.len(), pct(&mut v_water, 0.5), pct(&mut v_water, 0.9), pct(&mut v_water, 1.0)
        );
        println!(
            "  speed vs the wave   n={:<5} p50 {:6.2}  p90 {:6.2}  max {:6.2}   (SpeedX {speed_x})",
            v_rel.len(), pct(&mut v_rel, 0.5), pct(&mut v_rel, 0.9), pct(&mut v_rel, 1.0)
        );
        println!(
            "  speed clear of it   n={:<5} p50 {:6.2}  p90 {:6.2}  max {:6.2}",
            v_air.len(), pct(&mut v_air, 0.5), pct(&mut v_air, 0.9), pct(&mut v_air, 1.0)
        );
        let mut rank: Vec<(usize, usize)> = seen
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(z, n)| (z, *n))
            .collect();
        rank.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (z, n) in rank {
            println!("    zone {z:#04x}  {n:>5}  {:>5.1}%", 100.0 * n as f32 / total.max(1) as f32);
        }
        }
    }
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
