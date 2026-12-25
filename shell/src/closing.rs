//! Asks the open windows to close before the session ends, and waits until they
//! are gone. An app with unsaved work shows its own question then, as when its
//! close button is clicked.
//!
//! When windows stay, a card names their apps and lets the user stop waiting. It
//! brings one of those windows to the front, also a minimized one or one on
//! another workspace, and the next when that has closed. A click on an app's name
//! brings its window, or asks it again if it's in front already. The card must never be
//! over the app's question: it takes no keyboard, and keeps away from where the
//! window in front may have it.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use gtk4_layer_shell::{Edge, LayerShell};
use lux_shell::toplevels::{Toplevels, Window};
use lux_shell::{apps, logind, monitors, wayfire};

use crate::{dialog, panel};

/// How long the windows may take before the card comes.
const PATIENCE: Duration = Duration::from_secs(2);

/// Most apps named.
const MAX: usize = 4;

struct Closing {
    toplevels: OnceCell<Toplevels>,
    windows: RefCell<Vec<Window>>,
    /// The windows from the start that are still open, and whether they were asked.
    /// What opened later is most likely a question: closing it would answer it.
    asked: RefCell<BTreeMap<u32, bool>>,
    /// The window brought to the front last.
    front: Cell<Option<u32>>,
    /// Weak: what still holds a window keeps GTK from saying that it's destroyed.
    card: glib::WeakRef<gtk::Window>,
    /// A button for each app, and their names.
    apps: adw::WrapBox,
    names: RefCell<Vec<String>>,
    /// The app's name for an app ID.
    known: RefCell<HashMap<String, Option<String>>>,
    then: Box<dyn Fn()>,
}

/// Ask every window to close, and call `then` once they are gone or the user
/// doesn't want to wait. Destroying the card, which this returns before it is
/// shown, stops it all.
pub fn start(then: Box<dyn Fn()>) -> Result<gtk::Window, Box<dyn Error>> {
    // It would stay over the apps' questions, and keep the keyboard.
    panel::vicinae("close");
    let (card, content) = dialog::window("Waiting for Apps to Close");
    let apps = adw::WrapBox::new();
    apps.add_css_class("lux-names");
    apps.set_child_spacing(6);
    apps.set_line_spacing(6);
    content.append(&apps);
    // Nothing: in libadwaita's apps a request while their question is still open, from
    // before a Cancel, takes it away.
    let text = "If an app asks nothing, click its name. Close Anyway loses unsaved work. \
                If you cancel, closed apps stay closed.";
    content.append(&dialog::label(text, "lux-dim", 4));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    buttons.set_homogeneous(true);
    buttons.set_margin_top(6);
    let (cancel, anyway) = (dialog::button("Cancel"), dialog::button("Close Anyway"));
    anyway.add_css_class("destructive-action");
    buttons.append(&cancel);
    buttons.append(&anyway);
    content.append(&buttons);

    let this = Rc::new(Closing {
        toplevels: OnceCell::new(),
        windows: RefCell::default(),
        asked: RefCell::default(),
        front: Cell::new(None),
        card: card.downgrade(),
        apps,
        names: RefCell::default(),
        known: RefCell::default(),
        then,
    });
    // The only one that keeps `this`, until the watch is stopped.
    let watching = Rc::clone(&this);
    let toplevels = Toplevels::watch(move |windows| {
        watching.windows.replace(windows.to_vec());
        watching.update();
    })
    .inspect_err(|_| card.destroy())?;
    let windows = this.windows.borrow();
    let start = windows.iter().map(|window| (window.id(), false));
    this.asked.replace(start.collect());
    drop(windows);
    let _ = this.toplevels.set(toplevels.clone());
    card.connect_destroy(move |_| toplevels.stop());

    cancel.connect_clicked(glib::clone!(
        #[weak]
        card,
        move |_| card.destroy()
    ));
    let weak = Rc::downgrade(&this);
    anyway.connect_clicked(move |_| {
        if let Some(this) = weak.upgrade() {
            this.finish();
        }
    });
    // Not at once: without a window it's over then, and the caller has to have
    // the card first.
    let weak = Rc::downgrade(&this);
    glib::idle_add_local_once(move || {
        if let Some(this) = weak.upgrade() {
            this.update();
        }
    });
    let weak = Rc::downgrade(&this);
    glib::timeout_add_local_once(PATIENCE, move || {
        if let Some(this) = weak.upgrade()
            && let Some(card) = this.card.upgrade()
        {
            this.place(&card);
            card.present();
            this.update();
        }
    });
    Ok(card)
}

