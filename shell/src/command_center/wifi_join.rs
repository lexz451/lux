//! Joining a Wi-Fi network through NetworkManager, and what went wrong.
//!
//! What was saved before stays as it was until a new password works. A new
//! connection is "volatile" at first: NetworkManager forgets it by itself when
//! it fails, also without us. Passwords go to NetworkManager over D-Bus and
//! nowhere else.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::wifi::{CONNECTION_IFACE, DEVICE_IFACE, NM, Network};
use crate::dbus::{self, object_path, prop};

const ACTIVE_IFACE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const WIFI_SECURITY: &str = "802-11-wireless-security";
/// Its polkit action for connections that all users have.
const FOR_ALL_USERS: &str = "org.freedesktop.NetworkManager.settings.modify.system";
/// How often to look how it goes.
const LOOK: Duration = Duration::from_millis(100);

/// Set when the attempt isn't wanted any more.
pub type Cancelled = Rc<Cell<bool>>;

/// A connection's settings, by section.
type Settings = HashMap<String, HashMap<String, glib::Variant>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Security {
    /// No password, encrypted ("Enhanced Open") or not.
    Open,
    /// WPA2 or WPA3 with a password; `sae`: WPA3 only.
    Password { sae: bool },
    /// A user name, certificates, or WEP: that's for Settings.
    Other,
}

impl Security {
    /// From an access point's `Flags`, `WpaFlags` and `RsnFlags`.
    pub fn from_flags(flags: u32, wpa: u32, rsn: u32) -> Security {
        const PRIVACY: u32 = 0x1;
        const PSK: u32 = 0x100;
        const SAE: u32 = 0x400;
        const OWE: u32 = 0x800;
        const OWE_TRANSITION: u32 = 0x1000;
        let any = wpa | rsn;
        if any & PSK != 0 {
            Security::Password { sae: false }
        } else if any & SAE != 0 {
            Security::Password { sae: true }
        } else if any & (OWE | OWE_TRANSITION) != 0 || (any == 0 && flags & PRIVACY == 0) {
            Security::Open
        } else {
            Security::Other
        }
    }

