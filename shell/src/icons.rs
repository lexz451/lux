//! The desktop's icon theme: app icons on tiles, which lux-tiles makes (tiles/). Programs
//! that ask for an app's icon by name get its tile from GTK. For the others, an icon given
//! as a file and one that isn't only an app's (`user-trash`), `tiled` finds it.

use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::palette;

/// The theme lux-tiles makes. Its name is seen where a theme is chosen.
pub const TILES: &str = "Tiles";
/// In the theme's folder: what each tile was made from, written after all of them.
pub const SOURCES: &str = "sources";

/// The theme for who hasn't picked one.
pub fn default_theme() -> &'static str {
    palette::value("icons", "theme")
}

/// Where lux-tiles puts the theme.
pub fn folder() -> PathBuf {
    glib::user_data_dir().join("icons").join(TILES)
}

/// The name of a tile that can't have its icon's: of a file, by its path, or of an icon
/// that is used elsewhere too and must stay as it is there. FNV-1a, which stays the same.
pub fn alias(icon: &str) -> String {
    format!("tile-{:016x}", hash(icon.as_bytes()))
}

pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The icon, or its tile where only `alias` leads to it and the user's theme has it.
pub fn tiled(theme: &gtk::IconTheme, icon: &gio::Icon) -> gio::Icon {
    let name = if let Some(file) = icon.downcast_ref::<gio::FileIcon>() {
        file.file().path().map(|path| path.display().to_string())
    } else {
        let names = icon.downcast_ref::<gio::ThemedIcon>().map(|i| i.names());
        names.and_then(|names| Some(names.first()?.to_string()))
    };
    match name.map(|name| alias(&name)) {
        Some(tile) if theme.has_icon(&tile) => gio::ThemedIcon::new(&tile).upcast(),
        _ => icon.clone(),
    }
}

/// `tiled` with the display's theme.
pub fn app_icon(icon: &gio::Icon) -> gio::Icon {
    match gdk::Display::default() {
        Some(display) => tiled(&gtk::IconTheme::for_display(&display), icon),
        None => icon.clone(),
    }
}

/// Call `changed` when there are other icons now: the user picked another theme, or
/// lux-tiles made new ones. GTK alone would find those only at some later moment. For as
/// long as the program runs.
pub fn follow(display: &gdk::Display, changed: impl Fn() + 'static) {
    let theme = gtk::IconTheme::for_display(display);
    theme.connect_changed(move |_| changed());
    let sources = gio::File::for_path(folder().join(SOURCES));
    let monitor =
        match sources.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
            Ok(monitor) => monitor,
            Err(err) => return eprintln!("watching the icons: {err}"),
        };
    monitor.connect_changed(move |_, _, _, _| {
        // Setting it, also to the same, is what makes GTK read all themes again.
        let path = theme.search_path();
        let path: Vec<_> = path.iter().map(PathBuf::as_path).collect();
        theme.set_search_path(&path);
    });
    // Kept for as long as the program runs, or it would stop reporting.
    std::mem::forget(monitor);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_keeps_its_name() {
        // Another one would leave the dock without the tiles made before.
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(alias("/usr/share/pixmaps/slack.png").len(), 21);
        assert_ne!(alias("user-trash"), alias("user-trash-full"));
    }

    #[test]
    fn the_palette_names_a_theme() {
        assert!(!default_theme().is_empty());
        assert!(!palette::value("icons", "base").is_empty());
    }
}
