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
//! formula with a per-beach factor in it ([`ksps_formats::rider::Turn`]).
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
    pub pressed: Vec<ksps_formats::trickdata::Button>,
    /// Which way the stick is pushed, as a trick-table direction token.
    pub direction: Option<ksps_formats::trickdata::Button>,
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
fn direction_token(x: f32, y: f32) -> Option<ksps_formats::trickdata::Button> {
    use ksps_formats::trickdata::Button;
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
        use ksps_formats::trickdata::Button;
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
        use ksps_formats::trickdata::Button;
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
    // Start pauses (pause.rs); R alone resets the view.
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

// ---------------------------------------------------------------------------
// The real game's input form, for engine mode
// ---------------------------------------------------------------------------

/// Where a stick or d-pad counts as pushed in engine mode: the engine was
/// checked against keyboard recordings, whose axes are -1, 0 or 1, so the
/// pad is quantised to the same three values at this threshold.
pub const STICK_THRESHOLD: f32 = 0.5;

/// One `buttons` bit of the engine's `Inputs`, and what presses it.
///
/// From `tools/compare/SESSION_START.md` section 4: the slot labels are
/// Start.exe's, the default keys are key set 0 of its table at `0x426658`,
/// and the bits are the tap's (`tools/compare/tap_real.py`,
/// `BUTTON_CONTROLS`).
#[derive(Debug, Clone, Copy)]
pub struct RealButton {
    pub bit: u32,
    /// The PlayStation button the slot's glyph shows, or "-".
    pub playstation: &'static str,
    /// Start.exe's label for the slot.
    pub label: &'static str,
    /// The default key (set 0).
    pub key: KeyCode,
    pub key_name: &'static str,
    /// The pad button: the PlayStation button's place on the pad.
    pub pad: Option<GamepadButton>,
    pub pad_name: &'static str,
}

/// Every `buttons` bit the rider reads, in bit order.
pub const REAL_BUTTONS: [RealButton; 8] = [
    RealButton {
        bit: 0,
        playstation: "Triangle",
        label: "Floater (stand up: F held)",
        key: KeyCode::Numpad8,
        key_name: "KP8",
        pad: Some(GamepadButton::North),
        pad_name: "Y / Triangle",
    },
    RealButton {
        bit: 1,
        playstation: "Cross",
        label: "Jump",
        key: KeyCode::Numpad2,
        key_name: "KP2",
        pad: Some(GamepadButton::South),
        pad_name: "A / Cross",
    },
    RealButton {
        bit: 2,
        playstation: "Circle",
        label: "Grab Turns",
        key: KeyCode::Numpad6,
        key_name: "KP6",
        pad: Some(GamepadButton::East),
        pad_name: "B / Circle",
    },
    RealButton {
        bit: 3,
        playstation: "Square",
        label: "Carve/Snaps",
        key: KeyCode::Numpad4,
        key_name: "KP4",
        pad: Some(GamepadButton::West),
        pad_name: "X / Square",
    },
    RealButton {
        bit: 4,
        playstation: "L1",
        label: "Spin Left",
        key: KeyCode::Delete,
        key_name: "Del",
        pad: Some(GamepadButton::LeftTrigger),
        pad_name: "LB / L1",
    },
    RealButton {
        bit: 5,
        playstation: "R1",
        label: "Spin Right",
        key: KeyCode::PageDown,
        key_name: "PgDn",
        pad: Some(GamepadButton::RightTrigger),
        pad_name: "RB / R1",
    },
    RealButton {
        bit: 6,
        playstation: "-",
        label: "Camera Mode",
        key: KeyCode::Numpad7,
        key_name: "KP7",
        pad: None,
        pad_name: "-",
    },
    RealButton {
        bit: 7,
        playstation: "-",
        label: "Rear View",
        key: KeyCode::Numpad9,
        key_name: "KP9",
        pad: None,
        pad_name: "-",
    },
];

/// Keys the owner device also reads for a control (`FUN_004a1530`, the
/// switch at `0x4a1be0`; `tap_real.py`): control `0x0a` (Jump, bit 1) reads
/// Enter and keypad Enter, control `0x0b` (Grab Turns, bit 2) reads Esc.
/// Esc is left out here: in this viewer it pauses (`pause.rs`).
pub const OWNER_EXTRA_KEYS: [(KeyCode, u32, &str); 2] = [
    (KeyCode::Enter, 1, "Enter"),
    (KeyCode::NumpadEnter, 1, "KP Enter"),
];

/// What a pad reports, as plain data, so the mapping can be tested without
/// a device.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadState {
    /// The left stick, Bevy's sense: +y is up.
    pub stick: Vec2,
    /// The d-pad, the same sense.
    pub dpad: Vec2,
    /// Held buttons, in [`REAL_BUTTONS`] order (bits 0..7).
    pub held: [bool; 8],
}

