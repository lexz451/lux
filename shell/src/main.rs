mod background;
mod battery;
mod clock;
mod dbus;
mod network;
mod power;

use adw::prelude::*;
use gtk::{gio, glib};
use gtk4_layer_shell::{Edge, Layer, LayerShell};

/// The one place the app ID lives. Change it here if the codename changes.
const APP_ID: &str = "io.github.lexz451.Lux";

/// Panel height in pixels. Later this comes from the theme palette.
const PANEL_HEIGHT: i32 = 32;

fn main() -> glib::ExitCode {
    // adw::Application loads the libadwaita stylesheet, so the panel picks up
    // the CSS variables from the generated gtk.css.
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_panel);

    // The app is unique per D-Bus session bus. A second lux-shell (another
    // nested session shares the bus through Toolbx) would only activate the
    // first one, so say so and exit instead of silently doing nothing here.
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-shell: could not register {APP_ID}: {err}");
        return glib::ExitCode::FAILURE;
    }
    if app.is_remote() {
        eprintln!("lux-shell: already running on this D-Bus session bus, not starting another");
        return glib::ExitCode::SUCCESS;
    }

    app.run()
}

fn build_panel(app: &adw::Application) {
    // `activate` runs again whenever something activates the running app;
    // keep the one panel instead of stacking another.
    if !app.windows().is_empty() {
        return;
    }
    if !gtk4_layer_shell::is_supported() {
        eprintln!("lux-shell: this compositor has no layer-shell support (run it inside labwc)");
        app.quit();
        return;
    }

    background::style();
    background::window(app).present();

    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_namespace(Some("lux-panel"));
    window.set_layer(Layer::Top);
    for edge in [Edge::Top, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    // Reserve the panel's space so maximized windows don't cover it.
    window.auto_exclusive_zone_enable();
    window.set_height_request(PANEL_HEIGHT);

    // Start, center and end slots; the clock sits in the center and the
    // status icons on the right, as in GNOME.
    let bar = gtk::CenterBox::new();
    bar.set_center_widget(Some(&clock::clock()));
    bar.set_end_widget(Some(&status()));

    window.set_child(Some(&bar));
    window.present();
}

/// Status icons on the right: network, battery, then the power menu.
fn status() -> gtk::Box {
    let status = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    status.set_margin_end(10);
    status.append(&network::indicator());
    status.append(&battery::indicator());
    status.append(&power::button());
    status
}
