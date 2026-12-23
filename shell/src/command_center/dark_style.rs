//! Dark style tile. It sets GNOME's `color-scheme` setting, which libadwaita
//! apps follow, switches the shell itself, and switches the title bars
//! Wayfire draws (lux-decoration, for apps that don't draw their own). This
//! works in a real Lux session and in `dev/nested.sh`'s, which has settings of
//! its own (`crate::own_settings`). GTK3 apps don't know `color-scheme`, so
//! `gtk-theme` is kept on the light or dark adw-gtk3 to match (Lux's version of
//! it, which lux-bridge puts in place: bridge/accent.rs). All of it
//! follows the setting, so a style chosen in Settings does the same. Run any
//! other way it only prints what it would do: the setting is the host user's.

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

    let settings = follow();

    let after = Rc::clone(&refresh);
    tile.connect_clicked(move || {
        // Keeps the settings object, and with it the signal, alive.
        let _ = &settings;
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
}

/// Match the setting now and whenever it changes.
fn follow() -> Option<gio::Settings> {
    let settings = interface_settings().filter(|_| crate::own_settings())?;
    // Title bars start in the config file's style.
    set_title_bars(is_dark());
    set_gtk3_theme(&settings);
    settings.connect_changed(Some("color-scheme"), |settings, _| {
        let dark = is_dark();
        set_title_bars(dark);
        set_gtk3_theme(settings);
        // The shell follows right away, without waiting for the settings portal.
        adw::StyleManager::default().set_color_scheme(if dark {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        });
    });
    Some(settings)
}

/// A theme that isn't Lux's or GTK3's default is the user's choice and stays.
fn set_gtk3_theme(settings: &gio::Settings) {
    if !std::path::Path::new("/usr/share/themes/adw-gtk3").exists() {
        return;
    }
    let current = settings.string("gtk-theme");
    if let Some(theme) = gtk3_theme(&current, is_dark())
        && current != theme
        && let Err(err) = settings.set_string("gtk-theme", theme)
    {
        eprintln!("lux-shell: dark style: GTK3 theme: {err}");
    }
}

/// The GTK3 theme for a style, or None to leave `current` alone.
fn gtk3_theme(current: &str, dark: bool) -> Option<&'static str> {
    matches!(
        current,
        "" | "Adwaita" | "Adwaita-dark" | "adw-gtk3" | "adw-gtk3-dark"
            // lux-bridge's, for a moment.
            | "lux-reload" | "lux-reload-dark"
    )
    .then_some(if dark { "adw-gtk3-dark" } else { "adw-gtk3" })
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

#[cfg(test)]
mod tests {
    use super::gtk3_theme;

    #[test]
    fn gtk3_follows_unless_the_user_chose_a_theme() {
        assert_eq!(gtk3_theme("Adwaita", false), Some("adw-gtk3"));
        assert_eq!(gtk3_theme("adw-gtk3", true), Some("adw-gtk3-dark"));
        assert_eq!(gtk3_theme("lux-reload", true), Some("adw-gtk3-dark"));
        assert_eq!(gtk3_theme("Yaru", true), None);
        assert_eq!(gtk3_theme("HighContrast", true), None);
    }
}
