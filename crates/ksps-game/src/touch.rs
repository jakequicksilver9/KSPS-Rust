//! Touch controls for phones and tablets (docs/superpowers/specs/
//! 2026-12-16-touch-controls-design.md, with the owner's decisions).
//!
//! A floating stick under the left thumb (anywhere in the left 45 % of the
//! screen), four held buttons in the pad's diamond under the right (Floater
//! top, Carve left, Grab right, Jump bottom), and a pause button top right.
//! No camera, rear-view or spin buttons on touch: the keyboard and the pad
//! keep those.
//!
//! [`touch_form`] maps a plain list of touch points to what they press, so
//! it is tested with no device; [`touch_input`] runs it last in the
//! [`PlayerInput`] chain and, as the pad does, overrides a pushed axis and
//! or-s the buttons. With no finger on the screen it writes nothing, so every
//! keyboard, pad and replay run is as it was.
//!
//! **Two buttons at once.** The rider's input classifier (`classify` in the
//! engine's ride.rs, `FUN_004cd8c0`) has one class that needs two face
//! buttons together: Grab held while Floater is pressed (class 5, a grab-rail
//! maneuver). Floater and Grab are diagonal neighbours in the diamond, so the
//! empty corner cell between them is a chord: a finger there holds both, and
//! a thumb on Grab can slide up into it. The trick table needs no chord (its
//! two-button rows are presses in order within a window, which a sliding or
//! second finger gives).
//!
//! **Touch mode** is on at the start when the primary pointer is coarse (the
//! host says so in [`TouchEnv`]), else at the first touch; a key or a pad
//! turns it off, and the controls guide comes back. In touch mode the guide's
//! pill and card are hidden (the buttons carry their names) and its hint
//! reads [`HINT_STEER`] | [`HINT_PAUSE`].
//!
//! **Phones held upright** ([`TouchEnv::phone_portrait`], the host's call:
//! a coarse pointer, portrait, under 600 CSS px wide) pause under a "turn
//! your phone sideways" panel and resume when turned.
use bevy::input::gamepad::Gamepad;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::window::PrimaryWindow;

use crate::input::{PlayerInput, STICK_THRESHOLD};

/// A button's side, CSS px (Bevy UI px are CSS px).
pub const BUTTON: f32 = 64.0;
/// The gap between buttons.
pub const GAP: f32 = 8.0;
/// One cell of the 3x3 grid: a button and a gap.
pub const CELL: f32 = BUTTON + GAP;
/// The grid's right and bottom edges sit this far inside the safe area.
pub const GRID_IN: f32 = 16.0;
/// The pause button's side, and how far in from the top right it sits.
pub const PAUSE: f32 = 44.0;
pub const PAUSE_IN: f32 = 12.0;
/// The Fullscreen corner button: 44x44 on touch screens (a pill on a
/// desktop), this far in from the bottom right.
pub const CORNER_IN: f32 = 12.0;
/// The desktop pill's word.
pub const FULLSCREEN: &str = "Fullscreen";
/// The stick's travel: the base follows a thumb dragged past it.
pub const STICK_R: f32 = 56.0;
/// The base's and the knob's diameters.
pub const BASE: f32 = 112.0;
pub const KNOB: f32 = 48.0;
/// The stick zone: this share of the screen's width from the left.
pub const STICK_ZONE: f32 = 0.45;
/// The stick zone starts this far in from the left (iOS's back swipe) and
/// from the top (the notification pull).
pub const ZONE_IN: f32 = 24.0;
/// The rest ring's centre, in from the left and the bottom.
pub const REST: f32 = 96.0;
/// Opacity of a button nobody presses.
pub const REST_ALPHA: f32 = 0.35;

/// The hint's two parts in touch mode (ASCII, as the guide's text is).
pub const HINT_STEER: &str = "Left thumb steers";
pub const HINT_PAUSE: &str = "Pause to switch beach";
/// The portrait panel's text.
pub const TURN: &str = "Turn your phone sideways";
pub const TURN_SUB: &str = "The ride waits until you do.";

/// A touch button and the [`PlayerInput::held`] bits it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchButton {
    Floater,
    Carve,
    Grab,
    Jump,
    /// The corner between Floater and Grab: both.
    FloaterGrab,
}

impl TouchButton {
    pub const ALL: [TouchButton; 5] =
        [TouchButton::Floater, TouchButton::Carve, TouchButton::Grab, TouchButton::Jump, TouchButton::FloaterGrab];

