//! The day chosen in the calendar, under it: its weather and its events. A click opens an
//! event's details in place, one at a time. They come from lux-events; not there while
//! that has no answer, as without Evolution Data Server. Without the weather too, nothing is.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gio_unix::DesktopAppInfo;
use gtk::accessible::State;
use gtk::prelude::*;
use gtk::{gio, glib, pango};
use lux_shell::clock_format;
use lux_shell::events::{self, Event, NO_REMINDER};
use lux_shell::surface::GAP;
use lux_shell::weather;

use crate::calendar::{Calendar, Date};
use crate::card::set_label;
use crate::forecast;

/// How long details take to open, in milliseconds.
const OPEN: u32 = 180;

/// Opens the calendar app.
type OpenApp = Rc<dyn Fn(&DesktopAppInfo)>;

pub struct Events {
    pub root: gtk::Box,
    pub scroll: gtk::ScrolledWindow,
    /// All but the heading.
    pub body: gtk::Box,
    heading: gtk::Label,
    /// Beside the heading.
    weather: gtk::Box,
    /// In place of the list: that isn't lower than its scrollbar.
    none: gtk::Label,
    list: gtk::Box,
    calendar: Rc<Calendar>,
    settings: gio::Settings,
    open_app: OpenApp,
    /// None while there's no answer.
    known: RefCell<Option<Vec<Event>>>,
    /// Counts the questions: only the answer to the last one is of use.
    asked: Cell<u32>,
    /// What `list` was built for.
    built: RefCell<Option<Built>>,
    cards: RefCell<Vec<Card>>,
}

/// The day, its events, and whether it's a 12-hour clock.
type Built = (Date, Vec<Event>, bool);

struct Card {
    /// Which event, and which of its days if it repeats.
    key: (String, i64),
    button: gtk::Button,
    arrow: gtk::Image,
    details: gtk::Revealer,
}

impl Events {
    pub fn new(
        calendar: &Rc<Calendar>,
        open_app: impl Fn(&DesktopAppInfo) + Clone + 'static,
    ) -> Rc<Events> {
        let heading = gtk::Label::new(None);
        heading.set_xalign(0.0);
        heading.set_accessible_role(gtk::AccessibleRole::Heading);
        heading.set_hexpand(true);
        let weather = forecast::new(open_app.clone());
        let top = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
        top.add_css_class("heading");
        top.append(&heading);
        top.append(&weather);
        let list = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        scroll.set_focusable(false);
        scroll.set_child(Some(&list));
        let root = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        root.add_css_class("lux-events");
        root.set_visible(false);
        root.append(&top);
        let body = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        body.set_visible(false);
        root.append(&body);
        let none = gtk::Label::new(Some("No events"));
        none.set_xalign(0.0);
        none.add_css_class("none");
        body.append(&none);
        body.append(&scroll);

        let this = Rc::new(Events {
            root,
            scroll,
            body,
            heading,
            weather,
            none,
            list,
            calendar: Rc::clone(calendar),
            settings: gio::Settings::new(clock_format::SCHEMA),
            open_app: Rc::new(open_app),
            known: RefCell::default(),
            asked: Cell::new(0),
            built: RefCell::default(),
            cards: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        calendar.connect_changed(move |other_month| {
            if let Some(this) = weak.upgrade() {
                if other_month {
                    this.ask();
                }
                this.show();
            }
        });
        let weak = Rc::downgrade(&this);
        events::connect_changed(move || {
            if let Some(this) = weak.upgrade()
                && this.root.root().is_some_and(|window| window.is_mapped())
            {
                this.ask();
            }
        });
        let weak = Rc::downgrade(&this);
        weather::follow().show_on(&this.weather, move |root, weather| {
            root.set_tooltip_text(Some(&forecast::about(weather)));
            if let Some(this) = weak.upgrade() {
                this.calendar.forecast(&weather.days);
                this.show();
            }
        });
        this
    }

    /// Ask for the events of the days the calendar shows.
    pub fn ask(self: &Rc<Self>) {
        let asked = self.asked.get().wrapping_add(1);
        self.asked.set(asked);
        // A day more on both sides: whole days are UTC's.
        let (first, last) = self.calendar.span();
        let (from, to) = (first.add_days(-1), last.add_days(1));
        let (Ok(from), Ok(to)) = (from, to) else {
            return;
        };
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let answer = events::list(from.to_unix(), to.to_unix()).await;
            if this.asked.get() != asked {
                return;
            }
            // Not a word if it isn't there, which is usual.
            let quiet = [
                gio::DBusError::ServiceUnknown,
                gio::DBusError::NameHasNoOwner,
            ];
            if let Err(err) = &answer
                && !quiet.iter().any(|kind| err.matches(*kind))
            {
                eprintln!("lux-notifications: events: {err}");
            }
            let known = answer.ok();
            let days = known.iter().flatten().flat_map(days_of);
            this.calendar.mark(days);
            this.known.replace(known);
            this.show();
        });
    }

