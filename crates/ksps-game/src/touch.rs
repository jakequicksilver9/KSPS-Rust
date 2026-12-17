//! Touch controls for phones and tablets (docs/superpowers/specs/
//! 2026-12-16-touch-controls-design.md, with the owner's decisions).
//!
//! A floating stick under the left thumb (anywhere in the left 45 % of the
//! screen), four held buttons in the pad's diamond under the right (Floater
//! top, Carve left, Grab right, Jump bottom), marked with the PlayStation
//! face symbols in those places (triangle, square, circle, cross:
//! [`crate::face_symbol`]), and a pause button top right.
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
//! maneuver). That takes two fingers on touch: one holds Grab (circle) while
//! another presses Floater (triangle). The trick table needs no chord (its
//! two-button rows are presses in order within a window, which a sliding or
//! second finger gives).
//!
//! **Touch mode** is on at the start when the primary pointer is coarse (the
//! host says so in [`TouchEnv`]), else at the first touch; a key, a pad
//! button or a pad stick newly pushed turns it off, and the controls guide
//! comes back. In touch mode the guide's pill and card are hidden (the
//! buttons carry their symbols; the pause menu's "Controls" row says what
//! they do, [`CONTROLS`]) and its hint reads [`HINT_PADDLE`] | triangle
//! [`HINT_STAND`].
//!
//! **Phones held upright** ([`TouchEnv::phone_portrait`], the host's call:
//! a coarse pointer, portrait, a screen under 600 CSS px on its short side)
//! pause under a "turn your phone sideways" panel and resume when turned.
//! That pause is not the player's: it opens no menu ([`PortraitHold`]).
//!
//! **Fullscreen** is entered by the host, not here: the corner button's
//! place is published ([`TouchShown::corner`]) and the page hit-tests its
//! own pointer release against it, so the Fullscreen API is called inside
//! the release's own event handler.
use bevy::input::gamepad::Gamepad;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::window::PrimaryWindow;

use crate::input::{PlayerInput, STICK_THRESHOLD};

/// A button's side, CSS px (Bevy UI px are CSS px), on a phone.
pub const BUTTON: f32 = 64.0;
/// The gap between buttons.
pub const GAP: f32 = 8.0;
/// One cell of the 3x3 grid: a button and a gap.
pub const CELL: f32 = BUTTON + GAP;
/// The grid's right edge sits this far inside the safe area.
pub const GRID_IN: f32 = 16.0;
/// The grid's bottom edge sits this far inside the safe area on a phone
/// (Jump's centre 72 px up, where a thumb rests).
pub const GRID_BOTTOM: f32 = 40.0;
/// A tablet: the window's short side at least this (CSS px). Its cluster is
/// [`TABLET_SCALE`] the size and [`TABLET_RAISE`] higher than a phone's.
pub const TABLET_SHORT: f32 = 700.0;
pub const TABLET_SCALE: f32 = 1.25;
pub const TABLET_RAISE: f32 = 60.0;
/// The pause button's side, and how far in from the top right it sits.
pub const PAUSE: f32 = 44.0;
pub const PAUSE_IN: f32 = 12.0;
/// The Fullscreen corner button: 44x44 on touch screens (a pill on a
/// desktop), this far in from the bottom right.
pub const CORNER_IN: f32 = 12.0;
/// A finger that landed on the corner button and moves this far off it is a
/// button finger (it slides onto Jump).
pub const SLIDE: f32 = 10.0;
/// How far from a button's centre a press still counts, in cells: the
/// drawn button is small to hit while watching the screen.
pub const REACH: f32 = 1.5;
/// The desktop pill's word.
pub const FULLSCREEN: &str = "Fullscreen";
/// The stick's travel: the base follows a thumb dragged past it.
pub const STICK_R: f32 = 56.0;
/// Within this of where the thumb landed the stick is centred; past it the
/// direction is the nearest of eight (45 degree sectors).
pub const DEAD_ZONE: f32 = 17.0;
/// The base's and the knob's diameters.
pub const BASE: f32 = 112.0;
pub const KNOB: f32 = 48.0;
/// The stick zone: this share of the screen's width from the left.
pub const STICK_ZONE: f32 = 0.45;
/// The stick zone starts this far down from the top (the notification
/// pull); a thumb in the left edge strip still takes the stick, its base
/// this far in.
pub const ZONE_IN: f32 = 24.0;
/// The rest ring's centre, in from the left and the bottom.
pub const REST: f32 = 96.0;
/// A button nobody presses: its fill's and its edge's opacity (the label is
/// the guide's label colour).
pub const REST_FILL: f32 = 0.48;
pub const REST_EDGE: f32 = 0.35;
/// The side of a button's symbol, px (a tablet's scaled).
pub const SYMBOL_PX: f32 = 26.0;

/// The hint's two parts in touch mode (ASCII, as the guide's text is): the
/// second follows Floater's symbol ([`HINT_STAND_BUTTON`]).
pub const HINT_PADDLE: &str = "Hold up to paddle";
pub const HINT_STAND: &str = "to stand";
pub const HINT_STAND_BUTTON: TouchButton = TouchButton::Floater;

/// A piece of a line of the Controls view: words, or a button's symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Say {
    Text(&'static str),
    Button(TouchButton),
}

/// The pause menu's "Controls" view: what the stick and each button do
/// (bindings.rs' labels; input.rs: up paddles, Floater stands a paddling
/// rider up), each button named by its symbol.
pub const CONTROLS: [&[Say]; 6] = [
    &[Say::Text("Stick: steer; hold up to paddle")],
    &[Say::Button(TouchButton::Floater), Say::Text("stand up (a paddling rider); floater")],
    &[Say::Button(TouchButton::Carve), Say::Text("hold and turn to carve / snap")],
    &[Say::Button(TouchButton::Grab), Say::Text("hold and turn for a grab turn")],
    &[Say::Button(TouchButton::Jump), Say::Text("jump")],
    &[
        Say::Text("Floater and grab together: hold"),
        Say::Button(TouchButton::Grab),
        Say::Text("and press"),
        Say::Button(TouchButton::Floater),
    ],
];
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
}

impl TouchButton {
    pub const ALL: [TouchButton; 4] = [TouchButton::Floater, TouchButton::Carve, TouchButton::Grab, TouchButton::Jump];

