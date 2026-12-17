//! The menu on screen: the panel, its rows, and the wheel that turns while a
//! chosen beach is prepared.
//!
//! Every row can be tapped or clicked ([`MenuTap`]). In touch mode the list
//! is a scrolling column of 44 px rows (drag to scroll) with "Resume" first;
//! "Exit fullscreen" shows above the beaches while the page is fullscreen.
//! With neither (the native viewer, a keyboard) the panel is as it was.

use bevy::prelude::*;
use bevy::text::FontSize;

use super::{BeachSwitch, MenuTap};
use crate::menu::Extra;
use crate::touch::{TouchEnv, TouchMode};

/// The header's words.
pub const HEADER_KEYS: &str = "Beach  -  up / down, Enter / A to go";
pub const HEADER_TOUCH: &str = "Beach  -  tap to go";
/// A touch row's height, CSS px.
pub const TOUCH_ROW: f32 = 44.0;
/// A drag longer than this is a scroll, not a tap.
const TAP_SLOP: f32 = 10.0;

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
pub struct MenuRow(pub usize);

#[derive(Component)]
pub struct Wheel;

#[derive(Component)]
pub(super) struct MenuStatus;

#[derive(Component)]
pub(super) struct MenuHeader;

/// The rows' column (scrolls in touch mode).
#[derive(Component)]
pub(super) struct MenuList;

#[derive(Component)]
pub struct ExtraRow(pub Extra);

/// How far the pointer has moved since it was pressed on the list.
#[derive(Resource, Default)]
pub(super) struct MenuDrag(f32);

fn tapped(drag: &MenuDrag, click: &PointerClick) -> bool {
    click.button == PointerButton::Primary && drag.0 <= TAP_SLOP
}

const ROW_COLOUR: Color = Color::srgb(0.85, 0.88, 0.92);
const HIGHLIGHT: Color = Color::srgb(1.0, 0.85, 0.3);
const CURRENT: Color = Color::srgb(0.55, 0.85, 1.0);

