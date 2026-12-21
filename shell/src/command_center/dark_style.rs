//! Dark style tile. In a real Lux session (`LUX_SESSION=1`) it sets GNOME's
//! `color-scheme` setting, which libadwaita apps follow, switches the shell
//! itself, and switches labwc's title bars between the Lux and Lux-dark
//! themes in its rc.xml. Nested it only prints what it would do: the setting
//! is the host user's own, which nested runs must never change.

use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;

use super::Refresh;
use super::tile::Tile;

const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const LIGHT_THEME: &str = "<name>Lux</name>";
const DARK_THEME: &str = "<name>Lux-dark</name>";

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

    let after = Rc::clone(&refresh);
    tile.connect_clicked(move || {
        set_dark(!is_dark());
        after();
    });

    (tile, refresh)
}

fn is_dark() -> bool {
    match interface_settings() {
        Some(settings) if crate::real_session() => settings.string("color-scheme") == "prefer-dark",
        _ => adw::StyleManager::default().is_dark(),
    }
}

fn set_dark(dark: bool) {
    let scheme = if dark { "prefer-dark" } else { "default" };
    if !crate::real_session() {
        eprintln!(
            "lux-shell: dark style: would set color-scheme to {scheme}, but LUX_SESSION isn't 1"
        );
        return;
    }
    if let Some(settings) = interface_settings()
        && let Err(err) = settings.set_string("color-scheme", scheme)
    {
        eprintln!("lux-shell: dark style: {err}");
    }
    // The shell follows right away, without waiting for the settings portal.
    adw::StyleManager::default().set_color_scheme(if dark {
        adw::ColorScheme::ForceDark
    } else {
        adw::ColorScheme::ForceLight
    });
    if let Err(err) = switch_labwc_theme(dark) {
        eprintln!("lux-shell: dark style: labwc theme: {err}");
    }
}

/// GNOME's interface settings, if the schema is installed (a missing schema
/// would abort `gio::Settings::new`).
fn interface_settings() -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(INTERFACE_SCHEMA, true)?;
    Some(gio::Settings::new(INTERFACE_SCHEMA))
}

/// Point labwc's rc.xml at the light or dark theme and have labwc reload it.
fn switch_labwc_theme(dark: bool) -> std::io::Result<()> {
    let path = gtk::glib::user_config_dir().join("labwc").join("rc.xml");
    let xml = std::fs::read_to_string(&path)?;
    if let Some(xml) = with_theme(&xml, dark) {
        std::fs::write(&path, xml)?;
        std::process::Command::new("labwc")
            .arg("--reconfigure")
            .spawn()?;
    }
    Ok(())
}

/// rc.xml with the theme name switched, or None if it's already right.
fn with_theme(xml: &str, dark: bool) -> Option<String> {
    let (from, to) = if dark {
        (LIGHT_THEME, DARK_THEME)
    } else {
        (DARK_THEME, LIGHT_THEME)
    };
    xml.contains(from).then(|| xml.replacen(from, to, 1))
}

#[cfg(test)]
mod tests {
    use super::with_theme;

    #[test]
    fn switches_the_theme_name_both_ways() {
        let light = "<theme>\n  <name>Lux</name>\n</theme>";
        let dark = "<theme>\n  <name>Lux-dark</name>\n</theme>";
        assert_eq!(with_theme(light, true).as_deref(), Some(dark));
        assert_eq!(with_theme(dark, false).as_deref(), Some(light));
        assert_eq!(with_theme(dark, true), None);
    }
}
