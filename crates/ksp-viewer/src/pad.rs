//! Controller input, mapped the way the original game describes its own.
//!
//! # Where the mapping comes from
//!
//! Not from the binary — what reads the controller has not been found, and the
//! seven-bit field in the replay record that looked like a button mask turned
//! out to be the rider's state id. It comes from the game's **own tutorial
//! text**, in `GLOBALTEXT.DAT`, which writes buttons as `@` placeholders the
//! front end substitutes a glyph for:
//!
//! ```text
//! PADDLE BY HOLDING UP ON THE CONTROLLER.  WHEN THE WAVE BEGINS TO LIFT YOU
//!   UP, TAP @T TO STAND UP.
//! CARVING WILL INCREASE YOUR SPEED.  TO CARVE HOLD DOWN @S AND TURN LEFT OR
//!   RIGHT UNTIL YOU PERFORM A CARVE.
//! TO MAKE AN AGGRESSIVE TIGHT TURN HOLD DOWN @C AND TURN LEFT OR RIGHT UNTIL
//!   YOU PERFORM A GRAB TURN.
//! TO MAKE THE TIGHTEST TURN POSSIBLE, HOLD DOWN @T AND TURN LEFT OR RIGHT
//!   UNTIL YOU ARE CREDITED FOR A TAIL SLIDE.
//! HOLD DOWN @X AND POINT THE NOSE OF YOUR BOARD UP THE FACE OF THE WAVE.
//!   RELEASE @X AT THE LIP OF THE WAVE.
//! HOLD UP OR @X TO GAIN SPEED.  THIS WILL GET YOU OUT OF THE TUBE.
//! ```
//!
//! Six placeholders appear in the file: `@T` 38 times, `@C` 19, `@S` 18, `@X`
//! 18, and `@A`/`@B` three each — the last two **only** in menu prompts
//! (`@X,@A CONTINUE   @B BACK`), beside the Xbox strings the PC build carries
//! over. So `S`, `C`, `T` and `X` are the **PlayStation face buttons** —
//! Square, Circle, Triangle, Cross — which fits a PS2-led title and fits the
//! letters exactly. That last step is a reading, not something the data
//! states; everything above it is quoted.
//!
//! On the standard PlayStation-to-Xbox correspondence:
//!
//! | original | Xbox | what the game says it does |
//! | --- | --- | --- |
//! | Cross `@X` | **A** | gain speed; hold to launch, release at the lip |
//! | Square `@S` | **X** | carve — hold and turn |
//! | Circle `@C` | **B** | grab turn — "aggressive tight turn" |
//! | Triangle `@T` | **Y** | stand up; tail slide — "the tightest turn possible" |
//! | direction | left stick | turn; **up** paddles and gains speed |
//!
//! # What this viewer can actually honour
//!
//! Turning and speed, which are the two things the recovered mechanism has.
//! There is no state machine here, so standing up, tricks, floaters and tube
//! tricks have nothing to drive.
//!
//! The three hold-modifiers do map onto something real, though. The tutorial
//! ranks them by how tight the turn is — carve, then grab turn, then tail
//! slide, "the tightest turn possible" — and the engine's turn rate is a
//! formula with a per-beach factor in it ([`ksp_formats::rider::Turn`]).
//! So they
//! scale that gain, in the order the game gives. **The order is the game's;
//! the three magnitudes are invented.**

use bevy::prelude::*;
use bevy::input::gamepad::{Gamepad, GamepadConnection, GamepadConnectionEvent};

/// Below this a stick is treated as centred.
///
/// Bevy applies its own dead zone as well; this is a second, explicit one so
/// the viewer's behaviour does not depend on a default changing.
pub const DEAD_ZONE: f32 = 0.15;

/// How much each hold-modifier tightens the turn.
///
/// The **order** is the game's own, from its tutorial text: a carve, then a
/// grab turn ("aggressive tight turn"), then a tail slide ("the tightest turn
/// possible"). The three numbers are invented — nothing recovered says how
/// much tighter each one is.
pub const CARVE: f32 = 1.4;
/// See [`CARVE`].
pub const GRAB_TURN: f32 = 1.8;
/// See [`CARVE`].
pub const TAIL_SLIDE: f32 = 2.4;

