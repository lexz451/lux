//! One of something for each screen (the panel, the dock), made when a screen
//! appears and closed when it goes.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

type Open<T> = Box<dyn Fn(&gdk::Monitor, &str) -> T>;

pub struct PerMonitor<T> {
    entries: RefCell<Vec<(gdk::Monitor, T)>>,
    open: Open<T>,
    close: Box<dyn Fn(T)>,
}

impl<T: Clone + 'static> PerMonitor<T> {
    /// Call `open` with every screen and its name (its connector, "eDP-1"),
    /// the ones there are now and those that come later, and `close` with what
    /// it returned once the screen is gone. `close` has to destroy the windows:
    /// gtk4-layer-shell moves those of a screen that went to another one.
    pub fn follow(
        open: impl Fn(&gdk::Monitor, &str) -> T + 'static,
        close: impl Fn(T) + 'static,
    ) -> Rc<PerMonitor<T>> {
        let this = Rc::new(PerMonitor {
            entries: RefCell::default(),
            open: Box::new(open),
            close: Box::new(close),
        });
        if let Some(monitors) = all() {
            let weak = Rc::downgrade(&this);
            monitors.connect_items_changed(move |_, _, _, _| {
                if let Some(this) = weak.upgrade() {
                    this.update();
                }
            });
        }
        this.update();
        this
    }

    /// What's open now.
    pub fn list(&self) -> Vec<T> {
        let entries = self.entries.borrow();
        entries.iter().map(|(_, value)| value.clone()).collect()
    }

    fn update(self: &Rc<Self>) {
        let monitors = every();
        let (kept, gone) = std::mem::take(&mut *self.entries.borrow_mut())
            .into_iter()
            .partition(|(monitor, _)| monitors.contains(monitor));
        self.entries.replace(kept);
        for (_, value) in gone {
            (self.close)(value);
        }

        for monitor in monitors {
            if self.entries.borrow().iter().any(|(m, _)| *m == monitor) {
                continue;
            }
            // GTK lists a new screen before the compositor has told its name.
            let Some(name) = monitor.connector() else {
                let weak = Rc::downgrade(self);
                monitor.connect_connector_notify(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.update();
                    }
                });
                continue;
            };
            let value = (self.open)(&monitor, &name);
            self.entries.borrow_mut().push((monitor, value));
        }
    }
}

/// The screen with this name.
pub fn named(name: &str) -> Option<gdk::Monitor> {
    let is_it = |monitor: &gdk::Monitor| monitor.connector().is_some_and(|it| it == name);
    listed(&all()?).into_iter().find(is_it)
}

/// Any screen, if there is one.
pub fn first() -> Option<gdk::Monitor> {
    listed(&all()?).into_iter().next()
}

/// All screens there are now.
pub fn every() -> Vec<gdk::Monitor> {
    all().map(|all| listed(&all)).unwrap_or_default()
}

fn all() -> Option<gio::ListModel> {
    gdk::Display::default().map(|display| display.monitors())
}

fn listed(monitors: &gio::ListModel) -> Vec<gdk::Monitor> {
    let monitors = monitors.iter::<glib::Object>().flatten();
    monitors.filter_map(|m| m.downcast().ok()).collect()
}
