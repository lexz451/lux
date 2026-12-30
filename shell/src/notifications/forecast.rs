//! The weather of the chosen day, beside its name under the calendar. Empty for days
//! without a forecast. A click opens the weather app.

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use lux_shell::weather::{self, Day, Weather, degrees};

use crate::card::set_label;

pub fn new(open: impl Fn(&DesktopAppInfo) + 'static) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    root.set_accessible_role(gtk::AccessibleRole::Group);
    root.add_css_class("lux-forecast");
    let click = gtk::GestureClick::new();
    click.connect_released(move |_, _, _, _| {
        if let Some(app) = lux_shell::apps::default_for(weather::WEATHER_TYPE) {
            open(&app);
        }
    });
    root.add_controller(click);
    root
}

pub fn show(root: &gtk::Box, day: Option<&Day>) {
    while let Some(child) = root.first_child() {
        root.remove(&child);
    }
    root.set_visible(day.is_some());
    let Some(day) = day else {
        return;
    };
    if !day.icon.is_empty() {
        root.append(&gtk::Image::from_icon_name(&day.icon));
    }
    for (value, class) in [(day.high, "high"), (day.low, "lux-dim")] {
        let label = gtk::Label::new(Some(&degrees(value)));
        label.add_css_class(class);
        root.append(&label);
    }
    set_label(root, &spoken(day));
}

/// For screen readers: "Showers, high 12, low 7 degrees".
pub fn spoken(day: &Day) -> String {
    let words = if day.words.is_empty() {
        String::new()
    } else {
        format!("{}, ", day.words)
    };
    format!("{words}high {}, low {} degrees", day.high, day.low)
}

/// Where the weather is, and who says so.
pub fn about(weather: &Weather) -> String {
    let source = plain(&weather.source);
    let about = [weather.city.as_str(), source.as_str()];
    let about: Vec<&str> = about.into_iter().filter(|text| !text.is_empty()).collect();
    about.join("\n")
}

/// The text of a line of markup, whose links a tooltip can't have.
fn plain(markup: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for letter in markup.chars() {
        match letter {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => text.push(letter),
            _ => {}
        }
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn drops_links() {
        let source = "From the <a href=\"https://www.met.no/\">Institute</a> &amp; others.";
        assert_eq!(plain(source), "From the Institute & others.");
        assert_eq!(plain(""), "");
    }
}
