//! The menu on screen: the panel, its rows, and the wheel that turns while a
//! chosen beach is prepared.
//!
//! Every row can be tapped or clicked ([`MenuTap`]). In touch mode the list
//! is a scrolling column of 44 px rows on faint backgrounds (drag to scroll;
//! a thumb on the right shows where the list is), opened scrolled to the
//! beach being ridden, with "Resume" and "Controls" first; "Exit fullscreen"
//! shows above the beaches while the page is fullscreen. "Controls" shows
//! what the touch controls do in place of the rows ([`ControlsCard`]); a
//! tap goes back. With neither (the native viewer, a keyboard) the panel is
//! as it was.

use bevy::prelude::*;
use bevy::text::FontSize;

use super::{BeachSwitch, MenuTap};
use crate::menu::Extra;
use crate::touch::{CONTROLS, Say, TouchEnv, TouchMode};

/// The header's words.
pub const HEADER_KEYS: &str = "Beach  -  up / down, Enter / A to go";
pub const HEADER_TOUCH: &str = "Beach  -  tap to go";
/// A touch row's height, CSS px.
pub const TOUCH_ROW: f32 = 44.0;
/// A touch row and the gap under it.
pub const ROW_STEP: f32 = TOUCH_ROW + 2.0;
/// A drag longer than this is a scroll, not a tap.
const TAP_SLOP: f32 = 10.0;
/// A touch row's faint background.
const ROW_FILL: Color = Color::srgba(1.0, 1.0, 1.0, 0.06);
/// The corner button and its gap: the panel stops above it while it shows.
const CORNER_ROOM: f32 = 44.0 + 8.0;

/// A list scrolled to `y` (CSS px) kept inside its content: from 0 to the
/// content's height less the view's.
pub fn clamp_scroll(y: f32, content: f32, view: f32) -> f32 {
    y.clamp(0.0, (content - view).max(0.0))
}

/// The scroll that puts touch row `index` (counting the rows above the
/// beaches) mid-view.
pub fn scroll_to(index: usize, content: f32, view: f32) -> f32 {
    clamp_scroll(index as f32 * ROW_STEP - (view - TOUCH_ROW) / 2.0, content, view)
}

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
pub struct MenuList;

/// The scroll thumb beside the touch list.
#[derive(Component)]
pub(super) struct ScrollThumb;

