//! Wi-Fi tile, through NetworkManager: the tile turns Wi-Fi on and off, and
//! its details list nearby networks. Saved and open networks connect on a
//! click, and one with a password asks for it under its row (wifi_join.rs
//! does the joining). Networks that need more open Settings.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::tile::Tile;
use super::wifi_join::{self, Cancelled, Failure, Security};
use super::{Details, INSET, Refresh, Row, clear, details_list, details_note};
use crate::dbus::{self, path_prop, prop};

pub const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS_IFACE: &str = "org.freedesktop.NetworkManager.Settings";
pub const CONNECTION_IFACE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub const DEVICE_IFACE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS_IFACE: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP_IFACE: &str = "org.freedesktop.NetworkManager.AccessPoint";
const DEVICE_TYPE_WIFI: u32 = 2;

/// NetworkManager, and the Wi-Fi device once found.
#[derive(Default)]
struct State {
    nm: Option<gio::DBusProxy>,
    /// The Wi-Fi device: its object path and Device.Wireless proxy.
    device: Option<(String, gio::DBusProxy)>,
    /// The access point the tile shows, "/" for none. Followed from the first.
    shown: Option<String>,
    /// Called when that changes, for the list.
    changed: Option<Refresh>,
}

/// `open_settings` opens a page of the settings app, by its name.
pub fn tile(details: &Rc<Details>, open_settings: Rc<dyn Fn(&str)>) -> (Tile, Refresh) {
    let tile = Tile::new("network-wireless-signal-excellent-symbolic", "Wi-Fi", true);
    let state = Rc::new(RefCell::new(State::default()));
    let (scroll, list) = details_list();

    let refresh: Refresh = Rc::new(glib::clone!(
        #[strong]
        tile,
        #[strong]
        state,
        move || {
            glib::spawn_future_local(update_tile(tile.clone(), Rc::clone(&state)));
        }
    ));

    let networks = Networks::new(&state, list, Rc::clone(&refresh), open_settings);
    let shown = Rc::downgrade(&networks);
    state.borrow_mut().changed = Some(Rc::new(move || {
        if let Some(networks) = shown.upgrade() {
            networks.show_rows();
        }
    }));
    let load: Refresh = Rc::new(move || {
        glib::spawn_future_local(Rc::clone(&networks).load());
    });
    details.add("wifi", "Wi-Fi Networks", &scroll, load);

    tile.connect_clicked(glib::clone!(
        #[strong]
        state,
        #[strong]
        refresh,
        move || {
            let Some(nm) = state.borrow().nm.clone() else {
                return;
            };
            let refresh = Rc::clone(&refresh);
            glib::spawn_future_local(async move {
                let enabled = prop::<bool>(&nm, "WirelessEnabled").unwrap_or(false);
                let value = (!enabled).to_variant();
                if let Err(err) = dbus::set_property(&nm, "WirelessEnabled", value).await {
                    eprintln!("lux-shell: wifi: {err}");
                }
                refresh();
            });
        }
    ));
    tile.expands(details, "wifi");

    (tile, refresh)
}

