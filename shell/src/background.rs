//! Desktop background: a layer-shell surface on the background layer that
//! fills the output, so the desktop isn't the compositor's bare background.
//!
//! It shows the wallpaper (`assets/wallpaper.jpg`, built into the binary),
//! scaled to cover the output. Behind it is a gradient from `style.rs`, seen
//! only if the image can't be decoded. It takes no input: clicks go through
//! to the compositor.

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

static WALLPAPER: &[u8] = include_bytes!("../assets/wallpaper.jpg");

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
    match gdk::Texture::from_bytes(&glib::Bytes::from_static(WALLPAPER)) {
        Ok(texture) => {
            let picture = gtk::Picture::for_paintable(&texture);
            picture.set_content_fit(gtk::ContentFit::Cover);
            window.set_child(Some(&picture));
        }
        Err(err) => eprintln!("lux-shell: wallpaper: {err}"),
    }
    window.connect_realize(|window| {
        if let Some(surface) = window.surface() {
            // An empty region, not None: None means "input everywhere".
            surface.set_input_region(Some(&gtk::cairo::Region::create()));
        }
    });
    window
}
