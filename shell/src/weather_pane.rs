//! The weather in the panel: a button with the temperature, and the pane it opens,
//! with now, the next hours and the days ahead, and a button for the default weather app.
//! All of it is what lux-weather knows (weather/).

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib, pango};
use lux_shell::panel_config::{self, Item};
use lux_shell::shared::Shared;
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::surface::{GAP, PADDING};
use lux_shell::weather::{self, Day, Hour, Now, Weather, degrees};
use lux_shell::{apps, clock_format, ini};

const WIDTH: i32 = 352;

/// One for all screens.
pub struct WeatherPane {
    pub pane: Rc<SidePane>,
    /// Empty too while it's left out of the bar.
    shown: Rc<Shared<Weather>>,
}

impl WeatherPane {
    pub fn new(app: &adw::Application) -> Rc<WeatherPane> {
        let shown = Shared::new(Weather::default());
        let known = weather::follow();
        let update = {
            let (known, shown) = (Rc::clone(&known), Rc::downgrade(&shown));
            Rc::new(move || {
                let there = panel_config::shows(Item::Weather);
                if let Some(shown) = shown.upgrade() {
                    shown.set(if there {
                        known.get()
                    } else {
                        Weather::default()
                    });
                }
            })
        };

        let content = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        content.set_margin_top(PADDING);
        content.set_margin_bottom(PADDING);
        content.set_margin_start(PADDING);
        content.set_margin_end(PADDING);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&content));
        let pane = SidePane::new(app, "lux-weather-pane", "Weather", WIDTH, &scroll);

        // For as long as the panel is there, as the other services.
        let changed = Rc::clone(&update);
        known.show_on(&content, move |_, _| changed());
        std::mem::forget(ini::watch(&panel_config::path(), move || update()));

        let weak = Rc::downgrade(&pane);
        let fill = move |content: &gtk::Box, weather: &Weather| {
            let Some(pane) = weak.upgrade() else { return };
            if weather.now.is_empty() {
                pane.close();
            }
            fill(content, weather, &pane);
        };
        shown.show_on(&content, fill.clone());
        // The app, the clock's format or the day may be another one by now.
        let (weak, now) = (content.downgrade(), Rc::clone(&shown));
        pane.connect_changed(move |change| {
            if let (Change::Opening, Some(content)) = (change, weak.upgrade()) {
                fill(&content, &now.get());
            }
        });
        pane.prepare();
        Rc::new(WeatherPane { pane, shown })
    }

    /// The button in the panel of the screen with this name. Gone while there is
    /// nothing to show.
    pub fn button(&self, screen: &str) -> gtk::ToggleButton {
        let icon = gtk::Image::new();
        let temperature = label("", "numeric");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&icon);
        content.append(&temperature);
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&content));
        button.set_has_frame(false);
        button.add_css_class("lux-weather");
        self.shown.show_on(&button, move |button, weather| {
            let now = weather.now.first();
            button.set_visible(now.is_some());
            if let Some(now) = now {
                icon.set_icon_name(Some(&now.icon));
                icon.set_visible(!now.icon.is_empty());
                temperature.set_label(&degrees(now.temperature));
                let spoken = weather::spoken(now);
                button.update_property(&[gtk::accessible::Property::Label(&spoken)]);
                button.set_tooltip_text(Some(match weather.city.as_str() {
                    "" => "Weather",
                    city => city,
                }));
            }
        });
        self.pane.follow(&button, screen, true);
        button
    }
}

fn fill(content: &gtk::Box, weather: &Weather, pane: &Rc<SidePane>) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
    let Some(now) = weather.now.first() else {
        return;
    };
    content.append(&head(now, &weather.city));
    if !weather.hours.is_empty() {
        let settings = gio::Settings::new(clock_format::SCHEMA);
        let twelve = clock_format::twelve_hours(&settings);
        content.append(&hours(now, &weather.hours, twelve));
    }
    if !weather.days.is_empty() {
        content.append(&days(&weather.days));
    }
    content.append(&foot(&weather.source, pane));
}