async fn update_tile(tile: Tile, state: Rc<RefCell<State>>) {
    if let Err(err) = find_device(&state).await {
        eprintln!("lux-shell: wifi: {err}");
    }
    let (nm, device) = {
        let state = state.borrow();
        (state.nm.clone(), state.device.clone())
    };
    let (Some(nm), Some((_, wireless))) = (nm, device) else {
        return tile.set_unavailable();
    };
    let ap = path_prop(&wireless, "ActiveAccessPoint").unwrap_or_default();
    if state.borrow_mut().shown.replace(ap.clone()).is_none() {
        let (tile, state) = (tile.clone(), Rc::clone(&state));
        dbus::on_properties_changed(&wireless, move |wireless| {
            let ap = path_prop(wireless, "ActiveAccessPoint");
            if state.borrow().shown != ap {
                let changed = state.borrow().changed.clone();
                if let Some(changed) = changed {
                    changed();
                }
                glib::spawn_future_local(update_tile(tile.clone(), Rc::clone(&state)));
            }
        });
    }
    let enabled = prop::<bool>(&nm, "WirelessEnabled").unwrap_or(false);
    tile.set_active(enabled);
    if !enabled {
        tile.set_icon("network-wireless-disabled-symbolic");
        tile.set_subtitle("Off");
        return;
    }
    let ap = match ap.as_str() {
        "" | "/" => None,
        path => dbus::system_proxy(NM, path, AP_IFACE).await.ok(),
    };
    match ap {
        Some(ap) => {
            tile.set_subtitle(&ssid(&ap));
            tile.set_icon(signal_icon(prop(&ap, "Strength").unwrap_or(0)));
        }
        None => {
            tile.set_subtitle("Not connected");
            tile.set_icon("network-wireless-signal-none-symbolic");
        }
    }
}

/// Connect to NetworkManager and find the first Wi-Fi device, once.
async fn find_device(state: &Rc<RefCell<State>>) -> Result<(), glib::Error> {
    if state.borrow().device.is_some() {
        return Ok(());
    }
    // Clone first: a RefCell borrow must not be held across the await.
    let cached = state.borrow().nm.clone();
    let nm = match cached {
        Some(nm) => nm,
        None => dbus::system_proxy(NM, NM_PATH, NM).await?,
    };
    state.borrow_mut().nm = Some(nm.clone());
    let reply = dbus::call(&nm, "GetDevices", None).await?;
    for path in paths(&reply.child_value(0)) {
        let device = dbus::system_proxy(NM, &path, DEVICE_IFACE).await?;
        if prop::<u32>(&device, "DeviceType") == Some(DEVICE_TYPE_WIFI) {
            let wireless = dbus::system_proxy(NM, &path, WIRELESS_IFACE).await?;
            state.borrow_mut().device = Some((path, wireless));
            break;
        }
    }
    Ok(())
}

/// The list of networks, and the attempt to join one of them.
struct Networks {
    state: Rc<RefCell<State>>,
    list: gtk::Box,
    refresh: Refresh,
    open_settings: Rc<dyn Fn(&str)>,
    rows: RefCell<Vec<Listed>>,
    /// Under the row of the network it asks for, one at a time.
    prompt: Prompt,
    /// The one under way, or the last one if it failed. It goes on when the
    /// command center closes.
    attempt: RefCell<Option<Attempt>>,
}

/// A network's row.
struct Listed {
    network: Network,
    row: Row,
}

impl Listed {
    /// The row while nothing is going on.
    fn show(&self, active: &str) {
        let is_active = self.network.ap == active;
        let new = self.network.saved.is_none() && !is_active;
        let settings = lux_shell::settings_app::find().is_some();
        let security = self.network.security;
        self.row.set_subtitle(match security {
            _ if is_active => "Connected",
            _ if !new => "Saved",
            Security::Open => "Open network",
            Security::Password { .. } => "Needs a password",
            Security::Other if settings => "Set up in Settings",
            Security::Other => "Needs more than a password",
        });
        let usable = !new || security != Security::Other || settings;
        self.row.button.set_sensitive(usable);
        self.row.button.remove_css_class("current");
        if is_active {
            self.row.set_current();
        } else {
            let locked = new && security != Security::Open;
            self.row
                .set_end_icon(locked.then_some("network-wireless-encrypted-symbolic"));
        }
    }
}

struct Attempt {
    ssid: String,
    cancelled: Cancelled,
    /// None while it's under way.
    failure: Option<Failure>,
}

impl Attempt {
    fn text(&self) -> &'static str {
        self.failure.map_or("Connecting…", Failure::text)
    }
}

#[derive(Clone)]
struct Prompt {
    root: gtk::Box,
    entry: gtk::PasswordEntry,
    join: gtk::Button,
}

