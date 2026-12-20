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
