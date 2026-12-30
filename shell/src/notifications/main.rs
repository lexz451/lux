//! lux-notifications: the notification server, its banners, and the pane that
//! opens from the date in the panel. A process of its own, so that an app's
//! bad notification can't take the panel down.
//!
//! The panel talks to it through two GApplication actions, which GIO puts on
//! D-Bus: `pane` (the screen it's open on; activating it with one toggles it
//! there) and `do-not-disturb`. `src/notifications.rs` is the panel's side.

mod banners;
mod calendar;
mod card;
mod center;
mod edges;
mod events;
mod forecast;
mod glass;
mod history;
mod image;
mod markup;
mod notification;
mod pane;
mod reply;
mod rows;
mod server;
mod sound;
mod stack;
mod store;
mod style;
mod timers;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(lux_shell::NOTIFICATIONS_ID)
        .build();
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-notifications: could not register: {err}");
        return glib::ExitCode::FAILURE;
    }
    if app.is_remote() {
        eprintln!("lux-notifications: already running on this D-Bus session bus");
        return glib::ExitCode::SUCCESS;
    }
    if !gtk4_layer_shell::is_supported() {
        eprintln!("lux-notifications: this compositor has no layer-shell support");
        return glib::ExitCode::FAILURE;
    }
    let Some(connection) = app.dbus_connection() else {
        eprintln!("lux-notifications: no D-Bus session bus");
        return glib::ExitCode::FAILURE;
    };

    style::load();
    if let Some(display) = gtk::gdk::Display::default() {
        lux_shell::icons::follow(&display, || {});
    }
    let center = center::Center::new(&app, &connection);
    if let Err(err) = server::start(&connection, &center) {
        eprintln!("lux-notifications: {err}");
        return glib::ExitCode::FAILURE;
    }
    // Everything is set up already; the app only has to keep running, with
    // or without a window on screen.
    app.connect_activate(|_| {});
    let _running = app.hold();
    app.run()
}