impl Prompt {
    fn new() -> Prompt {
        let entry = gtk::PasswordEntry::new();
        entry.set_show_peek_icon(true);
        entry.set_hexpand(true);
        entry.set_placeholder_text(Some("Password"));
        entry.update_property(&[gtk::accessible::Property::Label("Password")]);
        let join = gtk::Button::with_label("Join");
        join.add_css_class("lux-button");
        join.set_valign(gtk::Align::Center);
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.set_margin_start(INSET);
        root.set_margin_end(INSET - 1);
        root.set_margin_top(3);
        root.set_margin_bottom(7);
        root.append(&entry);
        root.append(&join);
        // Closed before Join, or done with: the password is forgotten.
        entry.connect_unmap(|entry| entry.set_text(""));
        Prompt { root, entry, join }
    }

    fn remove(&self) {
        if let Some(list) = self.root.parent().and_downcast::<gtk::Box>() {
            list.remove(&self.root);
        }
    }
}

impl Networks {
    fn new(
        state: &Rc<RefCell<State>>,
        list: gtk::Box,
        refresh: Refresh,
        open_settings: Rc<dyn Fn(&str)>,
    ) -> Rc<Networks> {
        let this = Rc::new(Networks {
            state: Rc::clone(state),
            list,
            refresh,
            open_settings,
            rows: RefCell::default(),
            prompt: Prompt::new(),
            attempt: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        this.prompt.entry.connect_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.update_join();
            }
        });
        let weak = Rc::downgrade(&this);
        let submit = move || {
            if let Some(this) = weak.upgrade() {
                this.submit();
            }
        };
        let enter = submit.clone();
        this.prompt.entry.connect_activate(move |_| enter());
        this.prompt.join.connect_clicked(move |_| submit());
        // What went wrong was seen; the next time starts afresh.
        let weak = Rc::downgrade(&this);
        this.list.connect_unmap(move |_| {
            if let Some(this) = weak.upgrade() {
                let mut attempt = this.attempt.borrow_mut();
                if attempt.as_ref().is_some_and(|a| a.failure.is_some()) {
                    *attempt = None;
                }
            }
        });
        this
    }

    async fn load(self: Rc<Self>) {
        // The tile may still be looking for the device when the details open.
        if let Err(err) = find_device(&self.state).await {
            eprintln!("lux-shell: wifi: {err}");
        }
        let device = self.state.borrow().device.clone();
        let enabled = self
            .state
            .borrow()
            .nm
            .as_ref()
            .and_then(|nm| prop::<bool>(nm, "WirelessEnabled"))
            .unwrap_or(false);
        let Some((_, wireless)) = device else {
            return self.show_note("No Wi-Fi device.");
        };
        if !enabled {
            return self.show_note("Wi-Fi is off.");
        }
        self.show_note("Looking for networks…");

        // Ask for a fresh scan; NetworkManager refuses if it scanned just now,
        // and the last results are good enough then.
        let scan = HashMap::<String, glib::Variant>::new().to_variant();
        let _ = dbus::call(&wireless, "RequestScan", Some((scan,).to_variant())).await;

        let networks = match scan_results(&wireless).await {
            Ok(networks) => networks,
            Err(err) => {
                return self.show_note(&format!("Can't list networks: {}", err.message()));
            }
        };
        let mut saved = saved_networks().await.unwrap_or_default();
        let active = path_prop(&wireless, "ActiveAccessPoint").unwrap_or_default();
        if networks.is_empty() {
            return self.show_note("No networks found.");
        }

        self.clear();
        for mut network in sort_networks(networks, &active) {
            network.saved = saved.remove(&network.ssid);
            self.add(network);
        }
        self.show_attempt();
    }

    fn clear(&self) {
        self.rows.borrow_mut().clear();
        clear(&self.list);
    }

    fn show_note(&self, text: &str) {
        self.clear();
        self.list.append(&details_note(text));
    }

    fn add(self: &Rc<Self>, network: Network) {
        let row = Row::new(signal_icon(network.strength), &network.ssid);
        let (weak, ssid) = (Rc::downgrade(self), network.ssid.clone());
        row.button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.choose(&ssid);
            }
        });
        self.list.append(&row.button);
        self.rows.borrow_mut().push(Listed { network, row });
    }

    /// Every row as it is, and how the attempt goes on its own.
    fn show_rows(&self) {
        let active = self.active();
        let attempt = self.attempt.borrow();
        for listed in self.rows.borrow().iter() {
            match attempt.as_ref().filter(|a| a.ssid == listed.network.ssid) {
                // NetworkManager calls it active before it's connected.
                Some(attempt) => {
                    listed.show("");
                    listed.row.set_subtitle(attempt.text());
                }
                None => listed.show(&active),
            }
        }
    }

    /// The access point it's connected to, or "/".
    fn active(&self) -> String {
        let state = self.state.borrow();
        let wireless = state.device.as_ref().map(|(_, wireless)| wireless);
        let active = wireless.and_then(|wireless| path_prop(wireless, "ActiveAccessPoint"));
        active.unwrap_or_default()
    }

    /// A click on a network.
    fn choose(self: &Rc<Self>, ssid: &str) {
        let Some(network) = self.network(ssid) else {
            return;
        };
        let its_own = self.attempt.borrow().as_ref().map(|a| a.ssid == ssid);
        if self.is_joining() {
            if its_own == Some(true) {
                return;
            }
        } else if network.ap == self.active() {
            return;
        }
        let asking = self.asks_for().as_deref() == Some(ssid);
        self.stop();
        match (&network.saved, network.security) {
            // The one it asks for: a second click puts the prompt away.
            _ if asking => {}
            (None, Security::Password { .. }) => self.ask(ssid),
            (None, Security::Other) => (self.open_settings)("wifi"),
            _ => self.join(network, None),
        }
    }

    fn network(&self, ssid: &str) -> Option<Network> {
        find(&self.rows.borrow(), ssid).map(|listed| listed.network.clone())
    }

    fn is_joining(&self) -> bool {
        let attempt = self.attempt.borrow();
        attempt.as_ref().is_some_and(|a| a.failure.is_none())
    }

    /// End the attempt, and put the prompt away.
    fn stop(&self) {
        if let Some(attempt) = self.attempt.take() {
            attempt.cancelled.set(true);
        }
        self.prompt.remove();
        self.show_rows();
    }

    // ------------------------------------------------------- the prompt

    /// The network the prompt is under.
    fn asks_for(&self) -> Option<String> {
        let above = self.prompt.root.prev_sibling()?;
        let rows = self.rows.borrow();
        let listed = rows.iter().find(|listed| listed.row.button == above)?;
        Some(listed.network.ssid.clone())
    }

    fn ask(&self, ssid: &str) {
        self.prompt.remove();
        let rows = self.rows.borrow();
        let Some(listed) = find(&rows, ssid) else {
            return;
        };
        self.list
            .insert_child_after(&self.prompt.root, Some(&listed.row.button));
        drop(rows);
        self.update_join();
        self.prompt.entry.grab_focus();
    }

    /// The field and its button, as far as they can be used now.
    fn update_join(&self) {
        let network = self.asks_for().and_then(|ssid| self.network(&ssid));
        let fits = network.is_some_and(|n| n.security.accepts(&self.prompt.entry.text()));
        let free = !self.is_joining();
        self.prompt.entry.set_sensitive(free);
        self.prompt.join.set_sensitive(free && fits);
    }

    fn submit(self: &Rc<Self>) {
        let password = self.prompt.entry.text();
        if let Some(network) = self.asks_for().and_then(|ssid| self.network(&ssid))
            && !self.is_joining()
            && network.security.accepts(&password)
        {
            self.join(network, Some(password));
        }
    }

    // ---------------------------------------------------------- joining

    fn join(self: &Rc<Self>, network: Network, password: Option<glib::GString>) {
        let (nm, device) = {
            let state = self.state.borrow();
            (state.nm.clone(), state.device.clone())
        };
        let (Some(nm), Some((device, _))) = (nm, device) else {
            return;
        };
        let cancelled = Cancelled::default();
        self.attempt.replace(Some(Attempt {
            ssid: network.ssid.clone(),
            cancelled: Rc::clone(&cancelled),
            failure: None,
        }));
        self.show_attempt();
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let done = wifi_join::join(&nm, &device, &network, password, &cancelled).await;
            // Another one took its place.
            if cancelled.get() {
                return;
            }
            (this.refresh)();
            match done {
                Ok(()) => {
                    this.attempt.replace(None);
                    this.load().await;
                }
                Err(failure) => {
                    if let Some(attempt) = this.attempt.borrow_mut().as_mut() {
                        attempt.failure = Some(failure);
                    }
                    this.show_attempt();
                }
            }
        });
    }

    /// Show how the attempt goes, and ask again after a wrong password.
    fn show_attempt(&self) {
        self.show_rows();
        self.update_join();
        let (ssid, failure) = match &*self.attempt.borrow() {
            Some(attempt) => (attempt.ssid.clone(), attempt.failure),
            None => return,
        };
        let Some(failure) = failure.filter(|_| self.network(&ssid).is_some()) else {
            return;
        };
        self.list
            .announce(failure.text(), gtk::AccessibleAnnouncementPriority::High);
        if self.asks_for().as_ref() == Some(&ssid) {
            self.prompt.entry.grab_focus();
        } else if failure == Failure::Password {
            self.ask(&ssid);
        }
    }
}

