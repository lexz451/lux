//! Network indicator: NetworkManager's primary connection.
//!
//! Icons follow GNOME's top bar: wired, Wi-Fi by signal strength, VPN or
//! mobile; "acquiring" while connecting; "no route" when NetworkManager's
//! connectivity check says the internet isn't reachable.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus::{self, path_prop, prop};
use crate::shared::Shared;

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const ACTIVE_IFACE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const AP_IFACE: &str = "org.freedesktop.NetworkManager.AccessPoint";
const WIFI_TYPE: &str = "802-11-wireless";

/// The icon to show, or None without a network to speak of.
pub type State = Shared<Option<&'static str>>;

/// Follow the network, for as long as the shell runs.
pub fn watch() -> Rc<State> {
    let icon = Shared::new(None);
    let shown = Rc::clone(&icon);
    glib::spawn_future_local(async move {
        match dbus::system_proxy(NM, NM_PATH, NM).await {
            Ok(nm) => Watch::start(nm, shown),
            Err(err) => eprintln!("lux-shell: network: {err}"),
        }
    });
    icon
}

pub fn indicator(state: &State) -> gtk::Image {
    let image = gtk::Image::new();
    state.show_on(&image, |image, icon| {
        image.set_visible(icon.is_some());
        if let Some(icon) = icon {
            image.set_icon_name(Some(icon));
        }
    });
    image
}

/// A proxy plus our handler on it, disconnected when replaced.
type Watched = Option<(gio::DBusProxy, glib::SignalHandlerId)>;

struct Watch {
    nm: gio::DBusProxy,
    icon: Rc<State>,
    /// Object path of the primary connection we last saw, and whether it's Wi-Fi.
    /// NetworkManager tells the two one after the other.
    primary: RefCell<(String, bool)>,
    /// The primary connection while it is Wi-Fi, to follow access point changes.
    active: RefCell<Watched>,
    /// Its current access point, for signal strength.
    ap: RefCell<Watched>,
}

impl Watch {
    fn start(nm: gio::DBusProxy, icon: Rc<State>) {
        let watch = Rc::new(Watch {
            nm: nm.clone(),
            icon,
            primary: RefCell::default(),
            active: RefCell::default(),
            ap: RefCell::default(),
        });
        watch.refresh();
        // The handler keeps the watch alive for as long as NetworkManager's
        // proxy lives, which is as long as the shell.
        dbus::on_properties_changed(&nm, move |_| watch.refresh());
    }

    fn refresh(self: &Rc<Self>) {
        let primary = path_prop(&self.nm, "PrimaryConnection").unwrap_or_default();
        let is_wifi =
            prop::<String>(&self.nm, "PrimaryConnectionType").as_deref() == Some(WIFI_TYPE);
        let now = (primary.clone(), is_wifi);
        if *self.primary.borrow() != now {
            self.primary.replace(now);
            unwatch(&self.active);
            unwatch(&self.ap);
            if is_wifi && primary != "/" {
                glib::spawn_future_local(Rc::clone(self).follow_active(primary));
            }
        }
        self.redraw();
    }

    fn redraw(&self) {
        let strength = self
            .ap
            .borrow()
            .as_ref()
            .and_then(|(ap, _)| prop::<u8>(ap, "Strength"));
        self.icon.set(icon_name(
            prop(&self.nm, "State").unwrap_or(0),
            prop(&self.nm, "Connectivity").unwrap_or(0),
            &prop::<String>(&self.nm, "PrimaryConnectionType").unwrap_or_default(),
            strength,
        ));
    }

    /// Watch the Wi-Fi primary connection; its `SpecificObject` is the access
    /// point, which changes when roaming.
    async fn follow_active(self: Rc<Self>, path: String) {
        let active = match dbus::system_proxy(NM, &path, ACTIVE_IFACE).await {
            Ok(active) => active,
            Err(err) => return eprintln!("lux-shell: network: {err}"),
        };
        if self.primary.borrow().0 != path {
            return; // the primary connection changed while we waited
        }
        let weak = Rc::downgrade(&self);
        let id = dbus::on_properties_changed(&active, move |active| follow_ap(&weak, active));
        unwatch(&self.active);
        self.active.replace(Some((active.clone(), id)));
        follow_ap(&Rc::downgrade(&self), &active);
    }

    async fn follow_ap(self: Rc<Self>, active: gio::DBusProxy, ap_path: String) {
        let ap = match dbus::system_proxy(NM, &ap_path, AP_IFACE).await {
            Ok(ap) => ap,
            Err(err) => return eprintln!("lux-shell: network: {err}"),
        };
        // Still the same connection and access point?
        let current = self.active.borrow().as_ref().map(|(a, _)| a.clone());
        if current.as_ref() != Some(&active)
            || path_prop(&active, "SpecificObject").as_deref() != Some(ap_path.as_str())
        {
            return;
        }
        let weak = Rc::downgrade(&self);
        let id = dbus::on_properties_changed(&ap, move |_| {
            if let Some(watch) = weak.upgrade() {
                watch.redraw();
            }
        });
        unwatch(&self.ap);
        self.ap.replace(Some((ap, id)));
        self.redraw();
    }
}

/// Start following the access point the active connection currently uses,
/// unless we already are.
fn follow_ap(watch: &Weak<Watch>, active: &gio::DBusProxy) {
    let Some(watch) = watch.upgrade() else {
        return;
    };
    let Some(ap_path) = path_prop(active, "SpecificObject").filter(|p| p != "/") else {
        return;
    };
    let following = watch
        .ap
        .borrow()
        .as_ref()
        .is_some_and(|(ap, _)| ap.object_path() == ap_path);
    if !following {
        glib::spawn_future_local(watch.follow_ap(active.clone(), ap_path));
    }
}

