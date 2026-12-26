//! Keys and mouse clicks that control a presentation.

use super::session::Command;
use eframe::egui::{self, Key, PointerButton};

/// Every key with a meaning during a presentation. Matches the original app:
/// arrows, Space and Page Up/Down move, Home/End jump, B blanks the screen,
/// digits and Enter go to a slide number, Esc stops.
const KEYS: [(Key, Command); 24] = [
    (Key::ArrowRight, Command::Next),
    (Key::ArrowDown, Command::Next),
    (Key::Space, Command::Next),
    (Key::PageDown, Command::Next),
    (Key::ArrowLeft, Command::Previous),
    (Key::ArrowUp, Command::Previous),
    (Key::PageUp, Command::Previous),
    (Key::Home, Command::First),
    (Key::End, Command::Last),
    (Key::B, Command::ToggleBlack),
    (Key::Enter, Command::JumpToTyped),
    (Key::Escape, Command::Stop),
    (Key::Num0, Command::Digit(0)),
    (Key::Num1, Command::Digit(1)),
    (Key::Num2, Command::Digit(2)),
    (Key::Num3, Command::Digit(3)),
    (Key::Num4, Command::Digit(4)),
    (Key::Num5, Command::Digit(5)),
    (Key::Num6, Command::Digit(6)),
    (Key::Num7, Command::Digit(7)),
    (Key::Num8, Command::Digit(8)),
    (Key::Num9, Command::Digit(9)),
    (Key::Backspace, Command::Previous),
    (Key::N, Command::Next),
];

/// What a key does during a presentation, if anything.
pub fn command_for_key(key: Key) -> Option<Command> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, c)| *c)
}

/// The commands for the keys pressed in this frame.
pub fn key_commands(input: &egui::InputState) -> Vec<Command> {
    KEYS.iter()
        .filter(|(key, _)| input.key_pressed(*key))
        .map(|(_, command)| *command)
        .collect()
}

/// Left click goes forward and right click goes back, as in most slide shows.
pub fn click_commands(input: &egui::InputState) -> Vec<Command> {
    let mut commands = Vec::new();
    if input.pointer.button_clicked(PointerButton::Primary) {
        commands.push(Command::Next);
    }
    if input.pointer.button_clicked(PointerButton::Secondary) {
        commands.push(Command::Previous);
    }
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_the_original_app_keep_their_meaning() {
        for key in [Key::ArrowRight, Key::Space, Key::PageDown] {
            assert_eq!(command_for_key(key), Some(Command::Next), "{key:?}");
        }
        for key in [Key::ArrowLeft, Key::PageUp] {
            assert_eq!(command_for_key(key), Some(Command::Previous), "{key:?}");
        }
        assert_eq!(command_for_key(Key::Home), Some(Command::First));
        assert_eq!(command_for_key(Key::End), Some(Command::Last));
        assert_eq!(command_for_key(Key::B), Some(Command::ToggleBlack));
        assert_eq!(command_for_key(Key::Enter), Some(Command::JumpToTyped));
        assert_eq!(command_for_key(Key::Escape), Some(Command::Stop));
    }

    #[test]
    fn every_digit_key_types_its_digit() {
        let digits = [
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        for (expected, key) in digits.into_iter().enumerate() {
            assert_eq!(command_for_key(key), Some(Command::Digit(expected as u8)));
        }
    }

    #[test]
    fn unrelated_keys_do_nothing() {
        for key in [Key::A, Key::F1, Key::Tab, Key::Delete, Key::W, Key::P] {
            assert_eq!(command_for_key(key), None, "{key:?}");
        }
    }

    #[test]
    fn no_key_is_listed_twice() {
        for (i, (a, _)) in KEYS.iter().enumerate() {
            for (b, _) in &KEYS[i + 1..] {
                assert_ne!(a, b, "{a:?} appears twice");
            }
        }
    }
}
