//! Pause: Esc or P on the keyboard or Start on a pad stops the clock, and the
//! same key resumes it (`PlayerInput::pause`).
//!
//! Pausing stops `Time<Virtual>`, the clock every `Update` system reads as
//! `Res<Time>`: the engine step, the wave, the animation and the foam and
//! normal-map sequences all stand still while the window keeps drawing. A
//! line of text says so.
//!
//! This took Start from the view reset (R still resets the view) and Esc from
//! the "Grab Turns" control the original game's owner device also reads.

use bevy::prelude::*;
use bevy::text::FontSize;

pub struct PausePlugin;

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_banner)
            .add_systems(Update, toggle_pause.run_if(crate::warm_up::idle));
    }
}

/// The banner's words, and in touch mode (no Esc to name).
pub const BANNER_KEYS: &str = "PAUSED  -  Esc / Start to resume";
pub const BANNER_TOUCH: &str = "PAUSED";

/// Marks the "PAUSED" line.
#[derive(Component)]
pub struct PauseBanner;

/// Flip the virtual clock between running and paused; returns whether it is
/// now paused.
pub fn toggle(time: &mut Time<Virtual>) -> bool {
    if time.is_paused() {
        time.unpause();
        false
    } else {
        time.pause();
        true
    }
}

fn spawn_banner(mut commands: Commands) {
    commands.spawn((
        PauseBanner,
        Text::new(BANNER_KEYS),
        TextFont {
            font_size: FontSize::Px(28.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(24.0),
            left: Val::Px(24.0),
            ..default()
        },
        Visibility::Hidden,
    ));
}

fn toggle_pause(
    input: Res<crate::input::PlayerInput>,
    mut time: ResMut<Time<Virtual>>,
    mut banner: Query<&mut Visibility, With<PauseBanner>>,
) {
    if !input.pause {
        return;
    }
    let paused = toggle(&mut time);
    info!("{}", if paused { "paused" } else { "resumed" });
    for mut v in &mut banner {
        *v = if paused {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_pauses_then_resumes() {
        let mut t = Time::<Virtual>::default();
        assert!(toggle(&mut t));
        assert!(t.is_paused());
        assert!(!toggle(&mut t));
        assert!(!t.is_paused());
    }

    #[test]
    fn pause_keys_are_not_control_keys() {
        use crate::bindings::{Action, BUTTON_ACTIONS, binding};
        let pause = binding(Action::Pause).keys;
        for a in BUTTON_ACTIONS {
            assert!(binding(a).keys.iter().all(|k| !pause.contains(k)), "{a:?}");
        }
    }
}
