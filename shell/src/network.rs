//! Network indicator: NetworkManager's primary connection.
//!
//! Icons follow GNOME's top bar: wired, Wi-Fi by signal strength, VPN or
//! mobile; "acquiring" while connecting; "no route" when NetworkManager's
//! connectivity check says the internet isn't reachable. A wired connection that
//! works has no icon: there's nothing to know about it, unless a VPN runs over it.

use std::cell::{Cell, RefCell};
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    /// None without a network to speak of, or with a wired one that works.
    icon: Option<&'static str>,
    /// "Wired, connected", or empty without NetworkManager.
    pub words: &'static str,
}

pub type State = Shared<View>;

/// Follow the network, for as long as the shell runs.
pub fn watch() -> Rc<State> {
    let view = Shared::new(View::default());
    let shown = Rc::clone(&view);
    glib::spawn_future_local(async move {
        match dbus::system_proxy(NM, NM_PATH, NM).await {
            Ok(nm) => Watch::start(nm, shown),
            Err(err) => eprintln!("lux-shell: network: {err}"),
        }
    });
    view
}

pub fn indicator(state: &State) -> gtk::Image {
    let image = gtk::Image::new();
    state.show_on(&image, |image, view| {
        image.set_visible(view.icon.is_some());
        if let Some(icon) = view.icon {
            image.set_icon_name(Some(icon));
        }
    });
    image
}

/// A proxy plus our handler on it, disconnected when replaced.
type Watched = Option<(gio::DBusProxy, glib::SignalHandlerId)>;

struct Watch {
    nm: gio::DBusProxy,
    view: Rc<State>,
    /// The paths of the active connections, and whether one is a VPN: also one that
    /// isn't the primary connection, for a company's network alone.
    all: RefCell<Vec<String>>,
    vpn: Cell<bool>,
    /// Object path of the primary connection we last saw, and whether it's Wi-Fi.
    /// NetworkManager tells the two one after the other.
    primary: RefCell<(String, bool)>,
    /// The primary connection while it is Wi-Fi, to follow access point changes.
    active: RefCell<Watched>,
    /// Its current access point, for signal strength.
    ap: RefCell<Watched>,
}

impl Watch {
    fn start(nm: gio::DBusProxy, view: Rc<State>) {
        let watch = Rc::new(Watch {
            nm: nm.clone(),
            view,
            all: RefCell::default(),
            vpn: Cell::new(false),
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
        let all = self.nm.cached_property("ActiveConnections");
        let all: Vec<String> = all
            .iter()
            .flat_map(|all| all.iter())
            .filter_map(|path| path.str().map(str::to_owned))
            .collect();
        if *self.all.borrow() != all {
            self.all.replace(all.clone());
            glib::spawn_future_local(Rc::clone(self).look_for_vpn(all));
        }
        self.redraw();
    }

    async fn look_for_vpn(self: Rc<Self>, all: Vec<String>) {
        let mut vpn = false;
        for path in &all {
            // One that just ended has no answer.
            if let Ok(active) = dbus::system_proxy(NM, path, ACTIVE_IFACE).await {
                let kind = prop::<String>(&active, "Type").unwrap_or_default();
                vpn |= matches!(Kind::from_type(&kind), Kind::Vpn);
            }
        }
        // Others came or went while we asked: that asks again.
        if *self.all.borrow() == all {
            self.vpn.set(vpn);
            self.redraw();
        }
    }

    fn redraw(&self) {
        let strength = self
            .ap
            .borrow()
            .as_ref()
            .and_then(|(ap, _)| prop::<u8>(ap, "Strength"));
        self.view.set(view(
            prop(&self.nm, "State").unwrap_or(0),
            prop(&self.nm, "Connectivity").unwrap_or(0),
            &prop::<String>(&self.nm, "PrimaryConnectionType").unwrap_or_default(),
            strength,
            self.vpn.get(),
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

/// What to show for them, with `vpn` for one beside the primary connection.
fn view(
    state: u32,
    connectivity: u32,
    connection_type: &str,
    wifi_strength: Option<u8>,
    vpn: bool,
) -> View {
    const WIRED: &str = "network-wired-symbolic";
    let Some(icon) = icon_name(state, connectivity, connection_type, wifi_strength) else {
        return View::default();
    };
    let [connected, connecting, no_internet] = match Kind::from_type(connection_type) {
        Kind::Wired => [
            "Wired, connected",
            "Wired, connecting",
            "Wired, no internet",
        ],
        Kind::Wifi => [
            "Wi-Fi, connected",
            "Wi-Fi, connecting",
            "Wi-Fi, no internet",
        ],
        Kind::Vpn => ["VPN, connected", "VPN, connecting", "VPN, no internet"],
        Kind::Cellular => [
            "Mobile, connected",
            "Mobile, connecting",
            "Mobile, no internet",
        ],
    };
    let words = match state {
        10..=30 => "Not connected",
        40 => connecting,
        _ if (1..=3).contains(&connectivity) => no_internet,
        _ if icon == WIRED && vpn => "Wired, with a VPN",
        _ => connected,
    };
    let icon = match icon {
        WIRED if vpn => Some("network-vpn-symbolic"),
        WIRED => None,
        icon => Some(icon),
    };
    View { icon, words }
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
    use super::{View, icon_name, view};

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
    fn a_wired_connection_shows_only_what_matters() {
        let wired = |state, connectivity, vpn| {
            let View { icon, words } = view(state, connectivity, "802-3-ethernet", None, vpn);
            (icon, words)
        };
        assert_eq!(wired(70, FULL, false), (None, "Wired, connected"));
        assert_eq!(wired(70, 0, false), (None, "Wired, connected"));
        let vpn = (Some("network-vpn-symbolic"), "Wired, with a VPN");
        assert_eq!(wired(70, FULL, true), vpn);
        let broken = (
            Some("network-wired-no-route-symbolic"),
            "Wired, no internet",
        );
        assert_eq!(wired(70, 1, false), broken);
        assert_eq!(wired(60, 3, true), broken);
        let starting = (
            Some("network-wired-acquiring-symbolic"),
            "Wired, connecting",
        );
        assert_eq!(wired(40, 0, false), starting);
        // Unplugged: there's no primary connection then.
        let none = view(20, 1, "", None, false);
        assert_eq!(none.icon, Some("network-offline-symbolic"));
        assert_eq!(none.words, "Not connected");
        // The others always have theirs.
        let wifi = view(70, FULL, "802-11-wireless", Some(90), true);
        assert_eq!(
            wifi.icon,
            Some("network-wireless-signal-excellent-symbolic")
        );
        assert!(view(70, FULL, "vpn", None, true).icon.is_some());
        assert_eq!(view(0, 0, "", None, false), View::default());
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
