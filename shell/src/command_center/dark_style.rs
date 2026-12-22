//! Dark style tile. It sets GNOME's `color-scheme` setting, which libadwaita
//! apps follow, switches the shell itself, and switches the title bars
//! Wayfire draws (lux-decoration, for apps that don't draw their own). This
//! works in a real Lux session and in `dev/nested.sh`'s, which has settings of
//! its own (`crate::own_settings`). GTK3 apps don't know `color-scheme`, so
//! `gtk-theme` is kept on the light or dark adw-gtk3 to match, whoever changes
//! the style. Run any other way it only prints what it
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
    let gtk3 = follow_with_gtk3();

    let after = Rc::clone(&refresh);
    tile.connect_clicked(move || {
        // Keeps the settings object, and with it the signal, alive.
        let _ = &gtk3;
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

/// Set the GTK3 theme now and whenever `color-scheme` changes. A theme that
/// isn't Lux's or GTK3's default is the user's choice and stays.
fn follow_with_gtk3() -> Option<gio::Settings> {
    if !crate::own_settings() || !std::path::Path::new("/usr/share/themes/adw-gtk3").exists() {
        return None;
    }
    let settings = interface_settings()?;
    let follow = |settings: &gio::Settings| {
        let current = settings.string("gtk-theme");
        let Some(theme) = gtk3_theme(&current, settings.string("color-scheme") == "prefer-dark")
        else {
            return;
        };
        if current != theme
            && let Err(err) = settings.set_string("gtk-theme", theme)
        {
            eprintln!("lux-shell: dark style: GTK3 theme: {err}");
        }
    };
    follow(&settings);
    settings.connect_changed(Some("color-scheme"), move |settings, _| follow(settings));
    Some(settings)
}

/// The GTK3 theme for a style, or None to leave `current` alone.
fn gtk3_theme(current: &str, dark: bool) -> Option<&'static str> {
    matches!(
        current,
        "" | "Adwaita" | "Adwaita-dark" | "adw-gtk3" | "adw-gtk3-dark"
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
        assert_eq!(gtk3_theme("Yaru", true), None);
    }
}
