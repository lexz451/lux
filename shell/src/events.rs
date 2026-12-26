//! What lux-events (events/) tells the notification pane: the events in a span
//! of time, asked for over D-Bus. While it isn't running, or without Evolution
//! Data Server, there are none and the pane doesn't mention them.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

pub const EVENTS_ID: &str = "io.github.lexz451.Lux.Events";
pub const EVENTS_PATH: &str = "/io/github/lexz451/Lux/Events";

/// Times are Unix time. Those of an event for whole days are midnights in UTC,
/// whatever the time zone here.
#[derive(Clone, Debug, PartialEq, glib::Variant)]
pub struct Event {
    /// The same for all days of one that repeats.
    pub id: String,
    pub title: String,
    pub place: String,
    pub start: i64,
    /// The first moment after it.
    pub end: i64,
    pub all_day: bool,
    /// Minutes before the start, or `NO_REMINDER`: D-Bus has no optional values.
    pub reminder: i32,
}

pub const NO_REMINDER: i32 = -1;

/// Those that touch this span. The first time this starts Evolution Data Server.
pub async fn list(from: i64, to: i64) -> Result<Vec<Event>, glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let reply = bus
        .call_future(
            Some(EVENTS_ID),
            EVENTS_PATH,
            EVENTS_ID,
            "List",
            Some(&(from, to).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            -1,
        )
        .await?;
    let (events,) = reply.get().unwrap_or_default();
    Ok(events)
}

/// Call `f` when events may have changed, or lux-events went.
pub fn connect_changed(f: impl Fn() + 'static) {
    let f = Rc::new(f);
    let gone = Rc::clone(&f);
    let subscription = RefCell::new(None);
    // Never undone: it lasts as long as the program.
    gio::bus_watch_name(
        gio::BusType::Session,
        EVENTS_ID,
        gio::BusNameWatcherFlags::NONE,
        move |bus, _, _| {
            let f = Rc::clone(&f);
            subscription.replace(Some(bus.subscribe_to_signal(
                Some(EVENTS_ID),
                Some(EVENTS_ID),
                Some("Changed"),
                Some(EVENTS_PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |_| f(),
            )));
        },
        move |_, _| gone(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_through_dbus() {
        assert_eq!(Event::static_variant_type().as_str(), "(sssxxbi)");
        assert_eq!(EVENTS_PATH, format!("/{}", EVENTS_ID.replace('.', "/")));
        assert_eq!(EVENTS_ID.strip_prefix(crate::APP_ID), Some(".Events"));
    }
}
