//! What is written on the keys of the user's keyboard. Shared with Lux's pages in the
//! settings app (`settings/pages`, which builds this same file).

use gtk::gdk;
use gtk::gdk::prelude::DisplayExtManual;

/// Apple's keyboards say Cmd, Option and Control. So do Keychron's, with their switch on
/// Mac: the plugin lux-mac-keys takes the same ones for a Mac's.
pub fn apple_keyboard() -> bool {
    std::fs::read_to_string("/proc/bus/input/devices").is_ok_and(|text| has_apple_keyboard(&text))
}

fn has_apple_keyboard(devices: &str) -> bool {
    devices.split("\n\n").any(|device| {
        let has = |text: &str| device.contains(text);
        let apple = ["Vendor=05ac", "Vendor=004c", "Vendor=3434", "Name=\"Apple"]
            .into_iter()
            .any(has);
        apple && device.to_lowercase().contains("keyboard") && has("kbd")
    })
}

/// What is written on a key: in the keyboard's layout for those that type
/// something, so that KEY_Q is A on a French one.
pub fn key_name(key: &str, display: &gdk::Display) -> String {
    let name = key.strip_prefix("KEY_").unwrap_or(key);
    let known = match name {
        "ENTER" => "Return",
        "ESC" => "Escape",
        "SPACE" => "Space",
        "TAB" => "Tab",
        "BACKSPACE" => "Backspace",
        "LEFT" => "←",
        "RIGHT" => "→",
        "UP" => "↑",
        "DOWN" => "↓",
        "SYSRQ" => "Print",
        "PAGEUP" => "Page Up",
        "PAGEDOWN" => "Page Down",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    if let Some(typed) = keycode(name).and_then(|code| {
        let keys = display.map_keycode(code + 8)?;
        let (_, key) = keys
            .into_iter()
            .find(|(at, _)| at.group() == 0 && at.level() == 0)?;
        key.to_unicode()
            .filter(|c| c.is_alphanumeric() || c.is_ascii_punctuation())
    }) {
        return typed.to_uppercase().to_string();
    }
    match name.strip_prefix("KP") {
        Some(digit) if digit.len() == 1 => format!("Keypad {digit}"),
        _ => {
            let mut name = name.to_lowercase();
            if let Some(first) = name.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            name
        }
    }
}

/// The kernel's numbers for the keys that type (linux/input-event-codes.h),
/// which stand in rows.
fn keycode(name: &str) -> Option<u32> {
    const ROWS: [(u32, &[&str]); 4] = [
        (
            2,
            &[
                "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "MINUS", "EQUAL",
            ],
        ),
        (
            16,
            &[
                "Q",
                "W",
                "E",
                "R",
                "T",
                "Y",
                "U",
                "I",
                "O",
                "P",
                "LEFTBRACE",
                "RIGHTBRACE",
            ],
        ),
        (
            30,
            &[
                "A",
                "S",
                "D",
                "F",
                "G",
                "H",
                "J",
                "K",
                "L",
                "SEMICOLON",
                "APOSTROPHE",
                "GRAVE",
            ],
        ),
        (
            43,
            &[
                "BACKSLASH",
                "Z",
                "X",
                "C",
                "V",
                "B",
                "N",
                "M",
                "COMMA",
                "DOT",
                "SLASH",
            ],
        ),
    ];
    if name == "102ND" {
        return Some(86);
    }
    ROWS.iter().find_map(|(first, names)| {
        let at = names.iter().position(|other| *other == name)?;
        Some(first + at as u32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_apple_keyboards() {
        let device = |vendor: &str, name: &str| {
            format!(
                "I: Bus=0003 Vendor={vendor} Product=1\nN: Name=\"{name}\"\nH: Handlers=sysrq kbd event3\n"
            )
        };
        assert!(has_apple_keyboard(&device("05ac", "Magic Keyboard")));
        assert!(has_apple_keyboard(&device("0000", "Apple MTP keyboard")));
        assert!(has_apple_keyboard(&device(
            "3434",
            "Keychron Keychron K2 HE Keyboard"
        )));
        assert!(!has_apple_keyboard(&device("046d", "Logitech Keyboard")));
        // Two devices, and only the mouse is Apple's.
        let both = [device("05ac", "Magic Mouse"), device("046d", "Keyboard")].join("\n");
        assert!(!has_apple_keyboard(&both));
    }

    #[test]
    fn key_numbers() {
        assert_eq!(keycode("1"), Some(2));
        assert_eq!(keycode("RIGHTBRACE"), Some(27));
        assert_eq!(keycode("GRAVE"), Some(41));
        assert_eq!(keycode("SLASH"), Some(53));
        assert_eq!(keycode("F1"), None);
    }
}
