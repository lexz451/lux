//! Bluetooth tile, through BlueZ: the tile turns the adapter on and off, and
//! its details list paired devices, which connect or disconnect on a click.
//! Pairing new devices comes later.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::tile::Tile;
use super::{Details, Refresh, clear, details_list, details_note, details_row};
use crate::dbus;

const BLUEZ: &str = "org.bluez";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
const DEVICE_IFACE: &str = "org.bluez.Device1";

/// What BlueZ knows: the first adapter and the paired devices.
#[derive(Default)]
struct Bluez {
    adapter: Option<(String, bool)>,
    devices: Vec<Device>,
}

struct Device {
    path: String,
    alias: String,
    icon: String,
    connected: bool,
}

pub fn tile(details: &Rc<Details>) -> (Tile, Refresh) {
    let tile = Tile::new("bluetooth-active-symbolic", "Bluetooth", true);
    let (scroll, list) = details_list();

    let refresh: Refresh = Rc::new(glib::clone!(
        #[strong]
        tile,
        move || {
            let tile = tile.clone();
            glib::spawn_future_local(async move {
                let bluez = read().await.unwrap_or_default();
                update_tile(&tile, &bluez);
            });
        }
    ));

    let load: Refresh = Rc::new(glib::clone!(
        #[weak]
        list,
        #[strong]
        refresh,
        move || {
            glib::spawn_future_local(load_devices(list.clone(), Rc::clone(&refresh)));
        }
    ));
    details.add("bluetooth", "Bluetooth Devices", &scroll, load);

    tile.connect_clicked(glib::clone!(
        #[strong]
        refresh,
        move || {
            let refresh = Rc::clone(&refresh);
            glib::spawn_future_local(async move {
                if let Err(err) = toggle_power().await {
                    eprintln!("lux-shell: bluetooth: {err}");
                }
                refresh();
            });
        }
    ));
    let details = Rc::clone(details);
    tile.connect_expand(move || details.toggle("bluetooth"));

    (tile, refresh)
}

fn update_tile(tile: &Tile, bluez: &Bluez) {
    let Some((_, powered)) = bluez.adapter else {
        tile.set_sensitive(false);
        tile.set_subtitle("Unavailable");
        return;
    };
    tile.set_sensitive(true);
    tile.set_active(powered);
    tile.set_icon(if powered {
        "bluetooth-active-symbolic"
    } else {
        "bluetooth-disabled-symbolic"
    });
    let connected: Vec<&str> = bluez
        .devices
        .iter()
        .filter(|d| d.connected)
        .map(|d| d.alias.as_str())
        .collect();
    tile.set_subtitle(&subtitle(powered, &connected));
}

fn subtitle(powered: bool, connected: &[&str]) -> String {
    match (powered, connected) {
        (false, _) => "Off".into(),
        (true, []) => "On".into(),
        (true, [one]) => (*one).into(),
        (true, many) => format!("{} connected", many.len()),
    }
}

