//! The control bindings, one table for the keyboard, the pad and the guide.
//!
//! Keys are physical (`KeyCode` is a key's place, not its letter), so an
//! AZERTY player gets the same positions: WASD steers on the keys in the
//! same four places. `input.rs` reads this table and `guide.rs` prints it;
//! nothing else lists a key.
use bevy::input::gamepad::GamepadButton;
use bevy::input::keyboard::KeyCode;

/// What a row of [`BINDINGS`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Stick,
    Floater,
    Jump,
    GrabTurns,
    Carve,
    SpinLeft,
    SpinRight,
    CameraMode,
    RearView,
    Pause,
    Guide,
    Menu,
}

/// The rows that set a `buttons` bit, in bit order (`pad::REAL_BUTTONS`).
pub const BUTTON_ACTIONS: [Action; 8] = [
    Action::Floater,
    Action::Jump,
    Action::GrabTurns,
    Action::Carve,
    Action::SpinLeft,
    Action::SpinRight,
    Action::CameraMode,
    Action::RearView,
];

#[derive(Debug, Clone, Copy)]
pub struct Binding {
    pub action: Action,
    pub keys: &'static [KeyCode],
    /// The pad button, where one button does it (the stick row has none:
    /// its pad control is the left stick).
    pub pad: Option<GamepadButton>,
    pub label: &'static str,
}

/// [`Action::Stick`] keys: up, left, down, right.
pub const STICK_UP: usize = 0;
pub const STICK_LEFT: usize = 1;
pub const STICK_DOWN: usize = 2;
pub const STICK_RIGHT: usize = 3;

/// [`Action::Menu`] keys: up, down, up, down, select, select, select.
pub const MENU_UP: [usize; 2] = [0, 2];
pub const MENU_DOWN: [usize; 2] = [1, 3];
pub const MENU_SELECT: [usize; 3] = [4, 5, 6];

pub const BINDINGS: &[Binding] = &[
    Binding {
        action: Action::Stick,
        keys: &[KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD],
        pad: None,
        label: "Steer and paddle",
    },
    Binding {
        action: Action::Floater,
        keys: &[KeyCode::ArrowUp, KeyCode::Numpad8],
        pad: Some(GamepadButton::North),
        label: "Floater (stand up)",
    },
    Binding {
        action: Action::Jump,
        // Space is Jump (the owner's call). Enter and keypad Enter were the original owner device's Jump keys;
        // they stay Jump in the ride, and select in menus.
        keys: &[KeyCode::Space, KeyCode::ArrowDown, KeyCode::Numpad2, KeyCode::Enter, KeyCode::NumpadEnter],
        pad: Some(GamepadButton::South),
        label: "Jump",
    },
    Binding {
        action: Action::GrabTurns,
        keys: &[KeyCode::ArrowRight, KeyCode::Numpad6],
        pad: Some(GamepadButton::East),
        label: "Grab turns",
    },
    Binding {
        action: Action::Carve,
        keys: &[KeyCode::ArrowLeft, KeyCode::Numpad4],
        pad: Some(GamepadButton::West),
        label: "Carve / snaps",
    },
    Binding {
        action: Action::SpinLeft,
        keys: &[KeyCode::KeyQ, KeyCode::Delete],
        pad: Some(GamepadButton::LeftTrigger),
        label: "Spin left",
    },
    Binding {
        action: Action::SpinRight,
        keys: &[KeyCode::KeyE, KeyCode::PageDown],
        pad: Some(GamepadButton::RightTrigger),
        label: "Spin right",
    },
    Binding {
        action: Action::CameraMode,
        keys: &[KeyCode::KeyC, KeyCode::Numpad7],
        pad: None,
        label: "Camera mode",
    },
    Binding {
        action: Action::RearView,
        keys: &[KeyCode::KeyV, KeyCode::Numpad9],
        pad: None,
        label: "Rear view",
    },
    Binding {
        action: Action::Pause,
        keys: &[KeyCode::Escape, KeyCode::KeyP],
        pad: Some(GamepadButton::Start),
        label: "Pause / menu",
    },
    Binding {
        action: Action::Guide,
        keys: &[KeyCode::KeyH],
        pad: None,
        label: "Controls guide",
    },
    Binding {
        action: Action::Menu,
        keys: &[
            KeyCode::KeyW,
            KeyCode::KeyS,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::Enter,
            KeyCode::Space,
            KeyCode::NumpadEnter,
        ],
        pad: Some(GamepadButton::South),
        label: "Menu move / select",
    },
];

