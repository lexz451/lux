//! What every screen's dock shows, once for all of them: the apps, their
//! windows and badges, the settings, and what's being dragged. The docks
//! (`view.rs`) follow it.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::icons;
use lux_shell::monitors::PerMonitor;
use lux_shell::toplevels::{Toplevels, Window};
use lux_shell::wayfire::{self, View};

use crate::apps;
use crate::badges::{self, Update};
use crate::config::{self, Config};
use crate::item::Item;
use crate::switcher;
use crate::trash;
use crate::view::Dock;

/// One app in the docks.
pub struct Entry {
    /// Its desktop file ID, or `window:<app ID>` for a window without one.
    pub id: String,
    pub app: Option<DesktopAppInfo>,
    /// Its windows' app ID, for a name when there's no `app`.
    pub window_name: String,
    pub windows: Vec<Window>,
}

pub struct Drag {
    pub id: String,
    /// The screen of the dock it started from.
    pub from: String,
    /// The pinned apps when it started, for a cancelled drag.
    pub pinned: Vec<String>,
    /// Whether the pointer is over a dock.
    pub over: bool,
}

#[derive(Default)]
pub struct Model {
    docks: OnceCell<Rc<PerMonitor<Rc<Dock>>>>,
    pub config: RefCell<Config>,
    config_monitor: OnceCell<gio::FileMonitor>,
    toplevels: OnceCell<Toplevels>,
    pub windows: RefCell<Vec<Window>>,
    /// The shown windows' places, or None without Wayfire's IPC.
    pub views: RefCell<Option<Vec<View>>>,
    /// Whether something is in the trash, or None without one to show.
    trash: Cell<Option<bool>>,
    trash_watched: Cell<bool>,
    pub entries: RefCell<Vec<Entry>>,
    /// How many of `entries` are pinned; they come first.
    pub pinned_count: Cell<usize>,
    /// What each app in the docks last sent, for the dock of a new screen.
    badges: RefCell<HashMap<String, Update>>,
    /// Apps by window app ID, and by desktop file ID.
    found: RefCell<HashMap<String, Option<DesktopAppInfo>>>,
    pub drag: RefCell<Option<Drag>>,
    pub switcher: switcher::Told,
}

impl Model {
    /// It lasts as long as the program, and so do the docks on the screens
    /// there are.
    pub fn new(app: &adw::Application) -> Rc<Model> {
        let this = Rc::new(Model {
            config: RefCell::new(Config::load()),
            ..Model::default()
        });
        this.sync();
        let (model, application) = (Rc::clone(&this), app.clone());
        let docks = PerMonitor::follow(
            move |monitor, name| Dock::new(&application, &model, monitor, name),
            |dock| dock.close(),
        );
        let _ = this.docks.set(docks);
        this.follow_windows();
        this.follow_apps(app);
        this.follow_config();
        this.follow_trash();
        this
    }

    fn docks(&self) -> Vec<Rc<Dock>> {
        self.docks
            .get()
            .map(|docks| docks.list())
            .unwrap_or_default()
    }

    fn screens(&self) -> Vec<String> {
        self.docks()
            .iter()
            .map(|dock| dock.screen.clone())
            .collect()
    }

    fn update_away(&self) {
        for dock in self.docks() {
            dock.update_away();
        }
    }

    // ------------------------------------------------- windows and apps

    fn follow_windows(self: &Rc<Self>) {
        let this = self.clone();
        match Toplevels::watch(move |windows| {
            this.windows
                .replace(windows.iter().filter(|w| !w.is_child).cloned().collect());
            this.sync();
            this.update_away();
        }) {
            Ok(toplevels) => {
                let _ = self.toplevels.set(toplevels);
            }
            Err(err) => eprintln!("lux-dock: windows: {err}"),
        }

        let this = self.clone();
        glib::spawn_future_local(async move {
            let result = wayfire::watch_views(|views| {
                this.views.replace(Some(views.to_vec()));
                this.update_away();
            })
            .await;
            if let Err(err) = result {
                eprintln!("lux-dock: window positions: {err}");
            }
            this.views.replace(None);
            this.update_away();
        });
    }