fn find<'a>(rows: &'a [Listed], ssid: &str) -> Option<&'a Listed> {
    rows.iter().find(|listed| listed.network.ssid == ssid)
}

#[derive(Clone)]
pub struct Network {
    pub ssid: String,
    strength: u8,
    pub security: Security,
    /// The access point's object path.
    pub ap: String,
    /// Its saved connection's.
    pub saved: Option<String>,
}

async fn scan_results(wireless: &gio::DBusProxy) -> Result<Vec<Network>, glib::Error> {
    let reply = dbus::call(wireless, "GetAllAccessPoints", None).await?;
    let mut networks = Vec::new();
    for path in paths(&reply.child_value(0)) {
        let Ok(ap) = dbus::system_proxy(NM, &path, AP_IFACE).await else {
            continue;
        };
        let ssid = ssid(&ap);
        if ssid.is_empty() {
            continue; // hidden network
        }
        networks.push(Network {
            ssid,
            strength: prop(&ap, "Strength").unwrap_or(0),
            security: Security::from_flags(
                prop(&ap, "Flags").unwrap_or(0),
                prop(&ap, "WpaFlags").unwrap_or(0),
                prop(&ap, "RsnFlags").unwrap_or(0),
            ),
            ap: path,
            saved: None,
        });
    }
    Ok(networks)
}

