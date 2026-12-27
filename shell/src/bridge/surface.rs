//! How see-through the launcher is: as the shell's surfaces (surface.rs in the
//! library), 70% while the compositor limits the brightness of the blur, else 92%.
//! In a file of its own, which Lux's settings for Vicinae import
//! (theme/generate.py), as the clock's. An opacity in the user's `settings.json`
//! wins.

use gtk::glib;
use lux_shell::wayfire;
use serde_json::json;

use crate::accent::replace;

/// Runs until the process ends.
pub async fn run() {
    // First what can be read without the plugin: the file may be of a session
    // that had it.
    write(false);
    if let Err(err) = wayfire::watch_glass(|glass| write(glass.limit)).await {
        eprintln!("lux-bridge: the launcher stays at 92%: {err}");
    }
    write(false);
    std::future::pending::<()>().await;
}

fn write(limit: bool) {
    let file = glib::user_config_dir().join("vicinae/lux-surface.json");
    let opacity = if limit { 0.7 } else { 0.92 };
    let text = json!({"launcher_window": {"opacity": opacity}});
    if let Err(err) = replace(&file, format!("{text}\n").as_bytes()) {
        eprintln!("lux-bridge: {}: {err}", file.display());
    }
}
