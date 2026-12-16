//! The row-0 sky node `northernlights` (LOOK_COLUMNS.md 6, plan Task 34b).
//!
//! On row 0 the effects update (`FUN_005b2790`, `0x5b2d2a..0x5b2f5d`) runs a
//! four-state cycle on the first scene entity named `northernlights`: shown
//! at its loaded colour for 25 s, faded out over 1 s, hidden for 35 s, faded
//! in over 1 s (62 s). The alpha is `trunc(255 (1 - t))` fading in (state 0)
//! and `trunc(255 t)` fading out (state 2), with `t` read before the frame's
//! step, so each phase lasts its length plus one frame (live L4: 61 / 1501 /
//! 61 / 2101 frames at 1/60).
//!
//! The state and timer are process globals (`0x683fd8`, `0x683fd0`) that
//! nothing resets: they live for the whole session and carry across beaches.
//! Leaving row 0 freezes the cycle; coming back resumes it. The first row-0
//! frame of the process sets `t = 25` (once-bit, mask 0x1 of `0x949658`), and
//! the state starts at 1, so a first visit shows the node for 25 s first.
//!
//! The node's colour and active bit are kept here too and applied to each
//! newly loaded node, so a return to row 0 in the hidden phase finds it hidden
//! (live L4 read s 3 with the node inactive right after a row-0 load).

use bevy::prelude::*;

use crate::viewer_types::BeachRow;

/// The shown phase, s (`DAT_00683fd0`).
pub const SHOWN: f32 = 25.0;
/// The hidden phase, s (`DAT_00683fd4`).
pub const HIDDEN: f32 = 35.0;
/// Each fade, s.
pub const FADE: f32 = 1.0;
/// The loaded colour: drawn as loaded, no tint.
pub const OPAQUE: u32 = 0xffff_ffff;

/// The cycle (`0x683fd8` state, `0x683fd0` timer) and the node's colour
/// (`+0x1cc`) and active bit as the cycle last set them.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct NorthernLights {
    pub state: u8,
    pub t: f32,
    pub colour: u32,
    pub active: bool,
    /// The once-bit: the first row-0 frame sets `t = 25`.
    pub started: bool,
}

impl Default for NorthernLights {
    fn default() -> Self {
        NorthernLights { state: 1, t: SHOWN, colour: OPAQUE, active: true, started: false }
    }
}

impl NorthernLights {
    /// One row-0 frame of the effects update; `found` is whether the scene
    /// has the node. The timer steps whether or not it was found.
    pub fn frame(&mut self, found: bool, step: f32) {
        if !self.started {
            self.started = true;
            self.t = SHOWN;
        }
        if found {
            let t = self.t;
            match self.state {
                0 if t >= 0.0 => self.colour = alpha(255.0 * (1.0 - t)),
                0 => {
                    self.colour = OPAQUE;
                    self.state = 1;
                    self.t = SHOWN;
                }
                1 if t < 0.0 => {
                    self.state = 2;
                    self.t = FADE;
                }
                2 if t >= 0.0 => self.colour = alpha(255.0 * t),
                2 => {
                    self.active = false;
                    self.colour = 0x00ff_ffff;
                    self.state = 3;
                    self.t = HIDDEN;
                }
                3 if t < 0.0 => {
                    self.active = true;
                    self.state = 0;
                    self.t = FADE;
                }
                _ => {}
            }
        }
        self.t -= step;
    }

    /// The colour's alpha, 0..255.
    pub fn alpha(&self) -> u8 {
        (self.colour >> 24) as u8
    }
}

/// `(trunc(a) << 24) | 0xffffff`.
fn alpha(a: f32) -> u32 {
    ((a as i32 as u32 & 0xff) << 24) | 0x00ff_ffff
}

/// Marks the sections of the first scene entity named `northernlights`
/// (the level loader adds it), with its material as loaded and its material
/// flags (bit 0 clear: a tint draws it alpha-blended, mode 2).
#[derive(Component, Clone)]
pub struct NorthernLightsNode {
    pub loaded: Handle<StandardMaterial>,
    pub flags: u32,
}

/// The tinted copy of a node section's material, made on its first fade.
#[derive(Component)]
struct Tinted(Handle<StandardMaterial>);

pub struct NorthernLightsPlugin;

