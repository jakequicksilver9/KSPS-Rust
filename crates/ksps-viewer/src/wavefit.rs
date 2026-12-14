//! Fit this rebuild's wave timeline to a real-game recording.
//!
//! `KSPS_WAVE_FIT=<real telemetry csv>`, with a beach on the command line,
//! loads the beach, does the fit below, writes its findings, and exits. With
//! the variable unset nothing here runs.
//!
//! # Why
//!
//! A real rider on the water sits on the real wave's surface, so the real
//! file's `(x, y, z)` samples while he is lying, paddling or riding are
//! points on the real surface over time. This rebuild's surface is a pure
//! function of its wave clock, the phase accumulator that follows from it,
//! and the rolled break timeline. If the rebuild's wave is the real one at
//! some clock, its surface passes through those points there. So the clock
//! that minimises the points' distance from the rebuild's surface is the
//! wave state to seed a replay with (`KSPS_REPLAY_WAVE`), and the distance
//! left over at the best clock is a measurement of how far this wave model
//! is from the real one at that beach.
//!
//! # What is fitted
//!
//! - **One wave through the whole file**: clock = `t + offset`, offset
//!   scanned.
//! - **A fresh wave every ride**: clock = `t - t_ride + c0`, where `t_ride`
//!   is the first row of each ride (the respawn after a wipe-out), `c0`
//!   scanned. If the real game restarts its wave when the rider respawns,
//!   this fits and the first does not.
//! - **Each ride on its own**: the best `c0` for every ride separately, to
//!   see whether one value serves them all.
//! - **The resting surface**: no break and the oscillators neutral, as a
//!   baseline that any fitted clock has to beat.
//!
//! Each of those with the break line mirrored as this viewer has it and the
//! other way round, since the mirror flag is one of the inferred inputs.
//!
//! The residual of one sample is its distance from the rebuild's
//! cross-section at its x, in the (y, z) plane (`perp`), and its height
//! above the surface at its own (x, z) on the sheet nearest it (`dy`). The
//! fit's cost is the median `perp` over the samples. One formula for every
//! hypothesis, and it is the same projection `surf::drive` puts the rebuild's
//! own rider on the water with.

use crate::sink::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use bevy::prelude::*;

use crate::wave::{self, BreakCurves, Timeline, WarpState, WaveOscillators, WaveSample};

/// States in which the real rider is on the board on the water: lying and
/// paddling (`0x04`, `0x05`, `0x06`), taking off (`0x02`), standing and
/// turning (`0x4a`, `0x1c`, `0x3d`, `0x32`, `0x24`). Wipe-outs (`0x54`,
/// `0x53`) and the air states are not points on the surface.
pub const ON_THE_WATER: [u8; 9] = [0x04, 0x05, 0x06, 0x02, 0x4a, 0x1c, 0x3d, 0x32, 0x24];

/// Every this many rows of the file is used: the step is ~0.023 s, so a
/// sample every ~0.1 s.
const DECIMATE: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Point {
    t: f64,
    ride: usize,
    /// Seconds since this ride's first row.
    since: f64,
    at: Vec3,
    state: u8,
    zone: Option<u8>,
}

/// `KSPS_WAVE_FIT`, when set.
#[derive(Resource)]
pub struct WaveFit {
    path: PathBuf,
    points: Vec<Point>,
    rides: Vec<(f64, f64)>,
    done: bool,
}