/// What the player is asking for this frame, from pad or keyboard.
#[derive(Debug, Clone, Default)]
pub struct Controls {
    /// Turn, -1 to 1.
    pub turn: f32,
    /// Thrust, -1 to 1. Up on the stick, or the speed button.
    pub thrust: f32,
    /// How much the held modifier tightens the turn; 1.0 when none is held.
    pub tightness: f32,
    /// Which hold-modifier is down, if any.
    pub move_held: Option<Move>,
    /// Face buttons pressed this frame, as the trick table spells them.
    pub pressed: Vec<ksp_formats::trickdata::Button>,
    /// Which way the stick is pushed, as a trick-table direction token.
    pub direction: Option<ksp_formats::trickdata::Button>,
    /// Camera look, from the right stick.
    pub look: Vec2,
    /// Reset the view.
    pub reset: bool,
    /// Pause or resume a playing demo.
    pub toggle_demo: bool,
    /// Whether any of this came from a pad rather than the keyboard.
    pub from_pad: bool,
}

/// A held turn modifier, in the game's own order of tightness.
///
/// From `GLOBALTEXT.DAT`: "TO CARVE HOLD DOWN @S", "TO MAKE AN AGGRESSIVE
/// TIGHT TURN HOLD DOWN @C", "TO MAKE THE TIGHTEST TURN POSSIBLE, HOLD DOWN
/// @T". The buttons are the recovered mapping; which rider state each one
/// reaches is this viewer's, chosen from the states the recordings name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Square / X: a carve.
    Carve,
    /// Circle / B: a grab turn, mapped to the snap states.
    GrabTurn,
    /// Triangle / Y: a tail slide.
    TailSlide,
}

/// The trick table's direction token for a stick position.
///
/// The table spells eight ways -- `PAD_U`, `PAD_UR`, `PAD_R` and so on -- so
/// the stick is quantised to those rather than to four.
fn direction_token(x: f32, y: f32) -> Option<ksp_formats::trickdata::Button> {
    use ksp_formats::trickdata::Button;
    let (l, r) = (x < -0.5, x > 0.5);
    let (d, u) = (y < -0.5, y > 0.5);
    Some(match (u, d, l, r) {
        (true, _, true, _) => Button::UpLeft,
        (true, _, _, true) => Button::UpRight,
        (_, true, true, _) => Button::DownLeft,
        (_, true, _, true) => Button::DownRight,
        (true, ..) => Button::Up,
        (_, true, ..) => Button::Down,
        (_, _, true, _) => Button::Left,
        (_, _, _, true) => Button::Right,
        _ => return None,
    })
}

fn dead(v: f32) -> f32 {
    if v.abs() < DEAD_ZONE {
        0.0
    } else {
        // Rescale so the stick still reaches 1.0 at full deflection rather
        // than jumping from 0 to 0.15.
        (v.abs() - DEAD_ZONE) / (1.0 - DEAD_ZONE) * v.signum()
    }
}