    /// Bits in [`crate::input::REAL_BUTTONS`] order.
    pub fn bits(self) -> &'static [usize] {
        match self {
            TouchButton::Floater => &[0],
            TouchButton::Jump => &[1],
            TouchButton::Grab => &[2],
            TouchButton::Carve => &[3],
            TouchButton::FloaterGrab => &[0, 2],
        }
    }

    /// The grid cell: column, row (the pad's diamond, the chord top right).
    pub fn cell(self) -> (u32, u32) {
        match self {
            TouchButton::Floater => (1, 0),
            TouchButton::Carve => (0, 1),
            TouchButton::Grab => (2, 1),
            TouchButton::Jump => (1, 2),
            TouchButton::FloaterGrab => (2, 0),
        }
    }

    /// What the button shows: the action's name.
    pub fn label(self) -> &'static str {
        match self {
            TouchButton::Floater => "FLOAT",
            TouchButton::Carve => "CARVE",
            TouchButton::Grab => "GRAB",
            TouchButton::Jump => "JUMP",
            TouchButton::FloaterGrab => "F+G",
        }
    }

    /// The drawn size: the chord is a smaller chip in its corner.
    pub fn size(self) -> f32 {
        if self == TouchButton::FloaterGrab { 40.0 } else { BUTTON }
    }
}

/// Safe-area insets, CSS px.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// What the host knows about the screen: the browser fills it (and keeps it
/// current); natively it stays the default (no touch, no fullscreen item).
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct TouchEnv {
    /// The primary pointer is coarse (a phone or a tablet).
    pub coarse: bool,
    pub safe: Insets,
    /// Whether the page is fullscreen; `None` where the Fullscreen API is
    /// not offered (iPhone Safari, the native viewer): no menu item.
    pub fullscreen: Option<bool>,
    /// A phone held upright: the ride waits under a panel.
    pub phone_portrait: bool,
}

/// Whether the touch layer is showing and the guide is in its touch form.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct TouchMode {
    pub on: bool,
}

/// Asked of the host: toggle fullscreen (the corner button enters it, the
/// pause menu's "Exit fullscreen" leaves it). The host takes it (sets it
/// false) and calls the Fullscreen API, in the frame after the click, inside
/// the browser's user-activation window.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FullscreenRequest(pub bool);

/// A tap the menu turned into a pause edge (its Resume row), given to
/// [`PlayerInput::pause`] on the next frame.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct TouchTaps {
    pub pause: bool,
}

/// Where everything is, from the window's size and the safe area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchLayout {
    pub size: Vec2,
    pub safe: Insets,
    /// The Fullscreen corner button is showing.
    pub corner: bool,
}

impl TouchLayout {
    pub fn new(size: Vec2, safe: Insets) -> TouchLayout {
        TouchLayout { size, safe, corner: false }
    }

    /// The Fullscreen corner button's top-left corner (touch size). It sits
    /// in the diamond's empty bottom-right cell, clear of Jump's and Grab's
    /// cells (28 px each way).
    pub fn corner_origin(&self) -> Vec2 {
        Vec2::new(
            self.size.x - self.safe.right - CORNER_IN - PAUSE,
            self.size.y - self.safe.bottom - CORNER_IN - PAUSE,
        )
    }

    /// On the corner button (when it shows).
    pub fn on_corner(&self, p: Vec2) -> bool {
        let o = self.corner_origin();
        self.corner && p.x >= o.x && p.y >= o.y && p.x <= o.x + PAUSE && p.y <= o.y + PAUSE
    }

    /// The grid's top-left corner.
    pub fn grid_origin(&self) -> Vec2 {
        let grid = 3.0 * BUTTON + 2.0 * GAP;
        Vec2::new(
            self.size.x - self.safe.right - GRID_IN - grid,
            self.size.y - self.safe.bottom - GRID_IN - grid,
        )
    }

    /// The centre of grid cell `(col, row)`.
    pub fn cell_centre(&self, (c, r): (u32, u32)) -> Vec2 {
        self.grid_origin() + Vec2::new(c as f32 * CELL + BUTTON / 2.0, r as f32 * CELL + BUTTON / 2.0)
    }

    /// The button a point is on. Each button owns its whole cell, half the
    /// gap included, so the cells tile the grid and a sliding thumb goes
    /// from one button straight to the next.
    pub fn button_at(&self, p: Vec2) -> Option<TouchButton> {
        TouchButton::ALL.into_iter().find(|b| {
            let d = (p - self.cell_centre(b.cell())).abs();
            d.x <= CELL / 2.0 && d.y <= CELL / 2.0
        })
    }

    /// The pause button's top-left corner.
    pub fn pause_origin(&self) -> Vec2 {
        Vec2::new(self.size.x - self.safe.right - PAUSE_IN - PAUSE, self.safe.top + PAUSE_IN)
    }

    /// On the pause button, with a few px of slack round it.
    pub fn on_pause(&self, p: Vec2) -> bool {
        let o = self.pause_origin() - Vec2::splat(6.0);
        let e = o + Vec2::splat(PAUSE + 12.0);
        p.x >= o.x && p.y >= o.y && p.x <= e.x && p.y <= e.y
    }

