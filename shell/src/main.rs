use adw::prelude::*;
use gtk::glib;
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
    app.run()
}

fn build_panel(app: &adw::Application) {
    if !gtk4_layer_shell::is_supported() {
        eprintln!("lux-shell: this compositor has no layer-shell support (run it inside labwc)");
        app.quit();
        return;
    }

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

    window.set_child(Some(&gtk::Label::new(Some("Lux"))));
    window.present();
}