fn unwatch(watched: &RefCell<Watched>) {
    if let Some((proxy, id)) = watched.take() {
        proxy.disconnect(id);
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Wired,
    Wifi,
    Vpn,
    Cellular,
}

impl Kind {
    fn from_type(connection_type: &str) -> Kind {
        match connection_type {
            WIFI_TYPE => Kind::Wifi,
            "vpn" | "wireguard" => Kind::Vpn,
            "gsm" | "cdma" => Kind::Cellular,
            // Ethernet, and bridges, bonds and VLANs on top of it.
            _ => Kind::Wired,
        }
    }

    fn acquiring(self) -> &'static str {
        match self {
            Kind::Wired => "network-wired-acquiring-symbolic",
            Kind::Wifi => "network-wireless-acquiring-symbolic",
            Kind::Vpn => "network-vpn-acquiring-symbolic",
            Kind::Cellular => "network-cellular-acquiring-symbolic",
        }
    }

    fn no_route(self) -> &'static str {
        match self {
            Kind::Wired => "network-wired-no-route-symbolic",
            Kind::Wifi => "network-wireless-no-route-symbolic",
            Kind::Vpn => "network-vpn-no-route-symbolic",
            Kind::Cellular => "network-cellular-no-route-symbolic",
        }
    }
}

/// The icon for NetworkManager's `State` and `Connectivity` and the primary
/// connection's type, or `None` when NetworkManager isn't running.
fn icon_name(
    state: u32,
    connectivity: u32,
    connection_type: &str,
    wifi_strength: Option<u8>,
) -> Option<&'static str> {
    // NMState: 0 unknown, 10 asleep, 20 disconnected, 30 disconnecting,
    // 40 connecting, 50 connected (local), 60 (site), 70 (global).
    let kind = Kind::from_type(connection_type);
    match state {
        0 => return None,
        10..=30 => return Some("network-offline-symbolic"),
        40 => return Some(kind.acquiring()),
        _ => {}
    }
    // NMConnectivityState: 0 unknown (check off), 1 none, 2 portal,
    // 3 limited, 4 full.
    if (1..=3).contains(&connectivity) {
        return Some(kind.no_route());
    }
    Some(match kind {
        Kind::Wired => "network-wired-symbolic",
        Kind::Vpn => "network-vpn-symbolic",
        Kind::Cellular => "network-cellular-connected-symbolic",
        // Thresholds from GNOME Shell's signalToIcon().
        Kind::Wifi => match wifi_strength {
            None => "network-wireless-connected-symbolic",
            Some(s) if s < 20 => "network-wireless-signal-none-symbolic",
            Some(s) if s < 40 => "network-wireless-signal-weak-symbolic",
            Some(s) if s < 50 => "network-wireless-signal-ok-symbolic",
            Some(s) if s < 80 => "network-wireless-signal-good-symbolic",
            Some(_) => "network-wireless-signal-excellent-symbolic",
        },
    })
}

#[cfg(test)]
mod tests {
    use super::icon_name;

    const FULL: u32 = 4;

    #[test]
    fn hidden_without_networkmanager() {
        assert_eq!(icon_name(0, 0, "", None), None);
    }

    #[test]
    fn offline_when_disconnected() {
        assert_eq!(icon_name(20, 1, "", None), Some("network-offline-symbolic"));
    }

    #[test]
    fn acquiring_while_connecting() {
        assert_eq!(
            icon_name(40, 0, "802-11-wireless", None),
            Some("network-wireless-acquiring-symbolic")
        );
    }

    #[test]
    fn wired_connected() {
        assert_eq!(
            icon_name(70, FULL, "802-3-ethernet", None),
            Some("network-wired-symbolic")
        );
        // Connectivity check turned off.
        assert_eq!(
            icon_name(70, 0, "802-3-ethernet", None),
            Some("network-wired-symbolic")
        );
    }

    #[test]
    fn no_route_without_full_connectivity() {
        assert_eq!(
            icon_name(60, 3, "802-3-ethernet", None),
            Some("network-wired-no-route-symbolic")
        );
        assert_eq!(
            icon_name(60, 2, "802-11-wireless", Some(90)),
            Some("network-wireless-no-route-symbolic")
        );
    }

    #[test]
    fn wifi_signal_levels() {
        let wifi = |s| icon_name(70, FULL, "802-11-wireless", Some(s)).unwrap();
        assert_eq!(wifi(10), "network-wireless-signal-none-symbolic");
        assert_eq!(wifi(20), "network-wireless-signal-weak-symbolic");
        assert_eq!(wifi(45), "network-wireless-signal-ok-symbolic");
        assert_eq!(wifi(79), "network-wireless-signal-good-symbolic");
        assert_eq!(wifi(80), "network-wireless-signal-excellent-symbolic");
        assert_eq!(
            icon_name(70, FULL, "802-11-wireless", None),
            Some("network-wireless-connected-symbolic")
        );
    }

    #[test]
    fn vpn_and_mobile() {
        assert_eq!(
            icon_name(70, FULL, "wireguard", None),
            Some("network-vpn-symbolic")
        );
        assert_eq!(
            icon_name(70, FULL, "gsm", None),
            Some("network-cellular-connected-symbolic")
        );
    }
}
