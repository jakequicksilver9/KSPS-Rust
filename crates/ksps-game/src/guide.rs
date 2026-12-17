//! The controls guide: a bottom-left pill that opens to a card of keycaps, one
//! row per binding of [`crate::bindings::BINDINGS`] (grouped Ride, Camera,
//! Game), and a hint pill on the first ride frames. Nothing here lists a key;
//! the rows are made from the table. The node tree is built once; a frame
//! only toggles visibility, and fades the hint over its last 0.4 s.
use crate::bindings::{Action, BINDINGS, Binding, PadPart, binding, key_name, pad_parts, shown_keys};
use crate::input::PlayerInput;
use bevy::prelude::*;
use bevy::text::{FontSize, LetterSpacing, LineHeight};

/// The hint's words between its keycaps. The guide's text is ASCII: the font
/// it is drawn in (Bevy's default) has no glyph for a middle dot or a dash,
/// which drew as empty boxes.
pub const HINT_PAUSE: &str = "Pause";
pub const HINT_SWITCH: &str = "switch beach from the pause menu";
pub const HINT_GUIDE: &str = "Controls";
/// How long the hint stays, in seconds, unless the player pauses first.
pub const HINT_SECS: f32 = 6.0;
/// The hint fades out over its last this-many seconds.
pub const HINT_FADE_SECS: f32 = 0.4;
/// In touch mode the hint sits this far from the top (the buttons own the
/// bottom corners).
pub const HINT_TOUCH_TOP: f32 = 12.0;
/// The collapsed pill's word (next to the H keycap).
pub const COLLAPSED: &str = "Controls";

/// The card's groups, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Ride,
    Camera,
    Game,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Ride, Group::Camera, Group::Game];
    pub fn heading(self) -> &'static str {
        match self {
            Group::Ride => "RIDE",
            Group::Camera => "CAMERA",
            Group::Game => "GAME",
        }
    }
}

/// The group a row is listed under.
pub fn group_of(a: Action) -> Group {
    match a {
        Action::Stick
        | Action::Floater
        | Action::Jump
        | Action::GrabTurns
        | Action::Carve
        | Action::SpinLeft
        | Action::SpinRight => Group::Ride,
        Action::CameraMode | Action::RearView => Group::Camera,
        Action::Pause | Action::Guide | Action::Menu => Group::Game,
    }
}

/// The rows of a group, in table order.
pub fn group_rows(g: Group) -> Vec<&'static Binding> {
    BINDINGS.iter().filter(|b| group_of(b.action) == g).collect()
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

    /// How opaque the hint is: 1, then down to 0 over its last
    /// [`HINT_FADE_SECS`].
    pub fn alpha(&self) -> f32 {
        if self.done || !self.started {
            return 0.0;
        }
        ((HINT_SECS - self.shown) / HINT_FADE_SECS).clamp(0.0, 1.0)
    }
}

#[derive(Resource)]
pub struct GuideState {
    pub expanded: bool,
    pub pad_seen: bool,
    pub hint: Hint,
    /// The alpha last written to the hint's nodes.
    faded: f32,
}

impl Default for GuideState {
    fn default() -> Self {
        GuideState { expanded: false, pad_seen: false, hint: Hint::default(), faded: 1.0 }
    }
}

/// Everything the guide draws: hidden while the pause menu is open.
#[derive(Component)]
struct GuideRoot;
/// The card (the expanded guide).
#[derive(Component)]
struct GuideCard;
/// The hint's container.
#[derive(Component)]
struct HintRoot;
/// A node of the pad column: shown once a pad has been seen.
#[derive(Component)]
struct PadCell;
/// The collapsed pill: not in touch mode.
#[derive(Component)]
struct GuidePill;
/// The hint's keyboard bar, and its touch-mode bar.
#[derive(Component)]
struct KeyHintBar;
#[derive(Component)]
struct TouchHintBar;
/// The colours a hint node has at full opacity, for the fade.
#[derive(Component)]
struct Fade {
    bg: Option<Color>,
    text: Option<Color>,
    border: Option<Color>,
}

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

