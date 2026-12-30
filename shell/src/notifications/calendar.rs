//! The calendar in the pane: a month, with only the weeks that have a day of it
//! (GTK's own always shows six). A click or the arrow keys choose a day.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::{Rc, Weak};

use gtk::accessible::State;
use gtk::prelude::*;
use gtk::{gdk, glib};
use lux_shell::weather;

use crate::card::set_label;
use crate::forecast;

const DAYS: i32 = 7;
/// The most weeks a month can be in.
const WEEKS: i32 = 6;

/// A date, at midnight in UTC: that has a midnight on every day.
pub type Date = glib::DateTime;

pub struct Calendar {
    pub root: gtk::Box,
    month: gtk::Label,
    year: gtk::Label,
    /// One after the other, a week a row. Weeks that aren't needed are hidden.
    days: Vec<Day>,
    /// The day the week starts with: 1 is Monday, 7 Sunday.
    week_start: i32,
    /// What `days` starts with.
    first: RefCell<Date>,
    chosen: RefCell<Date>,
    today: RefCell<Date>,
    /// What's left of a scroll until it's a month.
    scrolled: Cell<f64>,
    /// The number of events on the days that have any, by `Date::to_unix`.
    events: RefCell<HashMap<i64, usize>>,
    /// For the days ahead that have a forecast, from today on.
    weather: RefCell<Vec<weather::Day>>,
    /// Called when another day is chosen, with whether other days are shown.
    changed: RefCell<Option<Changed>>,
}

type Changed = Box<dyn Fn(bool)>;

struct Day {
    button: gtk::Button,
    label: gtk::Label,
    /// The weather, on days with a forecast.
    icon: gtk::Image,
    /// Under the number of a day with events.
    dot: gtk::Box,
}

impl Calendar {
    pub fn new() -> Rc<Calendar> {
        let today = today();
        let week_start = week_start();
        let month = gtk::Label::new(None);
        // As wide as the longest, or its arrow would move from month to month.
        let names = (1..=12).filter_map(|month| date(2024, month, 1)?.format("%OB").ok());
        let longest = names.map(|name| name.chars().count()).max().unwrap_or(0);
        month.set_width_chars(longest as i32);
        let year = gtk::Label::new(None);

        let grid = gtk::Grid::new();
        grid.set_column_homogeneous(true);
        let week = first_shown(&today, week_start);
        for column in 0..DAYS {
            let name = week.add_days(column).and_then(|day| day.format("%a"));
            let label = gtk::Label::new(name.ok().as_deref());
            label.add_css_class("day-name");
            label.add_css_class("lux-dim");
            grid.attach(&label, column, 0, 1, 1);
        }

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.add_css_class("header");
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_accessible_role(gtk::AccessibleRole::Group);
        root.add_css_class("lux-calendar");
        set_label(&root, "Calendar");
        root.append(&header);
        root.append(&grid);

        let this = Rc::new_cyclic(|weak: &Weak<Calendar>| {
            let arrow = |icon: &str, name: &str, months: i32| {
                let button = gtk::Button::from_icon_name(icon);
                button.set_tooltip_text(Some(name));
                set_label(&button, name);
                let weak = weak.clone();
                button.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.turn(months);
                    }
                });
                button
            };
            let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            space.set_hexpand(true);
            header.append(&arrow("pan-start-symbolic", "Previous Month", -1));
            header.append(&month);
            header.append(&arrow("pan-end-symbolic", "Next Month", 1));
            header.append(&space);
            header.append(&arrow("pan-start-symbolic", "Previous Year", -12));
            header.append(&year);
            header.append(&arrow("pan-end-symbolic", "Next Year", 12));

