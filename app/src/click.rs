//! The mouse button for a quick click, as written by the GNOME Shell extension.

use std::fs;

use evdev::KeyCode;

use crate::focus::runtime_file;

const FILE_NAME: &str = "pen-scroll-click";

/// The button to click, or `None` when the extension is not suppressing the
/// pen button: GNOME then still sends the click by itself, and a second one
/// would repeat it. A missing or unreadable file means the same.
pub fn click_button() -> Option<KeyCode> {
    parse(&fs::read_to_string(runtime_file(FILE_NAME)?).ok()?)
}

/// `middle`, `right` or `default` (the left button) become a mouse button.
fn parse(text: &str) -> Option<KeyCode> {
    match text.trim() {
        "middle" => Some(KeyCode::BTN_MIDDLE),
        "right" => Some(KeyCode::BTN_RIGHT),
        "default" => Some(KeyCode::BTN_LEFT),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_action_has_its_mouse_button() {
        assert_eq!(parse("middle"), Some(KeyCode::BTN_MIDDLE));
        assert_eq!(parse("right\n"), Some(KeyCode::BTN_RIGHT));
        assert_eq!(parse("default"), Some(KeyCode::BTN_LEFT));
    }

    #[test]
    fn anything_else_means_no_click() {
        for text in ["", "\n", "keybinding", "Middle", "back", "middle right"] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }
}