    /// Bits in [`crate::input::REAL_BUTTONS`] order.
    pub fn bits(self) -> &'static [usize] {
        match self {
            TouchButton::Floater => &[0],
            TouchButton::Jump => &[1],
            TouchButton::Grab => &[2],
            TouchButton::Carve => &[3],
        }
    }

    /// The grid cell: column, row (the pad's diamond).
    pub fn cell(self) -> (u32, u32) {
        match self {
            TouchButton::Floater => (1, 0),
            TouchButton::Carve => (0, 1),
            TouchButton::Grab => (2, 1),
            TouchButton::Jump => (1, 2),
        }
    }

    /// The action's name (logs and tests; the button shows its symbol,
    /// [`crate::face_symbol::Shape::of`]).
    pub fn label(self) -> &'static str {
        match self {
            TouchButton::Floater => "FLOAT",
            TouchButton::Carve => "CARVE",
            TouchButton::Grab => "GRAB",
            TouchButton::Jump => "JUMP",
        }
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
    /// not offered (iPhone Safari, the native viewer): no corner button and
    /// no menu item.
    pub fullscreen: Option<bool>,
    /// A phone held upright: the ride waits under a panel.
    pub phone_portrait: bool,
    /// Counts the times the page lost the fingers (hidden, or the window
    /// blurred): each change lets go of every finger down.
    pub release: u32,
}

/// Whether the touch layer is showing and the guide is in its touch form.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct TouchMode {
    pub on: bool,
}

/// Asked of the host: leave fullscreen (the pause menu's "Exit
/// fullscreen"). The host takes it (sets it false). Entering is the page's
/// own (on the corner button's release, [`TouchShown::corner`]).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FullscreenRequest(pub bool);

/// A tap the menu turned into a pause edge (its Resume row), given to
/// [`PlayerInput::pause`] on the next frame.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct TouchTaps {
    pub pause: bool,
}

/// The clock is paused for the portrait panel, not by the player: the pause
/// menu stays shut (and fetches nothing).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct PortraitHold(pub bool);

/// What is on screen after the frame's layout, for the host: the corner
/// button's rect (CSS px) while it shows, and whether the portrait panel
/// shows.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct TouchShown {
    pub corner: Option<Rect>,
    pub panel: bool,
}

/// Where everything is, from the window's size and the safe area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchLayout {
    pub size: Vec2,
    pub safe: Insets,
    /// The Fullscreen corner button's rect, while it shows.
    pub corner: Option<Rect>,
    /// The cluster's scale (1, or [`TABLET_SCALE`] on a tablet).
    pub scale: f32,
    /// The grid's bottom edge above the safe area.
    pub lift: f32,
}

impl TouchLayout {
    pub fn new(size: Vec2, safe: Insets) -> TouchLayout {
        let tablet = size.min_element() >= TABLET_SHORT;
        TouchLayout {
            size,
            safe,
            corner: None,
            scale: if tablet { TABLET_SCALE } else { 1.0 },
            lift: if tablet { GRID_BOTTOM + TABLET_RAISE } else { GRID_BOTTOM },
        }
    }

    /// The window is a tablet's.
    pub fn tablet(&self) -> bool {
        self.scale > 1.0
    }

    /// A cell's side here.
    pub fn cell(&self) -> f32 {
        CELL * self.scale
    }

    /// The Fullscreen corner button's top-left corner (touch size). It sits
    /// in the diamond's empty bottom-right cell's corner, clear of Jump and
    /// Grab.
    pub fn corner_origin(&self) -> Vec2 {
        Vec2::new(
            self.size.x - self.safe.right - CORNER_IN - PAUSE,
            self.size.y - self.safe.bottom - CORNER_IN - PAUSE,
        )
    }

    /// The corner button's rect in touch mode.
    pub fn corner_rect(&self) -> Rect {
        Rect::from_corners(self.corner_origin(), self.corner_origin() + Vec2::splat(PAUSE))
    }

    /// On the corner button (when it shows).
    pub fn on_corner(&self, p: Vec2) -> bool {
        self.corner.is_some_and(|r| r.contains(p))
    }

    /// The grid's top-left corner.
    pub fn grid_origin(&self) -> Vec2 {
        let grid = (3.0 * BUTTON + 2.0 * GAP) * self.scale;
        Vec2::new(
            self.size.x - self.safe.right - GRID_IN - grid,
            self.size.y - self.safe.bottom - self.lift - grid,
        )
    }

    /// The centre of grid cell `(col, row)`.
    pub fn cell_centre(&self, (c, r): (u32, u32)) -> Vec2 {
        let half = BUTTON * self.scale / 2.0;
        self.grid_origin() + Vec2::new(c as f32 * self.cell() + half, r as f32 * self.cell() + half)
    }

