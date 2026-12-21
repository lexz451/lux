//! App launcher: a search box over a list of installed apps, in a layer-shell
//! surface the size of its card, centered on the output.
//!
//! The `app.launcher` action opens and closes it. The panel's Apps button
//! uses it, and so does Wayfire's Super key (`session/wayfire.ini`), through
//! `gapplication action io.github.lexz451.Lux launcher`: GApplication exports
//! its actions on the session bus.
//!
//! Esc, launching an app, or focus moving elsewhere (a click on a window)
//! closes it. Enter
//! launches the selected app; Up and Down move the selection. Apps match by
//! name, then by the desktop file's Keywords or the command name.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};

/// Adds the `app.launcher` action, which toggles the launcher.
pub fn install(app: &adw::Application) {
    let launcher = Launcher::new(app);
    let action = gio::SimpleAction::new("launcher", None);
    action.connect_activate(move |_, _| launcher.toggle());
    app.add_action(&action);
}

#[derive(Clone)]
struct Launcher {
    window: gtk::ApplicationWindow,
    entry: gtk::SearchEntry,
    list: gtk::ListBox,
    scroll: gtk::ScrolledWindow,
    /// All apps to choose from, read again each time the launcher opens.
    apps: Rc<RefCell<Vec<gio::AppInfo>>>,
    /// The apps in the list, in row order.
    shown: Rc<RefCell<Vec<gio::AppInfo>>>,
}

impl Launcher {
    fn new(app: &adw::Application) -> Self {
        let window = gtk::ApplicationWindow::new(app);
        window.init_layer_shell();
        window.set_namespace(Some("lux-launcher"));
        window.add_css_class("lux-launcher");
        window.set_layer(Layer::Overlay);
        // No anchors: the compositor centers the surface, sized to the card.
        // On demand: it takes the keyboard when shown, and gives it up when
        // the user clicks a window, which closes the launcher (below).
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        // Keep the window when it's closed, so it can be shown again.
        window.set_hide_on_close(true);

        let entry = gtk::SearchEntry::new();
        entry.set_placeholder_text(Some("Search apps"));

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Browse);
        list.add_css_class("navigation-sidebar");

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_min_content_height(360);
        scroll.set_max_content_height(360);
        scroll.set_child(Some(&list));

        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("card");
        card.add_css_class("lux-launcher-card");
        // Room around the card for its shadow; the window itself is clear.
        card.set_margin_top(12);
        card.set_margin_bottom(12);
        card.set_margin_start(12);
        card.set_margin_end(12);
        card.set_size_request(480, -1);
        card.append(&entry);
        card.append(&scroll);
        window.set_child(Some(&card));

        let launcher = Launcher {
            window,
            entry,
            list,
            scroll,
            apps: Rc::default(),
            shown: Rc::default(),
        };
        launcher.connect_signals();
        launcher
    }

    fn connect_signals(&self) {
        let this = self.clone();
        self.entry.connect_search_changed(move |_| this.refilter());

        // Enter in the search box launches the selected app.
        let this = self.clone();
        self.entry.connect_activate(move |_| {
            if let Some(row) = this.list.selected_row() {
                this.launch(row.index());
            }
        });

        let this = self.clone();
        self.list
            .connect_row_activated(move |_, row| this.launch(row.index()));

        // Esc in the search box closes the launcher.
        let this = self.clone();
        self.entry.connect_stop_search(move |_| this.hide());

        // Up and Down move the selection while typing goes on in the entry.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            let step = match key {
                gdk::Key::Down => 1,
                gdk::Key::Up => -1,
                _ => return glib::Propagation::Proceed,
            };
            this.move_selection(step);
            glib::Propagation::Stop
        });
        self.entry.add_controller(keys);

        // Losing the keyboard (a click on a window) closes the launcher.
        // Clicks on the panel and the background don't move it: they take no
        // keyboard, so the Apps button still toggles.
        let this = self.clone();
        self.window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                this.hide();
            }
        });
    }

    fn toggle(&self) {
        if self.window.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    fn show(&self) {
        let mut apps: Vec<gio::AppInfo> = gio::AppInfo::all()
            .into_iter()
            .filter(|app| app.should_show())
            .collect();
        apps.sort_by_cached_key(|app| app.display_name().to_lowercase());
        *self.apps.borrow_mut() = apps;

        self.entry.set_text("");
        self.refilter();
        self.window.present();
        self.entry.grab_focus();
    }

    fn hide(&self) {
        self.window.set_visible(false);
    }

    /// Fill the list with the apps that match the search text, best first.
    fn refilter(&self) {
        let query = self.entry.text().trim().to_lowercase();
        let mut matches: Vec<(u8, gio::AppInfo)> = self
            .apps
            .borrow()
            .iter()
            .filter_map(|app| {
                let rank = rank(&app.display_name(), &terms(app), &query)?;
                Some((rank, app.clone()))
            })
            .collect();
        // Stable: within a rank the apps stay in alphabetical order.
        matches.sort_by_key(|(rank, _)| *rank);

        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for (_, app) in &matches {
            self.list.append(&row(app));
        }
        *self.shown.borrow_mut() = matches.into_iter().map(|(_, app)| app).collect();

        if let Some(first) = self.list.row_at_index(0) {
            self.list.select_row(Some(&first));
        }
    }

    fn move_selection(&self, step: i32) {
        let current = self.list.selected_row().map_or(0, |row| row.index());
        if let Some(row) = self.list.row_at_index(current + step) {
            self.list.select_row(Some(&row));
            self.scroll_to(&row);
        }
    }

    /// Scroll just enough to show the row.
    fn scroll_to(&self, row: &gtk::ListBoxRow) {
        let Some(bounds) = row.compute_bounds(&self.list) else {
            return;
        };
        let adj = self.scroll.vadjustment();
        let top = f64::from(bounds.y());
        let bottom = f64::from(bounds.y() + bounds.height());
        if top < adj.value() {
            adj.set_value(top);
        } else if bottom > adj.value() + adj.page_size() {
            adj.set_value(bottom - adj.page_size());
        }
    }

    fn launch(&self, index: i32) {
        let Some(app) = usize::try_from(index)
            .ok()
            .and_then(|i| self.shown.borrow().get(i).cloned())
        else {
            return;
        };
        let context = WidgetExt::display(&self.window).app_launch_context();
        if let Err(err) = app.launch(&[], Some(&context)) {
            eprintln!("lux-shell: launcher: {}: {err}", app.display_name());
        }
        self.hide();
    }
}

