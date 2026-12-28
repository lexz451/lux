//! Whether Cmd works as on macOS, on unless turned off: `~/.config/lux/keyboard.ini`,
//! which Lux's settings write (`settings/pages` builds this same file) and lux-bridge
//! follows.
//!
//! ```ini
//! [keyboard]
//! mac-shortcuts=false
//! ```

use std::path::PathBuf;

use gtk::glib;

use crate::ini;

const GROUP: &str = "keyboard";
const KEY: &str = "mac-shortcuts";

pub fn path() -> PathBuf {
    ini::path("keyboard.ini")
}

pub fn mac_shortcuts() -> bool {
    std::fs::read_to_string(path()).map_or(true, |text| parse(&text))
}

pub fn set_mac_shortcuts(on: bool) -> Result<(), String> {
    ini::edit(&path(), |file| file.set_boolean(GROUP, KEY, on))
}

fn parse(text: &str) -> bool {
    let file = glib::KeyFile::new();
    file.load_from_data(text, glib::KeyFileFlags::NONE).is_err()
        || file.boolean(GROUP, KEY).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn is_on_unless_turned_off() {
        assert!(!parse("[keyboard]\nmac-shortcuts=false\n"));
        assert!(parse("[keyboard]\nmac-shortcuts=true\n"));
        assert!(parse("[keyboard]\nmac-shortcuts=perhaps\n"));
        assert!(parse("mac-shortcuts=false"));
        assert!(parse(""));
    }
}
