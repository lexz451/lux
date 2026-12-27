//! The dock's settings and pinned apps: `~/.config/lux/dock.ini`, written
//! when they change from the dock's menu or by dragging, and from the Dock page
//! in Lux's settings (`settings/pages`), which builds this same file.

use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::ini;

const GROUP: &str = "dock";

const BROWSER: &str = "brave-origin.desktop";

/// Pinned until the user changes it; the ones that aren't installed don't
/// show.
const DEFAULT_PINNED: &[&str] = &[
    "org.gnome.Nautilus.desktop",
    BROWSER,
    "io.github.c9dev.PenguinMail.desktop",
    "io.github.taara_apps.Din.desktop",
    "org.gnome.Ptyxis.desktop",
    "org.gnome.TextEditor.desktop",
    "io.github.lexz451.Lux.Settings.desktop",
];

pub const SIZES: &[(&str, i32)] = &[("Small", 36), ("Medium", 44), ("Large", 64)];

/// When the dock slides off the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hide {
    /// Never: windows are kept off it, as with the panel.
    Never,
    /// While a window overlaps it.
    Dodge,
    /// Always, until the pointer touches the bottom edge.
    Always,
}

impl Hide {
    pub fn name(self) -> &'static str {
        match self {
            Hide::Never => "never",
            Hide::Dodge => "dodge",
            Hide::Always => "always",
        }
    }

    pub fn parse(name: &str) -> Option<Hide> {
        [Hide::Never, Hide::Dodge, Hide::Always]
            .into_iter()
            .find(|hide| hide.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Desktop file IDs, in order.
    pub pinned: Vec<String>,
    pub hide: Hide,
    pub icon_size: i32,
    pub magnify: bool,
    /// Whether pictures of an app's windows show over its icon.
    pub previews: bool,
    /// Whether the trash is at its end.
    pub trash: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            pinned: DEFAULT_PINNED
                .iter()
                .map(|id| or_other_browser(id))
                .collect(),
            hide: Hide::Never,
            icon_size: 44,
            magnify: false,
            previews: true,
            trash: true,
        }
    }
}

/// The app itself, or without Lux's browser the one that opens web links.
fn or_other_browser(id: &str) -> String {
    let there = |app: &gio::AppInfo| app.id().is_some_and(|other| other == id);
    if id == BROWSER && !gio::AppInfo::all().iter().any(there) {
        let other = gio::AppInfo::default_for_uri_scheme("https").and_then(|app| app.id());
        if let Some(other) = other {
            return other.into();
        }
    }
    id.to_owned()
}

impl Config {
    pub fn load() -> Config {
        match std::fs::read_to_string(path()) {
            Ok(text) => Config::parse(&text),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) {
        let path = path();
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                glib::file_set_contents(&path, self.text().as_bytes())
                    .map_err(std::io::Error::other)
            });
        if let Err(err) = result {
            eprintln!("lux-dock: saving {}: {err}", path.display());
        }
    }

    /// Missing or invalid values keep their defaults.
    fn parse(text: &str) -> Config {
        let mut config = Config::default();
        let file = glib::KeyFile::new();
        if let Err(err) = file.load_from_data(text, glib::KeyFileFlags::NONE) {
            eprintln!("lux-dock: {}: {err}", path().display());
            return config;
        }
        if let Ok(pinned) = file.string_list(GROUP, "pinned") {
            config.pinned = pinned.iter().map(|id| id.to_string()).collect();
        }
        if let Some(hide) = file
            .string(GROUP, "hide")
            .ok()
            .and_then(|s| Hide::parse(&s))
        {
            config.hide = hide;
        }
        if let Ok(size) = file.integer(GROUP, "icon-size") {
            config.icon_size = size.clamp(24, 96);
        }
        if let Ok(magnify) = file.boolean(GROUP, "magnify") {
            config.magnify = magnify;
        }
        if let Ok(previews) = file.boolean(GROUP, "previews") {
            config.previews = previews;
        }
        if let Ok(trash) = file.boolean(GROUP, "trash") {
            config.trash = trash;
        }
        config
    }

    fn text(&self) -> String {
        let file = glib::KeyFile::new();
        let pinned: String = self
            .pinned
            .iter()
            .map(|id| format!("{};", id.replace('\\', "\\\\").replace(';', "\\;")))
            .collect();
        file.set_value(GROUP, "pinned", &pinned);
        file.set_string(GROUP, "hide", self.hide.name());
        file.set_integer(GROUP, "icon-size", self.icon_size);
        file.set_boolean(GROUP, "magnify", self.magnify);
        file.set_boolean(GROUP, "previews", self.previews);
        file.set_boolean(GROUP, "trash", self.trash);
        file.to_data().to_string()
    }
}

fn path() -> PathBuf {
    ini::path("dock.ini")
}

/// Call `changed` when the file changes, whoever wrote it, for as long as the
/// monitor returned is kept.
pub fn watch(changed: impl Fn() + 'static) -> Option<gio::FileMonitor> {
    ini::watch(&path(), changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let config = Config {
            pinned: vec!["a.desktop".into(), "b;\\ c.desktop".into()],
            hide: Hide::Always,
            icon_size: 64,
            magnify: false,
            previews: false,
            trash: false,
        };
        assert_eq!(Config::parse(&config.text()), config);
        let empty = Config {
            pinned: vec![],
            ..config
        };
        assert_eq!(Config::parse(&empty.text()), empty);
    }

    #[test]
    fn bad_values_keep_defaults() {
        let config = Config::parse("[dock]\nhide=sometimes\nicon-size=9999\nmagnify=7\n");
        assert_eq!(config.hide, Hide::Never);
        assert_eq!(config.icon_size, 96);
        assert!(!config.magnify);
        assert_eq!(Config::parse("not a key file"), Config::default());
    }
}
