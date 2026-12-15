//! The controls guide: a corner panel that says `H - controls` and opens to
//! one line per row of [`crate::bindings::BINDINGS`], and a hint on the first
//! ride frame. Nothing here lists a key; the text is made from the table.
use crate::bindings::{BINDINGS, key_name, pad_text};
use crate::input::PlayerInput;
use bevy::prelude::*;
use bevy::text::FontSize;

/// The hint shown on the first ride frame. The guide's text is ASCII: the
/// font it is drawn in (Bevy's default) has no glyph for a middle dot or a
/// dash, which drew as empty boxes.
pub const HINT: &str = "Esc / Start: pause  |  switch beaches from the pause menu  |  H: controls";
/// How long the hint stays, in seconds, unless the player pauses first.
pub const HINT_SECS: f32 = 6.0;
/// The collapsed panel.
pub const COLLAPSED: &str = "H - controls";

/// One line per binding: the label, the keys, and the pad's control once a
/// pad has been seen.
pub fn guide_lines(pad_seen: bool) -> Vec<String> {
    BINDINGS
        .iter()
        .map(|b| {
            let keys: Vec<String> = b.keys.iter().map(|&k| key_name(k)).collect();
            let mut line = format!("{}: {}", b.label, keys.join(" "));
            if pad_seen && let Some(p) = pad_text(b) {
                line.push_str(&format!("  |  pad: {p}"));
            }
            line
        })
        .collect()
}

/// When the hint shows.
#[derive(Debug, Default, Clone, Copy)]
pub struct Hint {
    shown: f32,
    started: bool,
    done: bool,
}

impl Hint {
    /// One frame; returns whether the hint shows. It starts on the first
    /// ride frame, and ends after [`HINT_SECS`] or at the first pause.
    pub fn step(&mut self, dt: f32, riding: bool, pause: bool) -> bool {
        if self.done {
            return false;
        }
        if pause {
            self.done = true;
            return false;
        }
        if !riding && !self.started {
            return false;
        }
        self.started = true;
        self.shown += dt;
        if self.shown >= HINT_SECS {
            self.done = true;
        }
        !self.done
    }
}

#[derive(Resource, Default)]
pub struct GuideState {
    pub expanded: bool,
    pub pad_seen: bool,
    pub hint: Hint,
}

#[derive(Component)]
struct GuidePanel;
#[derive(Component)]
struct GuideText;
#[derive(Component)]
struct HintText;

pub struct GuidePlugin;

impl Plugin for GuidePlugin {
    fn build(&self, app: &mut App) {
        // The drift guard: no panel, no hint.
        if crate::dev_env::flags().hide_guide {
            return;
        }
        app.init_resource::<GuideState>()
            .init_resource::<PlayerInput>()
            .add_systems(Startup, spawn)
            .add_systems(Update, update);
    }
}