    /// The button a point is on. Each of the four owns its whole cell, half
    /// the gap included, so the cells tile the diamond and a sliding thumb
    /// goes from one button straight to the next. Past its cells the
    /// reach is generous ([`REACH`] cells): the nearest button centre wins
    /// (ties go to the first in [`TouchButton::ALL`]), so the empty corner
    /// cells and a margin round the diamond count. The margin never takes
    /// the pause button, the Fullscreen corner button, the stick zone or
    /// anything off the window.
    pub fn button_at(&self, p: Vec2) -> Option<TouchButton> {
        let half = self.cell() / 2.0;
        let inside = TouchButton::ALL.into_iter().find(|b| {
            let d = p - self.cell_centre(b.cell());
            d.x.abs() <= half && d.y.abs() <= half
        });
        if inside.is_some() {
            return inside;
        }
        // The diamond's hollow centre stays dead (all four are as near).
        let c = p - self.cell_centre((1, 1));
        if c.x.abs() <= half && c.y.abs() <= half {
            return None;
        }
        let on_window = p.x >= 0.0 && p.y >= 0.0 && p.x <= self.size.x && p.y <= self.size.y;
        if !on_window || self.on_pause(p) || self.on_corner(p) || self.in_stick_zone(p) {
            return None;
        }
        let reach = REACH * self.cell();
        let mut best: Option<(f32, TouchButton)> = None;
        for b in TouchButton::ALL {
            let d = p.distance(self.cell_centre(b.cell()));
            if d <= reach && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, b));
            }
        }
        best.map(|(_, b)| b)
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

    /// In the stick's zone: the left 45 % (the edge strip included), clear
    /// of the top.
    pub fn in_stick_zone(&self, p: Vec2) -> bool {
        p.x >= 0.0
            && p.x <= self.size.x * STICK_ZONE
            && p.y >= self.safe.top + ZONE_IN
            && p.y <= self.size.y - self.safe.bottom
    }

    /// Where a stick's base goes for a thumb landing at `p`: there, or
    /// [`ZONE_IN`] in from the safe area's left edge.
    pub fn stick_base(&self, p: Vec2) -> Vec2 {
        Vec2::new(p.x.max(self.safe.left + ZONE_IN), p.y)
    }

    /// The rest ring's centre.
    pub fn rest(&self) -> Vec2 {
        Vec2::new(self.safe.left + REST, self.size.y - self.safe.bottom - REST - (self.lift - GRID_BOTTOM))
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
    /// On the Fullscreen corner button (the page takes its release); moved
    /// off it, a button finger.
    Corner,
    Buttons,
    /// Down through a pause or a lost focus: ignored until it lifts.
    Dead,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Finger {
    id: u64,
    role: Role,
    /// Where it landed.
    at: Vec2,
    /// It landed in the stick zone.
    zone: bool,
}

/// The fingers being followed, and the stick's base.
#[derive(Resource, Debug, Clone, Default)]
pub struct TouchState {
    fingers: Vec<Finger>,
    /// The stick's base, while a finger holds it.
    pub base: Option<Vec2>,
    /// The stick finger's offset from the base when it landed (a thumb in
    /// the edge strip, its base clamped in): the stick reads from there.
    grip: Vec2,
    /// The knob's place.
    pub knob: Vec2,
    /// Which buttons are down, in [`TouchButton::ALL`] order.
    pub pressed: [bool; 4],
    /// The stick has been used (the rest ring goes).
    pub used: bool,
}

impl TouchState {
    /// Let go of every finger in `points` (a pause, the portrait panel, a
    /// lost focus): each is ignored until it lifts.
    pub fn release_all(&mut self, points: &[TouchPoint]) {
        for p in points {
            match self.fingers.iter_mut().find(|f| f.id == p.id) {
                Some(f) => f.role = Role::Dead,
                None => self.fingers.push(Finger { id: p.id, role: Role::Dead, at: p.pos, zone: false }),
            }
        }
        self.fingers.retain(|f| points.iter().any(|p| p.id == f.id));
        self.base = None;
        self.pressed = [false; 4];
    }

    /// Fingers being followed (dead ones too).
    pub fn fingers(&self) -> usize {
        self.fingers.len()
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

/// The stick's reading for a thumb `d` from the base (screen px, +y down):
/// centred within [`DEAD_ZONE`], else the nearest of eight directions, each
/// axis -1, 0 or 1 (+y up).
pub fn direction(d: Vec2) -> Vec2 {
    if d.length() < DEAD_ZONE {
        return Vec2::ZERO;
    }
    let step = std::f32::consts::FRAC_PI_4;
    let sector = ((-d.y).atan2(d.x) / step).round();
    let a = sector * step;
    Vec2::new(a.cos().round(), a.sin().round())
}

/// The touch mapping on plain data: `points` are every finger down now (and
/// any lifted this frame, at their last place).
///
/// A new finger is classed once, where it lands: on the pause button it
/// pauses (once); on the corner button it waits (the page takes a release
/// there) and becomes a button finger once it slides [`SLIDE`] off it; in
/// the stick zone, if no finger holds the stick, it is the stick; anywhere
/// else it presses whatever button is under it, every frame, so it can
/// slide between buttons. When the stick's finger lifts, a finger that
/// landed in the stick zone and is on no button takes the stick over. The
/// stick's base is where its finger landed (clamped in from the left edge)
/// and follows a finger dragged past [`STICK_R`]; the reading is 8-way
/// ([`direction`]).
pub fn touch_form(points: &[TouchPoint], layout: &TouchLayout, state: &mut TouchState) -> TouchOut {
    let mut out = TouchOut::default();
    state.fingers.retain(|f| points.iter().any(|p| p.id == f.id));
    if !state.fingers.iter().any(|f| f.role == Role::Stick) {
        state.base = None;
    }
    state.pressed = [false; 4];
    // The stick lifted: a finger in the zone, on no button, takes it.
    if state.base.is_none() {
        let free = state.fingers.iter_mut().find(|f| {
            f.role == Role::Buttons
                && f.zone
                && points.iter().any(|p| p.id == f.id && layout.button_at(p.pos).is_none())
        });
        if let Some(f) = free {
            let pos = points.iter().find(|p| p.id == f.id).map_or(f.at, |p| p.pos);
            f.role = Role::Stick;
            let base = layout.stick_base(pos);
            state.base = Some(base);
            state.grip = pos - base;
        }
    }
    for p in points {
        let i = match state.fingers.iter().position(|f| f.id == p.id) {
            Some(i) => i,
            None => {
                let zone = layout.in_stick_zone(p.pos);
                let role = if layout.on_pause(p.pos) {
                    out.pause = true;
                    Role::Pause
                } else if layout.on_corner(p.pos) {
                    Role::Corner
                } else if state.base.is_none() && zone {
                    let base = layout.stick_base(p.pos);
                    state.base = Some(base);
                    state.grip = p.pos - base;
                    state.used = true;
                    Role::Stick
                } else {
                    Role::Buttons
                };
                state.fingers.push(Finger { id: p.id, role, at: p.pos, zone });
                state.fingers.len() - 1
            }
        };
        let f = &mut state.fingers[i];
        if f.role == Role::Corner && !layout.on_corner(p.pos) && (p.pos - f.at).length() > SLIDE {
            f.role = Role::Buttons;
        }
        match f.role {
            Role::Stick => {
                let mut base = state.base.unwrap_or(p.pos);
                let mut d = p.pos - state.grip - base;
                if d.length() > STICK_R {
                    base += d - d.normalize() * STICK_R;
                    d = p.pos - state.grip - base;
                }
                state.base = Some(base);
                state.knob = base + d;
                out.stick = direction(d);
            }
            Role::Pause | Role::Corner | Role::Dead => {}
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

/// What [`touch_input`] keeps between frames.
#[derive(Default)]
pub struct TouchSeen {
    /// A pad stick was past the threshold.
    pad_pushed: bool,
    /// [`TouchEnv::release`] last seen.
    release: u32,
}

/// Every finger down now, and those lifted this frame (a tap that lands and
/// lifts within one frame is still seen, at its last place).
pub fn touch_points(touches: &Touches) -> Vec<TouchPoint> {
    touches
        .iter()
        .chain(touches.iter_just_released())
        .map(|t| TouchPoint { id: t.id(), pos: t.position() })
        .collect()
}

/// The last system of the [`PlayerInput`] chain: touch mode on a touch, off
/// on a key or a pad, and the fingers' input added while the ride runs.
#[allow(clippy::too_many_arguments)]
pub fn touch_input(
    touches: Res<Touches>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    pads: Query<&Gamepad>,
    window: Query<&Window, With<PrimaryWindow>>,
    env: Res<TouchEnv>,
    shown: Option<Res<TouchShown>>,
    time: Res<Time<Virtual>>,
    mut seen: Local<TouchSeen>,
    mut mode: ResMut<TouchMode>,
    mut state: ResMut<TouchState>,
    mut taps: ResMut<TouchTaps>,
    mut out: ResMut<PlayerInput>,
) {
    // A pad stick turns touch mode off when newly pushed, not while held
    // (else a touch would turn it on for one frame only).
    let pushed = pads.iter().any(|p| {
        p.left_stick().abs().max_element() > STICK_THRESHOLD || p.right_stick().abs().max_element() > STICK_THRESHOLD
    });
    let pad_edge = pads.iter().any(|p| p.get_just_pressed().next().is_some()) || (pushed && !seen.pad_pushed);
    seen.pad_pushed = pushed;
    if touches.any_just_pressed() {
        mode.set_if_neq(TouchMode { on: true });
    } else if keys.get_just_pressed().next().is_some() || pad_edge {
        mode.set_if_neq(TouchMode { on: false });
    }
    if std::mem::take(&mut taps.pause) {
        out.pause = true;
    }
    let points = touch_points(&touches);
    // The page lost the fingers (hidden, blurred): none of them counts.
    if env.release != seen.release {
        seen.release = env.release;
        state.release_all(&points);
    }
    // In the menu, or under the portrait panel, the fingers are the menu's;
    // any still down after it are ignored until they lift.
    if time.is_paused() || env.phone_portrait {
        if !points.is_empty() || state.fingers() > 0 {
            state.release_all(&points);
        }
        return;
    }
    let Ok(w) = window.single() else { return };
    let mut layout = TouchLayout::new(Vec2::new(w.width(), w.height()), env.safe);
    // The pause button takes a mouse click too (a coarse-primary computer).
    if mode.on
        && mouse.is_some_and(|m| m.just_pressed(MouseButton::Left))
        && w.cursor_position().is_some_and(|c| layout.on_pause(c))
    {
        out.pause = true;
    }
    if points.is_empty() && state.fingers() == 0 {
        return;
    }
    layout.corner = shown.and_then(|s| s.corner);
    let t = touch_form(&points, &layout, &mut state);
    merge_touch(&mut out, &t);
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
    mut hold: ResMut<PortraitHold>,
) {
    if pending.is_some() || warm.is_some_and(|w| !w.done) {
        return;
    }
    if env.phone_portrait {
        if !time.is_paused() {
            time.pause();
            hold.set_if_neq(PortraitHold(true));
        }
    } else if hold.0 {
        hold.set_if_neq(PortraitHold(false));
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
/// A part of button `.0`'s symbol, and how it carries its colour.
struct ButtonLabel(usize, crate::face_symbol::Stroke);
/// Button `.0`'s symbol's box (scaled with the layout).
#[derive(Component)]
struct ButtonSymbol;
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

use crate::guide::{CAP_FILL, LABEL, PANEL_EDGE, PANEL_FILL};

fn faded(c: Color, a: f32) -> Color {
    c.with_alpha(c.alpha() * a)
}

/// A resting button's fill and edge.
fn rest_fill() -> Color {
    PANEL_FILL.with_alpha(REST_FILL)
}
fn rest_edge() -> Color {
    PANEL_EDGE.with_alpha(REST_EDGE)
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
                circle(BUTTON),
                BackgroundColor(rest_fill()),
                BorderColor::all(rest_edge()),
                Pickable::IGNORE,
                ChildOf(root),
            ))
            .id();
        let shape = crate::face_symbol::Shape::of(b);
        let (symbol, parts) = crate::face_symbol::spawn(&mut c, n, shape, SYMBOL_PX, shape.colour());
        c.entity(symbol).insert(ButtonSymbol);
        for (e, stroke) in parts {
            c.entity(e).insert(ButtonLabel(i, stroke));
        }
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
    // The Fullscreen corner button. The page takes its release (its rect
    // is published, TouchShown), so nothing here listens for it.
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
            Pickable::IGNORE,
            Visibility::Hidden,
        ))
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
    // A phone on its side.
    c.spawn((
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
    ));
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

/// Put a node's centre at `centre`, `size` across (written only on a
/// difference).
fn place(n: &mut Node, centre: Vec2, size: f32) {
    let (l, t) = (Val::Px(centre.x - size / 2.0), Val::Px(centre.y - size / 2.0));
    if n.left != l {
        n.left = l;
    }
    if n.top != t {
        n.top = t;
    }
    if n.width != Val::Px(size) {
        n.width = Val::Px(size);
        n.height = Val::Px(size);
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
        Query<(&mut Node, &mut Visibility, &mut BackgroundColor, &mut BorderColor), (With<CornerButton>, Without<TouchRoot>, Without<PortraitPanel>)>,
        Query<(&mut Node, Has<CornerWord>, Option<&mut BorderColor>), Or<(With<CornerWord>, With<CornerIcon>)>>,
        Query<(&ButtonLabel, &mut BackgroundColor, &mut BorderColor)>,
    )>,
    mut symbols: Query<&mut UiTransform, With<ButtonSymbol>>,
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
    // The corner: a touch button at the resting buttons' opacity, or the
    // desktop's opaque pill.
    let corner_on = corner_shows(&env);
    let (fill, line, icon) = if mode.on { (rest_fill(), rest_edge(), LABEL) } else { (PANEL_FILL, PANEL_EDGE, LABEL) };
    for (mut n, mut v, mut bg, mut edge) in &mut nodes.p5() {
        v.set_if_neq(if corner_on { Visibility::Visible } else { Visibility::Hidden });
        bg.set_if_neq(BackgroundColor(fill));
        edge.set_if_neq(BorderColor::all(line));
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
    for (mut n, word, edge) in &mut nodes.p6() {
        let want = if word != mode.on { Display::Flex } else { Display::None };
        if n.display != want {
            n.display = want;
        }
        if let Some(mut e) = edge {
            e.set_if_neq(BorderColor::all(icon));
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
        place(&mut n, layout.cell_centre(tb.cell()), BUTTON * layout.scale);
        let (fill, line) = if state.pressed[b.0] { (faded(CAP_FILL, 0.9), CAP_FILL) } else { (rest_fill(), rest_edge()) };
        bg.set_if_neq(BackgroundColor(fill));
        edge.set_if_neq(BorderColor::all(line));
    }
    for (l, mut bg, mut edge) in &mut nodes.p7() {
        let shape = crate::face_symbol::Shape::of(TouchButton::ALL[l.0]);
        let c = if state.pressed[l.0] { shape.pressed_colour() } else { shape.colour() };
        match l.1 {
            crate::face_symbol::Stroke::Fill => {
                bg.set_if_neq(BackgroundColor(c));
            }
            crate::face_symbol::Stroke::Line => {
                edge.set_if_neq(BorderColor::all(c));
            }
        }
    }
    let scale = Vec2::splat(layout.scale);
    for mut t in &mut symbols {
        if t.scale != scale {
            t.scale = scale;
        }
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
    // The rest ring until the stick is first used.
    for (mut n, mut v) in &mut nodes.p4() {
        v.set_if_neq(vis(!state.used && !held));
        place(&mut n, layout.rest(), BASE);
    }
}

/// The Fullscreen corner button shows: the page has the Fullscreen API, is
/// not fullscreen, and no portrait panel covers it.
pub fn corner_shows(env: &TouchEnv) -> bool {
    env.fullscreen == Some(false) && !env.phone_portrait
}

/// After the layout: the corner button's rect and whether the portrait
/// panel shows, for the host ([`TouchShown`]).
#[allow(clippy::type_complexity)]
fn measure_shown(
    corner: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), With<CornerButton>>,
    panel: Query<&InheritedVisibility, With<PortraitPanel>>,
    mut shown: ResMut<TouchShown>,
) {
    let corner = corner.iter().find_map(|(n, at, vis)| {
        if !vis.get() || n.size.x <= 0.0 {
            return None;
        }
        let k = n.inverse_scale_factor;
        let (c, s) = (at.translation * k, n.size * k);
        Some(Rect::from_center_size(c, s))
    });
    let panel = panel.iter().any(|v| v.get());
    shown.set_if_neq(TouchShown { corner, panel });
}

/// The touch layer. Not built when the host hides it (the replay, the drift
/// guard: [`crate::dev_env::DevFlags::touch_hidden`]); then nothing of this
/// runs and no touch reaches [`PlayerInput`].
pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TouchEnv>()
            .init_resource::<FullscreenRequest>()
            .init_resource::<TouchTaps>()
            .init_resource::<PortraitHold>()
            .init_resource::<TouchShown>();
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
            .add_systems(Update, (portrait_pause, draw))
            .add_systems(
                PostUpdate,
                measure_shown
                    .after(bevy::ui::UiSystems::Layout)
                    .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::touch::{TouchInput, TouchPhase};

    fn layout() -> TouchLayout {
        TouchLayout::new(Vec2::new(844.0, 390.0), Insets { left: 44.0, right: 44.0, bottom: 21.0, top: 0.0 })
    }

    fn pt(id: u64, x: f32, y: f32) -> TouchPoint {
        TouchPoint { id, pos: Vec2::new(x, y) }
    }

    fn at(id: u64, p: Vec2) -> TouchPoint {
        TouchPoint { id, pos: p }
    }

    #[test]
    fn the_grid_sits_in_the_safe_corner() {
        let l = layout();
        assert!(!l.tablet());
        // 3 * 64 + 2 * 8 = 208, 16 px in from the right and 40 up from the
        // bottom of the safe area.
        assert_eq!(l.grid_origin(), Vec2::new(844.0 - 44.0 - 16.0 - 208.0, 390.0 - 21.0 - 40.0 - 208.0));
        let o = l.grid_origin();
        assert_eq!(l.cell_centre((1, 0)), o + Vec2::new(72.0 + 32.0, 32.0));
        for b in TouchButton::ALL {
            assert_eq!(l.button_at(l.cell_centre(b.cell())), Some(b), "{b:?}");
        }
        // The hollow centre presses nothing; a corner cell goes to a
        // neighbour (see the reach tests).
        assert_eq!(l.button_at(l.cell_centre((1, 1))), None);
        assert!(l.on_pause(l.pause_origin() + Vec2::splat(22.0)));
        assert!(!l.on_pause(Vec2::new(400.0, 200.0)));
    }

    #[test]
    fn a_press_a_little_outside_a_button_still_counts() {
        let l = layout();
        let off = 40.0; // 8 px past the drawn edge (32) and 4 past the cell
        for (b, d) in [
            (TouchButton::Floater, Vec2::new(0.0, -off)),
            (TouchButton::Jump, Vec2::new(0.0, off + 20.0)),
            (TouchButton::Carve, Vec2::new(-off - 20.0, 0.0)),
            (TouchButton::Grab, Vec2::new(off + 20.0, 0.0)),
        ] {
            assert_eq!(l.button_at(l.cell_centre(b.cell()) + d), Some(b), "{b:?}");
        }
        // Past the reach: nothing.
        let far = l.cell_centre(TouchButton::Floater.cell()) - Vec2::new(0.0, REACH * l.cell() + 1.0);
        assert_eq!(l.button_at(far), None);
        assert_eq!(l.button_at(Vec2::new(500.0, 100.0)), None);
    }

    #[test]
    fn corner_cells_go_to_the_nearer_neighbour_and_ties_are_stable() {
        let l = layout();
        // Top-left corner cell, nudged toward Carve and then toward Floater.
        let tl = l.cell_centre((0, 0));
        assert_eq!(l.button_at(tl + Vec2::new(-6.0, 6.0)), Some(TouchButton::Carve));
        assert_eq!(l.button_at(tl + Vec2::new(6.0, -6.0)), Some(TouchButton::Floater));
        let br = l.cell_centre((2, 2));
        assert_eq!(l.button_at(br + Vec2::new(6.0, -6.0)), Some(TouchButton::Grab));
        assert_eq!(l.button_at(br + Vec2::new(-6.0, 6.0)), Some(TouchButton::Jump));
        // Exactly between two: the same answer every time.
        let tie = (l.cell_centre((1, 0)) + l.cell_centre((0, 1))) / 2.0 + Vec2::new(-0.0, 0.0);
        let first = l.button_at(tie);
        assert!(first.is_some());
        for _ in 0..4 {
            assert_eq!(l.button_at(tie), first);
        }
    }

    #[test]
    fn the_reach_never_takes_pause_corner_stick_or_the_edge() {
        for (size, safe) in [
            (Vec2::new(844.0, 390.0), Insets { left: 44.0, right: 44.0, bottom: 21.0, top: 0.0 }),
            (Vec2::new(667.0, 375.0), Insets::default()),
            (Vec2::new(932.0, 430.0), Insets { left: 59.0, right: 59.0, bottom: 21.0, top: 0.0 }),
            (Vec2::new(1180.0, 820.0), Insets::default()),
            (Vec2::new(568.0, 320.0), Insets::default()),
        ] {
            let mut l = TouchLayout::new(size, safe);
            l.corner = Some(l.corner_rect());
            let step = 3.0;
            let mut y = -20.0;
            while y < size.y + 20.0 {
                let mut x = -20.0;
                while x < size.x + 20.0 {
                    let p = Vec2::new(x, y);
                    if l.button_at(p).is_some() {
                        let on_cell = TouchButton::ALL.into_iter().any(|b| {
                            let d = (p - l.cell_centre(b.cell())).abs();
                            d.x <= l.cell() / 2.0 && d.y <= l.cell() / 2.0
                        });
                        if !on_cell {
                            assert!(!l.on_pause(p) && !l.on_corner(p) && !l.in_stick_zone(p), "{size:?} {p:?}");
                            assert!(x >= 0.0 && y >= 0.0 && x <= size.x && y <= size.y, "{size:?} {p:?}");
                        }
                    }
                    x += step;
                }
                y += step;
            }
            // The corner button and the pause button win in the caller.
            let mut s = TouchState::default();
            assert_eq!(touch_form(&[at(1, l.corner_rect().center())], &l, &mut s), TouchOut::default());
            assert!(touch_form(&[at(2, l.pause_origin() + Vec2::splat(PAUSE / 2.0))], &l, &mut s).pause);
        }
    }

    #[test]
    fn the_smallest_phone_fits() {
        // 568x320 (an iPhone SE turned): the grid is below the pause button
        // and right of the stick zone.
        let l = TouchLayout::new(Vec2::new(568.0, 320.0), Insets::default());
        let o = l.grid_origin();
        assert!(o.y >= l.pause_origin().y + PAUSE + 6.0, "{o:?}");
        assert!(o.x > 568.0 * STICK_ZONE, "{o:?}");
        assert!(l.button_at(l.pause_origin() + Vec2::splat(PAUSE / 2.0)).is_none());
    }

    #[test]
    fn a_tablet_is_bigger_and_higher() {
        let l = TouchLayout::new(Vec2::new(1180.0, 820.0), Insets::default());
        let p = layout();
        assert!(l.tablet());
        assert_eq!(l.scale, TABLET_SCALE);
        assert_eq!(l.grid_origin().y, 820.0 - (GRID_BOTTOM + TABLET_RAISE) - 208.0 * TABLET_SCALE);
        for b in TouchButton::ALL {
            assert_eq!(l.button_at(l.cell_centre(b.cell())), Some(b), "{b:?}");
        }
        assert_eq!(l.cell(), CELL * TABLET_SCALE);
        assert!(!p.tablet() && TouchLayout::new(Vec2::new(1024.0, 699.0), Insets::default()).scale == 1.0);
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
        // Four buttons, one face button each: no chord, camera, rear-view or
        // spin.
        assert_eq!(TouchButton::ALL.len(), 4);
        for b in TouchButton::ALL {
            assert!(b.label().is_ascii());
            assert_eq!(b.bits().len(), 1, "{b:?}");
            for bit in b.bits() {
                assert!(*bit < 4, "{b:?} holds a non-face bit {bit}");
            }
        }
    }

    #[test]
    fn eight_sectors_past_a_radial_dead_zone() {
        assert_eq!(direction(Vec2::new(16.0, 0.0)), Vec2::ZERO);
        assert_eq!(direction(Vec2::new(12.0, -12.0)), Vec2::ZERO);
        assert_eq!(direction(Vec2::new(18.0, 0.0)), Vec2::new(1.0, 0.0));
        // Screen y is down: a thumb pushed up reads +y.
        assert_eq!(direction(Vec2::new(0.0, -30.0)), Vec2::new(0.0, 1.0));
        assert_eq!(direction(Vec2::new(-30.0, 30.0)), Vec2::new(-1.0, -1.0));
        // 21.8 degrees is right; 33.7 is up-right; 67.5 + 1 is up.
        assert_eq!(direction(Vec2::new(30.0, -12.0)), Vec2::new(1.0, 0.0));
        assert_eq!(direction(Vec2::new(30.0, -20.0)), Vec2::new(1.0, 1.0));
        let a = 68.5f32.to_radians();
        assert_eq!(direction(Vec2::new(a.cos(), -a.sin()) * 40.0), Vec2::new(0.0, 1.0));
        // Every reading is -1, 0 or 1 on each axis.
        for deg in 0..360 {
            let r = (deg as f32).to_radians();
            let v = direction(Vec2::new(r.cos(), r.sin()) * 30.0);
            assert!(v.x.abs() <= 1.0 && v.y.abs() <= 1.0 && v != Vec2::ZERO);
            assert_eq!(v, v.round());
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
        assert!(s.used);
        // Inside the dead zone: still centred.
        let o = touch_form(&[pt(1, 212.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::ZERO);
        // Right and up (screen y down): +x, +y.
        let o = touch_form(&[pt(1, 240.0, 210.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 1.0));
        // Dragged far left: the base follows, the stick is full left.
        let o = touch_form(&[pt(1, 64.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick.x, -1.0);
        let b = s.base.unwrap();
        assert!(((Vec2::new(64.0, 250.0) - b).length() - STICK_R).abs() < 1e-3, "{b:?}");
        // Let go: nothing, and the base goes.
        let o = touch_form(&[], &l, &mut s);
        assert_eq!(o, TouchOut::default());
        assert!(s.base.is_none() && s.used);
    }

    #[test]
    fn the_edge_strip_takes_the_stick_with_its_base_clamped_in() {
        let l = layout();
        let mut s = TouchState::default();
        // Landing 10 px from the screen's edge (inside the 44 px notch side).
        let o = touch_form(&[pt(1, 10.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::ZERO, "a thumb that lands is centred");
        assert_eq!(s.base, Some(Vec2::new(44.0 + ZONE_IN, 250.0)));
        let o = touch_form(&[pt(1, 32.0, 250.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 0.0));
        // The knob is drawn off the clamped base by the thumb's travel.
        assert_eq!(s.knob, Vec2::new(44.0 + ZONE_IN + 22.0, 250.0));
    }

    #[test]
    fn the_rest_ring_stays_until_the_stick_is_used() {
        let l = layout();
        let mut s = TouchState::default();
        let jump = l.cell_centre(TouchButton::Jump.cell());
        touch_form(&[at(1, jump)], &l, &mut s);
        touch_form(&[], &l, &mut s);
        assert!(!s.used, "a button press keeps the ring");
        touch_form(&[pt(2, 200.0, 250.0)], &l, &mut s);
        assert!(s.used);
    }

    #[test]
    fn buttons_hold_while_touched_and_slide() {
        let l = layout();
        let mut s = TouchState::default();
        let jump = l.cell_centre(TouchButton::Jump.cell());
        let grab = l.cell_centre(TouchButton::Grab.cell());
        let o = touch_form(&[at(7, jump)], &l, &mut s);
        assert!(o.held[1] && o.held.iter().filter(|h| **h).count() == 1);
        // The same finger slides onto Grab.
        let o = touch_form(&[at(7, grab)], &l, &mut s);
        assert!(o.held[2] && !o.held[1]);
        // Up into the corner cell where the chord chip was: the nearer
        // neighbour (Grab, nudged down) takes it; far off, nothing.
        let o = touch_form(&[at(7, l.cell_centre((2, 0)) + Vec2::new(0.0, 8.0))], &l, &mut s);
        assert!(o.held[2] && !o.held[1]);
        let o = touch_form(&[at(7, Vec2::new(500.0, 100.0))], &l, &mut s);
        assert!(o.held.iter().all(|h| !h));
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
        let o = touch_form(&[pt(1, 260.0, 250.0), at(2, jump)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 0.0));
        assert!(o.held[1]);
        // A second finger in the stick zone, while the stick is held, is a
        // button finger (on no button).
        let o = touch_form(&[pt(1, 260.0, 250.0), at(2, jump), pt(3, 150.0, 300.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(1.0, 0.0));
        assert_eq!(o.held.iter().filter(|h| **h).count(), 1);
        // The first lifts: the second takes the stick over where it is.
        let o = touch_form(&[at(2, jump), pt(3, 150.0, 300.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::ZERO);
        assert_eq!(s.base, Some(Vec2::new(150.0, 300.0)));
        let o = touch_form(&[at(2, jump), pt(3, 150.0, 260.0)], &l, &mut s);
        assert_eq!(o.stick, Vec2::new(0.0, 1.0));
        assert!(o.held[1]);
    }

    #[test]
    fn the_corner_button_is_clear_of_the_cluster() {
        for size in [Vec2::new(844.0, 390.0), Vec2::new(568.0, 320.0), Vec2::new(1180.0, 820.0)] {
            let mut l = TouchLayout::new(size, Insets::default());
            l.corner = Some(l.corner_rect());
            let o = l.corner_origin();
            let corners = [o, o + Vec2::new(PAUSE, 0.0), o + Vec2::new(0.0, PAUSE), o + Vec2::splat(PAUSE)];
            for b in TouchButton::ALL {
                let c = l.cell_centre(b.cell());
                for p in corners {
                    let d = (p - c).abs();
                    assert!(d.x > l.cell() / 2.0 + 4.0 || d.y > l.cell() / 2.0 + 4.0, "{b:?} near the corner at {size:?}");
                }
                assert!(l.button_at(p_mid(&l)).is_none());
            }
        }
        // A finger on it presses nothing (the page takes its release).
        let mut l = layout();
        l.corner = Some(l.corner_rect());
        let mut s = TouchState::default();
        let p = p_mid(&l);
        assert_eq!(touch_form(&[at(9, p)], &l, &mut s), TouchOut::default());
        // A little wobble on it: still nothing.
        assert_eq!(touch_form(&[at(9, p + Vec2::new(-6.0, 0.0))], &l, &mut s), TouchOut::default());
        // Slid off onto Jump: Jump.
        let jump = l.cell_centre(TouchButton::Jump.cell());
        assert!(touch_form(&[at(9, jump)], &l, &mut s).held[1]);
    }

    fn p_mid(l: &TouchLayout) -> Vec2 {
        l.corner_origin() + Vec2::splat(PAUSE / 2.0)
    }

    #[test]
    fn the_corner_is_the_real_rect_not_a_guess() {
        // A desktop pill (112x32) on a touchscreen laptop: its left third
        // is the corner, not Jump.
        let mut l = TouchLayout::new(Vec2::new(1280.0, 720.0), Insets::default());
        let pill = Rect::new(1280.0 - 12.0 - 112.0, 720.0 - 12.0 - 32.0, 1280.0 - 12.0, 720.0 - 12.0);
        l.corner = Some(pill);
        let mut s = TouchState::default();
        let left = Vec2::new(pill.min.x + 8.0, pill.min.y + 4.0);
        assert_eq!(touch_form(&[at(1, left)], &l, &mut s), TouchOut::default());
        // The pill then shrinks to the touch size (touch mode came on): the
        // finger that did not move stays the corner's.
        l.corner = Some(l.corner_rect());
        assert_eq!(touch_form(&[at(1, left)], &l, &mut s), TouchOut::default());
    }

    #[test]
    fn the_corner_shows_only_with_the_api_and_windowed() {
        let mut env = TouchEnv::default();
        assert!(!corner_shows(&env), "no Fullscreen API (iPhone Safari, native)");
        env.fullscreen = Some(false);
        assert!(corner_shows(&env));
        env.fullscreen = Some(true);
        assert!(!corner_shows(&env), "fullscreen: hidden");
        env.fullscreen = Some(false);
        env.phone_portrait = true;
        assert!(!corner_shows(&env));
    }

    #[test]
    fn the_pause_button_is_an_edge() {
        let l = layout();
        let mut s = TouchState::default();
        let p = l.pause_origin() + Vec2::splat(20.0);
        assert!(touch_form(&[at(4, p)], &l, &mut s).pause);
        assert!(!touch_form(&[at(4, p)], &l, &mut s).pause);
        assert!(touch_form(&[at(5, p)], &l, &mut s).pause);
    }

    #[test]
    fn released_fingers_are_ignored_until_they_lift() {
        let l = layout();
        let mut s = TouchState::default();
        let jump = l.cell_centre(TouchButton::Jump.cell());
        touch_form(&[pt(1, 200.0, 250.0)], &l, &mut s);
        assert!(touch_form(&[pt(1, 260.0, 250.0), at(2, jump)], &l, &mut s).held[1]);
        s.release_all(&[pt(1, 260.0, 250.0), at(2, jump)]);
        // Still down: they press nothing and the stick is free.
        let o = touch_form(&[pt(1, 260.0, 250.0), at(2, jump)], &l, &mut s);
        assert_eq!(o, TouchOut::default());
        assert!(s.base.is_none());
        // Lifted and down again: they count.
        touch_form(&[], &l, &mut s);
        assert!(touch_form(&[at(2, jump)], &l, &mut s).held[1]);
    }

    #[test]
    fn a_cancelled_finger_lets_go() {
        // A cancelled touch leaves Touches (and is not among the released):
        // the next frame's points lack it.
        let l = layout();
        let mut s = TouchState::default();
        let jump = l.cell_centre(TouchButton::Jump.cell());
        assert!(touch_form(&[at(3, jump)], &l, &mut s).held[1]);
        assert_eq!(touch_form(&[], &l, &mut s), TouchOut::default());
        assert_eq!(s.fingers(), 0);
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
    fn hint_controls_and_panel_text_is_ascii() {
        let words = CONTROLS.iter().flat_map(|l| l.iter()).filter_map(|s| match s {
            Say::Text(t) => Some(*t),
            Say::Button(_) => None,
        });
        for s in [HINT_PADDLE, HINT_STAND, TURN, TURN_SUB].into_iter().chain(words) {
            assert!(s.is_ascii(), "{s}");
            // The symbols are drawn, never written.
            assert!(!s.contains("FLOAT") && !s.contains("F+G"), "{s}");
        }
        // Every button is explained by its symbol at the start of a line,
        // and the two-finger floater-grab names circle and triangle.
        for b in TouchButton::ALL {
            assert!(CONTROLS.iter().any(|l| l.first() == Some(&Say::Button(b))), "{b:?}");
        }
        assert!(CONTROLS.iter().any(|l| {
            l.contains(&Say::Button(TouchButton::Grab)) && l.contains(&Say::Button(TouchButton::Floater))
        }));
        assert_eq!(HINT_STAND_BUTTON, TouchButton::Floater);
    }

    #[test]
    fn floater_and_grab_take_two_fingers() {
        let l = layout();
        let mut s = TouchState::default();
        let grab = l.cell_centre(TouchButton::Grab.cell());
        let floater = l.cell_centre(TouchButton::Floater.cell());
        let o = touch_form(&[at(1, grab)], &l, &mut s);
        assert!(o.held[2] && !o.held[0]);
        // Circle held, triangle pressed: both bits in one frame.
        let o = touch_form(&[at(1, grab), at(2, floater)], &l, &mut s);
        assert!(o.held[0] && o.held[2]);
        assert_eq!(s.pressed, [true, false, true, false]);
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<TouchInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Touches>()
            .init_resource::<PlayerInput>()
            .init_resource::<TouchEnv>()
            .init_resource::<TouchMode>()
            .init_resource::<TouchState>()
            .init_resource::<TouchTaps>()
            .add_systems(
                PreUpdate,
                (bevy::input::touch::touch_screen_input_system, crate::input::keyboard_input, touch_input).chain(),
            );
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app
    }

    fn finger(app: &mut App, id: u64, phase: TouchPhase, p: Vec2) {
        let window = app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(app.world()).unwrap();
        app.world_mut().write_message(TouchInput { phase, position: p, window, force: None, id });
    }

    fn jump_at(app: &mut App) -> Vec2 {
        let w = app.world_mut().query::<&Window>().single(app.world()).unwrap().clone();
        TouchLayout::new(Vec2::new(w.width(), w.height()), Insets::default()).cell_centre(TouchButton::Jump.cell())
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

    #[test]
    fn a_tap_within_one_frame_is_seen() {
        let mut app = app();
        let jump = jump_at(&mut app);
        finger(&mut app, 1, TouchPhase::Started, jump);
        finger(&mut app, 1, TouchPhase::Ended, jump);
        app.update();
        assert!(app.world().resource::<PlayerInput>().held[1], "the tap pressed Jump for its frame");
        assert!(app.world().resource::<TouchMode>().on);
        app.update();
        assert!(!app.world().resource::<PlayerInput>().held[1]);
    }

    #[test]
    fn the_page_losing_focus_lets_go() {
        let mut app = app();
        let jump = jump_at(&mut app);
        finger(&mut app, 1, TouchPhase::Started, jump);
        app.update();
        assert!(app.world().resource::<PlayerInput>().held[1]);
        // No end ever comes; the page says it lost the fingers.
        app.world_mut().resource_mut::<TouchEnv>().release += 1;
        app.update();
        assert!(!app.world().resource::<PlayerInput>().held[1]);
        app.update();
        assert!(!app.world().resource::<PlayerInput>().held[1]);
        // A cancel (CDP touchCancel) lets go the same way.
        finger(&mut app, 2, TouchPhase::Started, jump);
        app.update();
        assert!(app.world().resource::<PlayerInput>().held[1]);
        finger(&mut app, 2, TouchPhase::Canceled, jump);
        app.update();
        assert!(!app.world().resource::<PlayerInput>().held[1]);
    }
}
