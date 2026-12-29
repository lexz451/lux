//! What lux-weather (weather/) tells the panel and the notification pane: the
//! state of its GApplication action `weather`, which GIO puts on D-Bus. While
//! it isn't running there is no weather.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::shared::Shared;

pub const WEATHER_ID: &str = "io.github.lexz451.Lux.Weather";
pub const WEATHER_ACTION: &str = "weather";
/// What the weather app is the default for, as mail apps are for mailto: links. There's
/// no such kind of link otherwise: session/lux-mimeapps.list names the apps for it, and
/// Settings has it under Default Apps.
pub const WEATHER_TYPE: &str = "x-scheme-handler/weather";

#[derive(Clone, Debug, Default, PartialEq, glib::Variant)]
pub struct Weather {
    /// One, or none when it isn't known: D-Bus has no optional values.
    pub now: Vec<Now>,
    /// The ones after now.
    pub hours: Vec<Hour>,
    /// From today on.
    pub days: Vec<Day>,
    pub city: String,
    /// Who the data is from, as the service wants to be named: text with links in
    /// Pango's markup. May be empty.
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, glib::Variant)]
pub struct Now {
    /// In whole degrees of the user's unit.
    pub temperature: i32,
    /// With the wind and the damp; the same as the temperature when it isn't known.
    pub feels_like: i32,
    pub icon: String,
    /// "Partly cloudy".
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, glib::Variant)]
pub struct Hour {
    /// From 0 to 23, by the clock of the place.
    pub hour: i32,
    pub temperature: i32,
    pub icon: String,
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, glib::Variant)]
pub struct Day {
    /// Midnight in UTC, whatever the time zone there.
    pub date: i64,
    pub high: i32,
    pub low: i32,
    pub icon: String,
    pub words: String,
}

/// "7°", with a real minus sign below zero.
pub fn degrees(value: i32) -> String {
    let sign = if value < 0 { "\u{2212}" } else { "" };
    format!("{sign}{}°", value.unsigned_abs())
}

/// For screen readers: "Partly cloudy, 7 degrees".
pub fn spoken(now: &Now) -> String {
    let Now {
        temperature, words, ..
    } = now;
    let unit = if temperature.abs() == 1 {
        "degree"
    } else {
        "degrees"
    };
    if words.is_empty() {
        format!("{temperature} {unit}")
    } else {
        format!("{words}, {temperature} {unit}")
    }
}

/// The weather, kept up to date for as long as the program runs.
pub fn follow() -> Rc<Shared<Weather>> {
    let weather = Shared::new(Weather::default());
    let read = |state: Option<glib::Variant>| -> Weather {
        state.and_then(|state| state.get()).unwrap_or_default()
    };
    let path = format!("/{}", WEATHER_ID.replace('.', "/"));
    // Dropped with the program that owned the name; nothing else holds it.
    let group = Rc::new(std::cell::RefCell::new(None));
    let (shown, gone) = (Rc::clone(&weather), Rc::clone(&weather));
    let kept = Rc::clone(&group);
    gio::bus_watch_name(
        gio::BusType::Session,
        WEATHER_ID,
        gio::BusNameWatcherFlags::NONE,
        move |connection, _, owner| {
            // A new one for each run of the process, as for the notifications.
            let actions = gio::DBusActionGroup::get(&connection, Some(owner), &path);
            let show = Rc::clone(&shown);
            actions.connect_action_added(Some(WEATHER_ACTION), move |actions, name| {
                show.set(read(actions.action_state(name)));
            });
            let show = Rc::clone(&shown);
            actions.connect_action_state_changed(Some(WEATHER_ACTION), move |_, _, state| {
                show.set(read(Some(state.clone())));
            });
            // Asks for the action; it arrives as a signal.
            actions.list_actions();
            kept.replace(Some(actions));
        },
        move |_, _| {
            group.replace(None);
            gone.set(Weather::default());
        },
    );
    weather
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_temperatures() {
        assert_eq!(degrees(7), "7°");
        assert_eq!(degrees(0), "0°");
        assert_eq!(degrees(-12), "\u{2212}12°");
        let now = |temperature, words: &str| {
            spoken(&Now {
                temperature,
                feels_like: temperature,
                icon: String::new(),
                words: words.into(),
            })
        };
        assert_eq!(now(7, "Partly cloudy"), "Partly cloudy, 7 degrees");
        assert_eq!(now(-1, ""), "-1 degree");
    }

    #[test]
    fn goes_through_dbus() {
        // D-Bus has no maybe types ("m").
        let kind = Weather::static_variant_type();
        assert_eq!(kind.as_str(), "(a(iiss)a(iiss)a(xiiss)ss)");
        let weather = Weather {
            now: vec![Now {
                temperature: -3,
                feels_like: -9,
                icon: "weather-snow-symbolic".into(),
                words: "Snow".into(),
            }],
            ..Weather::default()
        };
        assert_eq!(weather.to_variant().get(), Some(weather));
        let name = WEATHER_ID.strip_prefix(crate::APP_ID);
        assert_eq!(name, Some(".Weather"));
    }
}