fn spawn(mut commands: Commands) {
    commands
        .spawn((
            GuidePanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                right: Val::Px(12.0),
                padding: UiRect::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
        ))
        // A click on the panel does what H does.
        .observe(|_: On<PointerClick>, mut state: ResMut<GuideState>| {
            state.expanded = !state.expanded;
        })
        .with_children(|p| {
            p.spawn((
                GuideText,
                Text::new(COLLAPSED),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
    commands.spawn((
        HintText,
        Text::new(HINT),
        TextFont {
            font_size: FontSize::Px(20.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(12.0),
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// The guide panel hides while the pause menu is open.
pub fn panel_visibility(paused: bool) -> Visibility {
    if paused { Visibility::Hidden } else { Visibility::Visible }
}

fn update(
    input: Res<PlayerInput>,
    real: Res<Time<Real>>,
    live: Option<Res<crate::ride::Live>>,
    pads: Query<&Gamepad>,
    mut state: ResMut<GuideState>,
    mut text: Query<&mut Text, With<GuideText>>,
    mut hint: Query<&mut Visibility, (With<HintText>, Without<GuidePanel>)>,
    mut panel: Query<&mut Visibility, (With<GuidePanel>, Without<HintText>)>,
    virtual_time: Res<Time<Virtual>>,
) {
    // The pause menu's beach list takes the same corner.
    let panel_vis = panel_visibility(virtual_time.is_paused());
    // Written only on a change: an unchanged write still marks it changed
    // and sets visibility propagation going every frame.
    for mut v in &mut panel {
        v.set_if_neq(panel_vis);
    }
    if input.guide {
        state.expanded = !state.expanded;
    }
    if !pads.is_empty() {
        state.pad_seen = true;
    }
    let riding = live.is_some_and(|l| l.ticks > 0);
    let shows = state.hint.step(real.delta_secs(), riding, input.pause);
    for mut v in &mut hint {
        v.set_if_neq(if shows { Visibility::Visible } else { Visibility::Hidden });
    }
    let want = if state.expanded {
        guide_lines(state.pad_seen).join("\n")
    } else {
        COLLAPSED.to_string()
    };
    for mut t in &mut text {
        if t.0 != want {
            t.0 = want.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_lines_come_from_bindings() {
        let keys_only = guide_lines(false);
        assert_eq!(keys_only.len(), BINDINGS.len());
        for (line, b) in keys_only.iter().zip(BINDINGS) {
            assert!(line.starts_with(b.label), "{line}");
            for &k in b.keys {
                assert!(line.contains(&key_name(k)), "{line} lacks {k:?}");
            }
            assert!(!line.contains("pad:"), "{line}");
        }
        let with_pad = guide_lines(true);
        assert!(with_pad.iter().any(|l| l.contains("pad: Start")));
        assert!(with_pad.iter().any(|l| l.contains("pad: left stick")));
        // The rows with no pad control gain nothing.
        assert!(!with_pad[7].contains("pad:"));
    }

    #[test]
    fn hint_shows_six_seconds_from_the_first_ride_frame() {
        let mut h = Hint::default();
        assert!(!h.step(1.0, false, false));
        assert!(h.step(0.0, true, false));
        assert!(h.step(5.0, true, false));
        assert!(!h.step(1.5, true, false));
        assert!(!h.step(0.0, true, false));
    }

    #[test]
    fn hint_hides_on_first_pause() {
        let mut h = Hint::default();
        assert!(h.step(0.1, true, false));
        assert!(!h.step(0.1, true, true));
        // It does not come back.
        assert!(!h.step(0.1, true, false));
        // A pause before the ride starts also retires it.
        let mut h = Hint::default();
        assert!(!h.step(0.1, false, true));
        assert!(!h.step(0.1, true, false));
    }

    #[test]
    fn panel_hides_while_the_pause_menu_is_open() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GuideState>()
            .init_resource::<PlayerInput>()
            .add_systems(Update, update);
        let panel = app.world_mut().spawn((GuidePanel, Visibility::Visible)).id();
        app.world_mut().spawn((GuideText, Text::new(COLLAPSED)));
        app.world_mut().spawn((HintText, Visibility::Hidden));
        app.update();
        assert_eq!(*app.world().get::<Visibility>(panel).unwrap(), Visibility::Visible);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        assert_eq!(*app.world().get::<Visibility>(panel).unwrap(), Visibility::Hidden);
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.update();
        assert_eq!(*app.world().get::<Visibility>(panel).unwrap(), Visibility::Visible);
    }

    /// Every string the guide draws is ASCII, which the default font has.
    #[test]
    fn guide_text_is_ascii() {
        assert!(HINT.is_ascii(), "{HINT}");
        assert!(COLLAPSED.is_ascii(), "{COLLAPSED}");
        for line in guide_lines(true).iter().chain(guide_lines(false).iter()) {
            assert!(line.is_ascii(), "{line}");
        }
    }

    #[test]
    fn hint_text_names_the_pause_menu() {
        assert!(HINT.contains("pause menu") && !HINT.contains("Kelly"));
    }
}
