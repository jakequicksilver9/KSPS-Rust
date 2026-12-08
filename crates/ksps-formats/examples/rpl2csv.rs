//! A shipped demo replay as a telemetry CSV, in the format of
//! `tools/compare/SCHEMA.md`.
//!
//! The diff tool (`tools/compare/diff.py`) compares two of these files with
//! one formula. The live memory tap on the real game is the eventual source of
//! the `real` side; until it exists, the three `.RPL` demos are the only real
//! rides there are, and this puts them in the same shape.
//!
//! What a replay records and what it does not, column by column:
//!
//! - `t`, `frame`, `state`: every frame. The time is the track's own clock,
//!   which is not a uniform 1/60 in two of the three demos.
//! - `x,y,z`, `vx,vy,vz`: one rider sample every [`replay::SAMPLE_EVERY`]
//!   frames, so they are filled on those frames and **empty** on the others.
//!   The position is node B (floats 3..6), the board, which is the node
//!   `takeoff` and `ridestats` measure; the velocity is the recorded momentum
//!   over the mass of 1.0.
//! - `zone`, `airborne`: not recorded. Both are derived exactly as `takeoff`
//!   derives them, on the sample frames only: the rider's z is inverted onto
//!   the unwarped cross-section at his x (oscillators from the recorded wave
//!   phase), the zone is the authored zone at that column and row, and he is
//!   airborne when he is more than 1.0 above that water. Where his z falls
//!   outside the cross-section both are left empty, as `takeoff` drops those
//!   frames.
//! - `stick_x,stick_y,buttons`: not recorded at all. The second per-frame
//!   array looked like controller state once and turned out to be the state
//!   machine's output (see `replay::FrameRecord`), so these are always empty.
//!
//! Usage:
//!
//! ```text
//! cargo run -p ksps-formats --example rpl2csv -- <replay.RPL> [out.csv] [data root]
//! ```
//!
//! The data root defaults to the replay's grandparent directory, which is
//! `Game/Data` for a shipped demo. With no output path the CSV goes to stdout.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ksps_formats::wavemode::{Oscillators, Surface};
use ksps_formats::{replay, st2, wave, wavedata};

