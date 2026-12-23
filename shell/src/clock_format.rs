//! 12 or 24 hours, as chosen in Settings (GNOME's `clock-format`). Lux's own
//! default, 12 hours, is in session/20_lux.gschema.override.

use gtk::gio;
use gtk::prelude::*;

pub const SCHEMA: &str = "org.gnome.desktop.interface";
pub const KEY: &str = "clock-format";

pub fn twelve_hours(settings: &gio::Settings) -> bool {
    settings.string(KEY) == "12h"
}
