//! Desktop background: a layer-shell surface on the background layer that
//! fills the output, so the desktop isn't labwc's bare black.
//!
//! It takes no input: clicks go through to labwc, whose desktop right-click
//! menu (with Exit) must keep working.

use gtk::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// A gradient from the theme's accent color, through the CSS variables the
/// generated gtk.css sets. Loaded at application priority in `style()`.
const CSS: &str = "
window.lux-background {
  background-color: var(--accent-bg-color);
  background-image: linear-gradient(
    to bottom right,
    var(--accent-bg-color),
    color-mix(in srgb, var(--accent-bg-color) 45%, black)
  );
}
";

pub fn style() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_data(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub fn window(app: &adw::Application) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_namespace(Some("lux-background"));
    window.set_layer(Layer::Background);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    // -1: fill the whole output, under the panel too, ignoring its zone.
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.add_css_class("lux-background");
    window.connect_realize(|window| {
        if let Some(surface) = window.surface() {
            // An empty region, not None: None means "input everywhere".
            surface.set_input_region(Some(&gtk::cairo::Region::create()));
        }
    });
    window
}
