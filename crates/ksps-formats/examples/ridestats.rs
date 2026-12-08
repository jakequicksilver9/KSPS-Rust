//! How a real rider actually moves, measured from the shipped demos.
//!
//! Two numbers in this project's board are invented: the gain on the turn rate
//! (the engine's `+0xe0`, whose value is not recovered) and whatever moves the
//! rider across the face. Inventing them is unavoidable for now; inventing
//! them *blind* is not, because the demos record where the rider was every
//! fourth frame and what their velocity was.
//!
//! So this measures the ride itself — speed, how fast it changes, how quickly
//! the rider turns, and how far they range across the face — and those
//! measurements can be matched instead of guessed.
//!
//! The turn rate is read from the recorded quaternions, which is only possible
//! because their convention is settled: `(w, x, y, z)`, applied as matrix
//! rows, so a node's local axes are the conjugate rotation's axes. See
//! `ksps_formats::replay`.
//!
//! Usage: `cargo run --example ridestats -- <data root>`

use std::fs;
use std::path::{Path, PathBuf};

use ksps_formats::replay;

/// Seconds between rider samples, at the engine's 60 Hz tick.
const SAMPLE_SECONDS: f32 = replay::SAMPLE_EVERY as f32 / 60.0;

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Kelly Slater's Pro Surfer/Game/Data".to_string());
    let dir = Path::new(&root).join("DEMOS");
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
        println!("{}", "=".repeat(70));
        println!("{name}  {}  ({} samples)", demo.level, demo.samples.len());

        // Speed, from the recorded momentum. The mass is 1.0 exactly.
        let speeds: Vec<f32> = demo
            .samples
            .iter()
            .map(|s| {
                let v = s.velocity(ksps_formats::rider::MASS);
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            })
            .collect();
        percentiles("speed", &speeds);

        // How fast speed changes, which bounds any thrust a reimplementation
        // applies. The engine's thrust is 40 per unit of analog input, so this
        // says what fraction of that a rider actually uses.
        let accel: Vec<f32> = speeds
            .windows(2)
            .map(|w| (w[1] - w[0]).abs() / SAMPLE_SECONDS)
            .collect();
        percentiles("|change in speed| /s", &accel);

        // Turning, from the recorded rotations. The angle between successive
        // orientations, per second.
        let turns: Vec<f32> = demo
            .samples
            .windows(2)
            .map(|w| {
                let a = unit(w[0].rotation);
                let b = unit(w[1].rotation);
                // The quaternion dot gives the half-angle between them, and a
                // sign flip is the same rotation.
                let d: f32 = (0..4).map(|k| a[k] * b[k]).sum::<f32>().abs().min(1.0);
                2.0 * d.acos().to_degrees() / SAMPLE_SECONDS
            })
            .collect();
        percentiles("turn rate, deg/s", &turns);

        // How far the rider ranges across the face, in world units, and how
        // fast they cross it.
        let across: Vec<f32> = demo.samples.iter().map(|s| s.position_b[2]).collect();
        let (lo, hi) = (
            across.iter().copied().fold(f32::MAX, f32::min),
            across.iter().copied().fold(f32::MIN, f32::max),
        );
        println!("  across the face: {lo:.1} to {hi:.1}  (range {:.1})", hi - lo);
        let crossing: Vec<f32> = across
            .windows(2)
            .map(|w| (w[1] - w[0]).abs() / SAMPLE_SECONDS)
            .collect();
        percentiles("crossing rate /s", &crossing);

        // How high the rider actually was. This is the one thing the
        // recordings say about where a surfer sits on a wave that needs no
        // reconstruction of the water at all: the height is in the sample.
        // A viewer whose rider sits below this is not on the face, whatever
        // its own statistics say about slopes and rows.
        let height: Vec<f32> = demo.samples.iter().map(|s| s.position_b[1]).collect();
        percentiles("height", &height);
        // And how fast that height changes, which is the pumping -- a surfer
        // on a face is climbing and dropping all ride long, and one being
        // carried along a trough is not.
        let rise: Vec<f32> = height
            .windows(2)
            .map(|w| (w[1] - w[0]).abs() / SAMPLE_SECONDS)
            .collect();
        percentiles("|change in height| /s", &rise);

        // The wave's own cross-section, as the recordings draw it. Every
        // sample carries both the rider's across-face position and his
        // height, and a surfer is on the water nearly all the time, so
        // binning height against z recovers the shape of the water the game
        // actually put him on -- which is the only check there is on a
        // reconstructed wave profile.
        {
            const BIN: f32 = 1.5;
            let mut bins: std::collections::BTreeMap<i32, Vec<f32>> = Default::default();
            for s in &demo.samples {
                bins.entry((s.position_b[2] / BIN).floor() as i32)
                    .or_default()
                    .push(s.position_b[1]);
            }
            let cells: Vec<String> = bins
                .iter()
                .map(|(b, ys)| {
                    let mut v = ys.clone();
                    v.sort_by(|a, c| a.partial_cmp(c).unwrap());
                    format!("{:.0}:{:.1}", *b as f32 * BIN, v[v.len() / 2])
                })
                .collect();
            println!("  height by z (median): {}", cells.join("  "));
            // And the slope those bins imply, which is the number a
            // reconstruction has to match: how steep the water a rider is
            // actually on is, rather than how steep the mesh can get.
            let mut pts: Vec<(f32, f32)> = bins
                .iter()
                .filter(|(_, ys)| ys.len() >= 5)
                .map(|(b, ys)| {
                    let mut v = ys.clone();
                    v.sort_by(|a, c| a.partial_cmp(c).unwrap());
                    (*b as f32 * BIN, v[v.len() / 2])
                })
                .collect();
            pts.sort_by(|a, c| a.0.partial_cmp(&c.0).unwrap());
            let slopes: Vec<String> = pts
                .windows(2)
                .map(|w| format!("{:.0}:{:.2}", w[1].0, (w[1].1 - w[0].1) / (w[1].0 - w[0].0)))
                .collect();
            println!("  slope by z        : {}", slopes.join("  "));
        }

        // The drift angle: how far the board points away from where it is
        // actually going.
        //
        // This does not work yet, and the reason is worth printing rather
        // than hiding. All three local axes come out uniformly distributed
        // against the velocity direction -- medians near 45 degrees, 99th
        // percentiles near 90 -- which is what no correlation looks like. So
        // either the quaternion convention assumed here is wrong or the
        // momentum's direction is not the path's. Until one of those is
        // settled this cannot calibrate anything, and the path's own
        // curvature has to serve instead.
        //
        // Which local axis is forward is not assumed: all three are measured
        // against the velocity and the one that lines up is forward.
        {
            let mut angles: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            for s in &demo.samples {
                let v = s.velocity(ksps_formats::rider::MASS);
                let len = (v[0] * v[0] + v[2] * v[2]).sqrt();
                if len < 1.0 {
                    // Too slow for a direction of travel to mean anything.
                    continue;
                }
                let [w, x, y, z] = unit(s.rotation);
                // The rotation as matrix rows, per `ksps_formats::replay`; a
                // node's local axes are the conjugate rotation's axes, so the
                // columns are taken here.
                let axes = [
                    [
                        1.0 - 2.0 * (y * y + z * z),
                        2.0 * (x * y + w * z),
                        2.0 * (x * z - w * y),
                    ],
                    [
                        2.0 * (x * y - w * z),
                        1.0 - 2.0 * (x * x + z * z),
                        2.0 * (y * z + w * x),
                    ],
                    [
                        2.0 * (x * z + w * y),
                        2.0 * (y * z - w * x),
                        1.0 - 2.0 * (x * x + y * y),
                    ],
                ];
                for (k, a) in axes.iter().enumerate() {
                    let al = (a[0] * a[0] + a[2] * a[2]).sqrt();
                    if al < 1e-3 {
                        continue;
                    }
                    // Flat angle between the axis and the velocity, in the
                    // plane: a board that is upside down is still pointing
                    // somewhere.
                    let cos = ((a[0] * v[0] + a[2] * v[2]) / (al * len)).clamp(-1.0, 1.0);
                    angles[k].push(cos.acos().to_degrees());
                }
            }
            for (k, mut a) in angles.into_iter().enumerate() {
                if a.is_empty() {
                    continue;
                }
                a.sort_by(|p, q| p.partial_cmp(q).unwrap());
                let med = a[a.len() / 2];
                let name = ["local x", "local y", "local z"][k];
                percentiles(&format!("drift from {name}, deg (median {med:.0})"), &a);
            }
        }

        // And along the crest, which is what the steering walks.
        let along: Vec<f32> = demo
            .samples
            .windows(2)
            .map(|w| (w[1].position_b[0] - w[0].position_b[0]).abs() / SAMPLE_SECONDS)
            .collect();
        percentiles("along-crest rate /s", &along);
    }
}

fn unit(q: [f32; 4]) -> [f32; 4] {
    let n = (q.iter().map(|x| x * x).sum::<f32>()).sqrt();
    if n == 0.0 {
        return [1.0, 0.0, 0.0, 0.0];
    }
    [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
}

fn percentiles(what: &str, v: &[f32]) {
    if v.is_empty() {
        return;
    }
    let mut s: Vec<f32> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(f32::total_cmp);
    let n = s.len();
    println!(
        "  {what:<22} p10 {:7.2}  p50 {:7.2}  p90 {:7.2}  p99 {:7.2}  max {:7.2}",
        s[n / 10],
        s[n / 2],
        s[n * 9 / 10],
        s[n * 99 / 100],
        s[n - 1]
    );
}
