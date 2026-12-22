//! Wi-Fi tile, through NetworkManager: the tile turns Wi-Fi on and off, and
//! its details list nearby networks. Saved and open networks connect on a
//! click; joining a new secured network needs a password prompt, which Lux
//! doesn't have yet, so those are listed but can't be picked.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::tile::Tile;
use super::{Details, Refresh, Row, clear, details_list, details_note, radio};
use crate::dbus::{self, object_path, path_prop, prop};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS_IFACE: &str = "org.freedesktop.NetworkManager.Settings";
const CONNECTION_IFACE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const DEVICE_IFACE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS_IFACE: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP_IFACE: &str = "org.freedesktop.NetworkManager.AccessPoint";
const DEVICE_TYPE_WIFI: u32 = 2;

/// NetworkManager, and the Wi-Fi device once found.
#[derive(Default)]
struct State {
    nm: Option<gio::DBusProxy>,
    /// The Wi-Fi device: its object path and Device.Wireless proxy.
    device: Option<(String, gio::DBusProxy)>,
}

pub fn tile(details: &Rc<Details>) -> (Tile, Refresh) {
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

    let load: Refresh = Rc::new(glib::clone!(
        #[strong]
        state,
        #[weak]
        list,
        #[strong]
        refresh,
        move || {
            glib::spawn_future_local(load_networks(
                Rc::clone(&state),
                list.clone(),
                Rc::clone(&refresh),
            ));
        }
    ));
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
    let details = Rc::clone(details);
    tile.connect_expand(move || details.toggle("wifi"));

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
        tile.set_sensitive(false);
        tile.set_subtitle("Unavailable");
        return;
    };
    tile.set_sensitive(true);
    let enabled = prop::<bool>(&nm, "WirelessEnabled").unwrap_or(false);
    tile.set_active(enabled);
    if !enabled {
        tile.set_icon("network-wireless-disabled-symbolic");
        tile.set_subtitle("Off");
        return;
    }
    let active = path_prop(&wireless, "ActiveAccessPoint").filter(|p| p != "/");
    let ap = match active {
        Some(path) => dbus::system_proxy(NM, &path, AP_IFACE).await.ok(),
        None => None,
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

async fn load_networks(state: Rc<RefCell<State>>, list: gtk::Box, refresh: Refresh) {
    // The tile may still be looking for the device when the details open.
    if let Err(err) = find_device(&state).await {
        eprintln!("lux-shell: wifi: {err}");
    }
    let device = state.borrow().device.clone();
    let enabled = state
        .borrow()
        .nm
        .as_ref()
        .and_then(|nm| prop::<bool>(nm, "WirelessEnabled"))
        .unwrap_or(false);
    clear(&list);
    let Some((device_path, wireless)) = device else {
        list.append(&details_note("No Wi-Fi device."));
        return;
    };
    if !enabled {
        list.append(&details_note("Wi-Fi is off."));
        return;
    }
    list.append(&details_note("Looking for networks…"));

    // Ask for a fresh scan; NetworkManager refuses if it scanned just now,
    // and the last results are good enough then.
    let scan = HashMap::<String, glib::Variant>::new().to_variant();
    let _ = dbus::call(&wireless, "RequestScan", Some((scan,).to_variant())).await;

    let networks = match scan_results(&wireless).await {
        Ok(networks) => networks,
        Err(err) => {
            clear(&list);
            list.append(&details_note(&format!(
                "Can't list networks: {}",
                err.message()
            )));
            return;
        }
    };
    let saved = saved_networks().await.unwrap_or_default();
    let active = path_prop(&wireless, "ActiveAccessPoint").unwrap_or_default();

    clear(&list);
    if networks.is_empty() {
        list.append(&details_note("No networks found."));
    }
    for network in sort_networks(networks, &active) {
        let is_active = network.ap == active;
        let connection = saved.get(&network.ssid).cloned();
        let row = Row::new(signal_icon(network.strength), &network.ssid);
        // Lux can't ask for a new network's password yet.
        let locked = network.secured && connection.is_none() && !is_active;
        row.set_subtitle(match (is_active, locked, &connection) {
            (true, ..) => "Connected",
            (_, true, _) => "Needs a password",
            (.., Some(_)) => "Saved",
            _ => "Open network",
        });
        row.button.set_sensitive(!locked);
        if locked {
            let why = "Needs a password; Lux can't ask for one yet";
            row.button.set_tooltip_text(Some(why));
        }
        row.set_end_icon(if locked {
            "network-wireless-encrypted-symbolic"
        } else {
            radio(is_active)
        });
        let device_path = device_path.clone();
        let refresh = Rc::clone(&refresh);
        let list_for_reload = list.clone();
        let state_for_reload = Rc::clone(&state);
        row.button.connect_clicked(move |_| {
            if is_active {
                return;
            }
            let (connection, ap, device_path) =
                (connection.clone(), network.ap.clone(), device_path.clone());
            let refresh = Rc::clone(&refresh);
            let list = list_for_reload.clone();
            let state = Rc::clone(&state_for_reload);
            glib::spawn_future_local(async move {
                if let Err(err) = connect(connection, &ap, &device_path, &state).await {
                    eprintln!("lux-shell: wifi: {err}");
                }
                refresh();
                load_networks(state, list, refresh).await;
            });
        });
        list.append(&row.button);
    }
}

/// A saved connection is activated as is; an open network gets a new
/// connection that NetworkManager fills in from the access point.
async fn connect(
    connection: Option<String>,
    ap: &str,
    device: &str,
    state: &Rc<RefCell<State>>,
) -> Result<(), glib::Error> {
    let Some(nm) = state.borrow().nm.clone() else {
        return Ok(());
    };
    match connection {
        Some(connection) => {
            let args = (
                object_path(&connection),
                object_path(device),
                object_path(ap),
            );
            dbus::call(&nm, "ActivateConnection", Some(args.to_variant())).await?;
        }
        None => {
            let empty = HashMap::<String, HashMap<String, glib::Variant>>::new();
            let args = (empty, object_path(device), object_path(ap));
            dbus::call(&nm, "AddAndActivateConnection", Some(args.to_variant())).await?;
        }
    }
    Ok(())
}

struct Network {
    ssid: String,
    strength: u8,
    secured: bool,
    ap: String,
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
            secured: is_secured(
                prop(&ap, "Flags").unwrap_or(0),
                prop(&ap, "WpaFlags").unwrap_or(0),
                prop(&ap, "RsnFlags").unwrap_or(0),
            ),
            ap: path,
        });
    }
    Ok(networks)
}

