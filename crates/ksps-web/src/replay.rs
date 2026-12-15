//! The browser's drift check: `?replay=<input>&seed=<n>&capture=1`.
//!
//! The page plays one of the drift guard's committed input scripts
//! (`tools/drift/inputs/<input>.csv`, the file the native drift run plays
//! through `KSPS_INPUT_REPLAY`) into `PlayerInput` at the fixed tick, on a
//! manual clock (one engine tick a frame), with a fixed seed, the controls
//! guide and the timeline panel hidden: the native drift run's set-up
//! (`tools/drift/drift.py`). It hands the page, through functions the page
//! may define (`tools/drift/web_check.py` defines them):
//!
//! - `kspsTelemetry(text)`: telemetry rows, one per engine tick, in the
//!   native engine-mode CSV (`ksps-viewer` `telemetry::engine_header` and
//!   `engine_line`, kept in step here);
//! - `kspsCamtrace(line)`: the chase camera's trace, as `KSPS_CAMTRACE`;
//! - `kspsCapture(k, tick, width, height, rgba)`: with `capture=1`, frame
//!   `k` every [`EVERY`] engine ticks, [`COUNT`] of them, as the native
//!   capture takes them (`KSPS_CAPTURE_EVERY`, `KSPS_CAPTURE_COUNT`);
//! - `kspsReplayDone(rows)`: the run is over (where the native run exits).
//!
//! A test mode only: play never sets it.

use ksps_game::input::REAL_BUTTONS;
use ksps_game::ride::TickRecord;

use crate::query;

/// Engine ticks between captured frames (`drift.py` `EVERY`).
pub const EVERY: u64 = 300;
/// Frames captured (`drift.py` `COUNT`): the run ends at tick
/// `EVERY * (COUNT + 1)`, the last row of the input scripts.
pub const COUNT: usize = 8;

/// The drift guard's input scripts, as committed.
const INPUTS: [(&str, &str); 3] = [
    ("carve", include_str!("../../../tools/drift/inputs/carve.csv")),
    ("tricks", include_str!("../../../tools/drift/inputs/tricks.csv")),
    ("wipeout", include_str!("../../../tools/drift/inputs/wipeout.csv")),
];

/// What `?replay=` asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    /// The input script's name (`carve`).
    pub input: String,
    /// The fixed seed (`seed=`, decimal or `0x` hex; 1 when not given, the
    /// drift guard's).
    pub seed: u32,
    /// Capture frames (`capture=1`).
    pub capture: bool,
}

impl Replay {
    /// The replay a page query asks for, if it asks for one.
    pub fn from_query(search: &str) -> Option<Replay> {
        let input = query(search, "replay")?;
        let seed = query(search, "seed").and_then(|s| parse_seed(&s)).unwrap_or(1);
        let capture = query(search, "capture").is_some_and(|v| v == "1");
        Some(Replay { input, seed, capture })
    }

    /// The input script's text, if it is one of the committed ones.
    pub fn script_text(&self) -> Option<&'static str> {
        INPUTS.iter().find(|(n, _)| *n == self.input).map(|(_, t)| *t)
    }
}

/// A seed: decimal, or hex with `0x` (as `KSPS_SEED`).
fn parse_seed(s: &str) -> Option<u32> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

/// The telemetry file's header (ksps-viewer `telemetry::engine_header`).
pub fn header(beach: &str) -> Vec<String> {
    let bits: Vec<String> = REAL_BUTTONS
        .iter()
        .map(|b| format!("bit{}={}", b.bit, b.playstation.to_ascii_lowercase()))
        .collect();
    vec![
        format!("# source: rebuild, beach: {beach}, fps: 60, step: fixed 1/60, driven by the ported engine"),
        format!("# buttons: {}", bits.join(" ")),
        "# position, velocity: the engine's rider node, after the tick".to_string(),
        "# zone: empty, the session does not expose it".to_string(),
        "# stick_x, stick_y: the engine's controls 2 and 3 as given, stick_y -1 for up".to_string(),
        "t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons".to_string(),
    ]
}

/// One telemetry row: the record of the tick just taken
/// (ksps-viewer `telemetry::engine_line`).
pub fn line(rec: &TickRecord) -> String {
    let frame = rec.tick.saturating_sub(1);
    let f = |v: f32| format!("{v:.5}");
    format!(
        "{:.9},{frame},{},{},{},{},{},{},{:x},,{},{},{},{:x}",
        (frame + 1) as f64 / 60.0,
        f(rec.pos[0]),
        f(rec.pos[1]),
        f(rec.pos[2]),
        f(rec.velocity[0]),
        f(rec.velocity[1]),
        f(rec.velocity[2]),
        rec.state,
        u8::from(rec.airborne),
        rec.stick_x,
        rec.stick_y,
        rec.buttons,
    )
}