pub(crate) const PANEL_FILL: Color = Color::srgba(0.04, 0.08, 0.12, 0.72);
pub(crate) const PANEL_EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.15);
pub(crate) const CAP_FILL: Color = Color::srgba(0.94, 0.96, 0.97, 0.95);
pub(crate) const CAP_EDGE: Color = Color::srgba(0.50, 0.56, 0.61, 0.95);
pub(crate) const CAP_TEXT: Color = Color::srgb(0.082, 0.129, 0.169);
pub(crate) const LABEL: Color = Color::srgba(1.0, 1.0, 1.0, 0.88);
pub(crate) const DIM: Color = Color::srgba(1.0, 1.0, 1.0, 0.55);
pub(crate) const PILL_FILL: Color = Color::srgba(0.17, 0.22, 0.28, 1.0);
pub(crate) const PILL_TEXT: Color = Color::srgb(0.88, 0.92, 0.95);
pub(crate) const RULE: Color = Color::srgba(1.0, 1.0, 1.0, 0.22);

/// The conventional colours of the face buttons.
pub fn face_colour(letter: char) -> Color {
    match letter {
        'A' => Color::srgb_u8(0x3f, 0xae, 0x49),
        'B' => Color::srgb_u8(0xd9, 0x43, 0x3b),
        'X' => Color::srgb_u8(0x3b, 0x7b, 0xd9),
        _ => Color::srgb_u8(0xe3, 0xb2, 0x1f),
    }
}

fn font(px: f32) -> TextFont {
    TextFont { font_size: FontSize::Px(px), ..default() }
}

fn panel_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        border: UiRect::all(Val::Px(1.0)),
        ..default()
    }
}

/// Text, faded with the hint if `hint`.
fn text(c: &mut Commands, parent: Entity, s: &str, px: f32, colour: Color, hint: bool) -> Entity {
    let mut e = c.spawn((Text::new(s), font(px), TextColor(colour), ChildOf(parent)));
    if hint {
        e.insert(Fade { bg: None, text: Some(colour), border: None });
    }
    e.id()
}

