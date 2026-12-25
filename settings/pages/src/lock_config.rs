//! The lock screen's settings: `~/.config/lux/lock.ini`, which
//! `session/lux-lock` reads. session/README.md describes them.

use std::path::PathBuf;

use gtk::glib;

use crate::ini;

const GROUP: &str = "lock";

/// All in seconds, 0 for never.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub on_battery: u32,
    pub on_mains: u32,
    pub screen_off: u32,
    pub sleep_on_battery: u32,
}

impl Default for Config {
    /// The same as in `lux-lock`.
    fn default() -> Self {
        Config {
            on_battery: 300,
            on_mains: 600,
            screen_off: 30,
            sleep_on_battery: 0,
        }
    }
}

impl Config {
    pub fn load() -> Config {
        match std::fs::read_to_string(path()) {
            Ok(text) => Config::parse(&text),
            Err(_) => Config::default(),
        }
    }

    /// Missing or invalid values keep their defaults.
    fn parse(text: &str) -> Config {
        let mut config = Config::default();
        let file = glib::KeyFile::new();
        if let Err(err) = file.load_from_data(text, glib::KeyFileFlags::NONE) {
            eprintln!("lux-settings: {}: {err}", path().display());
            return config;
        }
        for (key, value) in [
            ("on-battery", &mut config.on_battery),
            ("on-mains", &mut config.on_mains),
            ("screen-off", &mut config.screen_off),
            ("sleep-on-battery", &mut config.sleep_on_battery),
        ] {
            if let Some(seconds) = file.value(GROUP, key).ok().and_then(|text| seconds(&text)) {
                *value = seconds;
            }
        }
        config
    }

    /// Set the values that differ from `old`. The others may be missing from
    /// the file, and follow the defaults.
    fn write(&self, old: &Config, file: &glib::KeyFile) {
        for (key, new, old) in [
            ("on-battery", self.on_battery, old.on_battery),
            ("on-mains", self.on_mains, old.on_mains),
            ("screen-off", self.screen_off, old.screen_off),
            (
                "sleep-on-battery",
                self.sleep_on_battery,
                old.sleep_on_battery,
            ),
        ] {
            if new != old {
                file.set_value(GROUP, key, &new.to_string());
            }
        }
    }
}

/// Up to six digits, as `lux-lock` takes them.
fn seconds(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.len() <= 6 && text.bytes().all(|byte| byte.is_ascii_digit());
    if digits { text.parse().ok() } else { None }
}

/// Change some settings, and keep everything else in the file. False if that
/// failed.
pub fn save(change: impl FnOnce(&mut Config)) -> bool {
    let old = Config::load();
    let mut new = old.clone();
    change(&mut new);
    if new == old {
        return true;
    }
    let result = ini::edit(&path(), |file| new.write(&old, file));
    if let Err(err) = &result {
        eprintln!("lux-settings: saving {}: {err}", path().display());
    }
    result.is_ok()
}

pub fn path() -> PathBuf {
    ini::path("lock.ini")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_values_keep_defaults() {
        let config = Config::parse(
            "[lock]\non-battery=5 min\non-mains=1234567\nscreen-off=-1\nsleep-on-battery=\n",
        );
        assert_eq!(config, Config::default());
        assert_eq!(Config::parse("not a key file"), Config::default());
    }

    #[test]
    fn writes_only_what_changed() {
        let old = Config::default();
        let new = Config {
            on_mains: 0,
            sleep_on_battery: 900,
            ..old.clone()
        };
        let file = glib::KeyFile::new();
        new.write(&old, &file);
        assert_eq!(
            file.to_data().trim(),
            "[lock]\non-mains=0\nsleep-on-battery=900"
        );
        assert_eq!(Config::parse(&file.to_data()), new);
    }

    /// The script has its own copy of the names and the defaults.
    #[test]
    fn agrees_with_lux_lock() {
        let script = include_str!("../../../session/lux-lock");
        let config = Config::default();
        for (key, value) in [
            ("on-battery", config.on_battery),
            ("on-mains", config.on_mains),
            ("screen-off", config.screen_off),
            ("sleep-on-battery", config.sleep_on_battery),
        ] {
            assert!(script.contains(&format!("setting {key} {value};")), "{key}");
        }
    }
}