/// The capture's schedule by engine tick (ksps-viewer `capture_frames` with
/// a scripted run): frame `k` at the first frame whose tick reaches
/// `EVERY * (k + 1)`, and the run over at the next step after the last.
#[derive(Clone, Debug)]
pub struct Schedule {
    pub taken: usize,
    pub next: u64,
    pub done: bool,
}

/// What [`Schedule::at`] says to do this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    Wait,
    /// Take frame `k`.
    Take(usize),
    /// The run is over.
    Done,
}

impl Default for Schedule {
    fn default() -> Schedule {
        Schedule { taken: 0, next: EVERY, done: false }
    }
}

impl Schedule {
    /// The frame whose engine tick count is `tick`.
    pub fn at(&mut self, tick: u64) -> Shot {
        if self.done || tick < self.next {
            return Shot::Wait;
        }
        if self.taken >= COUNT {
            self.done = true;
            return Shot::Done;
        }
        let k = self.taken;
        self.taken += 1;
        self.next = tick + EVERY;
        Shot::Take(k)
    }
}

/// A screenshot's pixels as RGBA8 with alpha 255, if its format is one of
/// the 8-bit RGBA or BGRA ones a surface has.
pub fn rgba8(format_bgra: bool, data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    for px in out.chunks_exact_mut(4) {
        if format_bgra {
            px.swap(0, 2);
        }
        px[3] = 255;
    }
    out
}

#[cfg(target_arch = "wasm32")]
pub use web::install;

#[cfg(target_arch = "wasm32")]
mod web {
    use bevy::prelude::*;
    use bevy::render::render_resource::TextureFormat;
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::time::TimeUpdateStrategy;
    use ksps_game::dev_env::{DevFlags, LookTuning};
    use ksps_game::ride::{GameSeed, Script, TickRecord, parse_script};
    use wasm_bindgen::JsValue;

    use super::{Replay, Schedule, Shot, header, line, rgba8};
    use crate::boot::page;

    /// The run's telemetry rows not yet handed to the page, and whether the
    /// run is over.
    #[derive(Resource, Default)]
    struct Sink {
        pending: String,
        rows: u64,
        done: bool,
    }

    #[derive(Resource)]
    struct Capture {
        on: bool,
        schedule: Schedule,
    }

    fn camtrace_line(line: &str) {
        page("kspsCamtrace", &[line.into()]);
    }

    /// Before the game is built: the developer switches the native drift
    /// run sets (`KSPS_NO_OVERLAY`, `KSPS_HIDE_GUIDE`, `KSPS_CAMTRACE`), the
    /// fixed seed and the script. Err if the script is not one of the
    /// committed ones.
    pub fn install(app: &mut App, replay: &Replay, beach: &str) -> Result<(), String> {
        let text = replay
            .script_text()
            .ok_or_else(|| format!("no input script called {:?}", replay.input))?;
        let rows = parse_script(text)?;
        if !ksps_game::dev_env::set(
            DevFlags {
                no_overlay: true,
                hide_guide: true,
                camtrace: Some(camtrace_line),
                ..DevFlags::default()
            },
            LookTuning::default(),
        ) {
            return Err("the developer switches were read before the replay set them".into());
        }
        info!("replay: {} ({} ticks), seed {}, capture {}", replay.input, rows.len(), replay.seed, replay.capture);
        let mut sink = Sink::default();
        for l in header(beach) {
            sink.pending.push_str(&l);
            sink.pending.push('\n');
        }
        app.insert_resource(GameSeed { seed: replay.seed, fixed: true })
            .insert_resource(Script {
                rows,
                cursor: 0,
                source: format!("tools/drift/inputs/{}.csv", replay.input),
            })
            .insert_resource(sink)
            .insert_resource(Capture { on: replay.capture, schedule: Schedule::default() });
        Ok(())
    }

