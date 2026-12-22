//! The panel's side of lux-notifications: its two switches, `pane` (the
//! notification pane is open) and `do-not-disturb`. They're GApplication
//! actions of that process, which GIO carries over D-Bus. While it isn't
//! running they have no state, and toggling them does nothing.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;
use lux_shell::NOTIFICATIONS_ID;

#[derive(Default)]
pub struct Notifications {
    actions: RefCell<Option<gio::DBusActionGroup>>,
    listeners: RefCell<Vec<Box<dyn Fn()>>>,
}

impl Notifications {
    pub fn new() -> Rc<Notifications> {
        let this = Rc::new(Notifications::default());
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

    /// Whether a switch is on; None while lux-notifications isn't running.
    pub fn is_on(&self, action: &str) -> Option<bool> {
        self.actions.borrow().as_ref()?.action_state(action)?.get()
    }

    pub fn toggle(&self, action: &str) {
        if let Some(actions) = &*self.actions.borrow() {
            actions.activate_action(action, None);
        }
    }

    /// Call `f` after either switch may have changed.
    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Box::new(f));
    }

    fn changed(&self) {
        for listener in self.listeners.borrow().iter() {
            listener();
        }
    }
}
