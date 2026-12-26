//! See-through app windows, off unless chosen: `~/.config/lux/windows.ini`, which
//! Lux's settings write (`settings/pages` builds this same file) and lux-bridge
//! follows.

use std::path::PathBuf;

use gtk::glib;

use crate::ini;

const GROUP: &str = "windows";
const KEY: &str = "see-through";

pub fn path() -> PathBuf {
    ini::path("windows.ini")
}

pub fn see_through() -> bool {
    std::fs::read_to_string(path()).is_ok_and(|text| parse(&text))
}

pub fn set_see_through(on: bool) -> Result<(), String> {
    ini::edit(&path(), |file| file.set_boolean(GROUP, KEY, on))
}

fn parse(text: &str) -> bool {
    let file = glib::KeyFile::new();
    file.load_from_data(text, glib::KeyFileFlags::NONE).is_ok()
        && file.boolean(GROUP, KEY).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn is_off_unless_chosen() {
        assert!(parse("[windows]\nsee-through=true\n"));
        assert!(!parse("[windows]\nsee-through=false\n"));
        assert!(!parse("[windows]\nsee-through=perhaps\n"));
        assert!(!parse("[windows]\n"));
        assert!(!parse("see-through=true"));
        assert!(!parse(""));
    }
}
