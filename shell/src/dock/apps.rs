//! Desktop files: finding one, and starting apps.

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gio, glib};
pub use lux_shell::apps::find;

pub fn by_id(id: &str) -> Option<DesktopAppInfo> {
    DesktopAppInfo::new(id)
}

/// Start an app, or open files with it.
pub fn launch(app: &DesktopAppInfo, files: &[gio::File]) {
    if let Err(err) = app.launch(files, context().as_ref()) {
        report(app, &err);
    }
}

/// Open another window: the app's own "New Window" action if it has one,
/// since starting it again may only focus the window it has.
pub fn new_window(app: &DesktopAppInfo) {
    match new_window_action(app) {
        Some(action) => app.launch_action(&action, context().as_ref()),
        None => launch(app, &[]),
    }
}

pub fn new_window_action(app: &DesktopAppInfo) -> Option<glib::GString> {
    app.list_actions().into_iter().find(|action| {
        action
            .replace(['-', '_'], "")
            .eq_ignore_ascii_case("newwindow")
    })
}

pub fn launch_action(app: &DesktopAppInfo, action: &str) {
    app.launch_action(action, context().as_ref());
}

/// Lets the started app take the focus (xdg-activation), and puts it in a scope
/// of its own.
pub fn context() -> Option<gtk::gdk::AppLaunchContext> {
    let context = gtk::gdk::Display::default()?.app_launch_context();
    lux_shell::scope::follow(context.upcast_ref());
    Some(context)
}

fn report(app: &DesktopAppInfo, err: &glib::Error) {
    eprintln!("lux-dock: starting {}: {err}", app.name());
}