    /// In the stick's zone: the left 45 %, clear of the left edge and the top.
    pub fn in_stick_zone(&self, p: Vec2) -> bool {
        p.x >= self.safe.left + ZONE_IN
            && p.x <= self.size.x * STICK_ZONE
            && p.y >= self.safe.top + ZONE_IN
            && p.y <= self.size.y - self.safe.bottom
    }

    /// The rest ring's centre.
    pub fn rest(&self) -> Vec2 {
        Vec2::new(self.safe.left + REST, self.size.y - self.safe.bottom - REST)
    }
}

/// One finger: its id and where it is now (window px, +y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchPoint {
    pub id: u64,
    pub pos: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Stick,
    Pause,
    /// On the Fullscreen corner button: picking's click takes it.
    Corner,
    Buttons,
}

/// The fingers being followed, and the stick's base.
#[derive(Resource, Debug, Clone, Default)]
pub struct TouchState {
    fingers: Vec<(u64, Role)>,
    /// The stick's base, while a finger holds it.
    pub base: Option<Vec2>,
    /// The knob's place.
    pub knob: Vec2,
    /// Which buttons are down, in [`TouchButton::ALL`] order.
    pub pressed: [bool; 5],
    /// A finger has touched the screen (the rest ring goes).
    pub used: bool,
}

impl TouchState {
    /// Let go of every finger (a pause, the portrait panel).
    pub fn clear(&mut self) {
        let used = self.used;
        *self = TouchState { used, ..default() };
    }
}

/// What the fingers ask for this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TouchOut {
    /// -1, 0 or 1 on each axis, +y up (the pad's quantising).
    pub stick: Vec2,
    pub held: [bool; 8],
    /// The pause button was touched (an edge).
    pub pause: bool,
}

fn quantise(v: f32) -> f32 {
    if v > STICK_THRESHOLD {
        1.0
    } else if v < -STICK_THRESHOLD {
        -1.0
    } else {
        0.0
    }
}

/// The touch mapping on plain data: `points` are every finger down now.
///
/// A new finger is classed once, where it lands: on the pause button it
/// pauses (once); in the stick zone, if no finger holds the stick, it is the
/// stick; anywhere else it presses whatever button is under it, every frame,
/// so it can slide between buttons. The stick's base is where its finger
/// landed and follows a finger dragged past [`STICK_R`]; each axis counts
/// as pushed past half the travel ([`STICK_THRESHOLD`]), so the stick is
/// 8-way, as the pad is here.
pub fn touch_form(points: &[TouchPoint], layout: &TouchLayout, state: &mut TouchState) -> TouchOut {
    let mut out = TouchOut::default();
    state.fingers.retain(|(id, _)| points.iter().any(|p| p.id == *id));
    if !state.fingers.iter().any(|(_, r)| *r == Role::Stick) {
        state.base = None;
    }
    state.pressed = [false; 5];
    for p in points {
        let role = match state.fingers.iter().find(|(id, _)| *id == p.id) {
            Some((_, r)) => *r,
            None => {
                state.used = true;
                let r = if layout.on_pause(p.pos) {
                    out.pause = true;
                    Role::Pause
                } else if layout.on_corner(p.pos) {
                    Role::Corner
                } else if state.base.is_none() && layout.in_stick_zone(p.pos) {
                    state.base = Some(p.pos);
                    Role::Stick
                } else {
                    Role::Buttons
                };
                state.fingers.push((p.id, r));
                r
            }
        };
        match role {
            Role::Stick => {
                let mut base = state.base.unwrap_or(p.pos);
                let mut d = p.pos - base;
                if d.length() > STICK_R {
                    base = p.pos - d.normalize() * STICK_R;
                    d = p.pos - base;
                }
                state.base = Some(base);
                state.knob = p.pos;
                out.stick = Vec2::new(quantise(d.x / STICK_R), quantise(-d.y / STICK_R));
            }
            Role::Pause | Role::Corner => {}
            Role::Buttons => {
                if let Some(b) = layout.button_at(p.pos) {
                    let i = TouchButton::ALL.iter().position(|x| *x == b).unwrap_or(0);
                    state.pressed[i] = true;
                    for &bit in b.bits() {
                        out.held[bit] = true;
                    }
                }
            }
        }
    }
    out
}

/// Add the touch's part to `p` as [`crate::input::merge_pad`] does: a pushed
/// axis overrides, buttons and the pause edge are or-ed.
pub fn merge_touch(p: &mut PlayerInput, t: &TouchOut) {
    if t.stick.x != 0.0 {
        p.stick.x = t.stick.x;
    }
    if t.stick.y != 0.0 {
        p.stick.y = t.stick.y;
    }
    for (h, &t) in p.held.iter_mut().zip(&t.held) {
        *h |= t;
    }
    p.pause |= t.pause;
}

