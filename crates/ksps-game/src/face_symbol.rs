//! The PlayStation face-button symbols, drawn with UI nodes (the UI font
//! has no glyphs for them): cross, square, circle and triangle, in their
//! usual colours. The touch buttons carry them ([`crate::touch`]), and the
//! touch hint and the pause menu's Controls view name the buttons with them.
use bevy::prelude::*;

use crate::touch::TouchButton;

/// The symbol a touch button shows: the pad's face button in that place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Bottom: Jump.
    Cross,
    /// Left: Carve.
    Square,
    /// Right: Grab.
    Circle,
    /// Top: Floater.
    Triangle,
}

impl Shape {
    pub fn of(b: TouchButton) -> Shape {
        match b {
            TouchButton::Jump => Shape::Cross,
            TouchButton::Carve => Shape::Square,
            TouchButton::Grab => Shape::Circle,
            TouchButton::Floater => Shape::Triangle,
        }
    }

    /// The symbol's colour: blue cross, pink square, red circle, green
    /// triangle.
    pub fn colour(self) -> Color {
        match self {
            Shape::Cross => Color::srgb_u8(0x7C, 0xB2, 0xE8),
            Shape::Square => Color::srgb_u8(0xE8, 0x9C, 0xD0),
            Shape::Circle => Color::srgb_u8(0xFF, 0x6B, 0x6B),
            Shape::Triangle => Color::srgb_u8(0x4C, 0xDB, 0xB0),
        }
    }

    /// The colour on a pressed (light) button: the same hue, darker, so it
    /// still reads on the near-white fill.
    pub fn pressed_colour(self) -> Color {
        let c = self.colour().to_srgba();
        Color::srgb(c.red * 0.62, c.green * 0.62, c.blue * 0.62)
    }

    /// Its name in words (logs, tests).
    pub fn name(self) -> &'static str {
        match self {
            Shape::Cross => "cross",
            Shape::Square => "square",
            Shape::Circle => "circle",
            Shape::Triangle => "triangle",
        }
    }
}

/// How a part of a drawn symbol carries its colour: a filled bar
/// ([`BackgroundColor`]) or an outline ([`BorderColor`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Fill,
    Line,
}

/// A part of a drawn symbol and the stroke it is drawn with.
#[derive(Component, Debug, Clone, Copy)]
pub struct SymbolPart(pub Stroke);

/// A stroke's width for a symbol `side` px across.
pub fn stroke_width(side: f32) -> f32 {
    (side * 0.115).max(2.0)
}

/// A straight bar `len` long, `t` thick, centred at `(cx, cy)` in its box,
/// turned `deg` degrees clockwise.
fn bar(len: f32, t: f32, cx: f32, cy: f32, deg: f32) -> (Node, UiTransform) {
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(cx - len / 2.0),
            top: Val::Px(cy - t / 2.0),
            width: Val::Px(len),
            height: Val::Px(t),
            border_radius: BorderRadius::all(Val::Px(t / 2.0)),
            ..default()
        },
        UiTransform { rotation: Rot2::degrees(deg), ..default() },
    )
}

/// An outline `size` across, `t` thick, centred in a box `side` across;
/// round for a circle.
fn outline(size: f32, t: f32, side: f32, round: bool) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px((side - size) / 2.0),
        top: Val::Px((side - size) / 2.0),
        width: Val::Px(size),
        height: Val::Px(size),
        border: UiRect::all(Val::Px(t)),
        border_radius: if round { BorderRadius::MAX } else { BorderRadius::all(Val::Px(t * 0.6)) },
        ..default()
    }
}

