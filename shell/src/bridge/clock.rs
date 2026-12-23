//! 12 or 24 hours for Vicinae's clock, which doesn't read GNOME's setting. In
//! a file of its own, which Lux's settings for Vicinae import (theme/generate.py):
//! Vicinae reads it again when it changes. A format in the user's
//! `settings.json` wins.

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::clock_format::{KEY, SCHEMA, twelve_hours};
use serde_json::json;

use crate::accent::replace;

/// Runs until the process ends.
pub async fn run() {
    let settings = gio::Settings::new(SCHEMA);
    write(&settings);
    settings.connect_changed(Some(KEY), |settings, _| write(settings));
    std::future::pending::<()>().await;
}

fn write(settings: &gio::Settings) {
    let file = glib::user_config_dir().join("vicinae/lux-clock.json");
    // Qt's letters, not GLib's.
    let format = match twelve_hours(settings) {
        true => "h:mm AP",
        false => "HH:mm",
    };
    let text = json!({"launcher_window": {"clock": {"format": format}}});
    if let Err(err) = replace(&file, format!("{text}\n").as_bytes()) {
        eprintln!("lux-bridge: {}: {err}", file.display());
    }
}
