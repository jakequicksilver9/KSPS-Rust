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
/// **0.2, the engine's own.** `FUN_004a1df0` is the whole of its axis
/// conditioning:
///
/// ```text
/// v = raw * 0.001                  // DAT_0062e424, from a +-1000 range
/// if |v| < 0.2: return 0           // DAT_0062e47c
/// v = (v - 0.2*sign(v)) * 1.25     // DAT_0062e9f8, so full stick reaches 1
/// return clamp(v, -1, 1)
/// ```
///
/// A linear rescaled dead zone and nothing else: no response curve, and
/// saturation only at full deflection. The axis is signed. DirectInput is set
/// up with `DIPROP_RANGE` alone (-1000..1000 at 0x4a0a60) and **no**
/// `DIPROP_DEADZONE` or `DIPROP_SATURATION`, so nothing else touches it
/// either.
///
/// Note that `1 / (1 - 0.2)` is exactly the 1.25 the engine multiplies by, so
/// the rescale below is the same arithmetic.
pub const DEAD_ZONE: f32 = 0.2;

/// The turn gain a modifier selects: the engine's `+0xe0`.
///
/// **There is no tightness multiplier.** This file used to carry three
/// invented magnitudes — 1.4 for a carve, 1.8 for a grab turn, 2.4 for a tail
/// slide — on the honest note that nothing recovered said how much tighter
/// each one was. Nothing does, because the engine has no such number.
///
/// What a modifier does is change the *maneuver*. `FUN_004cd8c0` classifies
/// the held buttons into an intent, the matching state writes that intent to
/// `+0xa68`, and `FUN_004d4840` reloads `+0xdc` and `+0xe0` from a table of
/// twenty-one presets written by the initialiser at 0x4adbc1..0x4adcfe. The
/// turn's clamp is then `21 * gain * (+0xe0)` degrees a second.
///
/// So a modifier changes the clamp by changing which preset is loaded:
///
/// | held | intent | `+0xe0` | clamp at gain 1 |
/// |---|---|---|---|
/// | nothing | 0 | 4.0 | 84 deg/s |
/// | the stick alone | 1 | 6.0 | 126, or 189 above speed 5 |
/// | the grab rail | 4 or 5 | 12.0 | 252, and 340 at the 1.35 gain |
/// | the other modifier | 0xf | 7.5 | 157 |
pub const STEER_GAIN: f32 = 6.0;
/// The maximum lean that goes with [`STEER_GAIN`], in degrees.
///
/// `+0xdc` and `+0xe0` are written **as a pair**: a maneuver code `k` loads
/// `board+0x34+8k` and `board+0x38+8k`, set as immediates at `0x4adc00`. So a
/// held modifier does not only change how fast the board turns, it changes how
/// far it banks, and the two cannot be chosen separately.
///
/// | code | max lean | gain | what holds it |
/// |---|---|---|---|
/// | 0 | 45 | 4.0 | neutral |
/// | 1 | **52** | 6.0 | riding |
/// | 2 | 50 | 9.5 | one modifier |
/// | 4, 5 | **3** | 12.0 | the grab rail |
/// | 6 | 3 | 8.0 | |
/// | 0xf | **59** | 7.5 | the other modifier |
/// | 0x14 | 20 | 5.0 | paddling |
pub const STEER_LEAN: f32 = 52.0;
/// The grab-rail maneuvers, intents 4 and 5. They also set `+0xdc` to 3, so
/// the board barely leans.
pub const GRAB_GAIN: f32 = 12.0;
/// And they bank by three degrees, not fifty-two. See [`STEER_LEAN`].
pub const GRAB_LEAN: f32 = 3.0;
/// Intent 0xf, which also cuts the thrust in the carve states.
pub const MODIFIER_GAIN: f32 = 7.5;
/// Intent 0xf banks furthest of all: 59 degrees. See [`STEER_LEAN`].
pub const MODIFIER_LEAN: f32 = 59.0;
/// Intent 0: no steering chosen. Any change of intent passes through this for
/// a frame.
pub const NEUTRAL_GAIN: f32 = 4.0;

/// What the player is asking for this frame, from pad or keyboard.
#[derive(Debug, Clone, Default)]
pub struct Controls {
    /// Turn, -1 to 1.
    pub turn: f32,
    /// Thrust, -1 to 1. Up on the stick, or the speed button.
    pub thrust: f32,
    /// How much the held modifier tightens the turn; 1.0 when none is held.
    /// The turn gain this frame's maneuver carries: the engine's `+0xe0`.
    pub turn_gain: f32,
    /// The `+0xdc` that comes with it: how far the board may bank, in degrees.
    pub lean_max: f32,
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
    /// Whether the speed button, Cross, is down. `thrust` already folds it
    /// in; telemetry records it as its own bit.
    pub cross: bool,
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
        turn_gain: STEER_GAIN,
        lean_max: STEER_LEAN,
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
        c.turn_gain = GRAB_GAIN;
        c.lean_max = GRAB_LEAN;
        c.move_held = Some(Move::TailSlide);
    } else if keys.pressed(KeyCode::KeyX) {
        c.turn_gain = GRAB_GAIN;
        c.lean_max = GRAB_LEAN;
        c.move_held = Some(Move::GrabTurn);
    } else if keys.pressed(KeyCode::ShiftLeft) {
        c.turn_gain = MODIFIER_GAIN;
        c.lean_max = MODIFIER_LEAN;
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
    c.cross = speed > 0.0;
    let thrust = up.max(speed);
    if thrust != 0.0 {
        c.thrust = thrust;
        c.from_pad = true;
    }

    // The three hold-modifiers, in the game's own order of tightness. The
    // tightest held wins rather than them multiplying together.
    if pad.pressed(GamepadButton::North) {
        c.turn_gain = GRAB_GAIN;
        c.lean_max = GRAB_LEAN;
        c.move_held = Some(Move::TailSlide);
    } else if pad.pressed(GamepadButton::East) {
        c.turn_gain = GRAB_GAIN;
        c.lean_max = GRAB_LEAN;
        c.move_held = Some(Move::GrabTurn);
    } else if pad.pressed(GamepadButton::West) {
        c.turn_gain = MODIFIER_GAIN;
        c.lean_max = MODIFIER_LEAN;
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

/// Controls from recorded inputs: a turn and a thrust already through the
/// dead zone, the speed button, and a held modifier.
///
/// The thrust axis is taken as it is -- this viewer's telemetry records the
/// thrust the model was actually given, which already has the speed button
/// folded in -- and the button raises it to full when it is down, as
/// [`read`] does. The modifier picks the maneuver's preset pair the same way
/// `read` does.
pub fn from_recorded(turn: f32, up: f32, cross: bool, held: Option<Move>) -> Controls {
    let mut c = Controls {
        turn_gain: STEER_GAIN,
        lean_max: STEER_LEAN,
        ..default()
    };
    c.turn = turn;
    c.thrust = if cross { up.max(1.0) } else { up };
    c.cross = cross;
    c.direction = direction_token(turn, up);
    match held {
        Some(Move::TailSlide) | Some(Move::GrabTurn) => {
            c.turn_gain = GRAB_GAIN;
            c.lean_max = GRAB_LEAN;
        }
        Some(Move::Carve) => {
            c.turn_gain = MODIFIER_GAIN;
            c.lean_max = MODIFIER_LEAN;
        }
        None => {}
    }
    c.move_held = held;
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
