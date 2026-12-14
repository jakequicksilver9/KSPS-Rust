//! `KSPS_FRAME_LOG=<file>`: the wall-clock time of every rendered frame, one
//! millisecond figure per line, written when the app exits. For the drift
//! guard's performance baseline (`tools/drift/perf.py`); nothing happens
//! without the variable.

use bevy::platform::time::Instant;

use bevy::prelude::*;

#[derive(Resource)]
struct FrameLog {
    path: std::path::PathBuf,
    last: Option<Instant>,
    ms: Vec<f32>,
}

impl Drop for FrameLog {
    fn drop(&mut self) {
        let text: String = self.ms.iter().map(|m| format!("{m:.3}\n")).collect();
        if let Err(e) = crate::sink::write(&self.path, text) {
            error!("KSPS_FRAME_LOG: {}: {e}", self.path.display());
        }
    }
}

fn record(mut log: ResMut<FrameLog>) {
    let now = Instant::now();
    if let Some(last) = log.last {
        let ms = now.duration_since(last).as_secs_f32() * 1000.0;
        log.ms.push(ms);
    }
    log.last = Some(now);
}

pub fn install(app: &mut App) {
    let Some(path) = crate::dev_env::flags().frame_log.clone() else { return };
    app.insert_resource(FrameLog {
        path: path.into(),
        last: None,
        ms: Vec::new(),
    })
    .add_systems(Last, record);
}