    /// Details are closed when the pane opens again.
    pub fn reset(self: &Rc<Self>) {
        self.built.take();
        self.show();
    }

    fn show(self: &Rc<Self>) {
        let day = self.calendar.chosen();
        let name = if self.calendar.is_today(&day) {
            "Today".into()
        } else {
            day.format("%a %b %-d").unwrap_or_default()
        };
        self.heading.set_label(&name);
        let weather = self.calendar.weather_on(&day);
        forecast::show(&self.weather, weather.as_ref());

        let known = self.known.borrow();
        let Some(known) = &*known else {
            self.body.set_visible(false);
            self.root.set_visible(weather.is_some());
            self.built.take();
            return;
        };
        let mut events: Vec<Event> = known.iter().filter(|e| is_on(e, &day)).cloned().collect();
        events.sort_by(|a, b| {
            let order = |event: &Event| (!event.all_day, event.start);
            order(a).cmp(&order(b)).then_with(|| a.title.cmp(&b.title))
        });
        let twelve_hours = clock_format::twelve_hours(&self.settings);
        let now = Some((day.clone(), events.clone(), twelve_hours));
        if *self.built.borrow() == now {
            return;
        }
        let same_day = self
            .built
            .borrow()
            .as_ref()
            .is_some_and(|(it, ..)| *it == day);
        self.built.replace(now);

        // What was open or had the keyboard stays so when the list changes.
        let old = self.cards.take();
        let key_of = |card: Option<&Card>| card.filter(|_| same_day).map(|card| card.key.clone());
        let open = key_of(old.iter().find(|card| card.details.reveals_child()));
        let focus = key_of(old.iter().find(|card| card.button.has_focus()));
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        self.none.set_visible(events.is_empty());
        self.scroll.set_visible(!events.is_empty());
        let app = calendar_app();
        let cards: Vec<Card> = events
            .iter()
            .map(|event| {
                let (root, card) = self.card(event, &day, twelve_hours, app.as_ref());
                self.list.append(&root);
                if open.as_ref() == Some(&card.key) {
                    card.details.set_transition_duration(0);
                    card.set_open(true);
                    card.details.set_transition_duration(OPEN);
                }
                if focus.as_ref() == Some(&card.key) {
                    card.button.grab_focus();
                }
                card
            })
            .collect();
        self.cards.replace(cards);
        // Last: the pane measures them then.
        self.root.set_visible(true);
        self.body.set_visible(true);
    }

    fn card(
        self: &Rc<Self>,
        event: &Event,
        day: &Date,
        twelve_hours: bool,
        app: Option<&DesktopAppInfo>,
    ) -> (gtk::Box, Card) {
        let title = if event.title.is_empty() {
            "No title"
        } else {
            &event.title
        };
        let time = time_on(event, day, twelve_hours);
        let title_label = line(title);
        title_label.add_css_class("title");
        let time_label = line(&time);
        time_label.add_css_class("lux-dim");
        time_label.add_css_class("numeric");
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
        texts.set_hexpand(true);
        texts.set_valign(gtk::Align::Center);
        texts.append(&title_label);
        texts.append(&time_label);
        let arrow = gtk::Image::new();
        arrow.add_css_class("arrow");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 11);
        row.append(&gtk::Image::from_icon_name("x-office-calendar-symbolic"));
        row.append(&texts);
        row.append(&arrow);
        let button = gtk::Button::new();
        button.set_child(Some(&row));
        set_label(&button, &format!("{title}, {time}"));

        let details = gtk::Revealer::new();
        details.set_transition_duration(OPEN);
        details.set_child(Some(&self.details(event, app)));
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("lux-event");
        root.append(&button);
        root.append(&details);
        // They may have opened below what's in sight.
        details.connect_child_revealed_notify(|details| {
            if details.is_child_revealed()
                && let Some(card) = details.parent()
            {
                bring_into_view(&card);
            }
        });

