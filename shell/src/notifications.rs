//! The panel's side of lux-notifications: its two switches, `pane` (the
//! screen the notification pane is open on) and `do-not-disturb`. They're GApplication
//! actions of that process, which GIO carries over D-Bus. While it isn't
//! running they have no state, and toggling them does nothing.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::{DND_ACTION, NOTIFICATIONS_ID, PANE_ACTION};

use crate::shared::Shared;

pub struct Notifications {
    actions: RefCell<Option<gio::DBusActionGroup>>,
    listeners: RefCell<Vec<Box<dyn Fn()>>>,
    /// The name of the screen the pane is open on, or empty.
    pub pane: Rc<Shared<String>>,
}

impl Notifications {
    pub fn new() -> Rc<Notifications> {
        let this = Rc::new(Notifications {
            actions: RefCell::default(),
            listeners: RefCell::default(),
            pane: Shared::new(String::new()),
        });
        let (appeared, vanished) = (Rc::clone(&this), Rc::clone(&this));
        let path = format!("/{}", NOTIFICATIONS_ID.replace('.', "/"));
        // Never undone: it lasts as long as the panel.
        gio::bus_watch_name(
            gio::BusType::Session,
            NOTIFICATIONS_ID,
            gio::BusNameWatcherFlags::NONE,
            move |connection, _, owner| {
                // A new one for each run of the process: a group doesn't
                // notice when the program behind it is replaced.
                let actions = gio::DBusActionGroup::get(&connection, Some(owner), &path);
                let this = Rc::clone(&appeared);
                actions.connect_action_added(None, move |_, _| this.changed());
                let this = Rc::clone(&appeared);
                actions.connect_action_state_changed(None, move |_, _, _| this.changed());
                // Asks for the actions; they arrive as signals.
                actions.list_actions();
                appeared.actions.replace(Some(actions));
            },
            move |_, _| {
                vanished.actions.replace(None);
                vanished.changed();
            },
        );
        this
    }

    /// None while lux-notifications isn't running.
    pub fn do_not_disturb(&self) -> Option<bool> {
        let actions = self.actions.borrow();
        actions.as_ref()?.action_state(DND_ACTION)?.get()
    }

    pub fn toggle_do_not_disturb(&self) {
        self.activate(DND_ACTION, None);
    }

    /// Open the pane on this screen, or close it if that's where it is.
    pub fn toggle_pane(&self, screen: &str) {
        self.activate(PANE_ACTION, Some(&screen.to_variant()));
    }

    pub fn close_pane(&self) {
        if !self.pane.get().is_empty() {
            self.toggle_pane("");
        }
    }

    fn activate(&self, action: &str, parameter: Option<&glib::Variant>) {
        if let Some(actions) = &*self.actions.borrow() {
            actions.activate_action(action, parameter);
        }
    }

    /// Call `f` after either switch may have changed.
    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Box::new(f));
    }

    fn changed(&self) {
        let actions = self.actions.borrow().clone();
        let state = actions.and_then(|actions| actions.action_state(PANE_ACTION));
        self.pane
            .set(state.and_then(|s| s.get()).unwrap_or_default());
        for listener in self.listeners.borrow().iter() {
            listener();
        }
    }
}