async fn load_devices(list: gtk::ListBox, refresh: Refresh) {
    clear(&list);
    let bluez = match read().await {
        Ok(bluez) => bluez,
        Err(err) => {
            list.append(&details_note(&format!(
                "Can't reach BlueZ: {}",
                err.message()
            )));
            return;
        }
    };
    match bluez.adapter {
        None => return list.append(&details_note("No Bluetooth adapter.")),
        Some((_, false)) => return list.append(&details_note("Bluetooth is off.")),
        Some(_) => {}
    }
    if bluez.devices.is_empty() {
        list.append(&details_note("No paired devices."));
    }
    for device in bluez.devices {
        let icon = if device.icon.is_empty() {
            "bluetooth-active-symbolic".to_owned()
        } else {
            format!("{}-symbolic", device.icon)
        };
        let end_icon = device.connected.then_some("object-select-symbolic");
        let row = details_row(&icon, &device.alias, end_icon);
        row.set_tooltip_text(Some(if device.connected {
            "Disconnect"
        } else {
            "Connect"
        }));
        let gesture = gtk::GestureClick::new();
        let refresh = Rc::clone(&refresh);
        let list_for_reload = list.clone();
        gesture.connect_released(glib::clone!(
            #[weak]
            row,
            move |_, _, _, _| {
                row.set_sensitive(false);
                let (path, connected) = (device.path.clone(), device.connected);
                let refresh = Rc::clone(&refresh);
                let list = list_for_reload.clone();
                glib::spawn_future_local(async move {
                    let method = if connected { "Disconnect" } else { "Connect" };
                    let result = match dbus::system_proxy(BLUEZ, &path, DEVICE_IFACE).await {
                        Ok(device) => dbus::call(&device, method, None).await.map(|_| ()),
                        Err(err) => Err(err),
                    };
                    if let Err(err) = result {
                        eprintln!("lux-shell: bluetooth: {method}: {err}");
                    }
                    refresh();
                    load_devices(list, refresh).await;
                });
            }
        ));
        row.add_controller(gesture);
        list.append(&row);
    }
}

async fn toggle_power() -> Result<(), glib::Error> {
    let powered = powered().await?;
    set_powered(!powered).await
}

/// Whether the first adapter is on; false without an adapter.
pub(super) async fn powered() -> Result<bool, glib::Error> {
    Ok(read().await?.adapter.is_some_and(|(_, powered)| powered))
}

/// Turn the first adapter on or off; nothing to do without one.
pub(super) async fn set_powered(on: bool) -> Result<(), glib::Error> {
    let Some((path, _)) = read().await?.adapter else {
        return Ok(());
    };
    let adapter = dbus::system_proxy(BLUEZ, &path, ADAPTER_IFACE).await?;
    dbus::set_property(&adapter, "Powered", on.to_variant()).await
}

/// BlueZ's objects, from its object manager.
async fn read() -> Result<Bluez, glib::Error> {
    let manager = dbus::system_proxy(BLUEZ, "/", OBJECT_MANAGER).await?;
    let reply = dbus::call(&manager, "GetManagedObjects", None).await?;
    let mut bluez = Bluez::default();
    // a{oa{sa{sv}}}: object path -> interface -> properties.
    for entry in reply.child_value(0).iter() {
        let path = entry.child_value(0).str().unwrap_or_default().to_owned();
        let interfaces = entry.child_value(1);
        let get = |iface: &str, key: &str| {
            dbus::dict_get(&interfaces, iface).and_then(|props| dbus::dict_get(&props, key))
        };
        if bluez.adapter.is_none() && dbus::dict_get(&interfaces, ADAPTER_IFACE).is_some() {
            let powered = get(ADAPTER_IFACE, "Powered").and_then(|v| v.get::<bool>());
            bluez.adapter = Some((path.clone(), powered.unwrap_or(false)));
        }
        let paired = get(DEVICE_IFACE, "Paired").and_then(|v| v.get::<bool>());
        if paired == Some(true) {
            let string = |key| get(DEVICE_IFACE, key).and_then(|v| v.get::<String>());
            bluez.devices.push(Device {
                alias: string("Alias").unwrap_or_else(|| path.clone()),
                icon: string("Icon").unwrap_or_default(),
                connected: get(DEVICE_IFACE, "Connected")
                    .and_then(|v| v.get::<bool>())
                    .unwrap_or(false),
                path,
            });
        }
    }
    bluez
        .devices
        .sort_by_key(|d| (!d.connected, d.alias.to_lowercase()));
    Ok(bluez)
}

#[cfg(test)]
mod tests {
    use super::subtitle;

    #[test]
    fn subtitle_names_one_device_and_counts_more() {
        assert_eq!(subtitle(false, &["Headphones"]), "Off");
        assert_eq!(subtitle(true, &[]), "On");
        assert_eq!(subtitle(true, &["Headphones"]), "Headphones");
        assert_eq!(subtitle(true, &["Headphones", "Mouse"]), "2 connected");
    }
}
