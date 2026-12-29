//! Small helpers for reading D-Bus properties with `gio::DBusProxy`.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::shared::Shared;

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

/// The same on the session bus. A service that isn't running isn't started.
pub async fn session_proxy(
    name: &str,
    path: &str,
    interface: &str,
) -> Result<gio::DBusProxy, glib::Error> {
    gio::DBusProxy::for_bus_future(
        gio::BusType::Session,
        gio::DBusProxyFlags::DO_NOT_AUTO_START,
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

/// Call `f` with the name and the arguments of each signal of the proxy's
/// interface. As above, not the typed `connect_g_signal`.
pub fn on_signal<F: Fn(&str, &glib::Variant) + 'static>(
    proxy: &gio::DBusProxy,
    f: F,
) -> glib::SignalHandlerId {
    proxy.connect_local("g-signal", false, move |args| {
        if let (Ok(name), Ok(arguments)) = (args[2].get::<&str>(), args[3].get::<glib::Variant>()) {
            f(name, &arguments);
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

/// An object path argument (D-Bus type `o`). Not as a `Variant`, which a tuple
/// of arguments would wrap in another one, for D-Bus a wrong type. Paths come from
/// D-Bus replies, so they're valid; an invalid one becomes "/", D-Bus's "none".
pub fn object_path(path: &str) -> glib::variant::ObjectPath {
    glib::variant::ObjectPath::try_from(path.to_owned()).unwrap_or_else(|_| {
        glib::variant::ObjectPath::try_from("/".to_owned()).expect("/ is valid")
    })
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

/// The state of another program's GApplication action, kept up to date for as long as this
/// one runs. Its default while the other isn't there, or when it's of another type.
pub fn follow_state<T>(id: &str, action: &'static str) -> Rc<Shared<T>>
where
    T: Clone + Default + PartialEq + glib::variant::FromVariant + 'static,
{
    let value = Shared::new(T::default());
    let read = |state: Option<glib::Variant>| -> T {
        state.and_then(|state| state.get()).unwrap_or_default()
    };
    let path = format!("/{}", id.replace('.', "/"));
    // Dropped with the program that owned the name; nothing else holds it.
    let group = Rc::new(RefCell::new(None));
    let (shown, gone) = (Rc::clone(&value), Rc::clone(&value));
    let kept = Rc::clone(&group);
    gio::bus_watch_name(
        gio::BusType::Session,
        id,
        gio::BusNameWatcherFlags::NONE,
        move |connection, _, owner| {
            // A new one for each run of the process, as for the notifications.
            let actions = gio::DBusActionGroup::get(&connection, Some(owner), &path);
            let show = Rc::clone(&shown);
            actions.connect_action_added(Some(action), move |actions, name| {
                show.set(read(actions.action_state(name)));
            });
            let show = Rc::clone(&shown);
            actions.connect_action_state_changed(Some(action), move |_, _, state| {
                show.set(read(Some(state.clone())));
            });
            // Asks for the action; it arrives as a signal.
            actions.list_actions();
            kept.replace(Some(actions));
        },
        move |_, _| {
            group.replace(None);
            gone.set(T::default());
        },
    );
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_paths_in_arguments() {
        let args = (object_path("/a/b"), object_path("not a path"), 1u32).to_variant();
        assert_eq!(args.type_().as_str(), "(oou)");
        assert_eq!(args.child_value(1).str(), Some("/"));
    }
}
