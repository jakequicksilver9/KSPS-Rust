//! Where the recordings' riders actually take off.
//!
//! The air cycle is a third of a real ride and ours never fires once. It is
//! gated on `PRELAUNCH_ZONES = [7, 8, 0x0f, 0x10, 2]`, taken from the set
//! `FUN_004cdc80` compares `R+0xdb4` against -- and that cannot be the
//! authored zone, because an authored zone id runs 0 to 14 while two of those
//! five are 15 and 16. The recordings never visit any of them.
//!
//! So ask the recordings instead. A take-off is observable without knowing
//! what the field is: it is the frame a rider stops being on the water and
//! starts being clear of it. This finds those transitions and reports where
//! he was in the frame before -- which zone, which row, how fast, and how
//! steeply he was already climbing.
//!
//! Usage: `cargo run --example takeoff -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::wavemode::{Oscillators, Surface};
use ksps_formats::{replay, st2, wave, wavedata};

/// How far clear of the water counts as airborne, the same threshold
/// `demozones` uses, so the two agree on what an air is.
const CLEAR: f32 = 1.0;

/// One resolved frame of a recording.
struct Frame {
    on_water: bool,
    zone: u8,
    row: f32,
    y: f32,
    pos: [f32; 3],
    /// The board's own rotation, so its yaw rate can be measured rather than
    /// quoted. The harness compares itself against "turn rate, deg/s p50
    /// 172-293", another hardcoded string, and five such references in this
    /// project have now turned out to measure something other than what they
    /// were compared against.
    rot: [f32; 4],
}