impl WaveFit {
    pub fn from_env() -> Option<WaveFit> {
        let path = PathBuf::from(crate::dev_env::var_os("KSPS_WAVE_FIT")?);
        let text = match crate::data::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                error!("KSPS_WAVE_FIT: {}: {e}", path.display());
                return None;
            }
        };
        let mut cols: Option<Vec<String>> = None;
        let mut points = Vec::new();
        let mut rides: Vec<(f64, f64)> = Vec::new();
        let mut ride_start: Option<f64> = None;
        let mut prev_state: Option<u8> = None;
        let mut row = 0usize;
        let mut last_t = 0.0;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let Some(c) = &cols else {
                cols = Some(cells.iter().map(|s| s.to_ascii_lowercase()).collect());
                continue;
            };
            let get = |name: &str| -> Option<&str> {
                let i = c.iter().position(|x| x == name)?;
                cells.get(i).copied().filter(|s| !s.is_empty())
            };
            let num = |name: &str| get(name).and_then(|s| s.parse::<f32>().ok());
            let Some(t) = get("t").and_then(|s| s.parse::<f64>().ok()) else {
                continue;
            };
            last_t = t;
            let state = get("state").and_then(|s| u8::from_str_radix(s, 16).ok());
            // A ride starts at the file's first row and at the first row
            // after a wipe-out (0x54) that is not one.
            let wiped = |s: Option<u8>| matches!(s, Some(0x54) | Some(0x53));
            if ride_start.is_none() || (wiped(prev_state) && !wiped(state)) {
                if let Some(s) = ride_start {
                    rides.push((s, t));
                }
                ride_start = Some(t);
            }
            prev_state = state.or(prev_state);
            row += 1;
            if row % DECIMATE != 0 {
                continue;
            }
            let (Some(x), Some(y), Some(z), Some(state)) = (num("x"), num("y"), num("z"), state)
            else {
                continue;
            };
            if get("airborne") != Some("0") || !ON_THE_WATER.contains(&state) {
                continue;
            }
            points.push(Point {
                t,
                ride: rides.len(),
                since: t - ride_start.unwrap_or(t),
                at: Vec3::new(x, y, z),
                state,
                zone: get("zone").and_then(|s| u8::from_str_radix(s, 16).ok()),
            });
        }
        if let Some(s) = ride_start {
            rides.push((s, last_t));
        }
        info!(
            "wave fit: {} on-water samples (every {DECIMATE}th row) over {} rides from {}",
            points.len(),
            rides.len(),
            path.display()
        );
        Some(WaveFit {
            path,
            points,
            rides,
            done: false,
        })
    }
}

/// One sample's residuals against one surface.
#[derive(Clone, Copy, Debug, Default)]
struct Residual {
    /// Distance from the cross-section at its x, in the (y, z) plane.
    perp: f32,
    /// Height above the surface at its own (x, z), on the sheet nearest it.
    dy: f32,
    /// The rebuild's authored zone at the projected point.
    zone: u8,
    /// Whether the sample is a standing rider's, on the face: see [`cost`].
    face: bool,
}

fn residual(sample: &WaveSample, at: Vec3) -> Residual {
    let profile = sample
        .surface
        .profile(sample.line(at.x), sample.osc.0, sample.osc.1);
    let rows = sample.rows();
    let d2 = |r: f32| {
        let (y, z) = profile.at(r);
        (y - at.y).powi(2) + (z - at.z).powi(2)
    };
    let mut best = 0.0f32;
    let mut best_d = f32::MAX;
    let mut r = 0.0;
    while r <= rows {
        let d = d2(r);
        if d < best_d {
            best_d = d;
            best = r;
        }
        r += 0.125;
    }
    let mut step = 0.0625;
    for _ in 0..10 {
        for cand in [(best - step).max(0.0), (best + step).min(rows)] {
            let d = d2(cand);
            if d < best_d {
                best_d = d;
                best = cand;
            }
        }
        step *= 0.5;
    }
    // Height at his own z: the crossing of z nearest the projected row.
    let mut dy = None;
    let mut near = f32::MAX;
    let mut prev: Option<(f32, f32, f32)> = None;
    let mut r = 0.0;
    while r <= rows {
        let (y, z) = profile.at(r);
        if let Some((py, pz, pr)) = prev
            && (pz - at.z) * (z - at.z) <= 0.0
            && (z - pz).abs() > 1e-6
        {
            let k = (at.z - pz) / (z - pz);
            let row = pr + (r - pr) * k;
            if (row - best).abs() < near {
                near = (row - best).abs();
                dy = Some(at.y - (py + (y - py) * k));
            }
        }
        prev = Some((y, z, r));
        r += 0.125;
    }
    Residual {
        perp: best_d.sqrt(),
        dy: dy.unwrap_or_else(|| at.y - profile.at(best).0),
        zone: sample
            .surface
            .zone(sample.surface.column_of(sample.line(at.x)), best),
        face: false,
    }
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn pct(mut v: Vec<f32>, p: f32) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f32 * p) as usize]
}