    /// Whether this can be the network's password at all.
    pub fn accepts(self, password: &str) -> bool {
        match self {
            Security::Password { sae: true } => !password.is_empty(),
            Security::Password { sae: false } => {
                (8..=63).contains(&password.len())
                    || password.len() == 64 && password.bytes().all(|b| b.is_ascii_hexdigit())
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    Password,
    OutOfReach,
    NoAddress,
    Other,
}

impl Failure {
    pub fn text(self) -> &'static str {
        match self {
            Failure::Password => "Wrong password",
            Failure::OutOfReach => "Out of reach",
            Failure::NoAddress => "The network gave no address",
            Failure::Other => "Couldn't connect",
        }
    }

    /// From NMDeviceStateReason.
    fn from_reason(reason: u32) -> Failure {
        match reason {
            // No secrets: NetworkManager found the password to be wrong, and
            // has nobody else to ask.
            7 => Failure::Password,
            5 | 15..=17 => Failure::NoAddress,
            53 => Failure::OutOfReach,
            _ => Failure::Other,
        }
    }
}

/// Connect, with a new password or as it's saved, and wait until it did.
pub async fn join(
    nm: &gio::DBusProxy,
    device: &str,
    network: &Network,
    password: Option<glib::GString>,
    cancelled: &Cancelled,
) -> Result<(), Failure> {
    let failed = |err: glib::Error| {
        eprintln!("lux-shell: wifi: {err}");
        Failure::Other
    };
    let proxy = dbus::system_proxy(NM, device, DEVICE_IFACE)
        .await
        .map_err(failed)?;
    // The device tells why it failed, and only as it happens.
    let failure: Rc<Cell<Option<Failure>>> = Rc::default();
    let asks = matches!(network.security, Security::Password { .. });
    let noted = Rc::clone(&failure);
    let handler = dbus::on_signal(&proxy, move |signal, arguments| {
        const NEED_AUTH: u32 = 60;
        const FAILED: u32 = 120;
        if signal != "StateChanged" || noted.get().is_some() {
            return;
        }
        let Some((state, _, reason)) = arguments.get::<(u32, u32, u32)>() else {
            return;
        };
        match state {
            // It asks for another password. Without a reason it's on its way to
            // look at the one it has.
            NEED_AUTH if asks && reason != 0 => noted.set(Some(Failure::Password)),
            FAILED => noted.set(Some(Failure::from_reason(reason))),
            _ => {}
        }
    });
    let done = connect(
        nm,
        device,
        network,
        password.as_deref(),
        &failure,
        cancelled,
    )
    .await;
    proxy.disconnect(handler);
    done.map_err(failed)?
}

async fn connect(
    nm: &gio::DBusProxy,
    device: &str,
    network: &Network,
    password: Option<&str>,
    failure: &Cell<Option<Failure>>,
    cancelled: &Cancelled,
) -> Result<Result<(), Failure>, glib::Error> {
    let (device, ap) = (object_path(device), object_path(&network.ap));
    // The saved connection, and what it becomes if the new password works.
    let mut saved = None;
    let (active, new) = match (&network.saved, password) {
        (Some(path), None) => {
            let args = (object_path(path), device, ap).to_variant();
            let reply = dbus::call(nm, "ActivateConnection", Some(args)).await?;
            (path_at(&reply, 0), None)
        }
        (path, password) => {
            let mut settings = Settings::new();
            if let Some(path) = path {
                let connection = dbus::system_proxy(NM, path, CONNECTION_IFACE).await?;
                let reply = dbus::call(&connection, "GetSettings", None).await?;
                settings = reply.child_value(0).get().unwrap_or_default();
            }
            set_security(&mut settings, network.security, password);
            if path.is_some() {
                saved = Some(settings.clone());
                // A connection of its own beside the saved one.
                if let Some(section) = settings.get_mut("connection") {
                    let uuid = glib::uuid_string_random();
                    section.insert("uuid".into(), uuid.as_str().to_variant());
                }
            } else if !may_save_for_all(nm).await {
                let user = glib::user_name();
                let only = vec![format!("user:{}:", user.to_string_lossy())];
                settings
                    .entry("connection".into())
                    .or_default()
                    .insert("permissions".into(), only.to_variant());
            }
            let options = HashMap::from([("persist", "volatile".to_variant())]);
            let args = (settings, device, ap, options).to_variant();
            let reply = dbus::call(nm, "AddAndActivateConnection2", Some(args)).await?;
            (path_at(&reply, 1), Some(path_at(&reply, 0)))
        }
    };

    if let Err(failure) = wait(&active, failure, cancelled).await {
        // Still there when it was cancelled, or waits for a password.
        let args = (object_path(&active),).to_variant();
        let _ = dbus::call(nm, "DeactivateConnection", Some(args)).await;
        return Ok(Err(failure));
    }
    // It works: keep it. For a saved one that's the new password; this
    // connection goes at the next disconnect, and the saved one is next.
    let (keep, settings) = match (network.saved.clone().zip(saved), new) {
        (Some((path, settings)), _) => (path, settings),
        (None, Some(path)) => (path, Settings::new()),
        (None, None) => return Ok(Ok(())),
    };
    const TO_DISK: u32 = 1;
    let connection = dbus::system_proxy(NM, &keep, CONNECTION_IFACE).await?;
    let nothing = HashMap::<String, glib::Variant>::new();
    // Without settings, those it has.
    let args = (settings, TO_DISK, nothing).to_variant();
    if let Err(err) = dbus::call(&connection, "Update2", Some(args)).await {
        // Connected all the same.
        eprintln!("lux-shell: wifi: can't save the network: {err}");
    }
    Ok(Ok(()))
}

/// Until it's connected, or isn't going to be.
async fn wait(
    active: &str,
    failure: &Cell<Option<Failure>>,
    cancelled: &Cancelled,
) -> Result<(), Failure> {
    const ACTIVATED: u32 = 2;
    const DEACTIVATING: u32 = 3;
    let Ok(active) = dbus::system_proxy(NM, active, ACTIVE_IFACE).await else {
        return Err(failure.get().unwrap_or(Failure::Other));
    };
    loop {
        if cancelled.get() {
            return Err(Failure::Other);
        }
        if let Some(failure) = failure.get() {
            return Err(failure);
        }
        match prop::<u32>(&active, "State") {
            Some(ACTIVATED) => return Ok(()),
            // None: gone already.
            None | Some(DEACTIVATING..) => {
                // The reason comes from the device, maybe a moment later.
                glib::timeout_future(LOOK).await;
                return Err(failure.get().unwrap_or(Failure::Other));
            }
            _ => glib::timeout_future(LOOK).await,
        }
    }
}

/// What NetworkManager can't tell from the access point. It keeps the
/// password with the connection: Lux has nothing that would answer for it.
fn set_security(settings: &mut Settings, security: Security, password: Option<&str>) {
    let (Security::Password { sae }, Some(password)) = (security, password) else {
        return;
    };
    let section = settings.entry(WIFI_SECURITY.into()).or_default();
    // "wpa-psk" is WPA3 too, where both sides can.
    let kind = if sae { "sae" } else { "wpa-psk" };
    section.insert("key-mgmt".into(), kind.to_variant());
    section.insert("psk".into(), password.to_variant());
    section.insert("psk-flags".into(), 0u32.to_variant());
}

/// Whether this user may add connections for everyone, without being asked for
/// a password. If not, it's only for this user, as in GNOME.
async fn may_save_for_all(nm: &gio::DBusProxy) -> bool {
    let reply = dbus::call(nm, "GetPermissions", None).await.ok();
    let permissions = reply.and_then(|reply| reply.child_value(0).get());
    permissions.is_none_or(|all: HashMap<String, String>| {
        all.get(FOR_ALL_USERS).is_none_or(|may| may == "yes")
    })
}

fn path_at(reply: &glib::Variant, index: usize) -> String {
    let path = reply.child_value(index);
    path.str().unwrap_or("/").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_from_flags() {
        let password = |sae| Security::Password { sae };
        assert_eq!(Security::from_flags(0, 0, 0), Security::Open);
        assert_eq!(Security::from_flags(1, 0, 0), Security::Other); // WEP
        assert_eq!(Security::from_flags(1, 0, 0x188), password(false));
        assert_eq!(Security::from_flags(1, 0x144, 0), password(false));
        assert_eq!(Security::from_flags(1, 0, 0x588), password(false)); // WPA2 and 3
        assert_eq!(Security::from_flags(1, 0, 0x488), password(true));
        assert_eq!(Security::from_flags(1, 0, 0x888), Security::Open); // OWE
        assert_eq!(Security::from_flags(0, 0, 0x1000), Security::Open);
        assert_eq!(Security::from_flags(1, 0, 0x288), Security::Other); // 802.1X
    }

    #[test]
    fn passwords_that_can_be() {
        let wpa2 = Security::Password { sae: false };
        assert!(!wpa2.accepts("1234567"));
        assert!(wpa2.accepts("12345678"));
        assert!(wpa2.accepts(&"x".repeat(63)));
        assert!(!wpa2.accepts(&"x".repeat(64)));
        assert!(wpa2.accepts(&"a1".repeat(32)));
        assert!(Security::Password { sae: true }.accepts("1"));
        assert!(!Security::Password { sae: true }.accepts(""));
        assert!(!Security::Open.accepts("12345678"));
    }

    #[test]
    fn a_new_password_leaves_the_rest() {
        let mut settings = Settings::from([
            (
                "ipv4".to_owned(),
                HashMap::from([("method".to_owned(), "manual".to_variant())]),
            ),
            (
                WIFI_SECURITY.to_owned(),
                HashMap::from([
                    ("key-mgmt".to_owned(), "sae".to_variant()),
                    ("psk-flags".to_owned(), 1u32.to_variant()),
                ]),
            ),
        ]);
        set_security(
            &mut settings,
            Security::Password { sae: false },
            Some("new one!"),
        );
        let security = &settings[WIFI_SECURITY];
        assert_eq!(security["psk"].str(), Some("new one!"));
        assert_eq!(security["key-mgmt"].str(), Some("wpa-psk"));
        assert_eq!(security["psk-flags"].get(), Some(0u32));
        assert_eq!(settings["ipv4"]["method"].str(), Some("manual"));
        // As D-Bus wants them.
        assert_eq!(settings.to_variant().type_().as_str(), "a{sa{sv}}");
    }
}
