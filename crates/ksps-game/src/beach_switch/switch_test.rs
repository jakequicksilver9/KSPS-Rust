//! `KSPS_SWITCH_TEST=<n>`: the beach switch's memory test, and the
//! process memory figures the switch reports.

use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;

use super::{BeachSwitch, prefetch};

/// The process's working set and private commit, in bytes.
#[cfg(windows)]
pub fn process_memory() -> Option<(usize, usize)> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_nonpaged: usize,
        quota_nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters {
        cb: std::mem::size_of::<Counters>() as u32,
        ..Default::default()
    };
    // SAFETY: a pseudo-handle to this process and a correctly sized,
    // writable PROCESS_MEMORY_COUNTERS.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then_some((c.working_set, c.pagefile))
}

#[cfg(not(windows))]
pub fn process_memory() -> Option<(usize, usize)> {
    None
}

pub(super) fn memory_note() -> String {
    process_memory().map_or(String::new(), |(ws, private)| {
        format!(
            "; process working set {:.0} MB, private {:.0} MB",
            ws as f64 / 1048576.0,
            private as f64 / 1048576.0
        )
    })
}

/// `KSPS_SWITCH_TEST=<n>`: measure memory with one beach, with the menu's
/// prefetch full, then switch `n` times and measure again, and exit.
#[derive(Resource)]
pub(super) struct SwitchTest {
    switches: u32,
    done: u32,
    stage: TestStage,
    at: Instant,
    baseline: Option<usize>,
    /// The row the test started on; the last switch goes back to it, so the
    /// final figure compares like with like.
    home: Option<usize>,
}

#[derive(PartialEq, Debug)]
enum TestStage {
    Settle,
    Prefetch,
    Switching,
    Riding,
    Final,
}

impl SwitchTest {
    pub(super) fn from_env() -> Option<SwitchTest> {
        let n = crate::dev_env::var("KSPS_SWITCH_TEST").ok()?.trim().parse().ok()?;
        Some(SwitchTest {
            switches: n,
            done: 0,
            stage: TestStage::Settle,
            at: Instant::now(),
            baseline: None,
            home: None,
        })
    }
}

pub(super) fn run(
    mut test: ResMut<SwitchTest>,
    mut sw: NonSendMut<BeachSwitch>,
    mut time: ResMut<Time<Virtual>>,
    mut exit: MessageWriter<AppExit>,
) {
    let wait = |d: f32, t: &SwitchTest| t.at.elapsed() >= Duration::from_secs_f32(d);
    let mem = || process_memory().map_or(0, |m| m.1);
    let mb = |b: usize| b as f64 / 1048576.0;
    match test.stage {
        TestStage::Settle if wait(6.0, &test) => {
            test.baseline = Some(mem());
            test.home = sw.menu.current;
            info!("switch test: one beach, private {:.0} MB{}", mb(mem()), memory_note());
            time.pause();
            test.stage = TestStage::Prefetch;
            test.at = Instant::now();
        }
        TestStage::Prefetch if sw.ready_count() >= prefetch::CAP.min(sw.menu.entries.len() - 1) => {
            info!(
                "switch test: one beach + {} prepared, private {:.0} MB (+{:.0}){}",
                sw.ready_count(),
                mb(mem()),
                mb(mem()) - mb(test.baseline.unwrap_or(0)),
                memory_note()
            );
            sw.menu.down();
            if Some(sw.menu.cursor) == sw.menu.current {
                sw.menu.down();
            }
            let row = sw.menu.cursor;
            sw.choose(row);
            test.stage = TestStage::Switching;
            test.at = Instant::now();
        }
        TestStage::Switching if !time.is_paused() => {
            test.done += 1;
            info!(
                "switch test: switch {} ({:.2} s from choosing), private {:.0} MB",
                test.done,
                test.at.elapsed().as_secs_f32(),
                mb(mem())
            );
            test.stage = TestStage::Riding;
            test.at = Instant::now();
        }
        TestStage::Riding if wait(2.0, &test) => {
            if test.done >= test.switches {
                test.stage = TestStage::Final;
                test.at = Instant::now();
            } else {
                // Choose the next beach straight away: it is not prepared
                // yet, so this goes through the wheel.
                time.pause();
                sw.open = true;
                sw.menu.down();
                if Some(sw.menu.cursor) == sw.menu.current {
                    sw.menu.down();
                }
                if test.done + 1 == test.switches
                    && let Some(home) = test.home
                {
                    sw.menu.cursor = home;
                }
                let row = sw.menu.cursor;
                sw.choose(row);
                test.stage = TestStage::Switching;
                test.at = Instant::now();
            }
        }
        TestStage::Final if wait(4.0, &test) => {
            let base = test.baseline.unwrap_or(0);
            info!(
                "switch test: after {} switches private {:.0} MB, one-beach baseline {:.0} MB ({:+.0}){}",
                test.done,
                mb(mem()),
                mb(base),
                mb(mem()) - mb(base),
                memory_note()
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