    fn follow_apps(self: &Rc<Self>, app: &adw::Application) {
        // Apps installed, removed or changed.
        let monitor = gio::AppInfoMonitor::get();
        let this = self.clone();
        monitor.connect_changed(move |_| {
            this.found.borrow_mut().clear();
            this.switcher.forget();
            for dock in this.docks() {
                dock.clear();
            }
            this.sync();
        });
        // Kept for as long as the program runs, or it would stop reporting.
        std::mem::forget(monitor);

        // Their icons: another theme, or new tiles.
        let this = self.clone();
        if let Some(display) = gdk::Display::default() {
            icons::follow(&display, move || {
                for dock in this.docks() {
                    dock.load_icons();
                }
                this.switcher.forget();
                this.sync();
            });
        }

        if let Some(connection) = app.dbus_connection() {
            let this = self.clone();
            badges::watch(&connection, move |id, update| {
                if !this.entries.borrow().iter().any(|entry| entry.id == id) {
                    return;
                }
                for dock in this.docks() {
                    dock.update_badge(id, &update);
                }
                let mut badges = this.badges.borrow_mut();
                badges.entry(id.to_owned()).or_default().add(update);
            });
        }
    }

    /// From when it's first shown.
    fn follow_trash(self: &Rc<Self>) {
        if !self.config.borrow().trash || self.trash_watched.replace(true) {
            return;
        }
        let this = self.clone();
        trash::watch(move |full| {
            this.trash.set(Some(full));
            for dock in this.docks() {
                dock.sync();
            }
        });
    }

    /// Whether something is in the trash, or None if the docks don't show it.
    pub fn trash(&self) -> Option<bool> {
        self.trash.get().filter(|_| self.config.borrow().trash)
    }

    /// What this app has sent so far.
    pub fn badge(&self, id: &str) -> Option<Update> {
        self.badges.borrow().get(id).cloned()
    }