    /// After the game is built: one engine tick a frame (the native drift
    /// run's manual clock), and the sinks.
    pub fn after_game(app: &mut App) {
        let step = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(step))
            .add_systems(
                FixedUpdate,
                write_row
                    .after(ksps_game::ride::tick)
                    .run_if(resource_changed::<TickRecord>),
            )
            .add_systems(Update, capture)
            .add_systems(Last, flush);
    }

    fn write_row(rec: Res<TickRecord>, mut sink: ResMut<Sink>) {
        if rec.tick > 0 && !sink.done {
            let l = line(&rec);
            sink.pending.push_str(&l);
            sink.pending.push('\n');
            sink.rows += 1;
        }
    }

    fn flush(mut sink: ResMut<Sink>) {
        if !sink.pending.is_empty() {
            let text = std::mem::take(&mut sink.pending);
            page("kspsTelemetry", &[text.into()]);
        }
    }

    fn capture(
        mut commands: Commands,
        rec: Option<Res<TickRecord>>,
        mut cap: ResMut<Capture>,
        mut sink: ResMut<Sink>,
    ) {
        let tick = rec.map_or(0, |r| r.tick);
        match cap.schedule.at(tick) {
            Shot::Wait => {}
            Shot::Done => {
                sink.done = true;
                info!("replay: over at tick {tick}, {} rows", sink.rows);
                page("kspsReplayDone", &[(sink.rows as f64).into()]);
            }
            Shot::Take(k) => {
                if !cap.on {
                    return;
                }
                info!("replay: frame {k} at tick {tick}");
                commands.spawn(Screenshot::primary_window()).observe(
                    move |shot: On<ScreenshotCaptured>| {
                        let img = &shot.image;
                        let bgra = matches!(
                            img.texture_descriptor.format,
                            TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
                        );
                        let rgba = matches!(
                            img.texture_descriptor.format,
                            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
                        );
                        let (w, h) = (img.width(), img.height());
                        match img.data.as_deref() {
                            Some(d) if (bgra || rgba) && d.len() == (w * h * 4) as usize => {
                                let px = rgba8(bgra, d);
                                let arr = js_sys::Uint8Array::from(&px[..]);
                                page(
                                    "kspsCapture",
                                    &[
                                        (k as f64).into(),
                                        (tick as f64).into(),
                                        w.into(),
                                        h.into(),
                                        arr.into(),
                                    ],
                                );
                            }
                            _ => {
                                let why = format!(
                                    "replay: frame {k}: cannot read a {:?} screenshot of {w}x{h}",
                                    img.texture_descriptor.format
                                );
                                error!("{why}");
                                page("kspsCapture", &[(k as f64).into(), (tick as f64).into(), JsValue::NULL, JsValue::NULL, why.into()]);
                            }
                        }
                    },
                );
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::after_game;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query() {
        let r = Replay::from_query("?pack=x&replay=carve&seed=1&capture=1").expect("a replay");
        assert_eq!(r, Replay { input: "carve".into(), seed: 1, capture: true });
        assert_eq!(Replay::from_query("?replay=tricks&seed=0x10").map(|r| (r.seed, r.capture)), Some((16, false)));
        assert_eq!(Replay::from_query("?replay=wipeout").map(|r| r.seed), Some(1));
        assert!(Replay::from_query("?pack=x").is_none());
    }

    #[test]
    fn the_scripts_are_the_drift_guards() {
        for name in ["carve", "tricks", "wipeout"] {
            let r = Replay { input: name.into(), seed: 1, capture: false };
            let rows = ksps_game::ride::parse_script(r.script_text().expect("committed")).expect("parses");
            // The native run's last capture is at tick 2400 and it stops at
            // 2700, the scripts' length: no tick reads live input.
            assert_eq!(rows.len() as u64, EVERY * (COUNT as u64 + 1), "{name}");
        }
        assert!(Replay { input: "nope".into(), seed: 1, capture: false }.script_text().is_none());
    }

    #[test]
    fn frames_by_tick_then_done() {
        let mut s = Schedule::default();
        let mut taken = Vec::new();
        let mut done = None;
        for tick in 0..=3000u64 {
            match s.at(tick) {
                Shot::Take(k) => taken.push((k, tick)),
                Shot::Done => done = done.or(Some(tick)),
                Shot::Wait => {}
            }
        }
        let want: Vec<(usize, u64)> = (0..COUNT).map(|k| (k, EVERY * (k as u64 + 1))).collect();
        assert_eq!(taken, want);
        assert_eq!(done, Some(2700));
    }

    #[test]
    fn rows_as_the_native_file() {
        let rec = TickRecord {
            tick: 1,
            state: 6,
            airborne: false,
            pos: [7.097946, 0.71922004, -8.749957],
            velocity: [0.0, 0.0, 0.0],
            stick_x: 0.0,
            stick_y: -1.0,
            buttons: 0,
        };
        // The first data row of captures/drift/base2/SEBASTIAN-carve.telemetry.csv.
        assert_eq!(line(&rec), "0.016666667,0,7.09795,0.71922,-8.74996,0.00000,0.00000,0.00000,6,,0,0,-1,0");
        let h = header("SEBASTIAN");
        assert_eq!(h[1], "# buttons: bit0=triangle bit1=cross bit2=circle bit3=square bit4=l1 bit5=r1 bit6=- bit7=-");
        assert_eq!(h.len(), 6);
    }

    #[test]
    fn bgra_is_swizzled_and_opaque() {
        assert_eq!(rgba8(true, &[1, 2, 3, 0, 5, 6, 7, 9]), vec![3, 2, 1, 255, 7, 6, 5, 255]);
        assert_eq!(rgba8(false, &[1, 2, 3, 0]), vec![1, 2, 3, 255]);
    }
}
