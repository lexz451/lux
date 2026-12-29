//! Clock at the right end of the panel: a button that opens and closes the notification
//! pane, which lux-notifications shows. Before it the weather, which opens the weather app.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::shared::Shared;
use lux_shell::weather::{self, Weather};
use lux_shell::{apps, clock_format};

use crate::corner::CornerToggle;
use crate::notifications::Notifications;

/// Clock text, in GLib's `g_date_time_format` syntax: "Sun Dec 20 3:42 PM" or
/// "Sun Dec 20 15:42".
fn format(twelve_hours: bool) -> &'static str {
    if twelve_hours {
        "%a %b %-d %-I:%M %p"
    } else {
        "%a %b %-d %H:%M"
    }
}

/// `screen` is the name of the one the panel is on.
pub fn button(notifications: &Rc<Notifications>, screen: &str) -> gtk::ToggleButton {
    let button: gtk::ToggleButton = CornerToggle::default().upcast();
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

/// Gone while there is nothing to show.
pub fn weather_button(weather: &Shared<Weather>) -> gtk::Button {
    let icon = gtk::Image::new();
    let temperature = gtk::Label::new(None);
    temperature.add_css_class("numeric");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&icon);
    content.append(&temperature);
    let shown = gtk::Button::builder()
        .child(&content)
        .has_frame(false)
        .build();
    // Not css_classes(), which takes away the class that has_frame(false) sets.
    shown.add_css_class("lux-weather");
    shown.connect_clicked(|_| open_weather_app());
    weather.show_on(&shown, move |shown, weather| {
        let now = weather.now.first();
        shown.set_visible(now.is_some());
        if let Some(now) = now {
            icon.set_icon_name(Some(&now.icon));
            icon.set_visible(!now.icon.is_empty());
            temperature.set_label(&weather::degrees(now.temperature));
            let spoken = weather::spoken(now);
            shown.update_property(&[gtk::accessible::Property::Label(&spoken)]);
            shown.set_tooltip_text(Some(match weather.city.as_str() {
                "" => "Weather",
                city => city,
            }));
        }
    });
    shown
}

fn open_weather_app() {
    let Some(app) = apps::default_for(weather::WEATHER_TYPE) else {
        eprintln!("lux-shell: no weather app");
        return;
    };
    let context = gtk::gdk::Display::default().map(|display| display.app_launch_context());
    if let Some(context) = &context {
        lux_shell::scope::follow(context.upcast_ref());
    }
    if let Err(err) = app.launch(&[], context.as_ref()) {
        eprintln!("lux-shell: starting {}: {err}", app.name());
    }
}

fn clock() -> gtk::Label {
    let label = gtk::Label::new(None);
    // libadwaita's tabular digits, so the text doesn't shift as it changes.
    label.add_css_class("numeric");
    let settings = gio::Settings::new(clock_format::SCHEMA);
    update(&label, &settings);
    settings.connect_changed(
        Some(clock_format::KEY),
        glib::clone!(
            #[weak]
            label,
            move |settings, _| update(&label, settings)
        ),
    );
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
                update(&label, &settings);
                glib::ControlFlow::Continue
            }
        ),
    );
    label
}

fn update(label: &gtk::Label, settings: &gio::Settings) {
    let format = format(clock_format::twelve_hours(settings));
    let Ok(text) = glib::DateTime::now_local().and_then(|now| now.format(format)) else {
        return;
    };
    if label.label() != text {
        label.set_label(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_and_midnight() {
        let utc = glib::TimeZone::utc();
        let show = |hour, twelve_hours| {
            let time = glib::DateTime::new(&utc, 2026, 12, 20, hour, 5, 0.0).unwrap();
            time.format(format(twelve_hours)).unwrap().to_string()
        };
        assert_eq!(show(0, true), "Sun Dec 20 12:05 AM");
        assert_eq!(show(12, true), "Sun Dec 20 12:05 PM");
        assert_eq!(show(15, true), "Sun Dec 20 3:05 PM");
        assert_eq!(show(0, false), "Sun Dec 20 00:05");
        assert_eq!(show(12, false), "Sun Dec 20 12:05");
    }
}