fn row(app: &gio::AppInfo) -> gtk::Box {
    let icon = match app.icon() {
        Some(icon) => gtk::Image::from_gicon(&icon),
        None => gtk::Image::from_icon_name("application-x-executable"),
    };
    icon.set_pixel_size(32);
    let name = gtk::Label::new(Some(&app.display_name()));
    name.set_xalign(0.0);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_top(4);
    row.set_margin_bottom(4);
    row.append(&icon);
    row.append(&name);
    row
}

/// Other words an app is found by, lowercased: the desktop file's Keywords
/// (e.g. "web" and "browser" for Firefox), and the command's file name, whole
/// and split at dashes and underscores (e.g. "gnome-text-editor", "text").
/// `DesktopAppInfo` comes from the gio-unix crate since GLib 2.86.
fn terms(app: &gio::AppInfo) -> Vec<String> {
    let mut terms: Vec<String> = app
        .downcast_ref::<gio_unix::DesktopAppInfo>()
        .map(|desktop| {
            desktop
                .keywords()
                .iter()
                .map(|k| k.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let path = app.executable();
    if let Some(file) = path.as_deref().and_then(|p| p.file_name()?.to_str()) {
        let file = file.to_lowercase();
        terms.extend(
            file.split(['-', '_'])
                .filter(|w| !w.is_empty())
                .map(str::to_string),
        );
        terms.push(file);
    }
    terms
}

/// How well an app matches the lowercased search text: lower is better, None
/// is no match. The name beats the other terms, and a match at the start of
/// a word beats one inside it.
fn rank(name: &str, terms: &[String], query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    if name.starts_with(query) {
        Some(0)
    } else if name.split_whitespace().any(|word| word.starts_with(query)) {
        Some(1)
    } else if name.contains(query) {
        Some(2)
    } else if terms.iter().any(|w| w.starts_with(query)) {
        Some(3)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::rank;

    #[test]
    fn ranks_name_start_then_word_then_inside_then_terms() {
        let none: [String; 0] = [];
        let firefox = [
            "web".to_string(),
            "browser".to_string(),
            "firefox".to_string(),
        ];
        assert_eq!(rank("Firefox", &none, "fire"), Some(0));
        assert_eq!(rank("Text Editor", &none, "edit"), Some(1));
        assert_eq!(rank("Firefox", &none, "fox"), Some(2));
        assert_eq!(rank("Web Browser", &firefox, "fire"), Some(3));
        assert_eq!(rank("Web Browser", &firefox, "mail"), None);
    }

    #[test]
    fn empty_search_shows_everything() {
        assert_eq!(rank("Anything", &[], ""), Some(0));
    }

    #[test]
    fn name_match_ignores_case() {
        assert_eq!(rank("GNOME Text Editor", &[], "gnome"), Some(0));
    }
}
