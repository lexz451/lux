//! Do Not Disturb tile: GNOME's `show-banners` setting, off while Do Not
//! Disturb is on, as GNOME does it. Lux has no notification server yet; the
//! one to come reads this setting. Like dark style, it only changes in a
//! real Lux session (`LUX_SESSION=1`): nested, the setting is the host
//! user's own, so the tile only prints what it would do.

use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;

use super::Refresh;
use super::tile::Tile;

const SCHEMA: &str = "org.gnome.desktop.notifications";
const KEY: &str = "show-banners";

pub fn tile() -> (Tile, Refresh) {
    let tile = Tile::new("notifications-disabled-symbolic", "Do Not Disturb", false);

    let refresh: Refresh = Rc::new({
        let tile = tile.clone();
        move || match settings() {
            Some(settings) => {
                let on = !settings.boolean(KEY);
                tile.set_sensitive(true);
                tile.set_active(on);
                tile.set_subtitle(if on { "On" } else { "Off" });
            }
            None => {
                tile.set_sensitive(false);
                tile.set_subtitle("Unavailable");
            }
        }
    });

    let after = Rc::clone(&refresh);
    tile.connect_clicked(move || {
        let Some(settings) = settings() else {
            return;
        };
        let show_banners = !settings.boolean(KEY);
        if !crate::real_session() {
            eprintln!(
                "lux-shell: do not disturb: would set {KEY} to {show_banners}, but LUX_SESSION isn't 1"
            );
            return;
        }
        if let Err(err) = settings.set_boolean(KEY, show_banners) {
            eprintln!("lux-shell: do not disturb: {err}");
        }
        after();
    });

    (tile, refresh)
}

/// The notification settings, if the schema is installed (a missing schema
/// would abort `gio::Settings::new`).
fn settings() -> Option<gio::Settings> {
    gio::SettingsSchemaSource::default()?.lookup(SCHEMA, true)?;
    Some(gio::Settings::new(SCHEMA))
}