/// Draw `shape` `side` px across in `colour` as a child of `parent`. Returns
/// the symbol's box (a flex child `side` square) and its parts with the
/// stroke each carries its colour in (a caller that fades or recolours
/// them).
pub fn spawn(c: &mut Commands, parent: Entity, shape: Shape, side: f32, colour: Color) -> (Entity, Vec<(Entity, Stroke)>) {
    let t = stroke_width(side);
    let symbol = c
        .spawn((
            Node { width: Val::Px(side), height: Val::Px(side), flex_shrink: 0.0, ..default() },
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .id();
    let mut parts = Vec::new();
    let mut fill = |c: &mut Commands, (n, tf): (Node, UiTransform)| {
        let e = c
            .spawn((n, tf, BackgroundColor(colour), SymbolPart(Stroke::Fill), Pickable::IGNORE, ChildOf(symbol)))
            .id();
        parts.push((e, Stroke::Fill));
    };
    let mid = side / 2.0;
    match shape {
        Shape::Cross => {
            let len = side * 1.02;
            fill(c, bar(len, t, mid, mid, 45.0));
            fill(c, bar(len, t, mid, mid, -45.0));
        }
        Shape::Triangle => {
            // An upright equilateral triangle `a` on a side, its box
            // centred: the base, and the two sides from its ends to the apex.
            let a = side * 0.96;
            let h = a * 3f32.sqrt() / 2.0;
            let (top, bottom) = (mid - h / 2.0, mid + h / 2.0);
            let len = a + t * 0.5;
            fill(c, bar(len, t, mid, bottom, 0.0));
            fill(c, bar(len, t, mid - a / 4.0, (top + bottom) / 2.0, -60.0));
            fill(c, bar(len, t, mid + a / 4.0, (top + bottom) / 2.0, 60.0));
        }
        Shape::Square | Shape::Circle => {
            let round = shape == Shape::Circle;
            let size = side * if round { 0.9 } else { 0.78 };
            let e = c
                .spawn((
                    outline(size, t, side, round),
                    BorderColor::all(colour),
                    SymbolPart(Stroke::Line),
                    Pickable::IGNORE,
                    ChildOf(symbol),
                ))
                .id();
            parts.push((e, Stroke::Line));
        }
    }
    (symbol, parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_symbols_sit_where_the_pads_do() {
        assert_eq!(Shape::of(TouchButton::Jump), Shape::Cross);
        assert_eq!(Shape::of(TouchButton::Carve), Shape::Square);
        assert_eq!(Shape::of(TouchButton::Grab), Shape::Circle);
        assert_eq!(Shape::of(TouchButton::Floater), Shape::Triangle);
        // Cross bottom, triangle top, square left, circle right.
        assert_eq!(TouchButton::Jump.cell(), (1, 2));
        assert_eq!(TouchButton::Floater.cell(), (1, 0));
        assert_eq!(TouchButton::Carve.cell(), (0, 1));
        assert_eq!(TouchButton::Grab.cell(), (2, 1));
    }

    #[test]
    fn the_colours_are_the_pads() {
        // Blue, pink, red, green: the strongest channel of each.
        let rgb = |s: Shape| {
            let c = s.colour().to_srgba();
            [c.red, c.green, c.blue]
        };
        let [r, g, b] = rgb(Shape::Cross);
        assert!(b > r && b > g);
        let [r, g, b] = rgb(Shape::Circle);
        assert!(r > g + 0.3 && r > b + 0.3);
        let [r, g, b] = rgb(Shape::Triangle);
        assert!(g > r && g > b);
        let [r, g, b] = rgb(Shape::Square);
        assert!(r > g && b > g);
    }

    #[test]
    fn each_symbol_draws_its_parts() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let world = app.world_mut();
        let root = world.spawn(Node::default()).id();
        let mut counts = Vec::new();
        for shape in [Shape::Cross, Shape::Square, Shape::Circle, Shape::Triangle] {
            let mut q = bevy::ecs::world::CommandQueue::default();
            let mut c = Commands::new(&mut q, world);
            let (_, parts) = spawn(&mut c, root, shape, 26.0, shape.colour());
            q.apply(world);
            counts.push((shape, parts.len(), parts[0].1));
        }
        assert_eq!(
            counts,
            [
                (Shape::Cross, 2, Stroke::Fill),
                (Shape::Square, 1, Stroke::Line),
                (Shape::Circle, 1, Stroke::Line),
                (Shape::Triangle, 3, Stroke::Fill),
            ]
        );
    }
}