/// A keycap: near-white, dark text, a darker bottom edge for depth.
fn keycap(c: &mut Commands, parent: Entity, label: &str, hint: bool) -> Entity {
    let cap = c
        .spawn((
            Node {
                min_width: Val::Px(26.0),
                height: Val::Px(24.0),
                padding: UiRect::horizontal(Val::Px(7.0)),
                border: UiRect::bottom(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(CAP_FILL),
            BorderColor::all(CAP_EDGE),
            ChildOf(parent),
        ))
        .id();
    if hint {
        c.entity(cap).insert(Fade { bg: Some(CAP_FILL), text: None, border: Some(CAP_EDGE) });
    }
    let t = text(c, cap, label, 14.0, CAP_TEXT, hint);
    c.entity(t).insert((LineHeight::Px(16.0), Node { margin: UiRect::top(Val::Px(2.0)), ..default() }));
    cap
}

/// A face-button badge: a round 24 px disc with its letter.
fn badge(c: &mut Commands, parent: Entity, letter: char) {
    let b = c
        .spawn((
            Node {
                width: Val::Px(24.0),
                height: Val::Px(24.0),
                border_radius: BorderRadius::MAX,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(face_colour(letter)),
            ChildOf(parent),
        ))
        .id();
    text(c, b, &letter.to_string(), 14.0, Color::WHITE, false);
}

/// A dark pill: LB, Start, the stick.
fn pill(c: &mut Commands, parent: Entity, label: &str) {
    let p = c
        .spawn((
            Node {
                height: Val::Px(22.0),
                padding: UiRect::horizontal(Val::Px(8.0)),
                border_radius: BorderRadius::MAX,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(PILL_FILL),
            ChildOf(parent),
        ))
        .id();
    text(c, p, label, 12.0, PILL_TEXT, false);
}

fn row_node() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(4.0),
        ..default()
    }
}

/// A thin vertical rule between the hint's parts.
/// A touch button's symbol in a hint (it fades with the hint).
fn touch_symbol(c: &mut Commands, parent: Entity, b: crate::touch::TouchButton, side: f32) {
    use crate::face_symbol::{Shape, Stroke, spawn};
    let shape = Shape::of(b);
    let colour = shape.colour();
    for (e, stroke) in spawn(c, parent, shape, side, colour).1 {
        c.entity(e).insert(match stroke {
            Stroke::Fill => Fade { bg: Some(colour), text: None, border: None },
            Stroke::Line => Fade { bg: None, text: None, border: Some(colour) },
        });
    }
}

fn rule(c: &mut Commands, parent: Entity) {
    c.spawn((
        Node {
            width: Val::Px(1.0),
            height: Val::Px(20.0),
            margin: UiRect::horizontal(Val::Px(14.0)),
            ..default()
        },
        BackgroundColor(RULE),
        Fade { bg: Some(RULE), text: None, border: None },
        ChildOf(parent),
    ));
}

fn toggle(_: On<PointerClick>, mut state: ResMut<GuideState>) {
    state.expanded = !state.expanded;
}

fn spawn(mut c: Commands) {
    let root = c
        .spawn((
            GuideRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();

    // The collapsed pill, 12 px from the corner: [H] Controls.
    let pill_root = c
        .spawn((
            GuidePill,
            Node {
                left: Val::Px(12.0),
                bottom: Val::Px(12.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..panel_node()
            },
            BackgroundColor(PANEL_FILL),
            BorderColor::all(PANEL_EDGE),
            ChildOf(root),
        ))
        .observe(toggle)
        .id();
    keycap(&mut c, pill_root, "H", false);
    text(&mut c, pill_root, COLLAPSED, 15.0, LABEL, false);

    // The card, above the pill.
    let card = c
        .spawn((
            GuideCard,
            Node {
                left: Val::Px(12.0),
                bottom: Val::Px(12.0 + 36.0 + 8.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                row_gap: Val::Px(2.0),
                ..panel_node()
            },
            BackgroundColor(PANEL_FILL),
            BorderColor::all(PANEL_EDGE),
            Visibility::Hidden,
            ChildOf(root),
        ))
        .id();
    let header = c
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(24.0),
                margin: UiRect::bottom(Val::Px(4.0)),
                ..default()
            },
            ChildOf(card),
        ))
        .observe(toggle)
        .id();
    let title = c
        .spawn((
            Text::new("CONTROLS"),
            font(13.0),
            LetterSpacing::Px(2.0),
            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.7)),
            ChildOf(header),
        ))
        .id();
    let _ = title;
    let close = c.spawn((row_node(), ChildOf(header))).id();
    keycap(&mut c, close, "H", false);
    text(&mut c, close, "close", 13.0, DIM, false);
    // The pad column sits behind the keys once a pad has been seen.
    for g in Group::ALL {
        c.spawn((
            Text::new(g.heading()),
            font(11.0),
            LetterSpacing::Px(1.5),
            TextColor(DIM),
            Node { margin: UiRect::top(Val::Px(8.0)), ..default() },
            ChildOf(card),
        ));
        for b in group_rows(g) {
            let row = c
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        height: Val::Px(28.0),
                        column_gap: Val::Px(14.0),
                        ..default()
                    },
                    ChildOf(card),
                ))
                .id();
            let label = c
                .spawn((Node { width: Val::Px(172.0), flex_shrink: 0.0, ..default() }, ChildOf(row)))
                .id();
            text(&mut c, label, b.label, 15.0, LABEL, false);
            let keys = c
                .spawn((
                    Node {
                        width: Val::Px(122.0),
                        flex_shrink: 0.0,
                        justify_content: JustifyContent::FlexEnd,
                        ..row_node()
                    },
                    ChildOf(row),
                ))
                .id();
            for k in shown_keys(b) {
                keycap(&mut c, keys, &key_name(k), false);
            }
            let pad = c
                .spawn((
                    PadCell,
                    Node { width: Val::Px(84.0), flex_shrink: 0.0, justify_content: JustifyContent::FlexStart, display: Display::None, ..row_node() },
                    ChildOf(row),
                ))
                .id();
            for part in pad_parts(b) {
                match part {
                    PadPart::Face(l) => badge(&mut c, pad, l),
                    PadPart::Pill(s) => pill(&mut c, pad, s),
                }
            }
        }
    }

    // The hint: bottom centre, 24 px up.
    let hint = c
        .spawn((
            HintRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(24.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            Visibility::Hidden,
            ChildOf(root),
        ))
        .id();
    let bar_node = || Node {
        padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(12.0)),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        ..default()
    };
    // In touch mode: "Hold up to paddle | <triangle> to stand".
    let touch_bar = c
        .spawn((
            TouchHintBar,
            Node { display: Display::None, ..bar_node() },
            BackgroundColor(PANEL_FILL),
            BorderColor::all(PANEL_EDGE),
            Fade { bg: Some(PANEL_FILL), text: None, border: Some(PANEL_EDGE) },
            Pickable::IGNORE,
            ChildOf(hint),
        ))
        .id();
    text(&mut c, touch_bar, crate::touch::HINT_PADDLE, 16.0, LABEL, true);
    rule(&mut c, touch_bar);
    touch_symbol(&mut c, touch_bar, crate::touch::HINT_STAND_BUTTON, 16.0);
    text(&mut c, touch_bar, crate::touch::HINT_STAND, 16.0, LABEL, true);
    let bar = c
        .spawn((
            KeyHintBar,
            Node {
                padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(12.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(PANEL_FILL),
            BorderColor::all(PANEL_EDGE),
            Fade { bg: Some(PANEL_FILL), text: None, border: Some(PANEL_EDGE) },
            Pickable::IGNORE,
            ChildOf(hint),
        ))
        .id();
    keycap(&mut c, bar, "Esc", true);
    text(&mut c, bar, HINT_PAUSE, 16.0, LABEL, true);
    rule(&mut c, bar);
    text(&mut c, bar, HINT_SWITCH, 16.0, LABEL, true);
    rule(&mut c, bar);
    keycap(&mut c, bar, "H", true);
    text(&mut c, bar, HINT_GUIDE, 16.0, LABEL, true);
}

/// The guide hides while the pause menu is open (the beach list takes the
/// same corner).
pub fn panel_visibility(paused: bool) -> Visibility {
    if paused { Visibility::Hidden } else { Visibility::Visible }
}

fn shown(on: bool) -> Visibility {
    if on { Visibility::Inherited } else { Visibility::Hidden }
}

#[allow(clippy::type_complexity)]
fn update(
    input: Res<PlayerInput>,
    real: Res<Time<Real>>,
    live: Option<Res<crate::ride::Live>>,
    pads: Query<&Gamepad>,
    mut state: ResMut<GuideState>,
    mut root: Query<&mut Visibility, (With<GuideRoot>, Without<GuideCard>, Without<HintRoot>)>,
    mut card: Query<&mut Visibility, (With<GuideCard>, Without<GuideRoot>, Without<HintRoot>)>,
    mut hint: Query<&mut Visibility, (With<HintRoot>, Without<GuideRoot>, Without<GuideCard>)>,
    mut pad_cells: Query<&mut Node, With<PadCell>>,
    mut modal: Query<(&mut Node, Has<TouchHintBar>), (Or<(With<GuidePill>, With<KeyHintBar>, With<TouchHintBar>)>, Without<PadCell>)>,
    mut hint_node: Query<&mut Node, (With<HintRoot>, Without<PadCell>, Without<GuidePill>, Without<KeyHintBar>, Without<TouchHintBar>)>,
    touch: Option<Res<crate::touch::TouchMode>>,
    env: Option<Res<crate::touch::TouchEnv>>,
    mut fades: Query<(&Fade, Option<&mut BackgroundColor>, Option<&mut TextColor>, Option<&mut BorderColor>)>,
    virtual_time: Res<Time<Virtual>>,
) {
    // Written only on a change: an unchanged write still marks it changed
    // and sets visibility propagation going every frame.
    let root_vis = panel_visibility(virtual_time.is_paused());
    for mut v in &mut root {
        v.set_if_neq(root_vis);
    }
    if input.guide {
        state.expanded = !state.expanded;
    }
    if !pads.is_empty() {
        state.pad_seen = true;
    }
    // In touch mode the buttons carry their names: no pill, no card, and
    // the hint's touch words.
    let touch = touch.is_some_and(|t| t.on);
    for (mut n, touch_part) in &mut modal {
        let want = if touch_part == touch { Display::Flex } else { Display::None };
        if n.display != want {
            n.display = want;
        }
    }
    for mut v in &mut card {
        v.set_if_neq(shown(state.expanded && !touch));
    }
    // In touch mode the hint goes to the top (inside the safe area), clear
    // of the thumbs' corners.
    let safe_top = env.map_or(0.0, |e| e.safe.top);
    let (top, bottom) = if touch { (Val::Px(HINT_TOUCH_TOP + safe_top), Val::Auto) } else { (Val::Auto, Val::Px(24.0)) };
    for mut n in &mut hint_node {
        if n.top != top || n.bottom != bottom {
            n.top = top;
            n.bottom = bottom;
        }
    }
    let want = if state.pad_seen { Display::Flex } else { Display::None };
    for mut n in &mut pad_cells {
        if n.display != want {
            n.display = want;
        }
    }
    let riding = live.is_some_and(|l| l.ticks > 0);
    let shows = state.hint.step(real.delta_secs(), riding, input.pause);
    for mut v in &mut hint {
        v.set_if_neq(shown(shows));
    }
    let alpha = if shows { state.hint.alpha() } else { 1.0 };
    if alpha != state.faded {
        state.faded = alpha;
        for (f, bg, tc, bc) in &mut fades {
            if let (Some(c), Some(mut b)) = (f.bg, bg) {
                b.0 = c.with_alpha(c.alpha() * alpha);
            }
            if let (Some(c), Some(mut t)) = (f.text, tc) {
                t.0 = c.with_alpha(c.alpha() * alpha);
            }
            if let (Some(c), Some(mut b)) = (f.border, bc) {
                *b = BorderColor::all(c.with_alpha(c.alpha() * alpha));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::{BINDINGS, pad_text};

    #[test]
    fn every_binding_is_in_exactly_one_group_row() {
        let mut seen = Vec::new();
        for g in Group::ALL {
            for b in group_rows(g) {
                seen.push(b.action);
            }
        }
        assert_eq!(seen.len(), BINDINGS.len());
        for b in BINDINGS {
            assert_eq!(seen.iter().filter(|&&a| a == b.action).count(), 1, "{:?}", b.action);
        }
        // The brief's groups.
        assert_eq!(group_rows(Group::Ride).len(), 7);
        assert_eq!(group_rows(Group::Camera).len(), 2);
        assert!(group_rows(Group::Game).iter().any(|b| b.action == Action::Guide));
    }

    #[test]
    fn the_card_shows_the_main_keys_only() {
        let jump = shown_keys(binding(Action::Jump));
        let names: Vec<String> = jump.iter().map(|&k| key_name(k)).collect();
        assert_eq!(names, ["Space", "Down"]);
        for g in Group::ALL {
            for b in group_rows(g) {
                for k in shown_keys(b) {
                    let n = key_name(k);
                    assert!(!n.starts_with("KP") && n != "Enter" && n != "Del" && n != "PgDn", "{n}");
                }
            }
        }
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
    fn hint_fades_over_its_last_four_tenths() {
        let mut h = Hint::default();
        assert_eq!(h.alpha(), 0.0);
        assert!(h.step(0.0, true, false));
        assert_eq!(h.alpha(), 1.0);
        assert!(h.step(5.5, true, false));
        assert_eq!(h.alpha(), 1.0);
        assert!(h.step(0.3, true, false));
        assert!((h.alpha() - 0.5).abs() < 1e-4, "{}", h.alpha());
        assert!(!h.step(0.3, true, false));
        assert_eq!(h.alpha(), 0.0);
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

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GuideState>()
            .init_resource::<PlayerInput>()
            .add_systems(Update, update);
        app
    }

    #[test]
    fn guide_hides_while_the_pause_menu_is_open() {
        let mut app = app();
        let root = app.world_mut().spawn((GuideRoot, Visibility::Visible)).id();
        app.world_mut().spawn((HintRoot, Visibility::Hidden));
        app.update();
        assert_eq!(*app.world().get::<Visibility>(root).unwrap(), Visibility::Visible);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        assert_eq!(*app.world().get::<Visibility>(root).unwrap(), Visibility::Hidden);
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.update();
        assert_eq!(*app.world().get::<Visibility>(root).unwrap(), Visibility::Visible);
    }

    #[test]
    fn the_card_follows_the_state_and_the_pad_column_waits_for_a_pad() {
        let mut app = app();
        let card = app.world_mut().spawn((GuideCard, Visibility::Hidden)).id();
        let cell = app.world_mut().spawn((PadCell, Node { display: Display::None, ..default() })).id();
        app.update();
        assert_eq!(*app.world().get::<Visibility>(card).unwrap(), Visibility::Hidden);
        assert_eq!(app.world().get::<Node>(cell).unwrap().display, Display::None);
        app.world_mut().resource_mut::<GuideState>().expanded = true;
        app.world_mut().spawn(Gamepad::default());
        app.update();
        assert_eq!(*app.world().get::<Visibility>(card).unwrap(), Visibility::Inherited);
        assert_eq!(app.world().get::<Node>(cell).unwrap().display, Display::Flex);
    }

    /// Every string the guide draws is ASCII, which the default font has.
    #[test]
    fn guide_text_is_ascii() {
        for s in [HINT_PAUSE, HINT_SWITCH, HINT_GUIDE, COLLAPSED, "CONTROLS", "close"] {
            assert!(s.is_ascii(), "{s}");
        }
        for g in Group::ALL {
            assert!(g.heading().is_ascii());
            for b in group_rows(g) {
                assert!(b.label.is_ascii(), "{}", b.label);
                for k in shown_keys(b) {
                    assert!(key_name(k).is_ascii());
                }
                for p in pad_parts(b) {
                    if let PadPart::Pill(s) = p {
                        assert!(s.is_ascii(), "{s}");
                    }
                }
                if let Some(t) = pad_text(b) {
                    assert!(t.is_ascii());
                }
            }
        }
    }

    #[test]
    fn hint_text_names_the_pause_menu() {
        assert!(HINT_SWITCH.contains("pause menu") && !HINT_SWITCH.contains("Kelly"));
    }
}