            let days = (0..WEEKS * DAYS).map(|at| {
                let label = gtk::Label::new(None);
                let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                dot.add_css_class("dot");
                dot.set_halign(gtk::Align::Center);
                dot.set_valign(gtk::Align::End);
                let number = gtk::Overlay::new();
                number.set_child(Some(&label));
                number.add_overlay(&dot);
                let icon = gtk::Image::new();
                let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                content.append(&icon);
                content.append(&number);
                let day = gtk::Button::new();
                day.set_child(Some(&content));
                day.add_css_class("day");
                // The number is in the middle of its column, with or without an icon.
                day.set_halign(gtk::Align::End);
                let weak = weak.clone();
                day.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.choose_at(at);
                    }
                });
                grid.attach(&day, at % DAYS, 1 + at / DAYS, 1, 1);
                Day {
                    button: day,
                    label,
                    icon,
                    dot,
                }
            });
            Calendar {
                root,
                month,
                year,
                days: days.collect(),
                week_start,
                first: RefCell::new(today.clone()),
                chosen: RefCell::new(today.clone()),
                today: RefCell::new(today),
                scrolled: Cell::new(0.0),
                events: RefCell::default(),
                weather: RefCell::default(),
                changed: RefCell::default(),
            }
        });
        this.show();

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(&this);
        keys.connect_key_pressed(move |_, key, _, _| {
            let known = weak.upgrade().is_some_and(|this| this.key(key));
            glib::Propagation::from(known)
        });
        grid.add_controller(keys);
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let weak = Rc::downgrade(&this);
        wheel.connect_scroll(move |_, _, by| {
            if let Some(this) = weak.upgrade() {
                let all = this.scrolled.get() + by;
                this.scrolled.set(all.fract());
                if all.trunc() != 0.0 {
                    this.turn(all.trunc() as i32);
                }
            }
            glib::Propagation::Stop
        });
        grid.add_controller(wheel);
        this
    }

    /// Back to today.
    pub fn reset(&self) {
        let today = today();
        self.today.replace(today.clone());
        self.choose(today);
    }

    /// The keyboard to the chosen day.
    pub fn grab_focus(&self) -> bool {
        let days = self.chosen.borrow().difference(&self.first.borrow());
        let day = self.days.get(days.as_days() as usize);
        day.is_some_and(|day| day.button.grab_focus())
    }

    fn choose(&self, day: Date) {
        self.chosen.replace(day);
        let before = self.first.borrow().clone();
        self.show();
        let other_days = *self.first.borrow() != before;
        if let Some(changed) = &*self.changed.borrow() {
            changed(other_days);
        }
    }

    pub fn connect_changed(&self, changed: impl Fn(bool) + 'static) {
        self.changed.replace(Some(Box::new(changed)));
    }

    pub fn chosen(&self) -> Date {
        self.chosen.borrow().clone()
    }

    pub fn is_today(&self, day: &Date) -> bool {
        *self.today.borrow() == *day
    }

    /// The first day shown, and the one after the last.
    pub fn span(&self) -> (Date, Date) {
        let first = self.first.borrow().clone();
        let last = first.add_days(WEEKS * DAYS);
        let last = last.unwrap_or_else(|_| first.clone());
        (first, last)
    }

    /// Put a dot on days with events: a day comes once for each of them.
    pub fn mark(&self, days: impl Iterator<Item = Date>) {
        let mut events = HashMap::new();
        for day in days {
            *events.entry(day.to_unix()).or_default() += 1;
        }
        if self.events.replace(events.clone()) != events {
            self.show();
        }
    }

    /// Show the weather on these days.
    pub fn forecast(&self, days: &[weather::Day]) {
        if *self.weather.borrow() != days {
            self.weather.replace(days.to_vec());
            self.show();
        }
    }

    pub fn weather_on(&self, day: &Date) -> Option<weather::Day> {
        let date = day.to_unix();
        let weather = self.weather.borrow();
        weather.iter().find(|day| day.date == date).cloned()
    }

    fn choose_at(&self, at: i32) {
        let day = self.first.borrow().add_days(at);
        if let Ok(day) = day {
            // In another month it's at another place now.
            self.choose(day);
            self.grab_focus();
        }
    }

    /// So many months on. On the 31st, a shorter month has its last day chosen.
    fn turn(&self, months: i32) {
        let day = self.chosen.borrow().add_months(months);
        if let Ok(day) = day {
            self.choose(day);
        }
    }

    /// Whether the key does something here.
    fn key(&self, key: gdk::Key) -> bool {
        let forward = match self.root.direction() {
            gtk::TextDirection::Rtl => -1,
            _ => 1,
        };
        let days = match key {
            gdk::Key::Left | gdk::Key::KP_Left => -forward,
            gdk::Key::Right | gdk::Key::KP_Right => forward,
            gdk::Key::Up | gdk::Key::KP_Up => -DAYS,
            gdk::Key::Down | gdk::Key::KP_Down => DAYS,
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => {
                self.turn(-1);
                return self.grab_focus();
            }
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => {
                self.turn(1);
                return self.grab_focus();
            }
            _ => return false,
        };
        let day = self.chosen.borrow().add_days(days);
        if let Ok(day) = day {
            self.choose(day);
        }
        self.grab_focus()
    }

    fn show(&self) {
        let chosen = self.chosen.borrow();
        let today = self.today.borrow();
        let first = first_shown(&chosen, self.week_start);
        let shown = weeks(&chosen, &first) * DAYS;
        let text = |day: &Date, format: &str| day.format(format).unwrap_or_default();
        self.month.set_label(&text(&chosen, "%OB"));
        self.year.set_label(&text(&chosen, "%Y"));
        let events = self.events.borrow();
        for (at, day_of) in (0..).zip(&self.days) {
            let Day {
                button,
                label,
                icon,
                dot,
            } = day_of;
            button.set_visible(at < shown);
            let Ok(day) = first.add_days(at) else {
                continue;
            };
            let is_chosen = day == *chosen;
            for (class, on) in [
                ("other-month", day.month() != chosen.month()),
                ("today", day == *today),
                ("chosen", is_chosen),
            ] {
                if on {
                    button.add_css_class(class);
                } else {
                    button.remove_css_class(class);
                }
            }
            label.set_label(&day.day_of_month().to_string());
            let count = events.get(&day.to_unix()).copied().unwrap_or(0);
            dot.set_visible(count > 0);
            // Tab stops at one day only; the arrow keys go to the others.
            button.set_focusable(is_chosen);
            let mut name = text(&day, "%A, %-d %B %Y").to_string();
            if day == *today {
                name.push_str(", today");
            }
            match count {
                0 => {}
                1 => name.push_str(", 1 event"),
                _ => name.push_str(&format!(", {count} events")),
            }
            let weather = self.weather_on(&day);
            if let Some(weather) = &weather {
                name.push_str(", ");
                name.push_str(&forecast::spoken(weather));
            }
            let symbol = weather.map(|weather| weather.icon);
            let symbol = symbol.filter(|name| !name.is_empty());
            icon.set_icon_name(symbol.as_deref());
            icon.set_visible(symbol.is_some());
            set_label(button, &name);
            button.update_state(&[State::Pressed(if is_chosen {
                gtk::AccessibleTristate::True
            } else {
                gtk::AccessibleTristate::False
            })]);
        }
        self.first.replace(first);
    }
}

