//! `KSPS_DRIFT_SWITCH=<id>[,<id>...]`: the drift guard's beach-switch run.
//!
//! The same path `KSPS_SWITCH_TEST` and the menu take (pause, choose a row,
//! wait for its preparation, swap in), but started by the engine's tick
//! counter instead of the wall clock, and onto beaches named by id: the
//! `k`-th switch is chosen once `k * KSPS_DRIFT_SWITCH_EVERY` engine ticks
//! (default 650) have been taken. The clock is paused while a preparation
//! runs, so how long the preparation takes does not move a tick.

use bevy::prelude::*;

use super::BeachSwitch;
use crate::engine_mode::TickRecord;

#[derive(Resource)]
pub struct DriftSwitch {
    targets: Vec<String>,
    every: u64,
    /// Switches chosen so far.
    next: usize,
    stage: Stage,
}

#[derive(PartialEq, Debug)]
enum Stage {
    Idle,
    Paused,
    Switching,
}

impl DriftSwitch {
    pub fn from_env() -> Option<DriftSwitch> {
        let list = crate::dev_env::var("KSPS_DRIFT_SWITCH").ok()?;
        let targets: Vec<String> = list
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        let every = crate::dev_env::var("KSPS_DRIFT_SWITCH_EVERY")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(650);
        (!targets.is_empty()).then_some(DriftSwitch {
            targets,
            every,
            next: 0,
            stage: Stage::Idle,
        })
    }
}

pub fn run(
    mut d: ResMut<DriftSwitch>,
    mut sw: NonSendMut<BeachSwitch>,
    mut time: ResMut<Time<Virtual>>,
    rec: Res<TickRecord>,
) {
    match d.stage {
        Stage::Idle => {
            if d.next < d.targets.len() && rec.tick >= d.every * (d.next as u64 + 1) {
                time.pause();
                d.stage = Stage::Paused;
            }
        }
        // The menu has noticed the pause (`sw.open`): choose the row.
        Stage::Paused if sw.open && sw.chosen.is_none() => {
            let id = d.targets[d.next].clone();
            match sw.menu.entries.iter().position(|e| e.id.eq_ignore_ascii_case(&id)) {
                Some(row) => {
                    info!("drift switch: choosing {id} at engine tick {}", rec.tick);
                    sw.menu.cursor = row;
                    sw.chosen = Some(row);
                    d.stage = Stage::Switching;
                }
                None => {
                    error!("drift switch: no beach {id}");
                    time.unpause();
                    d.next += 1;
                    d.stage = Stage::Idle;
                }
            }
        }
        Stage::Switching if !time.is_paused() => {
            d.next += 1;
            d.stage = Stage::Idle;
        }
        _ => {}
    }
}