    fn app_for_window(&self, app_id: &str) -> Option<DesktopAppInfo> {
        let key = format!("window:{app_id}");
        self.found
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| apps::find(app_id))
            .clone()
    }

    /// The ID of the entry that windows with this app ID belong to.
    pub fn id_for_window(&self, app_id: &str) -> String {
        self.app_for_window(app_id)
            .and_then(|app| app.id())
            .map_or_else(|| format!("window:{app_id}"), |id| id.to_string())
    }

    pub fn app(&self, id: &str) -> Option<DesktopAppInfo> {
        self.found
            .borrow_mut()
            .entry(id.to_owned())
            .or_insert_with(|| apps::by_id(id))
            .clone()
    }

    /// Make the entries match the pinned apps and the open windows: pinned
    /// ones first, then the other running apps in the order they opened.
    pub fn sync(&self) {
        let mut entries: Vec<Entry> = Vec::new();
        for id in &self.config.borrow().pinned {
            if let Some(app) = self.app(id) {
                entries.push(Entry {
                    id: id.clone(),
                    app: Some(app),
                    window_name: String::new(),
                    windows: Vec::new(),
                });
            }
        }
        self.pinned_count.set(entries.len());
        for window in self.windows.borrow().iter() {
            let app = self.app_for_window(&window.app_id);
            let id = self.id_for_window(&window.app_id);
            match entries.iter_mut().find(|entry| entry.id == id) {
                Some(entry) => entry.windows.push(window.clone()),
                None => entries.push(Entry {
                    id,
                    app,
                    window_name: window.app_id.clone(),
                    windows: vec![window.clone()],
                }),
            }
        }

        self.badges.borrow_mut().retain(|id, badge| {
            let entry = entries.iter().find(|entry| entry.id == *id);
            // As the items do: looking at the app is enough.
            if entry.is_some_and(|entry| entry.windows.iter().any(Window::is_active)) {
                badge.urgent = None;
            }
            entry.is_some()
        });
        self.entries.replace(entries);
        for dock in self.docks() {
            dock.sync();
        }
    }

    // ---------------------------------------------------------- actions

    /// Ctrl+Super+1 to 9, on the dock of the screen in use.
    pub fn activate_number(&self, number: usize) {
        let docks = self.docks();
        let focused = wayfire::focused_output().unwrap_or_default();
        let dock = docks.iter().find(|dock| dock.screen == focused);
        if let Some(dock) = dock.or(docks.first()) {
            dock.activate_number(number);
        }
    }

    pub fn focus(&self, window: &Window) {
        if let Some(toplevels) = self.toplevels.get() {
            toplevels.activate(window);
        }
    }

    pub fn minimize(&self, window: &Window) {
        if let Some(toplevels) = self.toplevels.get() {
            toplevels.minimize(window);
        }
    }

    pub fn close_windows(&self, item: &Item) {
        if let Some(toplevels) = self.toplevels.get() {
            for window in item.windows.borrow().iter() {
                toplevels.close(window);
            }
        }
    }

    // --------------------------------------------------------- settings

    pub fn configure(self: &Rc<Self>, change: impl FnOnce(&mut Config)) {
        change(&mut self.config.borrow_mut());
        self.config.borrow().save();
        self.config_changed();
    }

    /// Take up what another program (Lux's settings) wrote in the file. Not
    /// during a drag, which saves its own order when it ends.
    fn follow_config(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let monitor = config::watch(move || {
            let Some(this) = weak.upgrade() else { return };
            let config = Config::load();
            if this.drag.borrow().is_none() && config != *this.config.borrow() {
                this.config.replace(config);
                this.config_changed();
            }
        });
        if let Some(monitor) = monitor {
            let _ = self.config_monitor.set(monitor);
        }
    }

    fn config_changed(self: &Rc<Self>) {
        self.follow_trash();
        for dock in self.docks() {
            dock.apply_config();
        }
        self.sync();
        self.update_away();
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        let config = self.config.borrow();
        config.pinned.iter().any(|pinned| pinned == id)
    }

    pub fn set_pinned(self: &Rc<Self>, id: &str, pinned: bool) {
        self.configure(|config| {
            config.pinned.retain(|other| other != id);
            if pinned {
                config.pinned.push(id.to_owned());
            }
        });
    }

    // --------------------------------------------------------- dragging

    /// Nothing took what was dragged. True if that was off the docks, which
    /// unpins it, unless the drag ended because a screen went.
    pub fn cancel_drag(self: &Rc<Self>) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        self.config.borrow_mut().pinned = drag.pinned;
        if drag.over {
            self.sync();
            return false;
        }
        // GTK's reason doesn't tell: Wayland has the same one for every drag
        // that nothing took. When a screen goes, Wayfire cancels the drag
        // first and then says so, both before it answers `sync`. Idle, because
        // this runs while GTK handles Wayland's events.
        let screens = self.screens();
        let this = Rc::clone(self);
        glib::idle_add_local_once(move || {
            if let Some(display) = gdk::Display::default() {
                display.sync();
            }
            let now = this.screens();
            if screens.iter().all(|screen| now.contains(screen)) {
                this.set_pinned(&drag.id, false);
            } else {
                this.sync();
            }
        });
        true
    }

    pub fn end_drag(&self) {
        if self.drag.take().is_some() {
            self.config.borrow().save();
        }
        // It may have ended over another screen's.
        for dock in self.docks() {
            dock.pointer_left();
        }
    }

    /// The screen a dock was on is gone: so is a drag from it.
    pub fn forget_drag(&self, screen: &str) {
        let from_it = |drag: &mut Drag| drag.from == screen;
        let drag = self.drag.borrow_mut().take_if(from_it);
        if let Some(drag) = drag {
            self.config.borrow_mut().pinned = drag.pinned;
            self.sync();
            self.end_drag();
        }
    }
}
