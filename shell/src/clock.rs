//! Clock at the right end of the panel.

use gtk::glib;
use gtk::prelude::*;

/// Clock text, in GLib's `g_date_time_format` syntax: "Sun Dec 20 15:42".
const FORMAT: &str = "%a %b %-d %H:%M";

pub fn clock() -> gtk::Label {
    let label = gtk::Label::new(None);
    // libadwaita's tabular digits, so the text doesn't shift as it changes.
    label.add_css_class("numeric");
    update(&label);
    // Checking every second keeps the minute exact after suspend or a clock
    // change; the label only changes when the text does.
    glib::timeout_add_seconds_local(
        1,
        glib::clone!(
            #[weak]
            label,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                update(&label);
                glib::ControlFlow::Continue
            }
        ),
    );
    label
}

fn update(label: &gtk::Label) {
    let Ok(text) = glib::DateTime::now_local().and_then(|now| now.format(FORMAT)) else {
        return;
    };
    if label.label() != text {
        label.set_label(&text);
    }
}
