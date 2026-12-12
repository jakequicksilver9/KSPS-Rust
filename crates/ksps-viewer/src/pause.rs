//! Pause: Esc on the keyboard or Start on a pad stops the clock, and the same
//! key resumes it.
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
            .add_systems(Update, toggle_pause);
    }
}

/// Marks the "PAUSED" line.
#[derive(Component)]
pub(crate) struct PauseBanner;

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
        Text::new("PAUSED  -  Esc / Start to resume"),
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
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut time: ResMut<Time<Virtual>>,
    mut banner: Query<&mut Visibility, With<PauseBanner>>,
) {
    let pressed = keys.just_pressed(KeyCode::Escape)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::Start));
    if !pressed {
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
    fn esc_is_no_longer_a_control_key() {
        assert!(
            crate::pad::OWNER_EXTRA_KEYS
                .iter()
                .all(|(k, _, _)| *k != KeyCode::Escape)
        );
    }
}