/// The row for an action.
pub fn binding(action: Action) -> &'static Binding {
    BINDINGS
        .iter()
        .find(|b| b.action == action)
        .expect("every action has a row")
}

/// A key's short name for the guide.
pub fn key_name(k: KeyCode) -> String {
    match k {
        KeyCode::ArrowUp => "Up".into(),
        KeyCode::ArrowDown => "Down".into(),
        KeyCode::ArrowLeft => "Left".into(),
        KeyCode::ArrowRight => "Right".into(),
        KeyCode::Escape => "Esc".into(),
        KeyCode::Delete => "Del".into(),
        KeyCode::PageDown => "PgDn".into(),
        KeyCode::NumpadEnter => "KP Enter".into(),
        KeyCode::Numpad2 => "KP2".into(),
        KeyCode::Numpad4 => "KP4".into(),
        KeyCode::Numpad6 => "KP6".into(),
        KeyCode::Numpad7 => "KP7".into(),
        KeyCode::Numpad8 => "KP8".into(),
        KeyCode::Numpad9 => "KP9".into(),
        other => {
            let s = format!("{other:?}");
            s.strip_prefix("Key").map_or(s.clone(), str::to_string)
        }
    }
}

/// A pad button's name, the Xbox lettering.
pub fn pad_name(b: GamepadButton) -> &'static str {
    match b {
        GamepadButton::North => "Y",
        GamepadButton::South => "A",
        GamepadButton::East => "B",
        GamepadButton::West => "X",
        GamepadButton::LeftTrigger => "LB",
        GamepadButton::RightTrigger => "RB",
        GamepadButton::Start => "Start",
        _ => "?",
    }
}

/// What a pad does for a row, for the guide.
pub fn pad_text(b: &Binding) -> Option<String> {
    match b.action {
        Action::Stick => Some("left stick".into()),
        Action::Menu => Some("d-pad, A".into()),
        _ => b.pad.map(|p| pad_name(p).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;

    /// The spec's table, row for row.
    #[test]
    fn bindings_match_spec_table() {
        use GamepadButton as P;
        let spec: &[(Action, &[KeyCode], Option<GamepadButton>)] = &[
            (Action::Stick, &[KeyW, KeyA, KeyS, KeyD], None),
            (Action::Floater, &[ArrowUp, Numpad8], Some(P::North)),
            (Action::Jump, &[Space, ArrowDown, Numpad2, Enter, NumpadEnter], Some(P::South)),
            (Action::GrabTurns, &[ArrowRight, Numpad6], Some(P::East)),
            (Action::Carve, &[ArrowLeft, Numpad4], Some(P::West)),
            (Action::SpinLeft, &[KeyQ, Delete], Some(P::LeftTrigger)),
            (Action::SpinRight, &[KeyE, PageDown], Some(P::RightTrigger)),
            (Action::CameraMode, &[KeyC, Numpad7], None),
            (Action::RearView, &[KeyV, Numpad9], None),
            (Action::Pause, &[Escape, KeyP], Some(P::Start)),
            (Action::Guide, &[KeyH], None),
            (
                Action::Menu,
                &[KeyW, KeyS, ArrowUp, ArrowDown, Enter, Space, NumpadEnter],
                Some(P::South),
            ),
        ];
        assert_eq!(BINDINGS.len(), spec.len());
        for (b, (action, keys, pad)) in BINDINGS.iter().zip(spec) {
            assert_eq!(b.action, *action);
            assert_eq!(b.keys, *keys, "{:?}", b.action);
            assert_eq!(b.pad, *pad, "{:?}", b.action);
        }
    }

    /// The old `REAL_BUTTONS` table and this one say the same.
    #[test]
    fn button_rows_agree_with_real_buttons() {
        for (i, a) in BUTTON_ACTIONS.iter().enumerate() {
            let b = binding(*a);
            let r = &crate::input::REAL_BUTTONS[i];
            assert_eq!(r.bit as usize, i);
            assert_eq!(r.pad, b.pad, "{a:?}");
            assert!(b.keys.contains(&r.key), "{a:?}");
        }
    }
}
