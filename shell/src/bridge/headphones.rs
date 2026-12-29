//! Bluetooth headphones that connected for calls only: music then plays in the quality
//! of a call. It happens to AirPods that come back after a break. BlueZ is asked once
//! for the part for music, a while after they connected or lost it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::dbus::{self, dict_get};

const BLUEZ: &str = "org.bluez";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const DEVICE: &str = "org.bluez.Device1";
const TRANSPORT: &str = "org.bluez.MediaTransport1";
/// Bluetooth's number for "takes music" (A2DP sink).
const MUSIC: &str = "0000110b-0000-1000-8000-00805f9b34fb";
/// Time to connect everything by themselves, or to change the codec.
const WAIT: Duration = Duration::from_secs(8);
/// Between two attempts for the same headphones: who doesn't want it isn't pressed.
const PAUSE: Duration = Duration::from_secs(60);

pub async fn run() {
    let Ok(bus) = gio::bus_get_future(gio::BusType::System).await else {
        return;
    };
    let tried: Rc<RefCell<HashMap<String, Instant>>> = Rc::default();
    let look = move |device: String| {
        let now = Instant::now();
        let last = tried.borrow().get(&device).copied();
        if last.is_some_and(|last| now.duration_since(last) < PAUSE) {
            return;
        }
        tried.borrow_mut().insert(device.clone(), now);
        let tried = Rc::clone(&tried);
        glib::spawn_future_local(async move {
            glib::timeout_future(WAIT).await;
            match repair(&device).await {
                // Nothing was asked, so the next time counts as the first.
                Ok(false) => {
                    tried.borrow_mut().remove(&device);
                }
                Ok(true) => eprintln!("lux-bridge: headphones: asked for the music connection"),
                Err(err) => eprintln!("lux-bridge: headphones: {}", err.message()),
            }
        });
    };
    let connected = look.clone();
    let _connected = bus.subscribe_to_signal(
        Some(BLUEZ),
        Some("org.freedesktop.DBus.Properties"),
        Some("PropertiesChanged"),
        None,
        Some(DEVICE),
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let resolved = dict_get(&signal.parameters.child_value(1), "ServicesResolved");
            if resolved.and_then(|v| v.get()) == Some(true) {
                connected(signal.object_path.to_owned());
            }
        },
    );
    let _lost = bus.subscribe_to_signal(
        Some(BLUEZ),
        Some(OBJECT_MANAGER),
        Some("InterfacesRemoved"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let (path, gone) = (
                signal.parameters.child_value(0),
                signal.parameters.child_value(1),
            );
            let gone: Vec<String> = gone.get().unwrap_or_default();
            if gone.iter().any(|iface| iface == TRANSPORT)
                && let Some(device) = path.str().and_then(device_of)
            {
                look(device.to_owned());
            }
        },
    );
    std::future::pending::<()>().await;
}

/// Asks for the music connection where only that is missing; whether it did.
async fn repair(device: &str) -> Result<bool, glib::Error> {
    let manager = dbus::system_proxy(BLUEZ, "/", OBJECT_MANAGER).await?;
    let objects = dbus::call(&manager, "GetManagedObjects", None).await?;
    if !lacks_music(&objects.child_value(0), device) {
        return Ok(false);
    }
    let proxy = dbus::system_proxy(BLUEZ, device, DEVICE).await?;
    dbus::call(&proxy, "ConnectProfile", Some((MUSIC,).to_variant())).await?;
    Ok(true)
}

/// "/org/bluez/hci0/dev_X" of what is below it.
fn device_of(path: &str) -> Option<&str> {
    let start = path.find("/dev_")? + 1;
    let end = path[start..].find('/').map_or(path.len(), |at| start + at);
    Some(&path[..end])
}

/// Connected, takes music, and has no connection for it. `objects` is `a{oa{sa{sv}}}`.
fn lacks_music(objects: &glib::Variant, device: &str) -> bool {
    let Some(props) = dict_get(objects, device).and_then(|ifaces| dict_get(&ifaces, DEVICE)) else {
        return false;
    };
    let yes = |key| dict_get(&props, key).and_then(|v| v.get()) == Some(true);
    let uuids: Vec<String> = dict_get(&props, "UUIDs")
        .and_then(|v| v.get())
        .unwrap_or_default();
    let has_transport = objects.iter().any(|object| {
        object.child_value(0).str().and_then(device_of) == Some(device)
            && dict_get(&object.child_value(1), TRANSPORT).is_some()
    });
    yes("Connected")
        && yes("ServicesResolved")
        && uuids.iter().any(|uuid| uuid == MUSIC)
        && !has_transport
}

#[cfg(test)]
mod tests {
    use super::*;

    fn objects(connected: bool, uuid: &str, transport: bool) -> glib::Variant {
        let transport = match transport {
            true => {
                ", '/org/bluez/hci0/dev_A/sep2/fd0': {'org.bluez.MediaTransport1': {'State': <'idle'>}}"
            }
            false => "",
        };
        let text = format!(
            "{{objectpath '/org/bluez/hci0/dev_A': {{'org.bluez.Device1': {{'Connected': <{connected}>, \
             'ServicesResolved': <true>, 'UUIDs': <['{uuid}']>}}}}, \
             '/org/bluez/hci0/dev_AB/fd1': {{'org.bluez.MediaTransport1': {{'State': <'idle'>}}}}{transport}}}"
        );
        glib::Variant::parse(None, &text).unwrap()
    }

    #[test]
    fn asks_only_where_music_is_missing() {
        let device = "/org/bluez/hci0/dev_A";
        assert!(lacks_music(&objects(true, MUSIC, false), device));
        assert!(!lacks_music(&objects(true, MUSIC, true), device));
        assert!(!lacks_music(&objects(false, MUSIC, false), device));
        let mouse = "00001812-0000-1000-8000-00805f9b34fb";
        assert!(!lacks_music(&objects(true, mouse, false), device));
        assert!(!lacks_music(
            &objects(true, MUSIC, false),
            "/org/bluez/hci0/dev_C"
        ));
    }

    #[test]
    fn finds_the_device_of_a_connection() {
        let device = Some("/org/bluez/hci0/dev_A");
        assert_eq!(device_of("/org/bluez/hci0/dev_A/sep2/fd0"), device);
        assert_eq!(device_of("/org/bluez/hci0/dev_A"), device);
        assert_eq!(device_of("/org/bluez/hci0"), None);
    }
}
