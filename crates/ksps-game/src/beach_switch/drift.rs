//! The drift guard's beach-switch run, when the host inserts a
//! [`DriftSwitch`] before the switch's plugin is built (the viewer does, from
//! its drift variables).
//!
//! The same path the switch test and the menu take (pause, choose a row,
//! wait for its preparation, swap in), but started by the engine's tick
//! counter instead of the wall clock, and onto beaches named by id: the
//! `k`-th switch is chosen once `k * every` engine ticks have been taken. The clock is paused while a preparation
//! runs, so how long the preparation takes does not move a tick.

use bevy::prelude::*;

use super::BeachSwitch;
use crate::ride::TickRecord;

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
    /// Switch to the beaches `list` names (ids, comma-separated), one every
    /// `every` engine ticks; `None` when it names none.
    pub fn new(list: &str, every: u64) -> Option<DriftSwitch> {
        let targets: Vec<String> = list
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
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
                    sw.choose(row);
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
