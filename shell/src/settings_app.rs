//! Lux's settings (settings/), a program of its own that may be missing.

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gio, glib};

const ID: &str = "io.github.lexz451.Lux.Settings.desktop";

pub fn find() -> Option<DesktopAppInfo> {
    DesktopAppInfo::new(ID)
}

/// Open one of its pages, by its name, or the one it was last on with none.
pub fn open(page: &str, context: &gio::AppLaunchContext) {
    // Its desktop file has no way to name a page.
    let opened = find()
        .and_then(|app| app.executable())
        .and_then(|program| {
            let command = format!("{} {page}", glib::shell_quote(program).to_string_lossy());
            let flags = gio::AppInfoCreateFlags::SUPPORTS_STARTUP_NOTIFICATION;
            gio::AppInfo::create_from_commandline(command, Some("Settings"), flags).ok()
        })
        .map(|app| app.launch(&[], Some(context)));
    if let Some(Err(err)) = opened {
        eprintln!("lux: settings: {err}");
    }
}
