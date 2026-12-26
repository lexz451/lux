//! What happens to notifications: they come in from D-Bus (server.rs), show
//! as banners (banners.rs), stay in the pane (pane.rs), and end.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::toplevels::{Toplevels, Window};
use lux_shell::{DND_ACTION, PANE_ACTION};

use crate::card::Act;
use crate::history;
use crate::notification::{Notification, Timeout};
use crate::pane::Pane;
use crate::reply::Draft;
use crate::server::{self, Reason};
use crate::sound::{self, Sound};
use crate::store::{Group, Store};
use crate::timers::Timers;

/// GNOME's setting, off while Do Not Disturb is on.
const SCHEMA: &str = "org.gnome.desktop.notifications";
const KEY: &str = "show-banners";
/// How long it has to run before the notifications are stored again after the
/// start: the pane has drawn them by then (`SidePane::prepare`).
const SETTLED: Duration = Duration::from_secs(10);
/// Many at a time are stored once.
const STORE_AFTER: Duration = Duration::from_millis(200);

pub struct Center {
    connection: gio::DBusConnection,
    store: RefCell<Store>,
    /// Answers the user is writing, by notification.
    drafts: RefCell<HashMap<u32, Draft>>,
    /// A change waits to be stored, or it's too early.
    unsaved: Cell<bool>,
    timers: Rc<Timers>,
    pane: OnceCell<Rc<Pane>>,
    pane_open: gio::SimpleAction,
    do_not_disturb: gio::SimpleAction,
    windows: Rc<RefCell<Vec<Window>>>,
    toplevels: Option<Toplevels>,
    sounds: Rc<sound::Player>,
}

impl Center {
    pub fn new(app: &adw::Application, connection: &gio::DBusConnection) -> Rc<Center> {
        let windows: Rc<RefCell<Vec<Window>>> = Rc::default();
        let list = Rc::clone(&windows);
        let toplevels = Toplevels::watch(move |windows| {
            list.replace(windows.to_vec());
        })
        .inspect_err(|err| eprintln!("lux-notifications: windows: {err}"))
        .ok();

        let this = Rc::new_cyclic(|weak: &std::rc::Weak<Center>| {
            let ended = weak.clone();
            Center {
                connection: connection.clone(),
                // Not from 1, so that an ID from before a restart, which an
                // app may still use, is unlikely to be someone else's now.
                store: RefCell::new(Store::new((glib::real_time() / 1000) as u32 >> 1)),
                drafts: RefCell::default(),
                unsaved: Cell::new(true),
                timers: Timers::new(move |id| {
                    if let Some(center) = ended.upgrade() {
                        center.time_is_up(id);
                    }
                }),
                pane: OnceCell::new(),
                pane_open: gio::SimpleAction::new_stateful(
                    PANE_ACTION,
                    Some(glib::VariantTy::STRING),
                    &"".to_variant(),
                ),
                do_not_disturb: gio::SimpleAction::new_stateful(
                    DND_ACTION,
                    None,
                    &false.to_variant(),
                ),
                windows,
                toplevels,
                sounds: sound::Player::new(),
            }
        });
        this.restore();
        let _ = this.pane.set(Pane::new(app, &this));

        this.pane_open.connect_activate(glib::clone!(
            #[strong]
            this,
            move |_, screen| match screen.and_then(|screen| screen.str()) {
                None | Some("") => this.pane().close(),
                Some(screen) => this.pane().toggle(screen),
            }
        ));
        app.add_action(&this.pane_open);
        set_up_do_not_disturb(&this.do_not_disturb);
        app.add_action(&this.do_not_disturb);
        this
    }

    /// The notifications from before a restart, without their banners.
    fn restore(self: &Rc<Self>) {
        let items = history::take(&self.connection);
        // An app's own time limit starts over, and then ends it for the app.
        for item in items.iter().filter(|item| item.live) {
            if let (Timeout::After(_), Some(time)) = (item.timeout, item.lifetime()) {
                self.timers.start(item.id, time);
            }
        }
        self.store.borrow_mut().restore(items);
        self.save_after(SETTLED);
    }

    /// Something about the notifications changed.
    fn changed(self: &Rc<Self>) {
        if !self.unsaved.replace(true) {
            self.save_after(STORE_AFTER);
        }
    }

