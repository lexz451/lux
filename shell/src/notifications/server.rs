//! `org.freedesktop.Notifications` on the session bus.
//! https://specifications.freedesktop.org/notification-spec/

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::center::Center;
use crate::notification::Notification;
use crate::sound::Sound;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

const XML: &str = r#"
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="Notify">
      <arg name="app_name" type="s" direction="in"/>
      <arg name="replaces_id" type="u" direction="in"/>
      <arg name="app_icon" type="s" direction="in"/>
      <arg name="summary" type="s" direction="in"/>
      <arg name="body" type="s" direction="in"/>
      <arg name="actions" type="as" direction="in"/>
      <arg name="hints" type="a{sv}" direction="in"/>
      <arg name="expire_timeout" type="i" direction="in"/>
      <arg name="id" type="u" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg name="id" type="u" direction="in"/>
    </method>
    <method name="GetCapabilities">
      <arg name="capabilities" type="as" direction="out"/>
    </method>
    <method name="GetServerInformation">
      <arg name="name" type="s" direction="out"/>
      <arg name="vendor" type="s" direction="out"/>
      <arg name="version" type="s" direction="out"/>
      <arg name="spec_version" type="s" direction="out"/>
    </method>
    <signal name="NotificationClosed">
      <arg name="id" type="u"/>
      <arg name="reason" type="u"/>
    </signal>
    <signal name="ActionInvoked">
      <arg name="id" type="u"/>
      <arg name="action_key" type="s"/>
    </signal>
    <signal name="NotificationReplied">
      <arg name="id" type="u"/>
      <arg name="text" type="s"/>
    </signal>
    <signal name="ActivationToken">
      <arg name="id" type="u"/>
      <arg name="activation_token" type="s"/>
    </signal>
  </interface>
</node>
"#;

const CAPABILITIES: &[&str] = &[
    "actions",
    "body",
    "body-markup",
    "icon-static",
    "inline-reply",
    "persistence",
    "sound",
];

/// Why a notification ended, as `NotificationClosed` says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    Expired = 1,
    /// By the user.
    Dismissed = 2,
    /// By the app, with `CloseNotification`.
    Closed = 3,
    /// Anything else: pushed out by newer ones.
    Other = 4,
}

/// Answer calls, and take the name.
pub fn start(connection: &gio::DBusConnection, center: &Rc<Center>) -> Result<(), glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(NAME).expect("interface in XML");
    let center = Rc::clone(center);
    connection
        .register_object(PATH, &interface)
        .method_call(
            move |_, sender, _, _, method, parameters, invocation| match method {
                "Notify" => {
                    let now = glib::real_time() / 1_000_000;
                    match Notification::parse(&parameters, sender.unwrap_or_default(), now) {
                        Some((notification, replaces)) => {
                            let id = center.notify(notification, replaces);
                            invocation.return_value(Some(&(id,).to_variant()));
                            if let Some(sound) = Sound::asked_for(&parameters) {
                                center.play(sound);
                            }
                        }
                        None => invocation.return_dbus_error(
                            "org.freedesktop.DBus.Error.InvalidArgs",
                            "Not a notification",
                        ),
                    }
                }
                "CloseNotification" => {
                    let id = parameters.child_value(0).get().unwrap_or(0);
                    if center.close(id, Reason::Closed) {
                        invocation.return_value(None);
                    } else {
                        // As the specification asks, for one that is gone.
                        invocation
                            .return_dbus_error("org.freedesktop.Notifications.Error.NotFound", "");
                    }
                }
                "GetCapabilities" => {
                    invocation.return_value(Some(&(CAPABILITIES,).to_variant()));
                }
                _ => invocation.return_value(Some(
                    &("lux-notifications", "Lux", env!("CARGO_PKG_VERSION"), "1.2").to_variant(),
                )),
            },
        )
        .build()?;

    gio::bus_own_name_on_connection(
        connection,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        // Also when another server has it: we're next once it leaves.
        |_, name| eprintln!("lux-notifications: {name} belongs to another program"),
    );
    Ok(())
}

pub fn closed(connection: &gio::DBusConnection, id: u32, reason: Reason) {
    emit(connection, "NotificationClosed", (id, reason as u32));
}

/// An action's key. `token` lets the app take the focus (xdg-activation).
pub fn invoked(connection: &gio::DBusConnection, id: u32, key: &str, token: Option<&str>) {
    if let Some(token) = token {
        emit(connection, "ActivationToken", (id, token));
    }
    emit(connection, "ActionInvoked", (id, key));
}

/// The answer to a message (reply.rs). Only to the program that sent it
/// (`to`): others on the bus have no business reading what the user typed.
pub fn replied(connection: &gio::DBusConnection, to: &str, id: u32, text: &str) {
    emit_to(connection, Some(to), "NotificationReplied", (id, text));
}

fn emit(connection: &gio::DBusConnection, signal: &str, parameters: impl ToVariant) {
    emit_to(connection, None, signal, parameters);
}

/// `to`: a name on the bus, or None for everyone.
fn emit_to(
    connection: &gio::DBusConnection,
    to: Option<&str>,
    signal: &str,
    parameters: impl ToVariant,
) {
    let parameters = parameters.to_variant();
    if let Err(err) = connection.emit_signal(to, PATH, NAME, signal, Some(&parameters)) {
        eprintln!("lux-notifications: {signal}: {err}");
    }
}
