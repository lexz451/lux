//! Clock at the right end of the panel: a button that opens and closes the
//! notification pane, which lux-notifications shows.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use lux_shell::PANE_ACTION;

use crate::notifications::Notifications;

/// Clock text, in GLib's `g_date_time_format` syntax: "Sun Dec 20 15:42".
const FORMAT: &str = "%a %b %-d %H:%M";

pub fn button(notifications: &Rc<Notifications>) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.set_has_frame(false);
    button.add_css_class("lux-clock");
    button.set_child(Some(&clock()));
    button.set_tooltip_text(Some("Notifications"));

    // On while the pane is open, whoever opened or closed it: a click only
    // asks for it.
    let show = glib::clone!(
        #[weak]
        button,
        #[strong]
        notifications,
        move || button.set_active(notifications.is_on(PANE_ACTION) == Some(true))
    );
    notifications.connect_changed(show.clone());
    button.connect_clicked(glib::clone!(
        #[strong]
        notifications,
        move |_| {
            notifications.toggle(PANE_ACTION);
            show();
        }
    ));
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
