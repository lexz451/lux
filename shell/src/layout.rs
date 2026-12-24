//! The panel's keyboard layout button, there only with more than one layout or
//! input method: it shows the active one, and a click switches to the next, as
//! Super+Shift+Space does (session/wayfire.ini). lux-bridge does the switching.

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::layouts;

pub fn button() -> gtk::Button {
    let button = gtk::Button::with_label("");
    button.set_has_frame(false);
    button.set_visible(false);
    // Otherwise the settings are the host user's, and nothing applies them.
    if !crate::own_settings() {
        return button;
    }

    let settings = gio::Settings::new(layouts::SCHEMA);
    let show = glib::clone!(
        #[weak]
        button,
        move |settings: &gio::Settings| {
            let sources = layouts::all(settings);
            button.set_visible(sources.len() > 1);
            if sources.len() > 1 {
                let active = layouts::active(settings);
                button.set_label(&layouts::short(&sources, active));
                button.set_tooltip_text(Some(&layouts::full(&sources[active])));
            }
        }
    );
    show(&settings);
    settings.connect_changed(None, move |settings, _| show(settings));
    button.connect_clicked(move |_| layouts::switch(&settings, false));
    button
}
