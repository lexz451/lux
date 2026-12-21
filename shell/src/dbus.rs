//! Small helpers for reading D-Bus properties with `gio::DBusProxy`.

use gtk::prelude::*;
use gtk::{gio, glib};

/// A proxy on the system bus. Properties are cached and kept up to date by
/// GDBus; a service that restarts is picked up again.
pub async fn system_proxy(
    name: &str,
    path: &str,
    interface: &str,
) -> Result<gio::DBusProxy, glib::Error> {
    gio::DBusProxy::for_bus_future(
        gio::BusType::System,
        gio::DBusProxyFlags::NONE,
        None,
        name,
        path,
        interface,
    )
    .await
}

/// A cached property, or `None` if it is missing or has another type.
pub fn prop<T: glib::variant::FromVariant>(proxy: &gio::DBusProxy, name: &str) -> Option<T> {
    proxy.cached_property(name)?.get()
}

/// An object path property (D-Bus type `o`), which `prop::<String>` can't read.
pub fn path_prop(proxy: &gio::DBusProxy, name: &str) -> Option<String> {
    proxy.cached_property(name)?.str().map(str::to_owned)
}

/// Call `f` whenever the proxy's properties change.
///
/// `connect_local` rather than the typed `connect_g_properties_changed`, which
/// wants a `Send` closure; ours hold GTK widgets. GDBus emits the signal on
/// the main context the proxy was made on, which is the GTK main thread.
pub fn on_properties_changed<F: Fn(&gio::DBusProxy) + 'static>(
    proxy: &gio::DBusProxy,
    f: F,
) -> glib::SignalHandlerId {
    proxy.connect_local("g-properties-changed", false, move |args| {
        if let Ok(proxy) = args[0].get::<gio::DBusProxy>() {
            f(&proxy);
        }
        None
    })
}

/// Set a property on the proxy's interface (`org.freedesktop.DBus.Properties.Set`).
/// GDBus updates the proxy's cache when the service announces the change.
pub async fn set_property(
    proxy: &gio::DBusProxy,
    name: &str,
    value: glib::Variant,
) -> Result<(), glib::Error> {
    let args = (proxy.interface_name().as_str(), name, value).to_variant();
    call(proxy, "org.freedesktop.DBus.Properties.Set", Some(args))
        .await
        .map(|_| ())
}

/// Call a method on the proxy's interface.
pub async fn call(
    proxy: &gio::DBusProxy,
    method: &str,
    args: Option<glib::Variant>,
) -> Result<glib::Variant, glib::Error> {
    proxy
        .call_future(method, args.as_ref(), gio::DBusCallFlags::NONE, -1)
        .await
}

/// An object path argument (D-Bus type `o`). Paths come from D-Bus replies,
/// so they're valid; an invalid one becomes "/", D-Bus's "none".
pub fn object_path(path: &str) -> glib::Variant {
    let path = glib::variant::ObjectPath::try_from(path.to_owned()).unwrap_or_else(|_| {
        glib::variant::ObjectPath::try_from("/".to_owned()).expect("/ is valid")
    });
    path.to_variant()
}

/// The value for a key in a D-Bus dictionary (`a{sv}`, `a{sa{sv}}`, ...),
/// unboxed when it's a variant.
pub fn dict_get(dict: &glib::Variant, key: &str) -> Option<glib::Variant> {
    dict.iter()
        .find(|entry| entry.child_value(0).str() == Some(key))
        .map(|entry| entry.child_value(1))
        .map(|value| {
            if value.type_().is_variant() {
                value.as_variant().unwrap_or(value)
            } else {
                value
            }
        })
}