/// Read the first connected pad, falling back to the keyboard.
///
/// The keyboard keeps working alongside, because a pad is not always plugged
/// in and the capture runs have no one holding one.
pub fn read(pads: &Query<&Gamepad>, keys: &ButtonInput<KeyCode>) -> Controls {
    let mut c = Controls {
        tightness: 1.0,
        ..default()
    };

    // Keyboard first, so a pad overrides it rather than fighting it.
    c.turn = (keys.pressed(KeyCode::ArrowRight) as i32 as f32)
        - (keys.pressed(KeyCode::ArrowLeft) as i32 as f32);
    c.thrust = (keys.pressed(KeyCode::ArrowUp) as i32 as f32)
        - (keys.pressed(KeyCode::ArrowDown) as i32 as f32);
    // Which way the stick or the arrow keys are pushed, as the trick table
    // names directions: eight ways plus centre.
    c.direction = direction_token(c.turn, c.thrust);

    // The keyboard gets the same three, in the same order.
    {
        use ksp_formats::trickdata::Button;
        for (key, token) in [
            (KeyCode::ShiftLeft, Button::Square),
            (KeyCode::KeyX, Button::Circle),
            (KeyCode::KeyZ, Button::Triangle),
            (KeyCode::Space, Button::Cross),
        ] {
            if keys.just_pressed(key) {
                c.pressed.push(token);
            }
        }
    }
    if keys.pressed(KeyCode::KeyZ) {
        c.tightness = TAIL_SLIDE;
        c.move_held = Some(Move::TailSlide);
    } else if keys.pressed(KeyCode::KeyX) {
        c.tightness = GRAB_TURN;
        c.move_held = Some(Move::GrabTurn);
    } else if keys.pressed(KeyCode::ShiftLeft) {
        c.tightness = CARVE;
        c.move_held = Some(Move::Carve);
    }

    let Some(pad) = pads.iter().next() else {
        return c;
    };

    let stick = pad.left_stick();
    let dpad = pad.dpad();
    let turn = if dpad.x != 0.0 { dpad.x } else { dead(stick.x) };
    // Up on the stick paddles and gains speed, which the tutorial gives as an
    // alternative to the speed button: "HOLD UP OR @X TO GAIN SPEED".
    let up = if dpad.y != 0.0 { dpad.y } else { dead(stick.y) };
    // A is Cross: the speed button. Its analog value is used when the pad
    // reports one, so a trigger-style binding would still work.
    let speed = pad
        .get(GamepadButton::South)
        .unwrap_or(0.0)
        .max(pad.pressed(GamepadButton::South) as i32 as f32);

    if turn != 0.0 {
        c.turn = turn;
        c.from_pad = true;
    }
    let thrust = up.max(speed);
    if thrust != 0.0 {
        c.thrust = thrust;
        c.from_pad = true;
    }

    // The three hold-modifiers, in the game's own order of tightness. The
    // tightest held wins rather than them multiplying together.
    if pad.pressed(GamepadButton::North) {
        c.tightness = TAIL_SLIDE;
        c.move_held = Some(Move::TailSlide);
    } else if pad.pressed(GamepadButton::East) {
        c.tightness = GRAB_TURN;
        c.move_held = Some(Move::GrabTurn);
    } else if pad.pressed(GamepadButton::West) {
        c.tightness = CARVE;
        c.move_held = Some(Move::Carve);
    }

    let look = pad.right_stick();
    c.look = Vec2::new(dead(look.x), dead(look.y));
    {
        use ksp_formats::trickdata::Button;
        for (button, token) in [
            (GamepadButton::West, Button::Square),
            (GamepadButton::East, Button::Circle),
            (GamepadButton::North, Button::Triangle),
            (GamepadButton::South, Button::Cross),
            (GamepadButton::LeftTrigger, Button::L1),
            (GamepadButton::RightTrigger, Button::R1),
        ] {
            if pad.just_pressed(button) {
                c.pressed.push(token);
            }
        }
    }
    c.reset |= pad.just_pressed(GamepadButton::Start);
    c.toggle_demo |= pad.just_pressed(GamepadButton::Select);
    c
}

/// Log the controls whenever they change, so a dead-feeling board can be told
/// apart from input that never arrived.
///
/// A controller with no SDL mapping still connects and still reports axes,
/// just not under the names [`read`] looks up, so "a pad is connected" is not
/// evidence that the pad can steer. This prints what actually got through, and
/// every axis the device reports, the first time anything moves.
pub fn trace(
    pads: Query<&Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
    mut last: Local<Option<(i32, i32)>>,
    mut shown_raw: Local<bool>,
) {
    let c = read(&pads, &keys);
    let now = ((c.turn * 100.0) as i32, (c.thrust * 100.0) as i32);
    if *last != Some(now) {
        *last = Some(now);
        if now != (0, 0) {
            info!(
                "input: turn {:+.2} thrust {:+.2} from {}",
                c.turn,
                c.thrust,
                if c.from_pad { "pad" } else { "keyboard" }
            );
        }
    }
    if !*shown_raw && let Some(pad) = pads.iter().next() {
        let live: Vec<String> = pad
            .analog()
            .all_axes_and_values()
            .filter(|(_, v)| v.abs() > 0.2)
            .map(|(a, v)| format!("{a:?}={v:+.2}"))
            .collect();
        if !live.is_empty() {
            *shown_raw = true;
            info!("pad reports: {}", live.join("  "));
        }
    }
}

/// Say so when a pad connects or drops.
///
/// Worth a line in the log: a Bluetooth pad that has not paired, or has gone
/// to sleep, is otherwise indistinguishable from a mapping that does not work.
pub fn announce(mut events: MessageReader<GamepadConnectionEvent>) {
    for e in events.read() {
        match &e.connection {
            GamepadConnection::Connected { name, .. } => {
                info!(
                    "controller connected: {name}  
                       left stick turns, up or [A] for speed, 
                       [X] carve, [B] grab turn, [Y] tail slide (the game's own order), 
                       right stick looks, [start] resets the view, [back] pauses a demo"
                );
            }
            GamepadConnection::Disconnected => info!("controller disconnected"),
        }
    }
}
