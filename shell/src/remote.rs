//! What another `lux-shell`, started by a shortcut, has the running one do: a call to one
//! of its GApplication actions. Without GTK, so that it's quick.

use std::collections::HashMap;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::APP_ID;

/// How long the panel may take to answer: it can be busy when the session starts.
const ANSWER: Duration = Duration::from_secs(5);

/// Activate the action with this word. An error if the panel isn't there or doesn't answer.
pub fn activate(action: &str, word: &str) -> Result<(), glib::Error> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let platform = HashMap::<String, glib::Variant>::new();
    bus.call_sync(
        Some(APP_ID),
        &format!("/{}", APP_ID.replace('.', "/")),
        "org.gtk.Actions",
        "Activate",
        Some(&(action, vec![word.to_variant()], platform).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        ANSWER.as_millis() as i32,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
}