impl Closing {
    fn update(self: &Rc<Self>) {
        let Some(toplevels) = self.toplevels.get() else {
            return;
        };
        let windows = self.windows.borrow().clone();
        if windows.is_empty() {
            return self.finish();
        }
        let mut asked = self.asked.borrow_mut();
        // Another window may get the ID of one that closed.
        asked.retain(|id, _| windows.iter().any(|window| window.id() == *id));
        for window in &windows {
            // A dialog goes with its window, which is the one to ask.
            if !window.is_child
                && let Some(asked @ false) = asked.get_mut(&window.id())
            {
                *asked = true;
                toplevels.close(window);
            }
        }
        drop(asked);
        let Some(card) = self.card.upgrade().filter(|card| card.is_visible()) else {
            return;
        };
        self.name(&windows);
        let front = self.front.get();
        if !windows.iter().any(|window| Some(window.id()) == front) {
            // The one in use, so that nothing jumps, or the newest. Also when it has
            // the focus already: a question on another workspace gets it there.
            let active = windows.iter().find(|window| window.is_active());
            if let Some(next) = active.or(windows.last()) {
                self.front.set(Some(next.id()));
                toplevels.activate(next);
            }
        }
        self.place(&card);
    }

    fn finish(&self) {
        if let Some(card) = self.card.upgrade() {
            card.destroy();
        }
        (self.then)();
    }

    /// Show each app once.
    fn name(self: &Rc<Self>, windows: &[Window]) {
        let mut names = Vec::new();
        for window in windows {
            let name = self.app(window);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        // Only then: a button that is replaced loses the click.
        if *self.names.borrow() == names {
            return;
        }
        while let Some(child) = self.apps.first_child() {
            self.apps.remove(&child);
        }
        for name in names.iter().take(MAX) {
            let button = dialog::button(name);
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_ellipsize(pango::EllipsizeMode::End);
                label.set_max_width_chars(18);
            }
            let (weak, name) = (Rc::downgrade(self), name.clone());
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.show(&name);
                }
            });
            self.apps.append(&button);
        }
        if names.len() > MAX {
            let more = gtk::Label::new(Some(&format!("and {} more", names.len() - MAX)));
            more.add_css_class("lux-dim");
            self.apps.append(&more);
        }
        self.names.replace(names);
    }

    fn app(&self, window: &Window) -> String {
        let mut known = self.known.borrow_mut();
        let app = known
            .entry(window.app_id.clone())
            .or_insert_with(|| apps::find(&window.app_id).map(|app| app.name().into()));
        [app.as_deref(), Some(&window.app_id), Some(&window.title)]
            .into_iter()
            .flatten()
            .map(|name| logind::one_line(name, 40))
            .find(|name| !name.is_empty())
            .unwrap_or_else(|| "An app".into())
    }

    /// Bring this app's newest window to the front: its question, if that is one
    /// of its own. If it's there already, ask it again.
    fn show(&self, name: &str) {
        let windows = self.windows.borrow();
        let window = windows.iter().rfind(|window| self.app(window) == name);
        let (Some(window), Some(toplevels)) = (window, self.toplevels.get()) else {
            return;
        };
        if !window.is_active() {
            self.front.set(Some(window.id()));
            toplevels.activate(window);
        } else if !window.is_child && self.asked.borrow().contains_key(&window.id()) {
            toplevels.close(window);
        }
    }

    /// Above the dock, or below the panel while the window in front is low.
    fn place(&self, card: &gtk::Window) {
        let front = wayfire::windows().unwrap_or_default().into_iter().next();
        let low = front.is_some_and(|front| {
            let screen = monitors::named(&front.view.output);
            screen.is_some_and(|screen| is_low(&front.view, screen.geometry().height()))
        });
        card.set_anchor(Edge::Top, low);
        card.set_anchor(Edge::Bottom, !low);
    }
}

/// Whether a card at the bottom of the screen could cover the window's question.
/// Browsers ask at the top of their window, most other apps in its middle: what
/// counts is the height between those two.
fn is_low(window: &wayfire::View, screen: i32) -> bool {
    let question = window.y + window.height / 4;
    question * 5 > i64::from(screen) * 2
}

#[cfg(test)]
mod tests {
    use super::is_low;
    use lux_shell::wayfire::View;

    #[test]
    fn the_card_keeps_away_from_the_question() {
        let window = |y, height| View {
            output: "eDP-1".into(),
            x: 0,
            y,
            width: 600,
            height,
        };
        // Maximized, a browser's usual size, and a small one near the panel.
        assert!(!is_low(&window(30, 770), 800));
        assert!(!is_low(&window(50, 720), 800));
        assert!(!is_low(&window(40, 300), 800));
        // A question window in the middle, a window down to the lower edge, and a
        // small one there.
        assert!(is_low(&window(320, 160), 800));
        assert!(is_low(&window(200, 600), 800));
        assert!(is_low(&window(500, 300), 800));
    }
}
