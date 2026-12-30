//! What the top bar shows, and whether it is as high as the screen's notch, on a
//! MacBook that has one: `~/.config/lux/panel.ini`, which Lux's settings write
//! (`settings/pages` builds this same file) and the panel follows.
//!
//! ```ini
//! [panel]
//! match-notch=true
//! agents=true
//! music=true
//! weather=false
//! ```

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::ini;

const GROUP: &str = "panel";
const KEY: &str = "match-notch";

/// Something that can be left out of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Agents,
    Music,
    Weather,
}

impl Item {
    fn key(self) -> &'static str {
        match self {
            Item::Agents => "agents",
            Item::Music => "music",
            Item::Weather => "weather",
        }
    }
}

pub fn path() -> PathBuf {
    ini::path("panel.ini")
}

pub fn match_notch() -> bool {
    std::fs::read_to_string(path()).is_ok_and(|text| parse(&text))
}

pub fn set_match_notch(on: bool) -> Result<(), String> {
    ini::edit(&path(), |file| file.set_boolean(GROUP, KEY, on))
}

/// There unless it was left out.
pub fn shows(item: Item) -> bool {
    std::fs::read_to_string(path()).map_or(true, |text| parse_shows(&text, item))
}

pub fn set_shows(item: Item, on: bool) -> Result<(), String> {
    ini::edit(&path(), |file| file.set_boolean(GROUP, item.key(), on))
}

fn parse_shows(text: &str, item: Item) -> bool {
    let file = glib::KeyFile::new();
    file.load_from_data(text, glib::KeyFileFlags::NONE).is_err()
        || file.boolean(GROUP, item.key()).unwrap_or(true)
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
    use super::{Item, parse, parse_shows};

    #[test]
    fn is_off_unless_chosen() {
        assert!(parse("[panel]\nmatch-notch=true\n"));
        assert!(!parse("[panel]\nmatch-notch=perhaps\n"));
        assert!(!parse("[panel]\n"));
        assert!(!parse(""));
    }

    #[test]
    fn items_are_there_unless_left_out() {
        let weather = |text| parse_shows(text, Item::Weather);
        assert!(!weather("[panel]\nweather=false\n"));
        assert!(weather("[panel]\nweather=true\n"));
        assert!(weather("[panel]\nweather=perhaps\n"));
        assert!(weather("[panel]\nmatch-notch=true\n"));
        assert!(parse_shows("[panel]\nweather=false\n", Item::Music));
        assert!(weather("") && weather("not a key file"));
    }
}
