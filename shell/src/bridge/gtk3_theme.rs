//! Has GTK 3 programs use adw-gtk3, which Lux has a version of (accent.rs), in the
//! place of GTK's own theme. A theme the user chose stays. adw-gtk3's light name
//! stays too: Lux's version is dark under both, and the setting is shared with the
//! user's other desktops, as is `color-scheme`, which Lux never writes.

use gtk::gio;
use gtk::prelude::*;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "gtk-theme";

/// Once, before accent.rs, which has the name changed for a moment.
pub fn set() {
    if !std::path::Path::new("/usr/share/themes/adw-gtk3-dark").exists() {
        return;
    }
    let settings = gio::Settings::new(SCHEMA);
    if let Some(theme) = instead_of(&settings.string(KEY))
        && let Err(err) = settings.set_string(KEY, theme)
    {
        eprintln!("lux-bridge: GTK 3 theme: {err}");
    }
}

/// What to put in the place of a theme, or None to leave it.
fn instead_of(theme: &str) -> Option<&'static str> {
    match theme {
        "" | "Adwaita" | "Adwaita-dark" => Some("adw-gtk3-dark"),
        // accent.rs's names, left behind by a crash.
        "lux-reload" => Some("adw-gtk3"),
        "lux-reload-dark" => Some("adw-gtk3-dark"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::instead_of;

    #[test]
    fn leaves_a_theme_the_user_chose() {
        assert_eq!(instead_of("Adwaita"), Some("adw-gtk3-dark"));
        assert_eq!(instead_of("lux-reload"), Some("adw-gtk3"));
        assert_eq!(instead_of("adw-gtk3"), None);
        assert_eq!(instead_of("adw-gtk3-dark"), None);
        assert_eq!(instead_of("Yaru"), None);
        assert_eq!(instead_of("HighContrast"), None);
    }
}
