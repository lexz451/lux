//! The StatusNotifierWatcher: the session bus service apps register their
//! tray icons with, and tray hosts (our panel) read them from.
//!
//! The shell runs one only when no one else does. Nested, the host session
//! may already have one (an app or a GNOME extension); then the panel uses
//! that one.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

pub const NAME: &str = "org.kde.StatusNotifierWatcher";
pub const PATH: &str = "/StatusNotifierWatcher";
pub const IFACE: &str = "org.kde.StatusNotifierWatcher";

const XML: &str = r#"
<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem">
      <arg name="service" type="s" direction="in"/>
    </method>
    <method name="RegisterStatusNotifierHost">
      <arg name="service" type="s" direction="in"/>
    </method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
    <signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
    <signal name="StatusNotifierHostRegistered"/>
    <signal name="StatusNotifierHostUnregistered"/>
  </interface>
</node>
"#;

/// DBUS_NAME_FLAG_DO_NOT_QUEUE, and RequestName's "primary owner" reply.
const DO_NOT_QUEUE: u32 = 4;
const PRIMARY_OWNER: u32 = 1;

#[derive(Default)]
struct State {
    /// Registered items as "bus name" + "object path", e.g.
    /// ":1.42/StatusNotifierItem", the form hosts expect.
    items: Vec<String>,
    /// Bus names of registered hosts.
    hosts: Vec<String>,
}

/// Run the watcher if no one else does. Returns whether we run it.
pub async fn start(conn: &gio::DBusConnection) -> bool {
    let info = match gio::DBusNodeInfo::for_xml(XML) {
        Ok(node) => node.lookup_interface(IFACE).expect("interface in XML"),
        Err(err) => {
            eprintln!("lux-shell: tray: {err}");
            return false;
        }
    };
    let state = Rc::new(RefCell::new(State::default()));

    let calls = Rc::clone(&state);
    let props = Rc::clone(&state);
    let registration = conn
        .register_object(PATH, &info)
        .method_call(move |conn, sender, _, _, method, params, invocation| {
            let arg = params.child_value(0).str().unwrap_or_default().to_owned();
            let sender = sender.unwrap_or_default();
            match method {
                "RegisterStatusNotifierItem" => register_item(&conn, &calls, sender, &arg),
                "RegisterStatusNotifierHost" => register_host(&conn, &calls, sender, &arg),
                _ => {}
            }
            invocation.return_value(None);
        })
        .property(move |_, _, _, _, property| {
            let state = props.borrow();
            match property {
                "RegisteredStatusNotifierItems" => state.items.to_variant(),
                "IsStatusNotifierHostRegistered" => (!state.hosts.is_empty()).to_variant(),
                _ => 0i32.to_variant(),
            }
        })
        .build();
    let registration = match registration {
        Ok(id) => id,
        Err(err) => {
            eprintln!("lux-shell: tray: watcher: {err}");
            return false;
        }
    };

    if !request_name(conn, NAME).await {
        // Someone else runs it; use theirs.
        let _ = conn.unregister_object(registration);
        return false;
    }

    // Forget items and hosts whose owner leaves the bus.
    let state_for_owners = Rc::clone(&state);
    let subscription = conn.subscribe_to_signal(
        Some("org.freedesktop.DBus"),
        Some("org.freedesktop.DBus"),
        Some("NameOwnerChanged"),
        Some("/org/freedesktop/DBus"),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let (name, _, new_owner) = signal
                .parameters
                .get::<(String, String, String)>()
                .unwrap_or_default();
            if new_owner.is_empty() {
                forget(signal.connection, &state_for_owners, &name);
            }
        },
    );
    // Dropping the subscription would end it; the watcher lives as long as
    // the shell.
    std::mem::forget(subscription);
    true
}

/// Own a name on the bus, without queueing for it. True when we own it.
pub async fn request_name(conn: &gio::DBusConnection, name: &str) -> bool {
    let reply = conn
        .call_future(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name, DO_NOT_QUEUE).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await;
    match reply {
        Ok(reply) => reply.child_value(0).get::<u32>() == Some(PRIMARY_OWNER),
        Err(err) => {
            eprintln!("lux-shell: tray: RequestName {name}: {err}");
            false
        }
    }
}

fn register_item(conn: &gio::DBusConnection, state: &RefCell<State>, sender: &str, service: &str) {
    let id = item_id(sender, service);
    if state.borrow().items.contains(&id) {
        return;
    }
    state.borrow_mut().items.push(id.clone());
    emit(
        conn,
        "StatusNotifierItemRegistered",
        Some((id,).to_variant()),
    );
    properties_changed(conn, state);
}