/// Saved Wi-Fi connections by SSID: SSID -> connection object path.
async fn saved_networks() -> Result<HashMap<String, String>, glib::Error> {
    // One that is only being tried (wifi_join.rs).
    const VOLATILE: u32 = 0x4;
    let settings = dbus::system_proxy(NM, SETTINGS_PATH, SETTINGS_IFACE).await?;
    let reply = dbus::call(&settings, "ListConnections", None).await?;
    let mut saved = HashMap::new();
    for path in paths(&reply.child_value(0)) {
        let Ok(connection) = dbus::system_proxy(NM, &path, CONNECTION_IFACE).await else {
            continue;
        };
        if prop::<u32>(&connection, "Flags").unwrap_or(0) & VOLATILE != 0 {
            continue;
        }
        let Ok(reply) = dbus::call(&connection, "GetSettings", None).await else {
            continue;
        };
        let settings = reply.child_value(0);
        let ssid = dbus::dict_get(&settings, "802-11-wireless")
            .and_then(|wifi| dbus::dict_get(&wifi, "ssid"))
            .and_then(|ssid| ssid.get::<Vec<u8>>());
        if let Some(ssid) = ssid {
            saved.insert(ssid_text(&ssid), path);
        }
    }
    Ok(saved)
}

fn ssid(ap: &gio::DBusProxy) -> String {
    ssid_text(&prop::<Vec<u8>>(ap, "Ssid").unwrap_or_default())
}

