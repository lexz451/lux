//! Finding the app a window belongs to.

use gio_unix::DesktopAppInfo;
use gtk::gio;
use gtk::prelude::*;

/// The app a window's app ID names: its desktop file is `<app ID>.desktop`,
/// or names the ID as its StartupWMClass, or ends in it
/// (`org.gnome.Nautilus` for `nautilus`).
pub fn find(app_id: &str) -> Option<DesktopAppInfo> {
    if app_id.is_empty() {
        return None;
    }
    if let Some(app) = [app_id.to_owned(), app_id.to_lowercase()]
        .iter()
        .find_map(|id| DesktopAppInfo::new(&format!("{id}.desktop")))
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

/// The app the user has for a type, such as text/calendar. Settings lists them under
/// Default Apps.
pub fn default_for(content_type: &str) -> Option<DesktopAppInfo> {
    let app = gio::AppInfo::default_for_type(content_type, false)?;
    app.downcast()
        .ok()
        .filter(|app: &DesktopAppInfo| app.should_show())
}

/// `Nautilus` in `org.gnome.Nautilus.desktop`.
fn last_part(id: &str) -> &str {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    id.rsplit('.').next().unwrap_or(id)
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