fn date(year: i32, month: i32, day: i32) -> Option<Date> {
    Date::from_utc(year, month, day, 0, 0, 0.0).ok()
}

fn today() -> Date {
    glib::DateTime::now_local()
        .ok()
        .and_then(|now| date(now.year(), now.month(), now.day_of_month()))
        .unwrap_or_else(|| date(1970, 1, 1).expect("a date"))
}

/// The start of the week that the month of `day` starts in.
fn first_shown(day: &Date, week_start: i32) -> Date {
    let first = day.add_days(1 - day.day_of_month());
    let first = first.unwrap_or_else(|_| day.clone());
    let before = (first.day_of_week() - week_start).rem_euclid(DAYS);
    first.add_days(-before).unwrap_or(first)
}

/// In how many weeks the month of `day` is, the first of them starting at `first`.
fn weeks(day: &Date, first: &Date) -> i32 {
    let last = day
        .add_days(1 - day.day_of_month())
        .and_then(|first| first.add_months(1))
        .and_then(|next| next.add_days(-1));
    let days = last.map_or(0, |last| last.difference(first).as_days() as i32);
    (days / DAYS + 1).clamp(1, WEEKS)
}

/// The day a week starts with where the user lives, as GTK's calendar finds it.
fn week_start() -> i32 {
    // glibc's own, which the libc crate doesn't have. The first is a number in
    // the pointer's place, the second a byte that it points to.
    const WEEK_1STDAY: libc::nl_item = 131_174;
    const FIRST_WEEKDAY: libc::nl_item = 131_176;
    // SAFETY: nl_langinfo takes any item. Its answer for the second one points into
    // the locale's data, or to an empty string, so a byte can be read.
    let (origin, first) = unsafe {
        let origin = libc::nl_langinfo(WEEK_1STDAY) as usize;
        let first: *const c_char = libc::nl_langinfo(FIRST_WEEKDAY);
        (origin, i32::from(*first))
    };
    week_start_from(origin as u32, first)
}

/// `origin` is the date of a Sunday or Monday, `first` counts from that, from 1.
fn week_start_from(origin: u32, first: i32) -> i32 {
    let origin = match origin {
        19971201 => 1,
        _ => 7,
    };
    (origin + first.max(1) - 2).rem_euclid(DAYS) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first day shown and the number of weeks.
    fn month(year: i32, month: i32, week_start: i32) -> (String, i32) {
        let day = date(year, month, 17).unwrap();
        let first = first_shown(&day, week_start);
        let count = weeks(&day, &first);
        (first.format("%F").unwrap().to_string(), count)
    }

    #[test]
    fn shows_only_weeks_of_the_month() {
        // From Monday, then from Sunday.
        assert_eq!(month(2026, 12, 1), ("2026-11-30".into(), 5));
        assert_eq!(month(2026, 12, 7), ("2026-11-29".into(), 5));
        // Exactly four weeks, and six.
        assert_eq!(month(2027, 2, 1), ("2027-02-01".into(), 4));
        assert_eq!(month(2026, 8, 1), ("2026-07-27".into(), 6));
        assert_eq!(month(2027, 1, 1), ("2026-12-28".into(), 5));
        // From Saturday, as in Egypt.
        assert_eq!(month(2026, 12, 6), ("2026-11-28".into(), 5));
    }

    #[test]
    fn knows_the_first_day_of_the_week() {
        assert_eq!(week_start_from(19971130, 1), 7);
        assert_eq!(week_start_from(19971130, 2), 1);
        assert_eq!(week_start_from(19971130, 7), 6);
        assert_eq!(week_start_from(19971201, 1), 1);
        assert_eq!(week_start_from(0, 0), 7);
    }
}