pub(super) fn spawn_menu(mut commands: Commands, sw: NonSend<BeachSwitch>) {
    commands.init_resource::<MenuDrag>();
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
        MenuHeader,
        Text::new(HEADER_KEYS),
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
    // The rows' column: the panel's gap again, so the rows sit as they did
    // as the panel's own children.
    let list = commands
        .spawn((
            MenuList,
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            },
            ScrollPosition::default(),
            ChildOf(panel),
        ))
        .id();
    commands
        .entity(list)
        .observe(|_: On<PointerPress>, mut drag: ResMut<MenuDrag>| drag.0 = 0.0)
        .observe(move |d: On<PointerDrag>, mut drag: ResMut<MenuDrag>, mut scroll: Query<&mut ScrollPosition>| {
            drag.0 += d.delta.length();
            if let Ok(mut s) = scroll.get_mut(list) {
                s.0.y = (s.0.y - d.delta.y).max(0.0);
            }
        });
    for e in [Extra::Resume, Extra::ExitFullscreen] {
        commands
            .spawn((
                ExtraRow(e),
                Text::new(e.label()),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                Node { display: Display::None, ..default() },
                ChildOf(list),
            ))
            .observe(move |c: On<PointerClick>, drag: Res<MenuDrag>, mut tap: ResMut<MenuTap>| {
                if tapped(&drag, &c) {
                    *tap = MenuTap::Extra(e);
                }
            });
    }
    for (i, e) in sw.menu.entries.iter().enumerate() {
        commands
            .spawn((
                MenuRow(i),
                Text::new(e.name.clone()),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(ROW_COLOUR),
                ChildOf(list),
            ))
            .observe(move |c: On<PointerClick>, drag: Res<MenuDrag>, mut tap: ResMut<MenuTap>| {
                if tapped(&drag, &c) {
                    *tap = MenuTap::Beach(i);
                }
            });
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

/// The panel's and the rows' look for the mode: touch (a full-height
/// scrolling column of 44 px rows) or as it was.
#[allow(clippy::type_complexity)]
pub(super) fn style_menu(
    mode: Res<TouchMode>,
    env: Res<TouchEnv>,
    mut done: Local<Option<(bool, [i32; 4])>>,
    mut panel: Query<&mut Node, (With<MenuPanel>, Without<MenuList>, Without<MenuRow>, Without<ExtraRow>)>,
    mut list: Query<(&mut Node, &mut ScrollPosition), (With<MenuList>, Without<MenuRow>, Without<ExtraRow>)>,
    mut rows: Query<(&mut Node, &mut TextFont), (Or<(With<MenuRow>, With<ExtraRow>)>, Without<MenuHeader>)>,
    mut header: Query<&mut Text, With<MenuHeader>>,
) {
    let safe = env.safe;
    let key = (mode.on, [safe.top, safe.right, safe.bottom, safe.left].map(|v| v as i32));
    if *done == Some(key) {
        return;
    }
    // The keyboard's look is left untouched until touch mode is first on.
    if done.is_none() && !mode.on {
        *done = Some(key);
        return;
    }
    *done = Some(key);
    let touch = mode.on;
    for mut n in &mut panel {
        if touch {
            n.top = Val::Px(safe.top + 12.0);
            n.right = Val::Px(safe.right + 12.0);
            // Clear of the Fullscreen corner button.
            n.bottom = Val::Px(safe.bottom + 12.0 + 44.0 + 8.0);
            n.max_width = Val::Percent(60.0);
        } else {
            n.top = Val::Px(40.0);
            n.right = Val::Px(40.0);
            n.bottom = Val::Auto;
            n.max_width = Val::Auto;
        }
    }
    for (mut n, mut s) in &mut list {
        if touch {
            n.overflow = Overflow::scroll_y();
            n.flex_grow = 1.0;
            n.flex_shrink = 1.0;
            n.min_height = Val::Px(0.0);
        } else {
            n.overflow = Overflow::DEFAULT;
            n.flex_grow = 0.0;
            n.flex_shrink = 1.0;
            n.min_height = Val::Auto;
            s.0 = Vec2::ZERO;
        }
    }
    for (mut n, mut f) in &mut rows {
        let (px, pad) = if touch { (17.0, (TOUCH_ROW - 20.0) / 2.0) } else { (15.0, 0.0) };
        f.font_size = FontSize::Px(px);
        n.padding = UiRect::axes(Val::Px(if touch { 6.0 } else { 0.0 }), Val::Px(pad));
        // A fixed height in touch mode (padding inside it): a minimum height
        // on a text node came out 24 px taller than asked.
        n.height = if touch { Val::Px(TOUCH_ROW) } else { Val::Auto };
        n.flex_shrink = 0.0;
    }
    for mut t in &mut header {
        t.0 = if touch { HEADER_TOUCH } else { HEADER_KEYS }.to_string();
    }
}

#[allow(clippy::type_complexity)]
pub(super) fn draw_menu(
    sw: NonSend<BeachSwitch>,
    real: Res<Time<Real>>,
    mode: Res<TouchMode>,
    env: Res<TouchEnv>,
    mut panel: Query<&mut Visibility, (With<MenuPanel>, Without<Wheel>)>,
    mut rows: Query<(&MenuRow, &mut TextColor, &mut Text), (Without<MenuStatus>, Without<ExtraRow>)>,
    mut extra_rows: Query<(&ExtraRow, &mut Node, &mut TextColor, &mut Text), (Without<MenuStatus>, Without<MenuRow>)>,
    mut wheel: Query<(&mut Visibility, &mut UiTransform), (With<Wheel>, Without<MenuPanel>)>,
    mut status: Query<&mut Text, (With<MenuStatus>, Without<MenuRow>, Without<ExtraRow>)>,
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
    let extras = super::extras(mode.on, env.fullscreen);
    let focus = sw.menu.focus.filter(|f| extras.contains(f));
    for (row, mut n, mut colour, mut text) in &mut extra_rows {
        let display = if extras.contains(&row.0) { Display::Flex } else { Display::None };
        if n.display != display {
            n.display = display;
        }
        let on = focus == Some(row.0);
        let want_colour = if on { HIGHLIGHT } else { Color::WHITE };
        if colour.0 != want_colour {
            colour.0 = want_colour;
        }
        let mark = if on && !mode.on { "> " } else if mode.on { "" } else { "  " };
        let want = format!("{mark}{}", row.0.label());
        if text.0 != want {
            text.0 = want;
        }
    }
    for (row, mut colour, mut text) in &mut rows {
        let e = &sw.menu.entries[row.0];
        let here = sw.menu.current == Some(row.0);
        let cursor = focus.is_none() && row.0 == sw.menu.cursor;
        let want_colour = if cursor {
            HIGHLIGHT
        } else if here {
            CURRENT
        } else {
            ROW_COLOUR
        };
        if colour.0 != want_colour {
            colour.0 = want_colour;
        }
        let mark = if mode.on { "" } else if cursor { "> " } else { "  " };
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