        let card = Card {
            key: (event.id.clone(), event.start),
            button,
            arrow,
            details,
        };
        card.set_open(false);
        let (weak, key): (Weak<Self>, _) = (Rc::downgrade(self), card.key.clone());
        card.button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.toggle(&key);
            }
        });
        (root, card)
    }

    fn details(&self, event: &Event, app: Option<&DesktopAppInfo>) -> gtk::Box {
        let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
        details.add_css_class("details");
        let row = |icon: &str, what: &str, text: &str| {
            let label = gtk::Label::new(Some(text));
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.set_wrap_mode(pango::WrapMode::WordChar);
            label.set_lines(3);
            label.set_ellipsize(pango::EllipsizeMode::End);
            set_label(&label, &format!("{what}: {text}"));
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 11);
            row.append(&gtk::Image::from_icon_name(icon));
            row.append(&label);
            details.append(&row);
        };
        if !event.place.is_empty() {
            row("mark-location-symbolic", "Place", &event.place);
        }
        if let Some(text) = reminder(event.reminder) {
            row("alarm-symbolic", "Reminder", &text);
        }
        if let Some(app) = app {
            let open = gtk::Button::with_label("Open in Calendar");
            open.add_css_class("lux-button");
            open.set_halign(gtk::Align::End);
            let (app, open_app) = (app.clone(), Rc::clone(&self.open_app));
            open.connect_clicked(move |_| open_app(&app));
            details.append(&open);
        }
        if details.first_child().is_none() {
            let nothing = gtk::Label::new(Some("No details"));
            nothing.set_xalign(0.0);
            nothing.add_css_class("none");
            details.append(&nothing);
        }
        details
    }

    /// Open this card and close the others, or close it.
    fn toggle(&self, key: &(String, i64)) {
        for card in self.cards.borrow().iter() {
            let open = card.details.reveals_child();
            card.set_open(!open && card.key == *key);
        }
    }
}

impl Card {
    fn set_open(&self, open: bool) {
        self.details.set_reveal_child(open);
        let icon = if open {
            "pan-up-symbolic"
        } else {
            "pan-down-symbolic"
        };
        self.arrow.set_icon_name(Some(icon));
        self.button.update_state(&[State::Expanded(Some(open))]);
    }
}

/// In all that scrolls around it.
fn bring_into_view(widget: &gtk::Widget) {
    let around = std::iter::successors(widget.parent(), |widget| widget.parent());
    for viewport in around.filter_map(|widget| widget.downcast::<gtk::Viewport>().ok()) {
        viewport.scroll_to(widget, None);
    }
}