/// Saved Wi-Fi connections by SSID: SSID -> connection object path.
async fn saved_networks() -> Result<HashMap<String, String>, glib::Error> {
    let settings = dbus::system_proxy(NM, SETTINGS_PATH, SETTINGS_IFACE).await?;
    let reply = dbus::call(&settings, "ListConnections", None).await?;
    let mut saved = HashMap::new();
    for path in paths(&reply.child_value(0)) {
        let Ok(connection) = dbus::system_proxy(NM, &path, CONNECTION_IFACE).await else {
            continue;
        };
        let Ok(reply) = dbus::call(&connection, "GetSettings", None).await else {
            continue;
        };
        let settings = reply.child_value(0);
        let ssid = dbus::dict_get(&settings, "802-11-wireless")
            .and_then(|wifi| dbus::dict_get(&wifi, "ssid"))
            .and_then(|ssid| ssid.get::<Vec<u8>>());
        if let Some(ssid) = ssid {
            saved.insert(String::from_utf8_lossy(&ssid).into_owned(), path);
        }
    }
    Ok(saved)
}

fn ssid(ap: &gio::DBusProxy) -> String {
    let bytes = prop::<Vec<u8>>(ap, "Ssid").unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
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

/// NM_802_11_AP_FLAGS_PRIVACY, or any WPA/RSN security.
fn is_secured(flags: u32, wpa_flags: u32, rsn_flags: u32) -> bool {
    flags & 1 != 0 || wpa_flags != 0 || rsn_flags != 0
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
    use super::{Network, is_secured, signal_icon, sort_networks};

    fn net(ssid: &str, strength: u8, ap: &str) -> Network {
        Network {
            ssid: ssid.into(),
            strength,
            secured: false,
            ap: ap.into(),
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
    fn security_from_any_flag() {
        assert!(!is_secured(0, 0, 0));
        assert!(is_secured(1, 0, 0));
        assert!(is_secured(0, 0, 0x188));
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
