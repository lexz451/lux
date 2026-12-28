//! Whether there is Wi-Fi to connect to: the hardware, and no connection.

use gtk::glib;
use lux_shell::dbus::{self, prop};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIFI: u32 = 2;

/// NetworkManager's states up to "disconnected"; it says 0 when it doesn't know.
fn offline(state: u32) -> bool {
    (1..=20).contains(&state)
}

/// Call `changed` now and whenever the connection comes or goes. Never without Wi-Fi
/// hardware.
pub async fn watch(changed: impl Fn(bool) + 'static) -> Result<(), glib::Error> {
    let nm = dbus::system_proxy(NM, NM_PATH, NM).await?;
    let devices = dbus::call(&nm, "GetDevices", None).await?;
    for path in devices.child_value(0).iter() {
        let device = dbus::system_proxy(NM, path.str().unwrap_or("/"), DEVICE).await?;
        if prop::<u32>(&device, "DeviceType") == Some(WIFI) {
            let tell = move |nm: &gtk::gio::DBusProxy| {
                changed(offline(prop(nm, "State").unwrap_or(0)));
            };
            tell(&nm);
            dbus::on_properties_changed(&nm, tell);
            // For as long as the program runs.
            std::mem::forget(nm);
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_connection_on_its_way_counts() {
        // Unknown, off, disconnected, connecting, connected.
        let states = [0, 10, 20, 40, 70].map(super::offline);
        assert_eq!(states, [false, true, true, false, false]);
    }
}