/// Rotate a vector by a quaternion read as `[x, y, z, w]`.
fn spin(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let u = [x, y, z];
    let t = cross(u, v);
    let t = [t[0] + w * v[0], t[1] + w * v[1], t[2] + w * v[2]];
    let t = cross(u, t);
    [v[0] + 2.0 * t[0], v[1] + 2.0 * t[1], v[2] + 2.0 * t[2]]
}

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

    let mut zone_takeoff = [0usize; 32];
    let mut zone_all = [0usize; 32];
    let mut rows_takeoff: Vec<f32> = Vec::new();
    let mut rows_all: Vec<f32> = Vec::new();
    let mut climb: Vec<f32> = Vec::new();
    let mut speed: Vec<f32> = Vec::new();
    let mut airs = 0usize;
    let mut air_frames = 0usize;
    let mut water_frames = 0usize;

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
        let step = replay::SAMPLE_EVERY as f32 / 60.0;

        // Resolve every frame first, then look at the transitions, because a
        // take-off is a property of two consecutive frames and not of one.
        let mut frames: Vec<Option<Frame>> = Vec::new();
        for (i, s) in demo.samples.iter().enumerate() {
            let frame = i * replay::SAMPLE_EVERY as usize;
            let Some(key) = demo.track.get(frame) else {
                frames.push(None);
                continue;
            };
            let (scale, offset) =
                osc.map_or((1.0, 0.0), |o| (o.scale(key.value), o.offset(key.value)));
            let [x, y, z] = s.position_b;
            let profile = surface.profile(x, scale, offset);
            let (z0, z1) = (profile.at(0.0).1, profile.at(rows).1);
            let (lo, hi) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
            if z < lo || z > hi {
                frames.push(None);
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
            let above = y - profile.at(r).0;
            frames.push(Some(Frame {
                rot: s.rotation,
                on_water: above <= CLEAR,
                zone: surface.zone(surface.column_of(x), r),
                row: r,
                y,
                pos: [x, y, z],
            }));
        }

        let mut here_airs = 0usize;
        for i in 1..frames.len() {
            let (Some(prev), Some(now)) = (&frames[i - 1], &frames[i]) else {
                continue;
            };
            if prev.on_water {
                water_frames += 1;
                zone_all[prev.zone.min(31) as usize] += 1;
                rows_all.push(prev.row);
            } else {
                air_frames += 1;
            }
            // The take-off frame is the last one on the water.
            if prev.on_water && !now.on_water {
                here_airs += 1;
                airs += 1;
                zone_takeoff[prev.zone.min(31) as usize] += 1;
                rows_takeoff.push(prev.row);
                // How steeply he was already going up, and how fast, in the
                // frame he left. If the engine launches a rider who is
                // already climbing hard, that is what a bank test looks like
                // from the outside.
                if let Some(before) = frames.get(i - 2).and_then(|f| f.as_ref()) {
                    climb.push((prev.y - before.y) / step);
                    let d = ((prev.pos[0] - before.pos[0]).powi(2)
                        + (prev.pos[1] - before.pos[1]).powi(2)
                        + (prev.pos[2] - before.pos[2]).powi(2))
                    .sqrt();
                    speed.push(d / step);
                }
            }
        }
        println!(
            "{name:14} {:<14} wave {} scale {:.2}  {here_airs:>3} take-offs in {} resolved frames",
            demo.level,
            row.wave,
            row.scale,
            frames.iter().filter(|f| f.is_some()).count()
        );
        // Per replay, the two rates our harness prints for the rebuild, so
        // Bells can be compared against Bells rather than against a range
        // pooled over three different waves.
        let mut dy: Vec<f32> = Vec::new();
        let mut dz: Vec<f32> = Vec::new();
        let mut arc: Vec<f32> = Vec::new();
        let mut dx: Vec<f32> = Vec::new();
        for i in 1..frames.len() {
            let (Some(a), Some(b)) = (&frames[i - 1], &frames[i]) else {
                continue;
            };
            if !a.on_water || !b.on_water {
                continue;
            }
            let (ey, ez) = ((b.pos[1] - a.pos[1]).abs(), (b.pos[2] - a.pos[2]).abs());
            dy.push(ey / step);
            dz.push(ez / step);
            dx.push((b.pos[0] - a.pos[0]).abs() / step);
            arc.push((ey * ey + ez * ez).sqrt() / step);
        }
        let pct = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            if v.is_empty() {
                return (0.0, 0.0, 0.0);
            }
            let q = |p: f32| v[((v.len() - 1) as f32 * p) as usize];
            (q(0.1), q(0.5), q(0.9))
        };
        let (sy, my, hy) = pct(&mut dy);
        let (sz, mz, hz) = pct(&mut dz);
        let (sa, ma, ha) = pct(&mut arc);
        // Which way along the crest the ride goes. Our break sweeps from
        // x 91 outward to 140 while this rider's whole range is below that,
        // so the direction matters: a rider follows the break.
        let xs: Vec<f32> = frames
            .iter()
            .filter_map(|f| f.as_ref().map(|f| f.pos[0]))
            .collect();
        if xs.len() > 8 {
            let n = xs.len();
            let mean = |s: &[f32]| s.iter().sum::<f32>() / s.len() as f32;
            println!(
                "      x over the ride: first eighth {:.1}  middle {:.1}  last eighth {:.1}   ({} -> {})",
                mean(&xs[..n / 8]),
                mean(&xs[n * 3 / 8..n * 5 / 8]),
                mean(&xs[n - n / 8..]),
                if mean(&xs[..n / 8]) < mean(&xs[n - n / 8..]) { "outward" } else { "inward" },
                if mean(&xs[..n / 8]) < mean(&xs[n - n / 8..]) { "rising x" } else { "falling x" },
            );
        }
        // **What a landing does to speed.** Our model zeroes the rider's
        // momentum when he touches down, on the reading that `0x11` does, and
        // the consequence is that more airs make him slower -- which cannot
        // be right when the recordings are 39.2% airborne at a median speed
        // of 8.7 to 10.4. So measure it: the speed over the four frames
        // before touchdown against the four after.
        let speed_at = |i: usize| -> Option<f32> {
            let (a, b) = (frames.get(i)?.as_ref()?, frames.get(i + 1)?.as_ref()?);
            Some(
                ((b.pos[0] - a.pos[0]).powi(2)
                    + (b.pos[1] - a.pos[1]).powi(2)
                    + (b.pos[2] - a.pos[2]).powi(2))
                .sqrt()
                    / step,
            )
        };
        let mut before: Vec<f32> = Vec::new();
        let mut after: Vec<f32> = Vec::new();
        let mut ratio: Vec<f32> = Vec::new();
        for i in 2..frames.len().saturating_sub(3) {
            let (Some(p), Some(n)) = (&frames[i], &frames[i + 1]) else {
                continue;
            };
            // Touchdown: clear of the water, then on it.
            if p.on_water || !n.on_water {
                continue;
            }
            let (Some(b), Some(a)) = (speed_at(i - 2), speed_at(i + 1)) else {
                continue;
            };
            if b > 60.0 || a > 60.0 {
                continue;
            }
            before.push(b);
            after.push(a);
            if b > 1.0 {
                ratio.push(a / b);
            }
        }
        if !ratio.is_empty() {
            let m = |v: &mut Vec<f32>| {
                v.sort_by(f32::total_cmp);
                v[v.len() / 2]
            };
            println!(
                "      {} landings: speed p50 {:.2} before -> {:.2} after, kept p50 {:.0}%  (min {:.0}%, max {:.0}%)",
                ratio.len(),
                m(&mut before),
                m(&mut after),
                100.0 * m(&mut ratio),
                100.0 * ratio[0],
                100.0 * ratio[ratio.len() - 1],
            );
        }
        // **How often a real rider reverses across the face.** Our pilot's
        // across-face term is bang-bang -- it saturates on any error over
        // half a unit -- so the rider zig-zags, and the path's turn has a
        // median of 115 degrees a second against these recordings' 26 to 72
        // while matching them at p90. That is the signature of turning
        // constantly rather than turning hard occasionally. This measures the
        // thing to match: the time between sign changes of the across-face
        // velocity, on the water.
        let mut dwell: Vec<f32> = Vec::new();
        let mut sign = 0i32;
        let mut since = 0.0f32;
        for i in 1..frames.len() {
            let (Some(a), Some(b)) = (&frames[i - 1], &frames[i]) else {
                continue;
            };
            if !a.on_water || !b.on_water {
                continue;
            }
            let dz = b.pos[2] - a.pos[2];
            let now = if dz > 0.05 {
                1
            } else if dz < -0.05 {
                -1
            } else {
                sign
            };
            since += step;
            if now != 0 && sign != 0 && now != sign {
                dwell.push(since);
                since = 0.0;
            }
            sign = now;
        }
        if !dwell.is_empty() {
            dwell.sort_by(f32::total_cmp);
            let q = |p: f32| dwell[((dwell.len() - 1) as f32 * p) as usize];
            println!(
                "      {} reversals across the face: held p10 {:.2}s  p50 {:.2}s  p90 {:.2}s  max {:.2}s",
                dwell.len(),
                q(0.1),
                q(0.5),
                q(0.9),
                dwell[dwell.len() - 1]
            );
        }
        // **The path's own turning, both ways round.** The harness compares
        // itself against "the demos give p50 26-72 deg/s and a radius of
        // 4-7", and that figure is a hardcoded string whose provenance is a
        // different example. Three other references in this project turned
        // out to be measuring something else, so this recomputes it here with
        // the harness's own formula: the rate the direction of travel in the
        // (x, z) plane changes, and the radius it implies. Reported over
        // on-water frames and over every frame, because the harness counts
        // every frame and an air travels in a straight line.
        for on_water_only in [true, false] {
            let mut turn: Vec<f32> = Vec::new();
            let mut radius: Vec<f32> = Vec::new();
            let mut prev_ang: Option<f32> = None;
            for i in 1..frames.len() {
                let (Some(a), Some(b)) = (&frames[i - 1], &frames[i]) else {
                    prev_ang = None;
                    continue;
                };
                if on_water_only && (!a.on_water || !b.on_water) {
                    prev_ang = None;
                    continue;
                }
                let (dx, dz) = (b.pos[0] - a.pos[0], b.pos[2] - a.pos[2]);
                let len = (dx * dx + dz * dz).sqrt();
                if len <= 1e-3 {
                    continue;
                }
                let ang = dz.atan2(dx);
                if let Some(was) = prev_ang {
                    let mut d = ang - was;
                    while d > std::f32::consts::PI {
                        d -= std::f32::consts::TAU;
                    }
                    while d < -std::f32::consts::PI {
                        d += std::f32::consts::TAU;
                    }
                    let rate = d.abs().to_degrees() / step;
                    if rate < 2000.0 {
                        turn.push(rate);
                        if d.abs() > 1e-4 {
                            radius.push(len / d.abs());
                        }
                    }
                }
                prev_ang = Some(ang);
            }
            if turn.is_empty() {
                continue;
            }
            turn.sort_by(f32::total_cmp);
            radius.sort_by(f32::total_cmp);
            let q = |v: &Vec<f32>, p: f32| v[((v.len() - 1) as f32 * p) as usize];
            println!(
                "      path turn ({}) p10 {:.1}  p50 {:.1}  p90 {:.1}   radius p50 {:.2}",
                if on_water_only { "on water" } else { "every frame" },
                q(&turn, 0.1),
                q(&turn, 0.5),
                q(&turn, 0.9),
                if radius.is_empty() { 0.0 } else { q(&radius, 0.5) }
            );
        }
        // The board's own yaw rate, from the recorded rotation. Both
        // candidate body axes are reported, because the quaternion's
        // component order is a reading rather than a certainty, and whichever
        // axis lies in the water plane is the one that gives a yaw.
        for (name, axis) in [("x axis", [1.0, 0.0, 0.0]), ("z axis", [0.0, 0.0, 1.0])] {
            let mut yaw: Vec<f32> = Vec::new();
            for i in 1..frames.len() {
                let (Some(a), Some(b)) = (&frames[i - 1], &frames[i]) else {
                    continue;
                };
                if !a.on_water || !b.on_water {
                    continue;
                }
                let (pa, pb) = (spin(a.rot, axis), spin(b.rot, axis));
                let (aa, ab) = (pa[2].atan2(pa[0]), pb[2].atan2(pb[0]));
                let mut d = ab - aa;
                while d > std::f32::consts::PI {
                    d -= std::f32::consts::TAU;
                }
                while d < -std::f32::consts::PI {
                    d += std::f32::consts::TAU;
                }
                let rate = d.abs().to_degrees() / step;
                if rate < 2000.0 {
                    yaw.push(rate);
                }
            }
            if yaw.is_empty() {
                continue;
            }
            yaw.sort_by(f32::total_cmp);
            let q = |p: f32| yaw[((yaw.len() - 1) as f32 * p) as usize];
            println!(
                "      board yaw rate ({name}) p10 {:.1}  p50 {:.1}  p90 {:.1}  max {:.1} deg/s",
                q(0.1),
                q(0.5),
                q(0.9),
                yaw[yaw.len() - 1]
            );
        }
        // **How high each air actually goes, and how long it lasts.** Two
        // readings of the launch disagree and this settles which. Their airs
        // last 1.23 seconds, which at the airborne gravity of 20 * 0.72 =
        // 14.4 is a launch rise of 8.9; but their recorded height reaches
        // 10.9 to 11.6 on a wave whose crest is about 5, and rising six units
        // above the water needs 13.1. A parabola cannot do both, so one of
        // them is not a parabola: either the rise is 8.9 and the height comes
        // from somewhere else, or the rise is 13 and the air is cut short by
        // landing on water that has come up to meet him.
        {
            let mut apex: Vec<f32> = Vec::new();
            let mut flight: Vec<f32> = Vec::new();
            let mut i = 1;
            while i < frames.len() {
                let (Some(prev), Some(now)) = (&frames[i - 1], &frames[i]) else {
                    i += 1;
                    continue;
                };
                if !prev.on_water || now.on_water {
                    i += 1;
                    continue;
                }
                // A take-off: follow it to the touchdown.
                let left_at = prev.y;
                let mut high = now.y;
                let mut j = i + 1;
                let mut held = step;
                while j < frames.len() {
                    match &frames[j] {
                        Some(f) if !f.on_water => {
                            high = high.max(f.y);
                            held += step;
                            j += 1;
                        }
                        _ => break,
                    }
                }
                apex.push(high - left_at);
                flight.push(held);
                i = j.max(i + 1);
            }
            if !apex.is_empty() {
                apex.sort_by(f32::total_cmp);
                flight.sort_by(f32::total_cmp);
                let q = |v: &Vec<f32>, p: f32| v[((v.len() - 1) as f32 * p) as usize];
                // What a parabola with the engine's airborne gravity would
                // need to reach that apex, and what it would need to last
                // that long. If the two agree, the air is a parabola.
                let g = 14.4f32;
                let h = q(&apex, 0.5);
                let tm = q(&flight, 0.5);
                println!(
                    "      {} airs: apex above take-off p50 {:.2}  p90 {:.2}; flight p50 {:.2}s  p90 {:.2}s",
                    apex.len(),
                    h,
                    q(&apex, 0.9),
                    tm,
                    q(&flight, 0.9)
                );
                println!(
                    "        a parabola at g {g} needs a rise of {:.2} for that apex and {:.2} for that flight",
                    (2.0 * g * h.max(0.0)).sqrt(),
                    g * tm / 2.0
                );
            }
        }
        // **How long a real rider spends behind the wave.** Our model ends a
        // ride the instant the zone under him reads 0, which is the back of
        // the wave, and that is what ends every single one of our rides. The
        // recordings sit in zone 0 for a few per cent of their frames and
        // keep going, so the test needs something more than the zone. This
        // reports how long each visit lasts, which says whether a dwell would
        // do it.
        {
            let mut runs: Vec<f32> = Vec::new();
            let mut current = 0.0f32;
            let mut frames_in = 0usize;
            let mut total = 0usize;
            for f in frames.iter().flatten() {
                if !f.on_water {
                    continue;
                }
                total += 1;
                if f.zone == 0 {
                    current += step;
                    frames_in += 1;
                } else if current > 0.0 {
                    runs.push(current);
                    current = 0.0;
                }
            }
            if current > 0.0 {
                runs.push(current);
            }
            if runs.is_empty() {
                println!("      never behind the wave (zone 0)");
            } else {
                runs.sort_by(f32::total_cmp);
                let q = |p: f32| runs[((runs.len() - 1) as f32 * p) as usize];
                println!(
                    "      behind the wave (zone 0) on {:.1}% of on-water frames, in {} visits: p50 {:.2}s  p90 {:.2}s  max {:.2}s",
                    100.0 * frames_in as f32 / total.max(1) as f32,
                    runs.len(),
                    q(0.5),
                    q(0.9),
                    runs[runs.len() - 1]
                );
            }
        }
        println!("      |change in height| /s  p10 {sy:.2}  p50 {my:.2}  p90 {hy:.2}");
        let (sx, mx, hx) = pct(&mut dx);
        println!("      crossing rate /s       p10 {sz:.2}  p50 {mz:.2}  p90 {hz:.2}");
        println!("      along-crest rate /s    p10 {sx:.2}  p50 {mx:.2}  p90 {hx:.2}   across/along {:.2}",
            if mx > 1e-4 { mz / mx } else { 0.0 });
        println!("      across the face /s     p10 {sa:.2}  p50 {ma:.2}  p90 {ha:.2}   dy/dz {:.2}",
            if mz > 1e-4 { my / mz } else { 0.0 });
    }

    println!(
        "\n{airs} take-offs; {air_frames} frames clear of the water, {water_frames} on it ({:.1}% airborne)",
        100.0 * air_frames as f32 / (air_frames + water_frames).max(1) as f32
    );

    println!("\nthe zone a rider is in the frame he leaves the water,");
    println!("against the zone he is in on any on-water frame:");
    let t: usize = zone_takeoff.iter().sum();
    let a: usize = zone_all.iter().sum();
    let mut order: Vec<usize> = (0..32)
        .filter(|z| zone_takeoff[*z] + zone_all[*z] > 0)
        .collect();
    order.sort_by_key(|z| std::cmp::Reverse(zone_takeoff[*z]));
    println!("    zone   take-offs       all on-water    ratio");
    for z in order {
        let ts = 100.0 * zone_takeoff[z] as f32 / t.max(1) as f32;
        let all = 100.0 * zone_all[z] as f32 / a.max(1) as f32;
        println!(
            "    {z:#04x}   {:>4} {:>5.1}%      {:>5} {:>5.1}%    {:>5.2}",
            zone_takeoff[z],
            ts,
            zone_all[z],
            all,
            if all > 0.0 { ts / all } else { 0.0 }
        );
    }
    show("the row he takes off from", &mut rows_takeoff);
    show("the row on any on-water frame", &mut rows_all);
    show("his vertical speed as he leaves, units/s", &mut climb);
    show("his speed as he leaves, units/s", &mut speed);
}

fn show(what: &str, v: &mut Vec<f32>) {
    if v.is_empty() {
        println!("\n{what}: nothing");
        return;
    }
    v.sort_by(f32::total_cmp);
    let q = |p: f32| v[((v.len() - 1) as f32 * p) as usize];
    println!(
        "\n{what}:\n    n={} min {:.2}  p10 {:.2}  p50 {:.2}  p90 {:.2}  max {:.2}",
        v.len(),
        v[0],
        q(0.1),
        q(0.5),
        q(0.9),
        v[v.len() - 1]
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