/// The last system of the [`PlayerInput`] chain: touch mode on a touch, off
/// on a key or a pad, and the fingers' input added while the ride runs.
#[allow(clippy::too_many_arguments)]
pub fn touch_input(
    touches: Res<Touches>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    window: Query<&Window, With<PrimaryWindow>>,
    env: Res<TouchEnv>,
    time: Res<Time<Virtual>>,
    mut mode: ResMut<TouchMode>,
    mut state: ResMut<TouchState>,
    mut taps: ResMut<TouchTaps>,
    mut out: ResMut<PlayerInput>,
) {
    if touches.any_just_pressed() {
        mode.set_if_neq(TouchMode { on: true });
    } else if keys.get_just_pressed().next().is_some() || pads.iter().any(pad_used) {
        mode.set_if_neq(TouchMode { on: false });
    }
    if std::mem::take(&mut taps.pause) {
        out.pause = true;
    }
    // In the menu, or under the portrait panel, the fingers are the menu's.
    if time.is_paused() || env.phone_portrait {
        if !state.fingers.is_empty() {
            state.clear();
        }
        return;
    }
    if touches.iter().next().is_none() && state.fingers.is_empty() {
        return;
    }
    let Ok(w) = window.single() else { return };
    let mut layout = TouchLayout::new(Vec2::new(w.width(), w.height()), env.safe);
    layout.corner = env.fullscreen == Some(false);
    let points: Vec<TouchPoint> = touches.iter().map(|t| TouchPoint { id: t.id(), pos: t.position() }).collect();
    let t = touch_form(&points, &layout, &mut state);
    merge_touch(&mut out, &t);
}

/// A pad in use: a button pressed, or a stick pushed past the threshold.
fn pad_used(pad: &Gamepad) -> bool {
    pad.get_just_pressed().next().is_some()
        || pad.left_stick().abs().max_element() > STICK_THRESHOLD
        || pad.right_stick().abs().max_element() > STICK_THRESHOLD
}

// ---------------------------------------------------------------------------
// Phones held upright
// ---------------------------------------------------------------------------

/// Pause while a phone is upright and resume when it is turned, unless the
/// player paused first (then the menu stays).
fn portrait_pause(
    env: Res<TouchEnv>,
    pending: Option<Res<crate::PendingStart>>,
    warm: Option<Res<crate::warm_up::WarmUp>>,
    mut time: ResMut<Time<Virtual>>,
    mut ours: Local<bool>,
) {
    if pending.is_some() || warm.is_some_and(|w| !w.done) {
        return;
    }
    if env.phone_portrait {
        if !time.is_paused() {
            time.pause();
            *ours = true;
        }
    } else if *ours {
        *ours = false;
        if time.is_paused() {
            time.unpause();
        }
    }
}

// ---------------------------------------------------------------------------
// What is drawn
// ---------------------------------------------------------------------------

#[derive(Component)]
struct TouchRoot;
#[derive(Component)]
struct ButtonNode(usize);
#[derive(Component)]
struct ButtonLabel(usize);
#[derive(Component)]
struct PauseNode;
#[derive(Component)]
struct StickBase;
#[derive(Component)]
struct StickKnob;
#[derive(Component)]
struct RestRing;
#[derive(Component)]
struct PortraitPanel;
/// The Fullscreen corner button (every mode, while not fullscreen).
#[derive(Component)]
struct CornerButton;
/// Its word (a desktop's pill).
#[derive(Component)]
struct CornerWord;
/// Its screen icon (touch).
#[derive(Component)]
struct CornerIcon;

fn ask_fullscreen(click: On<PointerClick>, mut req: ResMut<FullscreenRequest>) {
    if click.button == PointerButton::Primary {
        req.0 = true;
    }
}

use crate::guide::{CAP_FILL, CAP_TEXT, LABEL, PANEL_EDGE, PANEL_FILL};

fn faded(c: Color, a: f32) -> Color {
    c.with_alpha(c.alpha() * a)
}

