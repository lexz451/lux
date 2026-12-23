//! System tray: icons apps put in the panel through the StatusNotifierItem
//! protocol (Discord, Steam, Nextcloud...). The panel is the tray host: it
//! asks the watcher (`watcher.rs`, ours or one already on the bus) for the
//! registered items and shows each as a button (`item.rs`), left of the
//! system status icons, as in macOS. One host for all screens; each panel has
//! an area with a button per item.

mod item;
mod menu;
mod watcher;

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

#[derive(Default)]
pub struct Tray {
    areas: RefCell<Vec<glib::WeakRef<gtk::Box>>>,
    /// In the order they came.
    items: RefCell<Vec<(String, Rc<item::Item>)>>,
    /// Held for as long as the tray lives: dropping the proxy would stop its
    /// signals.
    watcher: RefCell<Option<gio::DBusProxy>>,
}

impl Tray {
    /// It fills in once the session bus answers.
    pub fn new() -> Rc<Tray> {
        let this = Rc::new(Tray::default());
        let host = Rc::clone(&this);
        glib::spawn_future_local(async move {
            if let Err(err) = start(host).await {
                eprintln!("lux-shell: tray: {err}");
            }
        });
        this
    }

    /// The tray area of one panel.
    pub fn area(&self) -> gtk::Box {
        let area = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        area.add_css_class("lux-tray");
        for (_, item) in self.items.borrow().iter() {
            area.append(&item.button());
        }
        let mut areas = self.areas.borrow_mut();
        areas.retain(|area| area.upgrade().is_some());
        areas.push(area.downgrade());
        area
    }

    fn has(&self, id: &str) -> bool {
        self.items.borrow().iter().any(|(other, _)| other == id)
    }
}

async fn start(host: Rc<Tray>) -> Result<(), glib::Error> {
    let conn = gio::bus_get_future(gio::BusType::Session).await?;
    let ours = watcher::start(&conn).await;
    eprintln!(
        "lux-shell: tray: using {} StatusNotifierWatcher",
        if ours { "our own" } else { "the session's" }
    );
    let host_name = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    watcher::request_name(&conn, &host_name).await;

    let watcher = gio::DBusProxy::for_bus_future(
        gio::BusType::Session,
        gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES | gio::DBusProxyFlags::DO_NOT_AUTO_START,
        None,
        watcher::NAME,
        watcher::PATH,
        watcher::IFACE,
    )
    .await?;

    host.watcher.replace(Some(watcher.clone()));

    watcher.connect_local(
        "g-signal",
        false,
        glib::clone!(
            #[strong]
            host,
            move |args| {
                let signal = args[2].get::<String>().unwrap_or_default();
                let params = args[3].get::<glib::Variant>().ok()?;
                // Some watcher signals have no arguments.
                let id = (params.n_children() > 0)
                    .then(|| params.child_value(0).str().map(str::to_owned))
                    .flatten();
                match (signal.as_str(), id) {
                    ("StatusNotifierItemRegistered", Some(id)) => add(&host, id),
                    ("StatusNotifierItemUnregistered", Some(id)) => remove(&host, &id),
                    _ => {}
                }
                None
            }
        ),
    );

    // When the watcher (re)appears, register with it and load its items.
    let sync = glib::clone!(
        #[strong]
        host,
        #[strong]
        host_name,
        move |watcher: &gio::DBusProxy| {
            let (watcher, host, host_name) = (watcher.clone(), Rc::clone(&host), host_name.clone());
            glib::spawn_future_local(async move {
                if watcher.name_owner().is_none() {
                    for (_, item) in host.items.take() {
                        item.remove();
                    }
                    return;
                }
                let _ = watcher
                    .call_future(
                        "RegisterStatusNotifierHost",
                        Some(&(host_name.as_str(),).to_variant()),
                        gio::DBusCallFlags::NONE,
                        -1,
                    )
                    .await;
                for id in registered(&watcher).await {
                    add(&host, id);
                }
            });
        }
    );
    sync(&watcher);
    watcher.connect_notify_local(Some("g-name-owner"), move |watcher, _| sync(watcher));
    Ok(())
}

/// `value` if it has D-Bus type `signature`. Everything the tray reads comes
/// from other apps, and indexing into a value of the wrong shape panics.
fn of_type(value: glib::Variant, signature: &str) -> Option<glib::Variant> {
    (value.type_().as_str() == signature).then_some(value)
}

async fn registered(watcher: &gio::DBusProxy) -> Vec<String> {
    let reply = watcher
        .call_future(
            "org.freedesktop.DBus.Properties.Get",
            Some(&(watcher::IFACE, "RegisteredStatusNotifierItems").to_variant()),
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await;
    reply
        .ok()
        .and_then(|reply| of_type(reply, "(v)"))
        .and_then(|reply| reply.child_value(0).as_variant())
        .and_then(|items| items.get::<Vec<String>>())
        .unwrap_or_default()
}

fn add(host: &Rc<Tray>, id: String) {
    if host.has(&id) {
        return;
    }
    let host = Rc::clone(host);
    glib::spawn_future_local(async move {
        let (bus, path) = watcher::split_item_id(&id);
        match item::new(bus, path).await {
            Ok(item) => {
                // It may have been added meanwhile, by a signal and a sync.
                if host.has(&id) {
                    return;
                }
                for area in host.areas.borrow().iter().filter_map(|area| area.upgrade()) {
                    area.append(&item.button());
                }
                host.items.borrow_mut().push((id, item));
            }
            Err(err) => eprintln!("lux-shell: tray: {id}: {}", err.message()),
        }
    });
}

fn remove(host: &Tray, id: &str) {
    let mut items = host.items.borrow_mut();
    if let Some(at) = items.iter().position(|(other, _)| other == id) {
        let (_, item) = items.remove(at);
        drop(items);
        item.remove();
    }
}