/// How far clear of the water counts as airborne: `takeoff`'s and
/// `demozones`' threshold, so all three agree on what an air is.
const CLEAR: f32 = 1.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(rpl) = args.next() else {
        eprintln!("usage: rpl2csv <replay.RPL> [out.csv] [data root]");
        std::process::exit(2);
    };
    let out = args.next();
    let rpl = PathBuf::from(rpl);
    let root = args.next().map(PathBuf::from).unwrap_or_else(|| {
        rpl.parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    });

    let bytes = fs::read(&rpl).expect("read replay");
    let demo = replay::parse(&bytes).expect("parse replay");

    // The wave the replay was recorded on, the way `takeoff` finds it: the
    // level field is a career display name, resolved through CAREERDATA.
    let career = career_names(&root);
    let id = career
        .iter()
        .find(|(display, _)| display.eq_ignore_ascii_case(&demo.level))
        .map(|(_, id)| id.to_ascii_uppercase().replace(' ', ""));
    let table = find_wavedata(&root);
    let wave_bits = id.as_deref().and_then(|id| find_wave(&root, id)).and_then(|c| {
        let (grid, row) = c.into_iter().next()?;
        let surface = Surface::build(&grid, row.scale)?;
        let osc = table
            .as_ref()
            .and_then(|t| wavedata::find(t, &row.wavedata))
            .and_then(Oscillators::from_record);
        Some((surface, osc, row.wave.clone(), row.scale))
    });
    if wave_bits.is_none() {
        eprintln!(
            "rpl2csv: no wave found for '{}' under {}; zone and airborne will be empty",
            demo.level,
            root.display()
        );
    }

    let mut text = String::new();
    let name = rpl.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    text.push_str(&format!(
        "# source: real, beach: {}, fps: 60, from the shipped demo {name} (level '{}'), not the live tap\n",
        id.as_deref().unwrap_or("?"),
        demo.level
    ));
    if let Some((_, _, wave_name, scale)) = &wave_bits {
        text.push_str(&format!("# wave: {wave_name} at scale {scale:.2}\n"));
    }
    text.push_str(&format!(
        "# rows: one per recorded frame; x,y,z,vx,vy,vz,zone,airborne only every {} frames (one rider sample per {})\n",
        replay::SAMPLE_EVERY,
        replay::SAMPLE_EVERY
    ));
    text.push_str("# position: node B (sample floats 3..6, the board), wave grid frame as recorded; velocity: momentum / mass 1.0\n");
    text.push_str("# zone, airborne: derived as the takeoff example does (unwarped cross-section, clear of the water by > 1.0); empty off the profile\n");
    text.push_str("# stick_x, stick_y, buttons: not recorded by .RPL; buttons bits: none\n");
    text.push_str("t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons\n");

    let (mut air, mut water, mut unresolved) = (0usize, 0usize, 0usize);
    for (frame, key) in demo.track.iter().enumerate() {
        let state = demo.input.get(frame).map(|r| r.state());
        let sampled = frame % replay::SAMPLE_EVERY as usize == 0;
        let sample = sampled
            .then(|| demo.samples.get(frame / replay::SAMPLE_EVERY as usize))
            .flatten();
        let mut cells: Vec<String> = vec![format!("{:.5}", key.time), frame.to_string()];
        match sample {
            Some(s) => {
                let [x, y, z] = s.position_b;
                let v = s.velocity(ksps_formats::rider::MASS);
                for c in [x, y, z, v[0], v[1], v[2]] {
                    cells.push(format!("{c:.5}"));
                }
            }
            None => cells.extend(std::iter::repeat_n(String::new(), 6)),
        }
        cells.push(state.map_or_else(String::new, |s| format!("{s:x}")));
        // Zone and airborne, as `takeoff` resolves them.
        let resolved = match (sample, &wave_bits) {
            (Some(s), Some((surface, osc, _, _))) => resolve(surface, osc.as_ref(), key.value, s.position_b),
            _ => None,
        };
        match resolved {
            Some((zone, on_water)) => {
                cells.push(format!("{zone:x}"));
                cells.push(if on_water { "0" } else { "1" }.to_string());
                if on_water {
                    water += 1;
                } else {
                    air += 1;
                }
            }
            None => {
                if sample.is_some() {
                    unresolved += 1;
                }
                cells.push(String::new());
                cells.push(String::new());
            }
        }
        // Stick and buttons: not in the file.
        cells.extend(std::iter::repeat_n(String::new(), 3));
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    eprintln!(
        "rpl2csv: {} frames, {} samples: {water} on the water, {air} airborne ({:.1}%), {unresolved} off the profile",
        demo.track.len(),
        demo.samples.len(),
        100.0 * air as f32 / (air + water).max(1) as f32
    );

    match out {
        Some(path) => {
            if let Some(dir) = Path::new(&path).parent() {
                let _ = fs::create_dir_all(dir);
            }
            fs::write(&path, text).expect("write csv");
            eprintln!("rpl2csv: wrote {path}");
        }
        None => {
            std::io::stdout().write_all(text.as_bytes()).expect("stdout");
        }
    }
}

/// The zone under the rider and whether he is on the water, by `takeoff`'s
/// inversion: find the row whose cross-section z is his z, and compare his
/// height with the water there.
fn resolve(surface: &Surface, osc: Option<&Oscillators>, phase: f32, p: [f32; 3]) -> Option<(u8, bool)> {
    let rows = (surface.z_samples - 1) as f32;
    let (scale, offset) = osc.map_or((1.0, 0.0), |o| (o.scale(phase), o.offset(phase)));
    let [x, y, z] = p;
    let profile = surface.profile(x, scale, offset);
    let (z0, z1) = (profile.at(0.0).1, profile.at(rows).1);
    let (lo, hi) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
    if z < lo || z > hi {
        return None;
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
    let above = y - profile.at(r).0;
    Some((surface.zone(surface.column_of(x), r), above <= CLEAR))
}

fn find_wavedata(root: &Path) -> Option<Vec<wavedata::Record>> {
    for path in stashes(root) {
        let Ok(bytes) = fs::read(&path) else { continue };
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