fn circle(size: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Px(size),
        height: Val::Px(size),
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::MAX,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spawn(mut c: Commands) {
    let root = c
        .spawn((
            TouchRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                ..default()
            },
            Pickable::IGNORE,
            Visibility::Hidden,
            // Over the guide, under the menu.
            GlobalZIndex(5),
        ))
        .id();
    c.spawn((
        RestRing,
        circle(BASE),
        BackgroundColor(Color::NONE),
        BorderColor::all(faded(Color::WHITE, 0.22)),
        Pickable::IGNORE,
        ChildOf(root),
    ));
    c.spawn((
        StickBase,
        circle(BASE),
        BackgroundColor(faded(PANEL_FILL, 0.6)),
        BorderColor::all(PANEL_EDGE),
        Pickable::IGNORE,
        Visibility::Hidden,
        ChildOf(root),
    ));
    c.spawn((
        StickKnob,
        circle(KNOB),
        BackgroundColor(faded(CAP_FILL, 0.9)),
        BorderColor::all(PANEL_EDGE),
        Pickable::IGNORE,
        Visibility::Hidden,
        ChildOf(root),
    ));
    for (i, b) in TouchButton::ALL.into_iter().enumerate() {
        let n = c
            .spawn((
                ButtonNode(i),
                circle(b.size()),
                BackgroundColor(faded(PANEL_FILL, REST_ALPHA)),
                BorderColor::all(faded(PANEL_EDGE, REST_ALPHA)),
                Pickable::IGNORE,
                ChildOf(root),
            ))
            .id();
        let px = if b == TouchButton::FloaterGrab { 10.0 } else { 13.0 };
        c.spawn((
            ButtonLabel(i),
            Text::new(b.label()),
            TextFont { font_size: FontSize::Px(px), ..default() },
            TextColor(faded(LABEL, REST_ALPHA * 2.0)),
            Pickable::IGNORE,
            ChildOf(n),
        ));
    }
    // The pause button: two bars.
    let p = c
        .spawn((
            PauseNode,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(PAUSE),
                height: Val::Px(PAUSE),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(PANEL_FILL),
            BorderColor::all(PANEL_EDGE),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    for _ in 0..2 {
        c.spawn((
            Node { width: Val::Px(5.0), height: Val::Px(16.0), border_radius: BorderRadius::all(Val::Px(1.5)), ..default() },
            BackgroundColor(LABEL),
            Pickable::IGNORE,
            ChildOf(p),
        ));
    }
    // The Fullscreen corner button: picking's click (on release, which is
    // when a touch gives the page its user activation).
    let corner = c
        .spawn((
            CornerButton,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(CORNER_IN),
                bottom: Val::Px(CORNER_IN),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(PANEL_FILL),
            BorderColor::all(PANEL_EDGE),
            GlobalZIndex(6),
            Visibility::Hidden,
        ))
        .observe(ask_fullscreen)
        .id();
    c.spawn((
        CornerWord,
        Text::new(FULLSCREEN),
        TextFont { font_size: FontSize::Px(15.0), ..default() },
        TextColor(LABEL),
        Pickable::IGNORE,
        ChildOf(corner),
    ));
    // A screen's outline with its corners marked.
    c.spawn((
        CornerIcon,
        Node {
            width: Val::Px(20.0),
            height: Val::Px(15.0),
            border: UiRect::all(Val::Px(2.0)),
            border_radius: BorderRadius::all(Val::Px(2.0)),
            display: Display::None,
            ..default()
        },
        BorderColor::all(LABEL),
        Pickable::IGNORE,
        ChildOf(corner),
    ));
    // Phones held upright: an opaque panel over everything.
    let panel = c
        .spawn((
            PortraitPanel,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(24.0)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(0x0b, 0x22, 0x33)),
            GlobalZIndex(100),
            Visibility::Hidden,
        ))
        .id();
    // A phone on its side: a rounded outline with an arrow's worth of hint.
    let phone = c
        .spawn((
            Node {
                width: Val::Px(36.0),
                height: Val::Px(64.0),
                border: UiRect::all(Val::Px(3.0)),
                border_radius: BorderRadius::all(Val::Px(7.0)),
                margin: UiRect::bottom(Val::Px(8.0)),
                ..default()
            },
            BorderColor::all(Color::srgb(0.43, 0.76, 0.91)),
            UiTransform { rotation: Rot2::degrees(-90.0), ..default() },
            ChildOf(panel),
        ))
        .id();
    let _ = phone;
    c.spawn((
        Text::new(TURN),
        TextFont { font_size: FontSize::Px(22.0), ..default() },
        TextColor(Color::srgb(0.91, 0.95, 0.96)),
        ChildOf(panel),
    ));
    c.spawn((
        Text::new(TURN_SUB),
        TextFont { font_size: FontSize::Px(15.0), ..default() },
        TextColor(faded(Color::srgb(0.91, 0.95, 0.96), 0.7)),
        ChildOf(panel),
    ));
}

fn place(n: &mut Node, centre: Vec2, size: f32) {
    let (l, t) = (Val::Px(centre.x - size / 2.0), Val::Px(centre.y - size / 2.0));
    if n.left != l {
        n.left = l;
    }
    if n.top != t {
        n.top = t;
    }
}

#[allow(clippy::type_complexity)]
fn draw(
    mode: Res<TouchMode>,
    env: Res<TouchEnv>,
    state: Res<TouchState>,
    time: Res<Time<Virtual>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut root: Query<&mut Visibility, (With<TouchRoot>, Without<PortraitPanel>)>,
    mut panel: Query<&mut Visibility, (With<PortraitPanel>, Without<TouchRoot>)>,
    mut nodes: ParamSet<(
        Query<(&ButtonNode, &mut Node, &mut BackgroundColor, &mut BorderColor)>,
        Query<&mut Node, With<PauseNode>>,
        Query<(&mut Node, &mut Visibility), (With<StickBase>, Without<TouchRoot>, Without<PortraitPanel>)>,
        Query<(&mut Node, &mut Visibility), (With<StickKnob>, Without<TouchRoot>, Without<PortraitPanel>, Without<StickBase>)>,
        Query<(&mut Node, &mut Visibility), (With<RestRing>, Without<TouchRoot>, Without<PortraitPanel>, Without<StickBase>, Without<StickKnob>)>,
        Query<(&mut Node, &mut Visibility), (With<CornerButton>, Without<TouchRoot>, Without<PortraitPanel>)>,
        Query<(&mut Node, Has<CornerWord>), Or<(With<CornerWord>, With<CornerIcon>)>>,
    )>,
    mut labels: Query<(&ButtonLabel, &mut TextColor)>,
    mut banner: Query<&mut Text, With<crate::pause::PauseBanner>>,
) {
    // Every frame (the banner may be spawned after the mode last changed:
    // a deferred start runs the game's Startup late); written only on a
    // difference.
    let want = if mode.on { crate::pause::BANNER_TOUCH } else { crate::pause::BANNER_KEYS };
    for mut t in &mut banner {
        if t.0 != want {
            t.0 = want.to_string();
        }
    }
    for mut v in &mut panel {
        v.set_if_neq(if env.phone_portrait { Visibility::Visible } else { Visibility::Hidden });
    }
    let corner_on = env.fullscreen == Some(false) && !env.phone_portrait;
    for (mut n, mut v) in &mut nodes.p5() {
        v.set_if_neq(if corner_on { Visibility::Visible } else { Visibility::Hidden });
        let (r, b) = (Val::Px(env.safe.right + CORNER_IN), Val::Px(env.safe.bottom + CORNER_IN));
        let (w, h, pad) = if mode.on {
            (Val::Px(PAUSE), Val::Px(PAUSE), UiRect::ZERO)
        } else {
            (Val::Auto, Val::Auto, UiRect::axes(Val::Px(10.0), Val::Px(6.0)))
        };
        if n.right != r || n.bottom != b || n.width != w || n.height != h || n.padding != pad {
            n.right = r;
            n.bottom = b;
            n.width = w;
            n.height = h;
            n.padding = pad;
        }
    }
    for (mut n, word) in &mut nodes.p6() {
        let want = if word != mode.on { Display::Flex } else { Display::None };
        if n.display != want {
            n.display = want;
        }
    }
    let show = mode.on && !time.is_paused() && !env.phone_portrait;
    for mut v in &mut root {
        v.set_if_neq(if show { Visibility::Visible } else { Visibility::Hidden });
    }
    if !show {
        return;
    }
    let Ok(w) = window.single() else { return };
    let layout = TouchLayout::new(Vec2::new(w.width(), w.height()), env.safe);
    for (b, mut n, mut bg, mut edge) in &mut nodes.p0() {
        let tb = TouchButton::ALL[b.0];
        place(&mut n, layout.cell_centre(tb.cell()), tb.size());
        let (fill, line) = if state.pressed[b.0] {
            (faded(CAP_FILL, 0.9), CAP_FILL)
        } else {
            (faded(PANEL_FILL, REST_ALPHA), faded(PANEL_EDGE, REST_ALPHA * 2.0))
        };
        bg.set_if_neq(BackgroundColor(fill));
        edge.set_if_neq(BorderColor::all(line));
    }
    for (l, mut t) in &mut labels {
        let c = if state.pressed[l.0] { CAP_TEXT } else { faded(LABEL, REST_ALPHA * 2.0) };
        t.set_if_neq(TextColor(c));
    }
    for mut n in &mut nodes.p1() {
        place(&mut n, layout.pause_origin() + Vec2::splat(PAUSE / 2.0), PAUSE);
    }
    let held = state.base.is_some();
    let vis = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    for (mut n, mut v) in &mut nodes.p2() {
        v.set_if_neq(vis(held));
        if let Some(b) = state.base {
            place(&mut n, b, BASE);
        }
    }
    for (mut n, mut v) in &mut nodes.p3() {
        v.set_if_neq(vis(held));
        if let Some(b) = state.base {
            // The knob stays on the base's rim when the thumb is past it.
            let d = state.knob - b;
            let k = if d.length() > STICK_R { b + d.normalize() * STICK_R } else { state.knob };
            place(&mut n, k, KNOB);
        }
    }
    for (mut n, mut v) in &mut nodes.p4() {
        v.set_if_neq(vis(!state.used));
        place(&mut n, layout.rest(), BASE);
    }
}

/// The touch layer. Not built when the host hides it (the replay, the drift
/// guard: [`crate::dev_env::DevFlags::touch_hidden`]); then nothing of this
/// runs and no touch reaches [`PlayerInput`].
pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TouchEnv>()
            .init_resource::<FullscreenRequest>()
            .init_resource::<TouchTaps>();
        if crate::dev_env::flags().touch_hidden() {
            app.init_resource::<TouchMode>();
            return;
        }
        let coarse = app.world().resource::<TouchEnv>().coarse;
        app.insert_resource(TouchMode { on: coarse })
            .init_resource::<TouchState>()
            .add_systems(Startup, spawn)
            .add_systems(
                PreUpdate,
                touch_input
                    .after(crate::input::gamepad_input)
                    .after(bevy::input::InputSystems)
                    .run_if(crate::warm_up::idle),
            )
            .add_systems(Update, (portrait_pause, draw));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> TouchLayout {
        TouchLayout::new(Vec2::new(844.0, 390.0), Insets { left: 44.0, right: 44.0, bottom: 21.0, top: 0.0 })
    }

    fn pt(id: u64, x: f32, y: f32) -> TouchPoint {
        TouchPoint { id, pos: Vec2::new(x, y) }
    }

    #[test]
    fn the_grid_sits_in_the_safe_corner() {
        let l = layout();
        // 3 * 64 + 2 * 8 = 208, 16 px inside the safe area.
        assert_eq!(l.grid_origin(), Vec2::new(844.0 - 44.0 - 16.0 - 208.0, 390.0 - 21.0 - 16.0 - 208.0));
        let o = l.grid_origin();
        assert_eq!(l.cell_centre((1, 0)), o + Vec2::new(72.0 + 32.0, 32.0));
        for b in TouchButton::ALL {
            assert_eq!(l.button_at(l.cell_centre(b.cell())), Some(b), "{b:?}");
        }
        // The centre cell and three corners press nothing.
        for cell in [(1, 1), (0, 0), (0, 2), (2, 2)] {
            assert_eq!(l.button_at(l.cell_centre(cell)), None, "{cell:?}");
        }
        assert!(l.on_pause(l.pause_origin() + Vec2::splat(22.0)));
        assert!(!l.on_pause(Vec2::new(400.0, 200.0)));
    }

    #[test]
    fn the_diamond_is_the_pads() {
        // Floater top (Y), Carve left (X), Grab right (B), Jump bottom (A).
        let bits = |b: TouchButton| b.bits().to_vec();
        assert_eq!(bits(TouchButton::Floater), [0]);
        assert_eq!(bits(TouchButton::Jump), [1]);
        assert_eq!(bits(TouchButton::Grab), [2]);
        assert_eq!(bits(TouchButton::Carve), [3]);
        assert_eq!(TouchButton::Floater.cell(), (1, 0));
        assert_eq!(TouchButton::Jump.cell(), (1, 2));
        assert_eq!(TouchButton::Carve.cell(), (0, 1));
        assert_eq!(TouchButton::Grab.cell(), (2, 1));
        for b in TouchButton::ALL {
            assert!(b.label().is_ascii());
        }
    }

    #[test]
    fn the_stick_floats_and_is_eight_way() {
        let l = layout();
        let mut s = TouchState::default();
        // Lands: centred, nothing pushed.
        let o = touch_form(&[pt(1, 200.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::ZERO);
        assert_eq!(s.base, Some(Vec2::new(200.0, 250.0)));
        // Under half the travel: still centred.
        let o = touch_form(&[pt(1, 225.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::ZERO);
        // Right and up (screen y down): +x, +y.
        let o = touch_form(&[pt(1, 240.0, 210.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 1.0));
        // Dragged far left: the base follows, the stick is full left.
        let o = touch_form(&[pt(1, 20.0 + 44.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick.x, -1.0);
        let b = s.base.unwrap();
        assert!(((Vec2::new(64.0, 250.0) - b).length() - STICK_R).abs() < 1e-3, "{b:?}");
        // Let go: nothing, and the base goes.
        let o = touch_form(&[], &l, &mut s);
        assert_eq!(o, TouchOut::default());
        assert!(s.base.is_none() && s.used);
    }

    #[test]
    fn buttons_hold_while_touched_and_slide() {
        let l = layout();
        let mut s = TouchState::default();
        let jump = l.cell_centre(TouchButton::Jump.cell());
        let grab = l.cell_centre(TouchButton::Grab.cell());
        let o = touch_form(&[pt(7, jump.x, jump.y)], &l, &mut s);
        assert!(o.held[1] && o.held.iter().filter(|h| **h).count() == 1);
        // The same finger slides onto Grab.
        let o = touch_form(&[pt(7, grab.x, grab.y)], &l, &mut s);
        assert!(o.held[2] && !o.held[1]);
        // Up into the corner: Floater and Grab together.
        let corner = l.cell_centre((2, 0));
        let o = touch_form(&[pt(7, corner.x, corner.y)], &l, &mut s);
        assert!(o.held[0] && o.held[2]);
        // A finger that lands on a button is never the stick, even if it
        // slides into the stick zone.
        let o = touch_form(&[pt(7, 100.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::ZERO);
    }

    #[test]
    fn two_thumbs_steer_and_jump_together() {
        let l = layout();
        let mut s = TouchState::default();
        let jump = l.cell_centre(TouchButton::Jump.cell());
        touch_form(&[pt(1, 200.0, 250.0)], &l, &mut s);
        let o = touch_form(&[pt(1, 260.0, 250.0), pt(2, jump.x, jump.y)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 0.0));
        assert!(o.held[1]);
        // A second finger in the stick zone, while the stick is held, is a
        // button finger (on no button).
        let o = touch_form(&[pt(1, 260.0, 250.0), pt(2, jump.x, jump.y), pt(3, 150.0, 300.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 0.0));
        assert_eq!(o.held.iter().filter(|h| **h).count(), 1);
    }

    #[test]
    fn the_corner_button_is_clear_of_the_cluster() {
        let mut l = layout();
        l.corner = true;
        let o = l.corner_origin();
        let corners = [o, o + Vec2::new(PAUSE, 0.0), o + Vec2::new(0.0, PAUSE), o + Vec2::splat(PAUSE)];
        for b in TouchButton::ALL {
            let c = l.cell_centre(b.cell());
            for p in corners {
                let d = (p - c).abs();
                assert!(d.x > CELL / 2.0 + 20.0 || d.y > CELL / 2.0 + 20.0, "{b:?} near the corner button");
            }
        }
        // A finger on it presses nothing (picking's click takes it).
        let mut s = TouchState::default();
        let p = o + Vec2::splat(PAUSE / 2.0);
        assert_eq!(touch_form(&[pt(9, p.x, p.y)], &l, &mut s), TouchOut::default());
    }

    #[test]
    fn the_pause_button_is_an_edge() {
        let l = layout();
        let mut s = TouchState::default();
        let p = l.pause_origin() + Vec2::splat(20.0);
        assert!(touch_form(&[pt(4, p.x, p.y)], &l, &mut s).pause);
        assert!(!touch_form(&[pt(4, p.x, p.y)], &l, &mut s).pause);
        assert!(touch_form(&[pt(5, p.x, p.y)], &l, &mut s).pause);
    }

    #[test]
    fn merge_overrides_axes_and_ors_buttons() {
        let mut p = PlayerInput { stick: Vec2::new(-1.0, 1.0), ..default() };
        p.held[3] = true;
        let mut t = TouchOut { stick: Vec2::new(1.0, 0.0), ..default() };
        t.held[1] = true;
        merge_touch(&mut p, &t);
        assert_eq!(p.stick, Vec2::new(1.0, 1.0));
        assert!(p.held[1] && p.held[3]);
        // Nothing touched: nothing changes.
        let before = p;
        merge_touch(&mut p, &TouchOut::default());
        assert_eq!(p, before);
    }

    #[test]
    fn hint_and_panel_text_is_ascii() {
        for s in [HINT_STEER, HINT_PAUSE, TURN, TURN_SUB] {
            assert!(s.is_ascii(), "{s}");
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Touches>()
            .init_resource::<PlayerInput>()
            .init_resource::<TouchEnv>()
            .init_resource::<TouchMode>()
            .init_resource::<TouchState>()
            .init_resource::<TouchTaps>()
            .add_systems(PreUpdate, (crate::input::keyboard_input, touch_input).chain());
        app
    }

    /// With no finger down, the chain's output is the keyboard's alone.
    #[test]
    fn no_touch_writes_nothing() {
        let mut app = app();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyD);
        app.update();
        let p = *app.world().resource::<PlayerInput>();
        assert_eq!(p, crate::input::keyboard_form(app.world().resource::<ButtonInput<KeyCode>>()));
        assert!(!app.world().resource::<TouchMode>().on);
    }

    #[test]
    fn a_key_turns_touch_mode_off() {
        let mut app = app();
        app.world_mut().resource_mut::<TouchMode>().on = true;
        app.update();
        assert!(app.world().resource::<TouchMode>().on);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyW);
        app.update();
        assert!(!app.world().resource::<TouchMode>().on);
    }

    #[test]
    fn a_resume_tap_is_a_pause_edge() {
        let mut app = app();
        app.world_mut().resource_mut::<TouchTaps>().pause = true;
        app.update();
        assert!(app.world().resource::<PlayerInput>().pause);
        app.update();
        assert!(!app.world().resource::<PlayerInput>().pause);
    }
}