/// What the touch controls do, shown in place of the rows; a tap closes it.
#[derive(Component)]
pub struct ControlsCard;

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
        .observe(
            move |d: On<PointerDrag>, mut drag: ResMut<MenuDrag>, mut scroll: Query<(&mut ScrollPosition, &ComputedNode)>| {
                drag.0 += d.delta.length();
                if let Ok((mut s, n)) = scroll.get_mut(list) {
                    let k = n.inverse_scale_factor;
                    s.0.y = clamp_scroll(s.0.y - d.delta.y, n.content_size.y * k, n.size.y * k);
                }
            },
        );
    for e in [Extra::Resume, Extra::Controls, Extra::ExitFullscreen] {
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
                BackgroundColor(Color::NONE),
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
                BackgroundColor(Color::NONE),
                ChildOf(list),
            ))
            .observe(move |c: On<PointerClick>, drag: Res<MenuDrag>, mut tap: ResMut<MenuTap>| {
                if tapped(&drag, &c) {
                    *tap = MenuTap::Beach(i);
                }
            });
    }
    // The controls view (touch mode's "Controls" row).
    let card = commands
        .spawn((
            ControlsCard,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(6.0)),
                ..default()
            },
            ChildOf(panel),
        ))
        .observe(|c: On<PointerClick>, drag: Res<MenuDrag>, mut tap: ResMut<MenuTap>| {
            if tapped(&drag, &c) {
                *tap = MenuTap::CloseControls;
            }
        })
        .id();
    // Each line in a row: words, and the buttons' symbols drawn among them.
    let words = |s: &'static str| [Say::Text(s)];
    let back = words("Tap to go back");
    let blank = words("");
    for line in CONTROLS.iter().copied().chain([&blank[..], &back[..]]) {
        let row = commands
            .spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(7.0),
                    min_height: Val::Px(18.0),
                    ..default()
                },
                Pickable::IGNORE,
                ChildOf(card),
            ))
            .id();
        for piece in line {
            match *piece {
                Say::Text(t) => {
                    commands.spawn((
                        Text::new(t),
                        TextFont {
                            font_size: FontSize::Px(15.0),
                            ..default()
                        },
                        TextColor(if t.starts_with("Tap") { CURRENT } else { ROW_COLOUR }),
                        Pickable::IGNORE,
                        ChildOf(row),
                    ));
                }
                Say::Button(b) => {
                    let shape = crate::face_symbol::Shape::of(b);
                    crate::face_symbol::spawn(&mut commands, row, shape, 16.0, shape.colour());
                }
            }
        }
    }
    commands.spawn((
        ScrollThumb,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(3.0),
            width: Val::Px(3.0),
            display: Display::None,
            border_radius: BorderRadius::all(Val::Px(1.5)),
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.35)),
        Pickable::IGNORE,
        ChildOf(panel),
    ));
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
    touches: Option<Res<Touches>>,
    mut done: Local<Option<(bool, bool, [i32; 4])>>,
    mut panel: Query<&mut Node, (With<MenuPanel>, Without<MenuList>, Without<MenuRow>, Without<ExtraRow>)>,
    mut list: Query<(&mut Node, &mut ScrollPosition), (With<MenuList>, Without<MenuRow>, Without<ExtraRow>)>,
    mut rows: Query<(&mut Node, &mut TextFont, &mut BackgroundColor), (Or<(With<MenuRow>, With<ExtraRow>)>, Without<MenuHeader>)>,
    mut header: Query<&mut Text, With<MenuHeader>>,
) {
    let safe = env.safe;
    let corner = crate::touch::corner_shows(&env);
    let key = (mode.on, corner, [safe.top, safe.right, safe.bottom, safe.left].map(|v| v as i32));
    if *done == Some(key) {
        return;
    }
    // Not while a finger is down: the first touch on a touchscreen laptop
    // turns touch mode on, and the rows must not move under that tap.
    if touches.is_some_and(|t| t.iter().next().is_some()) {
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
            // Clear of the Fullscreen corner button while it shows.
            n.bottom = Val::Px(safe.bottom + 12.0 + if corner { CORNER_ROOM } else { 0.0 });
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
    for (mut n, mut f, mut bg) in &mut rows {
        bg.0 = if touch { ROW_FILL } else { Color::NONE };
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


/// While the menu is open in touch mode: the list kept inside its content,
/// scrolled to the beach being ridden when the menu opens (or touch mode
/// comes on), the scroll thumb, and the controls view in place of the rows.
#[allow(clippy::type_complexity)]
pub(super) fn scroll_menu(
    sw: NonSend<BeachSwitch>,
    mode: Res<TouchMode>,
    env: Res<TouchEnv>,
    // Open, touch mode, and frames left to scroll to the current beach (the
    // layout may follow a restyle a frame late).
    mut was: Local<(bool, bool, u8)>,
    panel: Query<(&ComputedNode, &UiGlobalTransform), (With<MenuPanel>, Without<MenuList>)>,
    mut list: Query<
        (&mut Node, &mut ScrollPosition, &ComputedNode, &UiGlobalTransform),
        (With<MenuList>, Without<ScrollThumb>, Without<ControlsCard>),
    >,
    mut thumb: Query<&mut Node, (With<ScrollThumb>, Without<MenuList>, Without<ControlsCard>)>,
    mut card: Query<&mut Node, (With<ControlsCard>, Without<MenuList>, Without<ScrollThumb>)>,
) {
    let touch = mode.on;
    if sw.open && (!was.0 || (touch && !was.1)) {
        was.2 = 3;
    }
    was.0 = sw.open;
    was.1 = touch;
    let controls = sw.open && sw.controls;
    let shown = |on: bool| if on { Display::Flex } else { Display::None };
    for mut n in &mut card {
        if n.display != shown(controls) {
            n.display = shown(controls);
        }
    }
    let Ok((mut ln, mut s, cn, at)) = list.single_mut() else { return };
    if ln.display != shown(!controls) {
        ln.display = shown(!controls);
    }
    let k = cn.inverse_scale_factor;
    let (content, view) = (cn.content_size.y * k, cn.size.y * k);
    let mut bar = None;
    if sw.open && touch && !controls && view > 0.0 {
        let y = if was.2 > 0 {
            was.2 -= 1;
            let above = super::extras(true, env.fullscreen).len();
            scroll_to(above + sw.menu.current.unwrap_or(0), content, view)
        } else {
            clamp_scroll(s.0.y, content, view)
        };
        if s.0.y != y {
            s.0.y = y;
        }
        if content > view + 1.0
            && let Ok((pn, pat)) = panel.single()
        {
            let pk = pn.inverse_scale_factor;
            let top = (at.translation.y * k - view / 2.0) - (pat.translation.y * pk - pn.size.y * pk / 2.0);
            let h = (view * view / content).max(16.0);
            bar = Some((top + y / (content - view) * (view - h), h));
        }
    }
    for mut n in &mut thumb {
        match bar {
            Some((top, h)) => {
                if n.display != Display::Flex || n.top != Val::Px(top) || n.height != Val::Px(h) {
                    n.display = Display::Flex;
                    n.top = Val::Px(top);
                    n.height = Val::Px(h);
                }
            }
            None if n.display != Display::None => n.display = Display::None,
            None => {}
        }
    }
}
