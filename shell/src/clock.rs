//! Clock at the right end of the panel: a button that opens and closes the
//! notification pane, which lux-notifications shows.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::notifications::Notifications;

/// Clock text, in GLib's `g_date_time_format` syntax: "Sun Dec 20 15:42".
const FORMAT: &str = "%a %b %-d %H:%M";

/// `screen` is the name of the one the panel is on.
pub fn button(notifications: &Rc<Notifications>, screen: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.set_has_frame(false);
    button.add_css_class("lux-clock");
    button.set_child(Some(&clock()));
    button.set_tooltip_text(Some("Notifications"));

    // On while the pane is open here, whoever opened or closed it: a click
    // only asks for it.
    let name = screen.to_owned();
    let show = move |button: &gtk::ToggleButton, open_on: &String| {
        button.set_active(*open_on == name);
    };
    notifications.pane.show_on(&button, show.clone());
    let (notifications, screen) = (Rc::clone(notifications), screen.to_owned());
    button.connect_clicked(move |button| {
        notifications.toggle_pane(&screen);
        show(button, &notifications.pane.get());
    });
    button
}

fn clock() -> gtk::Label {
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