impl Plugin for NorthernLightsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NorthernLights>().add_systems(Update, drive.run_if(crate::warm_up::idle));
    }
}

#[allow(clippy::type_complexity)]
fn drive(
    mut commands: Commands,
    time: Res<Time>,
    row: Option<Res<BeachRow>>,
    mut cycle: ResMut<NorthernLights>,
    mut nodes: Query<(
        Entity,
        &NorthernLightsNode,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Visibility,
        Option<&Tinted>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if row.and_then(|r| r.index) != Some(0) {
        return;
    }
    let found = !nodes.is_empty();
    cycle.frame(found, time.delta_secs());
    for (e, node, mut handle, mut vis, tinted) in &mut nodes {
        let want = if cycle.active { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        if cycle.colour == OPAQUE {
            if handle.0 != node.loaded {
                handle.0 = node.loaded.clone();
            }
            continue;
        }
        // A colour other than 0xffffffff tints (r, g, b, a) / 255 (render
        // flag 1); a material without bit 0 is then drawn alpha-blended.
        let a = cycle.alpha() as f32 / 255.0;
        let tint = match tinted {
            Some(t) => t.0.clone(),
            None => {
                let Some(mut m) = materials.get(&node.loaded).cloned() else { continue };
                if node.flags & 1 == 0 {
                    m.alpha_mode = AlphaMode::Blend;
                }
                let h = materials.add(m);
                commands.entity(e).insert(Tinted(h.clone()));
                h
            }
        };
        let loaded = materials.get(&node.loaded).map_or(Color::WHITE, |m| m.base_color);
        if let Some(mut m) = materials.get_mut(&tint) {
            m.base_color = loaded.with_alpha(loaded.alpha() * a);
        }
        if handle.0 != tint {
            handle.0 = tint;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run whole frames at 1/60 and count the frames spent in each state.
    #[test]
    fn the_cycle_is_25_1_35_1_seconds_plus_a_frame() {
        let step = 1.0 / 60.0;
        let mut c = NorthernLights::default();
        let mut runs: Vec<(u8, usize)> = Vec::new();
        for _ in 0..(60 * 130) {
            c.frame(true, step);
            match runs.last_mut() {
                Some((s, n)) if *s == c.state => *n += 1,
                _ => runs.push((c.state, 1)),
            }
        }
        // The first visit starts in state 1 at t = 25.
        assert_eq!(runs[0].0, 1);
        // Steady state, live L4: 61 / 1501 / 61 / 2101 frames.
        let lens: Vec<(u8, usize)> = runs[1..6].to_vec();
        assert_eq!(lens, vec![(2, 61), (3, 2101), (0, 61), (1, 1501), (2, 61)]);
    }

    #[test]
    fn alpha_uses_t_before_the_step() {
        let mut c = NorthernLights { state: 2, t: 1.0, started: true, ..default() };
        c.frame(true, 0.25);
        assert_eq!(c.alpha(), 255);
        c.frame(true, 0.25);
        assert_eq!(c.alpha(), (255.0 * 0.75) as u8);
        // The fade in: alpha 255 (1 - t).
        let mut c = NorthernLights { state: 0, t: 1.0, started: true, colour: 0x00ff_ffff, ..default() };
        c.frame(true, 0.1);
        assert_eq!(c.alpha(), 0);
        c.frame(true, 0.1);
        assert_eq!(c.alpha(), (255.0 * (1.0 - 0.9f32)) as u8);
    }

    #[test]
    fn hiding_and_showing_follow_the_states() {
        let mut c = NorthernLights { state: 2, t: -0.01, started: true, ..default() };
        c.frame(true, 0.01);
        assert!(!c.active && c.colour == 0x00ff_ffff && c.state == 3);
        c.t = -0.01;
        c.frame(true, 0.01);
        assert!(c.active && c.state == 0 && c.colour == 0x00ff_ffff);
    }

    #[test]
    fn the_timer_steps_without_the_node_and_the_first_frame_sets_25() {
        let mut c = NorthernLights { t: 3.0, ..default() };
        c.frame(false, 0.5);
        assert_eq!((c.state, c.t), (1, 24.5));
        // Later frames keep the carried state: no reset.
        c.frame(false, 0.5);
        assert_eq!(c.t, 24.0);
    }
}
