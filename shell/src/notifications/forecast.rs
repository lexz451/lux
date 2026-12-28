//! The days ahead, under the calendar: a tile with a column for each. Not there
//! while lux-weather has nothing to show. A click opens the weather app.

use gio_unix::DesktopAppInfo;
use gtk::glib;
use gtk::prelude::*;
use lux_shell::surface::{GAP, PADDING, WIDTH};
use lux_shell::weather::{self, Day, Weather, degrees};

use crate::card::set_label;

/// The room under the calendar, inside the surface's edges (style.rs).
const ROOM: i32 = WIDTH - 2 * GAP - 2 * PADDING;

pub fn tile(open: impl Fn(&DesktopAppInfo) + 'static) -> gtk::Box {
    let tile = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tile.set_homogeneous(true);
    tile.set_accessible_role(gtk::AccessibleRole::List);
    tile.add_css_class("lux-forecast");
    set_label(&tile, "Forecast");
    weather::follow().show_on(&tile, show);
    let click = gtk::GestureClick::new();
    click.connect_released(move |_, _, _, _| {
        if let Some(app) = lux_shell::apps::default_for(weather::WEATHER_TYPE) {
            open(&app);
        }
    });
    tile.add_controller(click);
    // The size of text may have changed.
    tile.connect_map(fit);
    tile
}

fn show(tile: &gtk::Box, weather: &Weather) {
    while let Some(day) = tile.first_child() {
        tile.remove(&day);
    }
    for day in &weather.days {
        tile.append(&column(day));
    }
    tile.set_visible(!weather.days.is_empty());
    fit(tile);
    let source = plain(&weather.source);
    let about: Vec<&str> = [weather.city.as_str(), source.as_str()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect();
    tile.set_tooltip_text(Some(about.join("\n").as_str()));
}

/// Temperatures like −12° and 104° are too wide beside the icons: then these are
/// beside the weekdays.
fn fit(tile: &gtk::Box) {
    place_icons(tile, false);
    let (_, width, _, _) = tile.measure(gtk::Orientation::Horizontal, -1);
    if width > ROOM {
        place_icons(tile, true);
    }
}

fn place_icons(tile: &gtk::Box, above: bool) {
    let columns = std::iter::successors(tile.first_child(), |column| column.next_sibling());
    for column in columns {
        let (Some(top), Some(bottom)) = (column.first_child(), column.last_child()) else {
            continue;
        };
        let (from, to) = if above { (bottom, top) } else { (top, bottom) };
        let icon = from.first_child().and_downcast::<gtk::Image>();
        if let (Some(icon), Some(to)) = (icon, to.downcast_ref::<gtk::Box>()) {
            from.downcast_ref::<gtk::Box>()
                .inspect(|from| from.remove(&icon));
            to.prepend(&icon);
        }
    }
}

fn column(day: &Day) -> gtk::Box {
    let date = glib::DateTime::from_unix_utc(day.date);
    let name = |format: &str| {
        let name = date.as_ref().ok().and_then(|date| date.format(format).ok());
        name.unwrap_or_default()
    };
    let label = |text: &str, class: &str| {
        let label = gtk::Label::new(Some(text));
        label.add_css_class(class);
        label
    };

    let line = || {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        line.set_halign(gtk::Align::Center);
        line
    };
    let values = line();
    if !day.icon.is_empty() {
        values.append(&gtk::Image::from_icon_name(&day.icon));
    }
    values.append(&label(&degrees(day.high), "high"));
    values.append(&label(&degrees(day.low), "lux-dim"));

    let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
    column.set_accessible_role(gtk::AccessibleRole::ListItem);
    let weekday = line();
    weekday.append(&label(&name("%a"), "lux-dim"));
    column.append(&weekday);
    column.append(&values);
    let words = if day.words.is_empty() {
        String::new()
    } else {
        format!("{}, ", day.words)
    };
    let (weekday, high, low) = (name("%A"), day.high, day.low);
    set_label(
        &column,
        &format!("{weekday}: {words}high {high}, low {low} degrees"),
    );
    column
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