/// Everything a surface at one clock needs, borrowed from the app.
struct Wave<'a> {
    timeline: &'a mut Timeline,
    curves: &'a BreakCurves,
    warp: &'a WarpState,
    osc: &'a WaveOscillators,
    /// The phase accumulator at each 1/60 of clock, from zero.
    phase_table: Vec<f32>,
}

impl Wave<'_> {
    fn phase_of(&self, clock: f32) -> f32 {
        let i = clock * 60.0;
        let lo = (i.floor().max(0.0) as usize).min(self.phase_table.len() - 1);
        let hi = (lo + 1).min(self.phase_table.len() - 1);
        let k = (i - lo as f32).clamp(0.0, 1.0);
        self.phase_table[lo] + (self.phase_table[hi] - self.phase_table[lo]) * k
    }

    /// The residuals of `points` at the clocks `clock_of` gives, with the
    /// break line mirrored as given. `None` for the clock means the resting
    /// surface: no break, oscillators neutral, accumulator zero.
    fn residuals(
        &mut self,
        points: &[Point],
        clock_of: impl Fn(&Point) -> Option<f32>,
        mirrored: bool,
    ) -> Vec<Residual> {
        points
            .iter()
            .map(|p| {
                let clock = clock_of(p);
                let (curve, phase, accum) = match clock {
                    Some(c) => {
                        self.timeline.clock = c;
                        let current = self.timeline.current().map(|m| (m, self.timeline.stage_of(m)));
                        let curve = current
                            .and_then(|(m, at)| self.curves.get(m).map(|cv| (cv, at, mirrored)));
                        (curve, wave::wave_phase(c, self.warp.life), self.phase_of(c))
                    }
                    None => (None, ksps_formats::wavemode::WavePhase::STANDING, 0.0),
                };
                let osc = match clock {
                    Some(_) => self
                        .osc
                        .0
                        .map_or((1.0, 0.0), |o| (o.scale(accum), o.offset(accum))),
                    None => (1.0, 0.0),
                };
                let sample = WaveSample {
                    surface: &self.warp.surface,
                    curve,
                    phase,
                    ripple: if clock.is_some() {
                        self.warp.ripple.as_ref().map(|r| (r, accum))
                    } else {
                        None
                    },
                    osc,
                };
                Residual {
                    face: STANDING.contains(&p.state),
                    ..residual(&sample, p.at)
                }
            })
            .collect()
    }
}

/// The fit's cost: the median distance of the **standing** samples from the
/// surface, or of every sample when there are none.
///
/// Measured first over every sample, the cost landscape was nearly flat
/// (0.075 to 0.154 over 300 seconds of offset, the best clock for each ride
/// scattered from 9 to 108 s): a third of the samples are the rider lying on
/// flat water in front of the wave, which is the same at every clock, and
/// the median sat on them. The standing rider is on the face, where the
/// shape and the breaking line are, so that is where timing shows.
fn cost(r: &[Residual]) -> f32 {
    let face: Vec<f32> = r.iter().filter(|x| x.face).map(|x| x.perp).collect();
    if face.is_empty() {
        median(r.iter().map(|x| x.perp).collect())
    } else {
        median(face)
    }
}

/// States in which the real rider is standing on the face.
const STANDING: [u8; 5] = [0x4a, 0x1c, 0x3d, 0x32, 0x24];

