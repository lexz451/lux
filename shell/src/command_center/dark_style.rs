//! Dark style tile. It sets GNOME's `color-scheme` setting, which libadwaita
//! apps follow, switches the shell itself, and switches the title bars
//! Wayfire draws (lux-decoration, for apps that don't draw their own). This
//! works in a real Lux session and in `dev/nested.sh`'s, which has settings of
//! its own (`crate::own_settings`). Run any other way it only prints what it
//! would do: the setting is the host user's.

use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;

use super::Refresh;
use super::tile::Tile;

const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";

pub fn tile() -> (Tile, Refresh) {
    let tile = Tile::new("weather-clear-night-symbolic", "Dark Style", false);

    let refresh: Refresh = Rc::new({
        let tile = tile.clone();
        move || {
            let dark = is_dark();
            tile.set_active(dark);
            tile.set_subtitle(if dark { "On" } else { "Off" });
        }
    });

    // Title bars start in the config file's style; match the setting.
    if crate::own_settings() {
        set_title_bars(is_dark());
    }

    let after = Rc::clone(&refresh);
    tile.connect_clicked(move || {
        set_dark(!is_dark());
        after();
    });

    (tile, refresh)
}

fn is_dark() -> bool {
    match interface_settings() {
        Some(settings) if crate::own_settings() => settings.string("color-scheme") == "prefer-dark",
        _ => adw::StyleManager::default().is_dark(),
    }
}

fn set_dark(dark: bool) {
    let scheme = if dark { "prefer-dark" } else { "default" };
    if !crate::own_settings() {
        eprintln!(
            "lux-shell: dark style: would set color-scheme to {scheme}, but neither LUX_SESSION nor LUX_NESTED is 1"
        );
        return;
    }
    if let Some(settings) = interface_settings()
        && let Err(err) = settings.set_string("color-scheme", scheme)
    {
        eprintln!("lux-shell: dark style: {err}");
    }
    set_title_bars(dark);
    // The shell follows right away, without waiting for the settings portal.
    adw::StyleManager::default().set_color_scheme(if dark {
        adw::ColorScheme::ForceDark
    } else {
        adw::ColorScheme::ForceLight
    });
}

fn set_title_bars(dark: bool) {
    let scheme = if dark { "dark" } else { "light" };
    if let Err(err) = lux_shell::wayfire::set_options(&[("lux-decoration/color_scheme", scheme)]) {
        eprintln!("lux-shell: dark style: title bars: {err}");
    }
}

/// GNOME's interface settings, if the schema is installed (a missing schema
/// would abort `gio::Settings::new`).
fn interface_settings() -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(INTERFACE_SCHEMA, true)?;
    Some(gio::Settings::new(INTERFACE_SCHEMA))
}
