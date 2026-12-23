//! Desktop files: finding the one a window belongs to, and starting apps.

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gio, glib};

/// The app a window's app ID names: its desktop file is `<app ID>.desktop`,
/// or names the ID as its StartupWMClass, or ends in it
/// (`org.gnome.Nautilus` for `nautilus`).
pub fn find(app_id: &str) -> Option<DesktopAppInfo> {
    if app_id.is_empty() {
        return None;
    }
    if let Some(app) = [app_id.to_owned(), app_id.to_lowercase()]
        .iter()
        .find_map(|id| by_id(&format!("{id}.desktop")))
    {
        return Some(app);
    }
    let apps: Vec<DesktopAppInfo> = gio::AppInfo::all()
        .into_iter()
        .filter_map(|app| app.downcast().ok())
        .collect();
    let same = |name: &str| name.eq_ignore_ascii_case(app_id);
    apps.iter()
        .find(|app| app.startup_wm_class().is_some_and(|class| same(&class)))
        .or_else(|| {
            apps.iter()
                .find(|app| app.id().is_some_and(|id| same(last_part(&id))))
        })
        .cloned()
}

pub fn by_id(id: &str) -> Option<DesktopAppInfo> {
    DesktopAppInfo::new(id)
}

/// `Nautilus` in `org.gnome.Nautilus.desktop`.
fn last_part(id: &str) -> &str {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    id.rsplit('.').next().unwrap_or(id)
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

#[cfg(test)]
mod tests {
    use super::last_part;

    #[test]
    fn last_part_of_ids() {
        assert_eq!(last_part("org.gnome.Nautilus.desktop"), "Nautilus");
        assert_eq!(last_part("foot.desktop"), "foot");
        assert_eq!(last_part(""), "");
    }
}