impl PadState {
    pub fn of(pad: &Gamepad) -> PadState {
        let mut held = [false; 8];
        for (i, b) in REAL_BUTTONS.iter().enumerate() {
            if let Some(button) = b.pad {
                held[i] = pad.pressed(button);
            }
        }
        PadState {
            stick: pad.left_stick(),
            dpad: pad.dpad(),
            held,
        }
    }
}

/// The engine's inputs for one frame, and where they came from.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RealInput {
    /// Control 2: -1 left, +1 right.
    pub stick_x: f32,
    /// Control 3: **-1 up** (paddle, speed up), +1 down.
    pub stick_y: f32,
    pub buttons: u32,
    pub from_pad: bool,
}

impl RealInput {
    pub fn inputs(&self) -> ksps_formats::engine::state::Inputs {
        ksps_formats::engine::state::Inputs {
            stick_x: self.stick_x,
            stick_y: self.stick_y,
            buttons: self.buttons,
        }
    }
}

/// Pad and keyboard in the real game's input form: the stick quantised to
/// -1/0/1 at [`STICK_THRESHOLD`] (the d-pad first), stick y negated to the
/// engine's sense, and the buttons as [`REAL_BUTTONS`] bits. Keyboard and
/// pad buttons are or-ed; a pushed pad axis overrides the arrow keys.
pub fn real_form(pad: Option<&PadState>, keys: &ButtonInput<KeyCode>) -> RealInput {
    let key = |k: KeyCode| keys.pressed(k) as i32 as f32;
    // Slots 0..3 (Up, Down, Left, Right): control 2 is right minus left,
    // control 3 down minus up.
    let mut r = RealInput {
        stick_x: key(KeyCode::ArrowRight) - key(KeyCode::ArrowLeft),
        stick_y: key(KeyCode::ArrowDown) - key(KeyCode::ArrowUp),
        ..default()
    };
    for b in &REAL_BUTTONS {
        if keys.pressed(b.key) {
            r.buttons |= 1 << b.bit;
        }
    }
    for (k, bit, _) in OWNER_EXTRA_KEYS {
        if keys.pressed(k) {
            r.buttons |= 1 << bit;
        }
    }
    let Some(pad) = pad else {
        return r;
    };
    let quantise = |v: f32| {
        if v > STICK_THRESHOLD {
            1.0
        } else if v < -STICK_THRESHOLD {
            -1.0
        } else {
            0.0
        }
    };
    let pick = |d: f32, s: f32| {
        let d = quantise(d);
        if d != 0.0 { d } else { quantise(s) }
    };
    let x = pick(pad.dpad.x, pad.stick.x);
    // Bevy's +y is up; the engine's control 3 is -1 for up.
    let y = -pick(pad.dpad.y, pad.stick.y);
    if x != 0.0 {
        r.stick_x = x;
        r.from_pad = true;
    }
    if y != 0.0 {
        r.stick_y = y;
        r.from_pad = true;
    }
    for (b, &held) in REAL_BUTTONS.iter().zip(&pad.held) {
        if held {
            r.buttons |= 1 << b.bit;
            r.from_pad = true;
        }
    }
    r
}

/// [`real_form`] from the first connected pad, if any.
pub fn read_real(pads: &Query<&Gamepad>, keys: &ButtonInput<KeyCode>) -> RealInput {
    let pad = pads.iter().next().map(PadState::of);
    real_form(pad.as_ref(), keys)
}

/// The mapping as a table, for the F1 panel and the log.
pub fn real_mapping_table() -> String {
    let row = |a: &str, b: &str, c: &str, d: &str, e: &str| {
        format!("{a:<3}  {b:<11}  {c:<26}  {d:<11}  {e}\n")
    };
    let mut s = String::from(
        "controls (the real game's defaults, SESSION_START.md section 4)   [F1] hides\n",
    );
    s.push_str(&row("bit", "PlayStation", "Start.exe slot", "key (set 0)", "pad"));
    s.push_str(&row(" -", "stick", "Speed Up/Stall/Turn L/R", "arrows", "left stick, d-pad (+-0.5)"));
    for b in &REAL_BUTTONS {
        let bit = format!(" {}", b.bit);
        s.push_str(&row(&bit, b.playstation, b.label, b.key_name, b.pad_name));
    }
    s.push_str("also: Enter / KP Enter = Jump (the owner device's extra key); Esc / Start = pause\n");
    s.push_str("stick y is -1 for up: up paddles; Triangle (KP8 / Y) held while paddling stands up");
    s
}
