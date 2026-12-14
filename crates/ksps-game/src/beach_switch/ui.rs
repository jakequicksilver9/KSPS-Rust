//! The menu on screen: the panel, its rows, and the wheel that turns while a
//! chosen beach is prepared.

use bevy::prelude::*;
use bevy::text::FontSize;

use super::BeachSwitch;

/// A row's text: the cursor mark, the name, `beta` for a beach not yet
/// checked against the real game, and what the row is.
pub fn row_text(mark: &str, name: &str, id: &str, here: bool, failed: bool) -> String {
    format!(
        "{mark}{name}{}{}{}",
        if super::checked(id) { "" } else { " beta" },
        if here { "  (here)" } else { "" },
        if failed { "  couldn't load" } else { "" }
    )
}

#[derive(Component)]
pub(super) struct MenuPanel;

#[derive(Component)]
pub(super) struct MenuRow(usize);

#[derive(Component)]
pub struct Wheel;

#[derive(Component)]
pub(super) struct MenuStatus;

const ROW_COLOUR: Color = Color::srgb(0.85, 0.88, 0.92);
const HIGHLIGHT: Color = Color::srgb(1.0, 0.85, 0.3);
const CURRENT: Color = Color::srgb(0.55, 0.85, 1.0);

pub(super) fn spawn_menu(mut commands: Commands, sw: NonSend<BeachSwitch>) {
    let panel = commands
        .spawn((
            MenuPanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(40.0),
                right: Val::Px(40.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(2.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.05, 0.08, 0.82)),
            Visibility::Hidden,
        ))
        .id();
    commands.spawn((
        Text::new("Beach  -  up / down, Enter / A to go"),
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            margin: UiRect::bottom(Val::Px(6.0)),
            ..default()
        },
        ChildOf(panel),
    ));
    for (i, e) in sw.menu.entries.iter().enumerate() {
        commands.spawn((
            MenuRow(i),
            Text::new(e.name.clone()),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(ROW_COLOUR),
            ChildOf(panel),
        ));
    }
    let status = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                margin: UiRect::top(Val::Px(6.0)),
                min_height: Val::Px(22.0),
                ..default()
            },
            ChildOf(panel),
        ))
        .id();
    // The wheel: a ring with one bright quarter, turned each frame.
    commands.spawn((
        Wheel,
        Node {
            width: Val::Px(18.0),
            height: Val::Px(18.0),
            border: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor {
            top: Color::WHITE,
            right: Color::srgba(1.0, 1.0, 1.0, 0.2),
            bottom: Color::srgba(1.0, 1.0, 1.0, 0.2),
            left: Color::srgba(1.0, 1.0, 1.0, 0.2),
        },
        UiTransform::default(),
        Visibility::Hidden,
        ChildOf(status),
    ));
    commands.spawn((
        MenuStatus,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::srgb(0.8, 0.8, 0.8)),
        ChildOf(status),
    ));
}

#[allow(clippy::type_complexity)]
pub(super) fn draw_menu(
    sw: NonSend<BeachSwitch>,
    real: Res<Time<Real>>,
    mut panel: Query<&mut Visibility, (With<MenuPanel>, Without<Wheel>)>,
    mut rows: Query<(&MenuRow, &mut TextColor, &mut Text), Without<MenuStatus>>,
    mut wheel: Query<(&mut Visibility, &mut UiTransform), (With<Wheel>, Without<MenuPanel>)>,
    mut status: Query<&mut Text, (With<MenuStatus>, Without<MenuRow>)>,
) {
    let show = sw.open;
    for mut v in &mut panel {
        let want = if show { Visibility::Visible } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
    if !show {
        return;
    }
    for (row, mut colour, mut text) in &mut rows {
        let e = &sw.menu.entries[row.0];
        let here = sw.menu.current == Some(row.0);
        let want_colour = if row.0 == sw.menu.cursor {
            HIGHLIGHT
        } else if here {
            CURRENT
        } else {
            ROW_COLOUR
        };
        if colour.0 != want_colour {
            colour.0 = want_colour;
        }
        let mark = if row.0 == sw.menu.cursor { "> " } else { "  " };
        let want = row_text(mark, &e.name, &e.id, here, sw.failed.contains(&row.0));
        if text.0 != want {
            text.0 = want;
        }
    }
    let waiting = sw.chosen.is_some();
    let failed = sw.failed.contains(&sw.menu.cursor);
    for (mut v, mut t) in &mut wheel {
        let want = if waiting { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
        if waiting {
            t.rotation = Rot2::radians(real.elapsed_secs() * std::f32::consts::TAU * 1.2);
        }
    }
    let line = if waiting {
        "loading".to_string()
    } else if failed {
        "couldn't load".to_string()
    } else if sw
        .slots
        .iter()
        .any(|s| s.row == sw.menu.cursor && s.ready())
    {
        "ready".to_string()
    } else {
        String::new()
    };
    for mut t in &mut status {
        if t.0 != line {
            t.0.clone_from(&line);
        }
    }
}