fn line(text: &str) -> gtk::Label {
    // A title may have line breaks.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let label = gtk::Label::new(Some(&text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}

/// What opens calendar files, unless it's nothing a user would call an app.
fn calendar_app() -> Option<DesktopAppInfo> {
    lux_shell::apps::default_for("text/calendar")
}

/// The first moment of the day, in Unix time: here, or for whole days in UTC.
fn midnight(day: &Date, all_day: bool) -> i64 {
    if all_day {
        return day.to_unix();
    }
    let (year, month, day_of_month) = day.ymd();
    glib::DateTime::from_local(year, month, day_of_month, 0, 0, 0.0)
        .map_or(day.to_unix(), |midnight| midnight.to_unix())
}

/// From when to when this day is.
fn span(day: &Date, all_day: bool) -> (i64, i64) {
    let next = day.add_days(1).unwrap_or_else(|_| day.clone());
    (midnight(day, all_day), midnight(&next, all_day))
}

fn is_on(event: &Event, day: &Date) -> bool {
    let (from, to) = span(day, event.all_day);
    // One that ends at midnight isn't on the next day; one without a length is on
    // the day it starts.
    event.start < to && (event.end > from || event.start >= from)
}

/// The days an event is on.
fn days_of(event: &Event) -> Vec<Date> {
    /// Enough for all that the calendar shows, for a corrupt one too.
    const MOST: i32 = 100;
    let time = if event.all_day {
        glib::DateTime::from_unix_utc(event.start)
    } else {
        glib::DateTime::from_unix_local(event.start)
    };
    let first = time.ok().and_then(|time| {
        let (year, month, day) = time.ymd();
        glib::DateTime::from_utc(year, month, day, 0, 0, 0.0).ok()
    });
    let Some(first) = first else {
        return Vec::new();
    };
    let days = (0..MOST).map_while(|after| first.add_days(after).ok());
    days.take_while(|day| is_on(event, day)).collect()
}

/// "12:30 to 1:30 PM", or for a day of a longer event what is of use then.
fn time_on(event: &Event, day: &Date, twelve_hours: bool) -> String {
    let (from, to) = span(day, event.all_day);
    let (before, after) = (event.start < from, event.end > to);
    if event.all_day || (before && after) || (event.start == from && event.end == to) {
        return "All day".into();
    }
    let local = |time: i64| glib::DateTime::from_unix_local(time).ok();
    let write = |time: i64, format: &str| {
        let text = local(time).and_then(|time| time.format(format).ok());
        text.unwrap_or_default().to_string()
    };
    let full = if twelve_hours { "%-I:%M %p" } else { "%H:%M" };
    let (start, end) = (event.start, event.end);
    if before {
        return format!("Until {}", write(end, full));
    }
    if after {
        return format!("From {}", write(start, full));
    }
    if start == end {
        return write(start, full);
    }
    let half = |time: i64| local(time).map(|time| time.hour() / 12);
    let first = if twelve_hours && half(start) == half(end) && end < to {
        "%-I:%M"
    } else {
        full
    };
    format!("{} to {}", write(start, first), write(end, full))
}

/// "10 min before".
fn reminder(minutes: i32) -> Option<String> {
    let (count, unit) = match minutes {
        ..=NO_REMINDER => return None,
        0 => return Some("When it starts".into()),
        _ if minutes % 10080 == 0 => (minutes / 10080, "week"),
        _ if minutes % 1440 == 0 => (minutes / 1440, "day"),
        _ if minutes % 60 == 0 => (minutes / 60, "hour"),
        _ => return Some(format!("{minutes} min before")),
    };
    let plural = if count == 1 { "" } else { "s" };
    Some(format!("{count} {unit}{plural} before"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: i32, day: i32) -> Date {
        glib::DateTime::from_utc(2026, month, day, 0, 0, 0.0).unwrap()
    }

    fn at(month: i32, day: i32, hour: i32, minute: i32) -> i64 {
        let time = glib::DateTime::from_local(2026, month, day, hour, minute, 0.0);
        time.unwrap().to_unix()
    }

    fn event(start: i64, end: i64, all_day: bool) -> Event {
        Event {
            id: String::new(),
            title: String::new(),
            place: String::new(),
            start,
            end,
            all_day,
            reminder: NO_REMINDER,
        }
    }

    #[test]
    fn writes_times() {
        let on = day(12, 26);
        let time = |from: (i32, i32), to: (i32, i32), twelve| {
            let event = event(at(12, 26, from.0, from.1), at(12, 26, to.0, to.1), false);
            time_on(&event, &on, twelve)
        };
        assert_eq!(time((12, 30), (13, 30), true), "12:30 to 1:30 PM");
        assert_eq!(time((11, 30), (13, 0), true), "11:30 AM to 1:00 PM");
        assert_eq!(time((12, 30), (13, 30), false), "12:30 to 13:30");
        assert_eq!(time((9, 0), (9, 0), true), "9:00 AM");

        // To midnight: that one isn't on the next day.
        let late = event(at(12, 26, 22, 0), at(12, 27, 0, 0), false);
        assert_eq!(time_on(&late, &on, true), "10:00 PM to 12:00 AM");
        assert_eq!(days_of(&late), std::slice::from_ref(&on));
        let whole = event(at(12, 26, 0, 0), at(12, 27, 0, 0), false);
        assert_eq!(time_on(&whole, &on, true), "All day");
    }

    #[test]
    fn long_events_are_on_each_of_their_days() {
        let trip = event(at(12, 26, 22, 0), at(12, 28, 7, 0), false);
        let days = [day(12, 26), day(12, 27), day(12, 28)];
        assert_eq!(days_of(&trip), days);
        let times: Vec<_> = days.iter().map(|on| time_on(&trip, on, true)).collect();
        assert_eq!(times, ["From 10:00 PM", "All day", "Until 7:00 AM"]);

        // Two whole days, whatever the time zone here.
        let holiday = event(day(12, 26).to_unix(), day(12, 28).to_unix(), true);
        assert_eq!(days_of(&holiday), days[..2]);
        // One that ends before it starts, or never.
        assert_eq!(days_of(&event(at(12, 26, 9, 0), 0, false)), days[..1]);
        assert_eq!(
            days_of(&event(at(12, 26, 9, 0), i64::MAX, false)).len(),
            100
        );
    }

    #[test]
    fn writes_reminders() {
        let text = |minutes| reminder(minutes).unwrap_or_default();
        assert_eq!(text(NO_REMINDER), "");
        assert_eq!(text(0), "When it starts");
        assert_eq!(text(10), "10 min before");
        assert_eq!(text(90), "90 min before");
        assert_eq!(text(60), "1 hour before");
        assert_eq!(text(2880), "2 days before");
        assert_eq!(text(10080), "1 week before");
    }
}