fn register_host(conn: &gio::DBusConnection, state: &RefCell<State>, sender: &str, service: &str) {
    let name = if service.starts_with('/') {
        sender
    } else {
        service
    };
    if !state.borrow().hosts.iter().any(|h| h == name) {
        state.borrow_mut().hosts.push(name.to_owned());
        emit(conn, "StatusNotifierHostRegistered", None);
        properties_changed(conn, state);
    }
}

/// Drop everything a bus name that left had registered.
fn forget(conn: &gio::DBusConnection, state: &RefCell<State>, name: &str) {
    let gone: Vec<String> = state
        .borrow()
        .items
        .iter()
        .filter(|id| id.split('/').next() == Some(name))
        .cloned()
        .collect();
    state.borrow_mut().items.retain(|id| !gone.contains(id));
    let mut changed = !gone.is_empty();
    for id in gone {
        emit(
            conn,
            "StatusNotifierItemUnregistered",
            Some((id,).to_variant()),
        );
    }
    let had_host = state.borrow().hosts.iter().any(|h| h == name);
    if had_host {
        state.borrow_mut().hosts.retain(|h| h != name);
        emit(conn, "StatusNotifierHostUnregistered", None);
        changed = true;
    }
    if changed {
        properties_changed(conn, state);
    }
}

/// The standard PropertiesChanged signal, besides the watcher's own ones.
/// libappindicator apps follow IsStatusNotifierHostRegistered through it:
/// when the watcher appears before its host (the panel registers a moment
/// after it owns the name), they wait for this to put their icon back.
fn properties_changed(conn: &gio::DBusConnection, state: &RefCell<State>) {
    let state = state.borrow();
    let changed = glib::VariantDict::new(None);
    changed.insert_value("RegisteredStatusNotifierItems", &state.items.to_variant());
    changed.insert_value(
        "IsStatusNotifierHostRegistered",
        &(!state.hosts.is_empty()).to_variant(),
    );
    let invalidated: Vec<String> = Vec::new();
    // Built from parts: in a Rust tuple the dictionary would be boxed as "v".
    let params = glib::Variant::tuple_from_iter([
        IFACE.to_variant(),
        changed.end(),
        invalidated.to_variant(),
    ]);
    if let Err(err) = conn.emit_signal(
        None,
        PATH,
        "org.freedesktop.DBus.Properties",
        "PropertiesChanged",
        Some(&params),
    ) {
        eprintln!("lux-shell: tray: watcher: PropertiesChanged: {err}");
    }
}

fn emit(conn: &gio::DBusConnection, signal: &str, params: Option<glib::Variant>) {
    if let Err(err) = conn.emit_signal(None, PATH, IFACE, signal, params.as_ref()) {
        eprintln!("lux-shell: tray: watcher: {signal}: {err}");
    }
}

/// An item registers with a bus name (its object is then at
/// /StatusNotifierItem) or with an object path (on the sender's connection).
fn item_id(sender: &str, service: &str) -> String {
    if service.starts_with('/') {
        format!("{sender}{service}")
    } else {
        format!("{service}/StatusNotifierItem")
    }
}

/// Split an item id into bus name and object path; a bare bus name means the
/// standard path.
pub fn split_item_id(id: &str) -> (String, String) {
    match id.find('/') {
        Some(slash) => (id[..slash].to_owned(), id[slash..].to_owned()),
        None => (id.to_owned(), "/StatusNotifierItem".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{item_id, split_item_id};

    #[test]
    fn item_ids_from_bus_names_and_paths() {
        assert_eq!(
            item_id(":1.5", "org.kde.StatusNotifierItem-9-1"),
            "org.kde.StatusNotifierItem-9-1/StatusNotifierItem"
        );
        assert_eq!(
            item_id(":1.5", "/org/ayatana/NotificationItem/x"),
            ":1.5/org/ayatana/NotificationItem/x"
        );
    }

    #[test]
    fn splits_item_ids() {
        assert_eq!(
            split_item_id(":1.72/StatusNotifierItem"),
            (":1.72".into(), "/StatusNotifierItem".into())
        );
        assert_eq!(
            split_item_id("org.kde.StatusNotifierItem-1-1"),
            (
                "org.kde.StatusNotifierItem-1-1".into(),
                "/StatusNotifierItem".into()
            )
        );
    }
}