    fn save_after(self: &Rc<Self>, time: Duration) {
        let this = Rc::clone(self);
        glib::timeout_add_local_once(time, move || {
            this.unsaved.set(false);
            history::save(&this.connection, this.store.borrow().items());
        });
    }

    pub fn pane(&self) -> &Rc<Pane> {
        self.pane.get().expect("set in new")
    }

    /// Tell the panel of the screen it's on, which highlights the date.
    pub fn pane_changed(&self, screen: &str) {
        self.pane_open.set_state(&screen.to_variant());
    }

    pub fn groups(&self, alone: impl Fn(&Notification) -> bool) -> Vec<Group> {
        self.store.borrow().groups(alone)
    }

    pub fn items(&self) -> HashMap<u32, Notification> {
        let store = self.store.borrow();
        let items = store.items().iter();
        items.map(|item| (item.id, item.clone())).collect()
    }

    pub fn ids(&self) -> Vec<u32> {
        let store = self.store.borrow();
        store.items().iter().rev().map(|item| item.id).collect()
    }

    pub fn get(&self, id: u32) -> Option<Notification> {
        self.store.borrow().get(id).cloned()
    }

    /// The pane opens, with these as banners on the screen.
    pub fn bring_up(&self, ids: &[u32]) {
        self.store.borrow_mut().bring_up(ids);
    }

    /// A new notification, or a new version of the one called `replaces`.
    pub fn notify(self: &Rc<Self>, new: Notification, replaces: u32) -> u32 {
        let (critical, lifetime) = (new.critical, new.lifetime());
        let (id, pushed_out) = self.store.borrow_mut().add(new.clone(), replaces);
        self.changed();
        for old in pushed_out {
            self.forget(&old, Reason::Other);
        }
        self.timers.stop(id);
        // The new version goes on with the answer, if it can have one.
        if new.reply.is_none() {
            self.drafts.borrow_mut().remove(&id);
        }
        let writing =
            self.draft(id).is_some() && (self.pane().is_open() || self.pane().is_writing(id));
        if let Some(lifetime) = lifetime.filter(|_| !writing) {
            self.timers.start(id, lifetime);
        }
        if self.pane().is_open() {
            self.pane().refresh();
        } else if critical || !self.quiet() {
            self.pane().show_banner(&Notification { id, ..new });
        } else {
            self.pane().hide_banner(id);
        }
        id
    }

    fn quiet(&self) -> bool {
        self.do_not_disturb.state().and_then(|on| on.get()) == Some(true)
    }

    /// The sound a notification asked for. In Do Not Disturb not even a
    /// critical one has it.
    pub fn play(&self, sound: Sound) {
        if !self.quiet() {
            self.sounds.play(sound);
        }
    }

    /// Remove a notification for good. False if there's none with this ID.
    pub fn close(self: &Rc<Self>, id: u32, reason: Reason) -> bool {
        let Some(old) = self.store.borrow_mut().remove(id) else {
            return false;
        };
        self.changed();
        self.forget(&old, reason);
        self.pane().refresh();
        true
    }

    fn forget(&self, old: &Notification, reason: Reason) {
        self.timers.stop(old.id);
        self.drafts.borrow_mut().remove(&old.id);
        self.pane().hide_banner(old.id);
        if old.live {
            server::closed(&self.connection, old.id, reason);
        }
    }

    fn time_is_up(self: &Rc<Self>, id: u32) {
        let (transient, timeout) = match self.store.borrow().get(id) {
            Some(item) => (item.transient, item.timeout),
            None => return,
        };
        if transient {
            self.close(id, Reason::Expired);
            return;
        }
        self.pane().hide_banner(id);
        // Its own time limit: it ended for the app, and stays as history.
        if matches!(timeout, Timeout::After(_)) {
            if let Some(item) = self.store.borrow_mut().get_mut(id) {
                item.live = false;
            }
            self.changed();
            server::closed(&self.connection, id, Reason::Expired);
            self.pane().refresh();
        }
    }

    /// The pointer is on the banners, or left them.
    pub fn hold(&self, hold: bool) {
        if hold {
            self.timers.pause();
        } else {
            self.timers.resume();
        }
    }