pub fn run_wave_fit(
    mut fit: ResMut<WaveFit>,
    timeline: Option<ResMut<Timeline>>,
    curves: Option<Res<BreakCurves>>,
    warp: Option<Res<WarpState>>,
    oscillators: Option<Res<WaveOscillators>>,
    mut exit: MessageWriter<AppExit>,
) {
    if fit.done {
        return;
    }
    let (Some(mut timeline), Some(curves), Some(warp), Some(osc)) = (timeline, curves, warp, oscillators)
    else {
        return;
    };
    fit.done = true;
    let saved = (timeline.clock, timeline.phase);
    let points = fit.points.clone();
    let rides = fit.rides.clone();
    let t_max = points.iter().map(|p| p.t).fold(0.0, f64::max) as f32;
    let span = timeline.span;
    let keyframes: Vec<String> = timeline
        .script
        .keyframes
        .iter()
        .zip(&timeline.rolls)
        .map(|(k, r)| format!("{:.1}:{}", k.time, r.map_or("skip", |m| m.name())))
        .collect();
    info!(
        "wave fit: timeline span {span:.1} s (restarts at {:.1} when no one is riding), keyframes {}",
        span * 1.15,
        keyframes.join(" ")
    );
    // The accumulator, integrated once at the harness's step.
    let limit = t_max + 400.0;
    let velocity = osc.1;
    let mut phase_table = vec![0.0f32];
    let mut c = 0.0f32;
    let mut ph = 0.0f32;
    while c < limit {
        c += 1.0 / 60.0;
        if let Some(v) = velocity {
            ph += v.at(wave::wave_phase(c, warp.life)).0 / 60.0;
        } else {
            ph += 1.0 / 60.0;
        }
        phase_table.push(ph);
    }
    let mirrored = warp.mirrored;
    let mut w = Wave {
        timeline: &mut timeline,
        curves: &curves,
        warp: &warp,
        osc: &osc,
        phase_table,
    };

    let mut out: Vec<String> = Vec::new();
    // A constant height offset first. Lying and paddling on the flat in
    // front of the wave, the real rider's y does not vary at all, and the
    // rebuild's water there is flat too; the difference between the two is
    // a constant that has nothing to do with the wave's timing (where the
    // engine's board node sits above its water, or a datum the rebuild does
    // not apply), and left in, it dominates every distance below. So it is
    // measured on those samples against the resting surface, reported, and
    // taken off every real y before the clock is fitted. `KSPS_WAVE_FIT_DY`
    // overrides it.
    let raw_rest = w.residuals(&points, |_| None, mirrored);
    let lying: Vec<f32> = points
        .iter()
        .zip(&raw_rest)
        .filter(|(p, _)| matches!(p.state, 0x04 | 0x05 | 0x06))
        .map(|(_, r)| r.dy)
        .collect();
    let datum = crate::dev_env::var("KSPS_WAVE_FIT_DY")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| if lying.is_empty() { 0.0 } else { median(lying.clone()) });
    out.push(format!(
        "height datum: lying/paddling samples sit dy p10 {:+.4} p50 {:+.4} p90 {:+.4} above the resting surface          (n {}); {datum:+.4} is taken off every real y below",
        pct(lying.clone(), 0.1),
        median(lying.clone()),
        pct(lying.clone(), 0.9),
        lying.len()
    ));
    out.push(format!(
        "without the datum: resting surface median perp {:.3}, median dy {:+.3}",
        cost(&raw_rest),
        median(raw_rest.iter().map(|r| r.dy).collect())
    ));
    let points: Vec<Point> = points
        .iter()
        .map(|p| Point {
            at: p.at - Vec3::Y * datum,
            ..*p
        })
        .collect();
    let rest = w.residuals(&points, |_| None, mirrored);
    out.push(format!(
        "resting surface (no break, oscillators neutral): median perp {:.3}, p90 {:.3}, median dy {:+.3}",
        cost(&rest),
        pct(rest.iter().map(|r| r.perp).collect(), 0.9),
        median(rest.iter().map(|r| r.dy).collect()),
    ));

    // Where this rebuild's wave stands, clock by clock: `surf::drive` holds
    // its rider inside `standing_section` (the crest where the water is at
    // least `ON_THE_WAVE` tall), so a seed outside it is moved to its edge on
    // the first step. Listed with the share of the real standing samples whose
    // x lies inside it at that clock.
    {
        let xs: Vec<f32> = points
            .iter()
            .filter(|p| STANDING.contains(&p.state))
            .map(|p| p.at.x)
            .collect();
        let mut line = String::from("standing section by clock (clock: from..to, share of real standing x inside):");
        let mut c = 0.0f32;
        while c <= span * 1.15 {
            w.timeline.clock = c;
            let accum = w.phase_of(c);
            let current = w.timeline.current().map(|m| (m, w.timeline.stage_of(m)));
            let curve = current.and_then(|(m, at)| w.curves.get(m).map(|cv| (cv, at, mirrored)));
            let sample = WaveSample {
                surface: &w.warp.surface,
                curve,
                phase: wave::wave_phase(c, w.warp.life),
                ripple: w.warp.ripple.as_ref().map(|r| (r, accum)),
                osc: w.osc.0.map_or((1.0, 0.0), |o| (o.scale(accum), o.offset(accum))),
            };
            let (a, b) = crate::surf::standing_section(&sample);
            let inside = xs.iter().filter(|x| **x >= a && **x <= b).count();
            line.push_str(&format!(
                " {c:.0}:{a:.0}..{b:.0}/{:.0}%",
                100.0 * inside as f32 / xs.len().max(1) as f32
            ));
            c += 2.0;
        }
        out.push(line);
    }
    // A scan, then a refinement around the best.
    let scan = |w: &mut Wave, lo: f32, hi: f32, step: f32, f: &dyn Fn(&Point, f32) -> f32, mir: bool| {
        let mut curve = Vec::new();
        let mut o = lo;
        while o <= hi + 1e-4 {
            let r = w.residuals(&points, |p| Some(f(p, o).max(0.0)), mir);
            curve.push((o, cost(&r)));
            o += step;
        }
        let (mut best, mut best_c) = curve
            .iter()
            .copied()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((lo, f32::MAX));
        let mut o = best - step;
        while o <= best + step + 1e-4 {
            let r = w.residuals(&points, |p| Some(f(p, o).max(0.0)), mir);
            let cst = cost(&r);
            if cst < best_c {
                best_c = cst;
                best = o;
            }
            o += step / 10.0;
        }
        (best, best_c, curve)
    };

    let global = |p: &Point, o: f32| p.t as f32 + o;
    let restart = |p: &Point, c0: f32| p.since as f32 + c0;
    let mut curves_out: Vec<(String, Vec<(f32, f32)>)> = Vec::new();
    let mut best_overall: Option<(String, f32, f32, bool)> = None;
    for mir in [mirrored, !mirrored] {
        let tag = if mir == mirrored { "as the viewer mirrors it" } else { "mirror flipped" };
        let (o, c, curve) = scan(&mut w, 0.0, 300.0, 0.5, &global, mir);
        out.push(format!(
            "one wave through the file, clock = t + offset, break line {tag}: best offset {o:.2} s, median perp {c:.3}"
        ));
        curves_out.push((format!("global_{}", if mir { "mirrored" } else { "unmirrored" }), curve));
        if best_overall.as_ref().is_none_or(|b| c < b.2) {
            best_overall = Some((format!("{o}"), o, c, mir));
        }
        let (o2, c2, curve2) = scan(&mut w, 0.0, 120.0, 0.25, &restart, mir);
        out.push(format!(
            "a fresh wave every ride, clock = t - t_ride + c0, break line {tag}: best c0 {o2:.2} s, median perp {c2:.3}"
        ));
        curves_out.push((format!("restart_{}", if mir { "mirrored" } else { "unmirrored" }), curve2));
        if best_overall.as_ref().is_none_or(|b| c2 < b.2) {
            best_overall = Some((format!("restart:{o2}"), o2, c2, mir));
        }
    }
    let (spec, _, best_cost, best_mir) = best_overall.expect("scanned");
    out.push(format!(
        "best: KSPS_REPLAY_WAVE={spec} (break line {}), median perp {best_cost:.3}",
        if best_mir == mirrored { "as the viewer mirrors it" } else { "mirror flipped" }
    ));

    // The overall best as a clock for any point.
    let best_restart: Option<f32> = spec.strip_prefix("restart:").and_then(|c| c.parse().ok());
    let best_offset: f32 = spec.parse().unwrap_or(0.0);
    let best_clock = move |p: &Point| {
        Some(match best_restart {
            Some(c0) => p.since as f32 + c0,
            None => p.t as f32 + best_offset,
        })
    };
    // Each ride on its own, restart hypothesis.
    for (k, (a, b)) in rides.iter().enumerate() {
        let mine: Vec<Point> = points.iter().copied().filter(|p| p.ride == k).collect();
        if mine.len() < 5 {
            continue;
        }
        let mut best = (0.0f32, f32::MAX);
        let mut c0 = 0.0;
        while c0 <= 120.0 {
            let r = w.residuals(&mine, |p| Some(p.since as f32 + c0), mirrored);
            let cst = cost(&r);
            if cst < best.1 {
                best = (c0, cst);
            }
            c0 += 0.5;
        }
        let rest_k = w.residuals(&mine, |_| None, mirrored);
        let g = w.residuals(&mine, best_clock, best_mir);
        out.push(format!(
            "  ride {k:2} t {a:7.2}-{b:7.2}: {:3} samples; resting surface {:.3}; at the overall best {:.3}; own best c0 {:.1} -> {:.3}",
            mine.len(),
            cost(&rest_k),
            cost(&g),
            best.0,
            best.1
        ));
    }

    // Residuals at the overall best, by state, x and time in the ride.
    let at_best: Vec<Residual> = w.residuals(&points, best_clock, best_mir);
    let groups: [(&str, &[u8]); 3] = [
        ("lying/paddling 04,05,06", &[0x04, 0x05, 0x06]),
        ("take-off 02", &[0x02]),
        ("standing/turning 4a,1c,3d,32,24", &[0x4a, 0x1c, 0x3d, 0x32, 0x24]),
    ];
    for (name, states) in groups {
        let sel: Vec<(Residual, Residual)> = points
            .iter()
            .zip(at_best.iter().zip(rest.iter()))
            .filter(|(p, _)| states.contains(&p.state))
            .map(|(_, (b, r))| (*b, *r))
            .collect();
        out.push(format!(
            "  {name}: {} samples; at best perp p50 {:.3} p90 {:.3}, dy p10 {:+.3} p50 {:+.3} p90 {:+.3}; resting perp p50 {:.3}",
            sel.len(),
            median(sel.iter().map(|s| s.0.perp).collect()),
            pct(sel.iter().map(|s| s.0.perp).collect(), 0.9),
            pct(sel.iter().map(|s| s.0.dy).collect(), 0.1),
            median(sel.iter().map(|s| s.0.dy).collect()),
            pct(sel.iter().map(|s| s.0.dy).collect(), 0.9),
            median(sel.iter().map(|s| s.1.perp).collect()),
        ));
    }
    out.push("  height error dy (real y - rebuild surface at the same x, z) against x, at the best fit:".into());
    let mut x0 = -40.0f32;
    while x0 < 80.0 {
        let sel: Vec<f32> = points
            .iter()
            .zip(&at_best)
            .filter(|(p, _)| p.at.x >= x0 && p.at.x < x0 + 5.0)
            .map(|(_, r)| r.dy)
            .collect();
        if !sel.is_empty() {
            out.push(format!(
                "    x {x0:5.0}..{:3.0}: {:4} samples, dy p10 {:+.3} p50 {:+.3} p90 {:+.3}",
                x0 + 5.0,
                sel.len(),
                pct(sel.clone(), 0.1),
                median(sel.clone()),
                pct(sel, 0.9)
            ));
        }
        x0 += 5.0;
    }
    out.push("  ... and against time since the ride started:".into());
    let mut s0 = 0.0f64;
    while s0 < 30.0 {
        let sel: Vec<f32> = points
            .iter()
            .zip(&at_best)
            .filter(|(p, _)| p.since >= s0 && p.since < s0 + 1.0)
            .map(|(_, r)| r.dy)
            .collect();
        if !sel.is_empty() {
            out.push(format!(
                "    {s0:4.0}..{:2.0} s: {:4} samples, dy p10 {:+.3} p50 {:+.3} p90 {:+.3}",
                s0 + 1.0,
                sel.len(),
                pct(sel.clone(), 0.1),
                median(sel.clone()),
                pct(sel, 0.9)
            ));
        }
        s0 += 1.0;
    }
    let zoned: Vec<(u8, u8)> = points
        .iter()
        .zip(&at_best)
        .filter_map(|(p, r)| p.zone.map(|z| (z, r.zone)))
        .collect();
    let agree = zoned.iter().filter(|(a, b)| a == b).count();
    out.push(format!(
        "  zone agreement at the best fit (real zone against the rebuild's at the projected point): {agree} of {} ({:.1}%)",
        zoned.len(),
        100.0 * agree as f32 / zoned.len().max(1) as f32
    ));
    let rest_agree = points
        .iter()
        .zip(&rest)
        .filter(|(p, r)| p.zone == Some(r.zone))
        .count();
    out.push(format!(
        "  ... and on the resting surface: {rest_agree} of {} ({:.1}%)",
        zoned.len(),
        100.0 * rest_agree as f32 / zoned.len().max(1) as f32
    ));

    for line in &out {
        info!("wave fit: {line}");
    }
    // Files beside the input: the per-sample residuals and the cost curves.
    let stem = fit
        .path
        .file_stem()
        .map_or_else(|| "fit".to_string(), |s| s.to_string_lossy().into_owned());
    let dir = fit.path.parent().map(PathBuf::from).unwrap_or_default();
    let write = |name: String, body: String| {
        let p = dir.join(name);
        match File::create(&p) {
            Ok(f) => {
                let mut f = BufWriter::new(f);
                let _ = f.write_all(body.as_bytes());
                info!("wave fit: wrote {}", p.display());
            }
            Err(e) => error!("wave fit: {}: {e}", p.display()),
        }
    };
    let mut body = String::from("# wave fit residuals; see crates/ksps-viewer/src/wavefit.rs\n");
    for line in &out {
        body.push_str(&format!("# {line}\n"));
    }
    body.push_str("t,ride,since,x,y,z,state,real_zone,perp,dy,rebuild_zone,rest_perp,rest_dy\n");
    for ((p, r), q) in points.iter().zip(&at_best).zip(&rest) {
        body.push_str(&format!(
            "{:.5},{},{:.5},{:.5},{:.5},{:.5},{:x},{},{:.5},{:.5},{:x},{:.5},{:.5}\n",
            p.t,
            p.ride,
            p.since,
            p.at.x,
            p.at.y,
            p.at.z,
            p.state,
            p.zone.map_or(String::new(), |z| format!("{z:x}")),
            r.perp,
            r.dy,
            r.zone,
            q.perp,
            q.dy
        ));
    }
    write(format!("{stem}_wavefit.csv"), body);
    let mut body = String::from("hypothesis,offset,median_perp\n");
    for (name, curve) in &curves_out {
        for (o, c) in curve {
            body.push_str(&format!("{name},{o:.3},{c:.5}\n"));
        }
    }
    write(format!("{stem}_wavefit_curves.csv"), body);
    (timeline.clock, timeline.phase) = saved;
    exit.write(AppExit::Success);
}