fn head(now: &Now, city: &str) -> gtk::Box {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    head.add_css_class("lux-weather-now");
    if !now.icon.is_empty() {
        let icon = gtk::Image::from_icon_name(&now.icon);
        icon.set_pixel_size(40);
        head.append(&icon);
    }
    head.append(&label(&degrees(now.temperature), "large"));
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    let about = about(now, city);
    for (words, class) in [(&now.words, "heading"), (&about, "lux-dim")] {
        if !words.is_empty() {
            let line = label(words, class);
            line.set_xalign(0.0);
            line.set_ellipsize(pango::EllipsizeMode::End);
            text.append(&line);
        }
    }
    head.append(&text);
    head
}

/// "Rivermouth · feels like 51°": only when it feels like something else.
fn about(now: &Now, city: &str) -> String {
    let feels = (now.feels_like != now.temperature)
        .then(|| format!("feels like {}", degrees(now.feels_like)));
    match (city, feels) {
        ("", Some(feels)) => format!("F{}", &feels[1..]),
        (city, Some(feels)) => format!("{city} · {feels}"),
        (city, None) => city.to_owned(),
    }
}

/// "1 PM" or "13:00".
fn clock(hour: i32, twelve_hours: bool) -> String {
    if !twelve_hours {
        return format!("{hour}:00");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    format!("{} {half}", (hour + 11) % 12 + 1)
}

fn hours(now: &Now, hours: &[Hour], twelve_hours: bool) -> gtk::Box {
    let row = list(gtk::Orientation::Horizontal, "Hours");
    row.set_homogeneous(true);
    row.add_css_class("lux-weather-hours");
    let column = |time: &str, icon: &str, temperature: i32, words: &str| {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        column.append(&label(time, "lux-dim"));
        column.append(&gtk::Image::from_icon_name(icon));
        column.append(&label(&degrees(temperature), "numeric"));
        describe(&column, &format!("{time}: {words}, {temperature} degrees"));
        row.append(&column);
    };
    column("Now", &now.icon, now.temperature, &now.words);
    for hour in hours {
        let time = clock(hour.hour, twelve_hours);
        column(&time, &hour.icon, hour.temperature, &hour.words);
    }
    row
}

fn days(days: &[Day]) -> gtk::Box {
    let all = list(gtk::Orientation::Vertical, "Days");
    all.add_css_class("lux-weather-days");
    let columns = [(); 3].map(|()| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
    let range = (
        days.iter().map(|day| day.low).min().unwrap_or(0),
        days.iter().map(|day| day.high).max().unwrap_or(0),
    );
    for (at, day) in days.iter().enumerate() {
        let name = match at {
            0 => "Today".into(),
            _ => glib::DateTime::from_unix_utc(day.date)
                .and_then(|date| date.format("%A"))
                .unwrap_or_default(),
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let weekday = label(&name, "");
        weekday.set_xalign(0.0);
        let (low, high) = (
            label(&degrees(day.low), "lux-dim"),
            label(&degrees(day.high), ""),
        );
        for value in [&low, &high] {
            value.add_css_class("numeric");
            value.set_xalign(1.0);
        }
        for (column, label) in columns.iter().zip([&weekday, &low, &high]) {
            column.add_widget(label);
        }
        row.append(&weekday);
        row.append(&gtk::Image::from_icon_name(&day.icon));
        row.append(&low);
        row.append(&bar(part(day, range)));
        row.append(&high);
        let Day {
            high, low, words, ..
        } = day;
        describe(
            &row,
            &format!("{name}: {words}, high {high}, low {low} degrees"),
        );
        all.append(&row);
    }
    all
}

/// From and to, from 0 to 1, of a day's temperatures among those of all days.
fn part(day: &Day, (lowest, highest): (i32, i32)) -> (f64, f64) {
    let all = f64::from((highest - lowest).max(1));
    let at = |value: i32| f64::from(value - lowest) / all;
    (at(day.low), at(day.high))
}

fn bar((from, to): (f64, f64)) -> gtk::DrawingArea {
    let bar = gtk::DrawingArea::new();
    bar.set_hexpand(true);
    bar.set_content_height(4);
    bar.set_valign(gtk::Align::Center);
    bar.set_draw_func(move |bar, cairo, width, height| {
        let (width, height, color) = (f64::from(width), f64::from(height), bar.color());
        // Never shorter than round.
        let line = |from: f64, to: f64, alpha: f32| {
            let from = (from * width).min(width - height) + height / 2.0;
            let to = (to * width - height / 2.0).max(from);
            let color = color.with_alpha(alpha);
            cairo.set_source_color(&color);
            cairo.set_line_width(height);
            cairo.set_line_cap(gtk::cairo::LineCap::Round);
            cairo.move_to(from, height / 2.0);
            cairo.line_to(to, height / 2.0);
            // It only fails on a surface that is gone.
            let _ = cairo.stroke();
        };
        line(0.0, 1.0, 0.12);
        line(from, to, 0.75);
    });
    bar
}

/// Who the data is from, as the service asks for, and the way to the weather app,
/// if there is one.
fn foot(source: &str, pane: &Rc<SidePane>) -> gtk::Box {
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    foot.add_css_class("lux-weather-foot");
    let words = label(source, "lux-dim");
    words.set_use_markup(is_markup(source));
    words.set_xalign(0.0);
    words.set_wrap(true);
    words.set_hexpand(true);
    // Its links open in the browser, behind the pane.
    let weak = Rc::downgrade(pane);
    words.connect_activate_link(move |_, _| {
        if let Some(pane) = weak.upgrade() {
            pane.close();
        }
        glib::Propagation::Proceed
    });
    foot.append(&words);
    if apps::default_for(weather::WEATHER_TYPE).is_some() {
        let open = gtk::Button::with_label("Open Weather");
        open.add_css_class("lux-button");
        open.set_valign(gtk::Align::Center);
        let weak = Rc::downgrade(pane);
        open.connect_clicked(move |_| {
            if let Some(pane) = weak.upgrade() {
                pane.close();
            }
            open_app();
        });
        foot.append(&open);
    }
    foot
}

/// Whether a label can show it: with links, which Pango alone doesn't know.
fn is_markup(text: &str) -> bool {
    let mut rest = text.replace("</a>", "");
    while let Some(start) = rest.find("<a ") {
        let Some(end) = rest[start..].find('>') else {
            return false;
        };
        rest.replace_range(start..=start + end, "");
    }
    pango::parse_markup(&rest, '\0').is_ok()
}

fn open_app() {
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

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    if !class.is_empty() {
        label.add_css_class(class);
    }
    label
}

fn list(orientation: gtk::Orientation, name: &str) -> gtk::Box {
    let list = gtk::Box::new(orientation, 0);
    list.set_accessible_role(gtk::AccessibleRole::List);
    list.update_property(&[gtk::accessible::Property::Label(name)]);
    list.add_css_class("lux-fill");
    list
}

/// One of a list's, and what a screen reader says for it.
fn describe(item: &gtk::Box, text: &str) {
    item.set_accessible_role(gtk::AccessibleRole::ListItem);
    item.update_property(&[gtk::accessible::Property::Label(text)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_hours() {
        let twelve = [0, 1, 11, 12, 13, 23].map(|hour| clock(hour, true));
        assert_eq!(twelve, ["12 AM", "1 AM", "11 AM", "12 PM", "1 PM", "11 PM"]);
        assert_eq!(
            [0, 9, 13].map(|hour| clock(hour, false)),
            ["0:00", "9:00", "13:00"]
        );
    }

    #[test]
    fn says_what_it_feels_like() {
        let now = |feels_like| Now {
            temperature: 1,
            feels_like,
            icon: String::new(),
            words: String::new(),
        };
        assert_eq!(
            about(&now(-4), "Rivermouth"),
            "Rivermouth · feels like \u{2212}4°"
        );
        assert_eq!(about(&now(1), "Rivermouth"), "Rivermouth");
        assert_eq!(about(&now(3), ""), "Feels like 3°");
        assert_eq!(about(&now(1), ""), "");
    }

    #[test]
    fn names_the_source() {
        let source = "From the <a href=\"https://www.met.no/\">Institute</a> &amp; others.";
        assert!(is_markup(source));
        assert!(is_markup("") && is_markup("The Institute"));
        assert!(!is_markup("not <markup"));
        assert!(!is_markup("this & that"));
        assert!(!is_markup("<a href=\"https://www.met.no/\""));
    }

    #[test]
    fn a_day_among_the_others() {
        let day = |low, high| Day {
            date: 0,
            high,
            low,
            icon: String::new(),
            words: String::new(),
        };
        assert_eq!(part(&day(0, 5), (-5, 5)), (0.5, 1.0));
        // The same all along.
        assert_eq!(part(&day(3, 3), (3, 3)), (0.0, 0.0));
    }
}