    pub fn draft(&self, id: u32) -> Option<Draft> {
        self.drafts.borrow().get(&id).cloned()
    }

    /// A button of a card was pressed.
    pub fn act(self: &Rc<Self>, id: u32, act: Act) {
        match act {
            Act::Run(key) => self.invoke(id, Some(&key)),
            // Its time doesn't run out while the user writes.
            Act::Write(draft) => {
                self.timers.stop(id);
                self.drafts.borrow_mut().insert(id, draft);
            }
            Act::StopWriting => {
                self.drafts.borrow_mut().remove(&id);
                let lifetime = self.store.borrow().get(id).and_then(|item| item.lifetime());
                if let Some(lifetime) = lifetime {
                    self.timers.start(id, lifetime);
                }
            }
            Act::Send(text) => self.reply(id, &text),
        }
    }

    fn reply(self: &Rc<Self>, id: u32, text: &str) {
        let Some(item) = self.store.borrow().get(id).cloned() else {
            return;
        };
        if item.live {
            server::replied(&self.connection, &item.sender, id, text);
        }
        if item.resident {
            self.drafts.borrow_mut().remove(&id);
            self.pane().hide_banner(id);
            self.pane().refresh();
        } else {
            self.close(id, Reason::Dismissed);
        }
    }

    /// Run an action, or with None what a click does: the default action, or
    /// opening the app when there's none.
    pub fn invoke(self: &Rc<Self>, id: u32, action: Option<&str>) {
        let Some(item) = self.store.borrow().get(id).cloned() else {
            return;
        };
        let key = action.or(item.has_default.then_some("default"));
        match key.filter(|_| item.live) {
            Some(key) => {
                // Without an app: only its ID in the token would change.
                let token = gtk::gdk::Display::default().and_then(|display| {
                    let context = display.app_launch_context();
                    context.startup_notify_id(item.app.desktop.as_ref(), &[])
                });
                server::invoked(&self.connection, id, key, token.as_deref());
            }
            None => {
                if let Some(app) = &item.app.desktop {
                    self.open_app(app);
                }
            }
        }
        // A resident one stays, for more of its actions (a music player's).
        if !item.resident {
            self.close(id, Reason::Dismissed);
        }
        if !item.resident || action.is_none() {
            self.pane().hide_banner(id);
            self.pane().close();
        }
    }

    /// Focus the app's window, or start it.
    pub fn open_app(&self, app: &DesktopAppInfo) {
        let id = app.id().unwrap_or_default();
        let id = id.strip_suffix(".desktop").unwrap_or(&id);
        let class = app.startup_wm_class();
        let windows = self.windows.borrow();
        let window = windows.iter().rev().find(|window| {
            window.app_id.eq_ignore_ascii_case(id)
                || class
                    .as_ref()
                    .is_some_and(|class| window.app_id.eq_ignore_ascii_case(class))
        });
        if let (Some(window), Some(toplevels)) = (window, &self.toplevels) {
            toplevels.activate(window);
            return;
        }
        let context = gtk::gdk::Display::default().map(|display| display.app_launch_context());
        if let Err(err) = app.launch(&[], context.as_ref()) {
            eprintln!("lux-notifications: starting {}: {err}", app.name());
        }
    }
}

/// In a real session Do Not Disturb is GNOME's setting, as GNOME's own apps
/// expect. Nested, that setting is the host user's, so it's only kept here.
fn set_up_do_not_disturb(action: &gio::SimpleAction) {
    let settings = gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(SCHEMA, true))
        .filter(|_| lux_shell::real_session())
        .map(|_| gio::Settings::new(SCHEMA));
    if let Some(settings) = &settings {
        action.set_state(&(!settings.boolean(KEY)).to_variant());
        settings.connect_changed(
            Some(KEY),
            glib::clone!(
                #[strong]
                action,
                move |settings, _| action.set_state(&(!settings.boolean(KEY)).to_variant())
            ),
        );
    }
    action.connect_activate(move |action, _| {
        let on = action.state().and_then(|on| on.get()) != Some(true);
        if let Some(settings) = &settings
            && let Err(err) = settings.set_boolean(KEY, !on)
        {
            eprintln!("lux-notifications: do not disturb: {err}");
        }
        action.set_state(&on.to_variant());
    });
}
