//! Whether the panel is as high as the screen's notch, on a MacBook that has one:
//! `~/.config/lux/panel.ini`, which Lux's settings write (`settings/pages` builds this
//! same file) and the panel follows.
//!
//! ```ini
//! [panel]
//! match-notch=true
//! ```

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::ini;

const GROUP: &str = "panel";
const KEY: &str = "match-notch";

pub fn path() -> PathBuf {
    ini::path("panel.ini")
}

pub fn match_notch() -> bool {
    std::fs::read_to_string(path()).is_ok_and(|text| parse(&text))
}

pub fn set_match_notch(on: bool) -> Result<(), String> {
    ini::edit(&path(), |file| file.set_boolean(GROUP, KEY, on))
}

fn parse(text: &str) -> bool {
    let file = glib::KeyFile::new();
    file.load_from_data(text, glib::KeyFileFlags::NONE).is_ok()
        && file.boolean(GROUP, KEY).unwrap_or(false)
}

/// The notch's height in the screen's own pixels, as the firmware tells it. None on
/// a computer without one.
pub fn notch() -> Option<i32> {
    let soc = Path::new("/sys/firmware/devicetree/base/soc");
    let file = std::fs::read_dir(soc)
        .ok()?
        .flatten()
        .map(|dcp| dcp.path().join("apple,notch-height"))
        .find(|file| file.exists())?;
    let bytes: [u8; 4] = std::fs::read(file).ok()?.try_into().ok()?;
    i32::try_from(u32::from_be_bytes(bytes))
        .ok()
        .filter(|h| *h > 0)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn is_off_unless_chosen() {
        assert!(parse("[panel]\nmatch-notch=true\n"));
        assert!(!parse("[panel]\nmatch-notch=perhaps\n"));
        assert!(!parse("[panel]\n"));
        assert!(!parse(""));
    }
}