/// A network's name may be any bytes, and whoever is nearby picks them: GTK takes no
/// zeros in a text, and one of them would leave the whole list empty.
fn ssid_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.replace(char::is_control, "\u{fffd}")
}

/// Object paths from an `ao` value.
fn paths(value: &glib::Variant) -> Vec<String> {
    value
        .iter()
        .filter_map(|path| path.str().map(str::to_owned))
        .collect()
}

/// One entry per SSID (the strongest access point), the connected one first,
/// then by signal strength.
fn sort_networks(networks: Vec<Network>, active: &str) -> Vec<Network> {
    let mut best: Vec<Network> = Vec::new();
    for network in networks {
        match best.iter_mut().find(|n| n.ssid == network.ssid) {
            Some(existing) => {
                if network.ap == active
                    || (existing.ap != active && network.strength > existing.strength)
                {
                    *existing = network;
                }
            }
            None => best.push(network),
        }
    }
    best.sort_by_key(|n| (n.ap != active, std::cmp::Reverse(n.strength)));
    best
}

fn signal_icon(strength: u8) -> &'static str {
    match strength {
        0..=19 => "network-wireless-signal-none-symbolic",
        20..=39 => "network-wireless-signal-weak-symbolic",
        40..=59 => "network-wireless-signal-ok-symbolic",
        60..=79 => "network-wireless-signal-good-symbolic",
        _ => "network-wireless-signal-excellent-symbolic",
    }
}

#[cfg(test)]
mod tests {
    use super::{Network, Security, signal_icon, sort_networks, ssid_text};

    #[test]
    fn odd_names_can_be_shown() {
        assert_eq!(ssid_text("Café 5 GHz".as_bytes()), "Café 5 GHz");
        assert_eq!(ssid_text(b"a\0b\nc\xff"), "a\u{fffd}b\u{fffd}c\u{fffd}");
        assert_eq!(ssid_text(b""), "");
    }

    fn net(ssid: &str, strength: u8, ap: &str) -> Network {
        Network {
            ssid: ssid.into(),
            strength,
            security: Security::Open,
            ap: ap.into(),
            saved: None,
        }
    }

    #[test]
    fn keeps_strongest_per_ssid_and_puts_active_first() {
        let networks = vec![
            net("home", 40, "/ap/1"),
            net("cafe", 90, "/ap/2"),
            net("home", 70, "/ap/3"),
            net("work", 50, "/ap/4"),
        ];
        let sorted = sort_networks(networks, "/ap/4");
        let order: Vec<_> = sorted
            .iter()
            .map(|n| (n.ssid.as_str(), n.strength))
            .collect();
        assert_eq!(order, [("work", 50), ("cafe", 90), ("home", 70)]);
    }

    #[test]
    fn active_access_point_wins_over_a_stronger_one() {
        let networks = vec![net("home", 40, "/ap/1"), net("home", 80, "/ap/2")];
        let sorted = sort_networks(networks, "/ap/1");
        assert_eq!(sorted.len(), 1);
        assert_eq!(sorted[0].ap, "/ap/1");
    }

    #[test]
    fn signal_icons_by_strength() {
        assert_eq!(signal_icon(10), "network-wireless-signal-none-symbolic");
        assert_eq!(signal_icon(55), "network-wireless-signal-ok-symbolic");
        assert_eq!(
            signal_icon(100),
            "network-wireless-signal-excellent-symbolic"
        );
    }
}
