//! The Weather page: the city and the unit, in `~/.config/lux/weather.ini`,
//! which `lux-weather` follows. Without a city there is no weather. The search
//! is `lux-weather`'s, in the list of cities on the computer, and so is the name
//! of who the data is from. The location is never found automatically.

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::cc_panel::CcPanel;
use crate::weather_config::{self, City, Place, Unit};
use crate::{ini, widgets};

/// `lux-weather`'s name on the session bus, its interface and its path.
const SERVICE: &str = "io.github.lexz451.Lux.Weather";
const PATH: &str = "/io/github/lexz451/Lux/Weather";
/// Its action, whose state ends with who the data is from.
const ACTION: &str = "weather";

const UNITS: &[(Unit, &str)] = &[
    (Unit::Automatic, "Automatic"),
    (Unit::Celsius, "Celsius"),
    (Unit::Fahrenheit, "Fahrenheit"),
];

/// Markup from who the data is from, at the end of the action's state.
fn source(state: Option<glib::Variant>) -> String {
    state
        .filter(|state| state.type_().as_str() == "(a(iss)a(xiiss)ss)")
        .and_then(|state| state.child_value(3).get())
        .unwrap_or_default()
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::prelude::*;

    use super::*;

    struct Rows {
        chosen: adw::ActionRow,
        here: gtk::Button,
        off: gtk::Button,
        search: gtk::SearchEntry,
        found: gtk::ListBox,
        hint: gtk::Label,
        unit: adw::ComboRow,
        source: gtk::Label,
    }

    #[derive(Default)]
    pub struct WeatherPanel {
        rows: OnceCell<Rows>,
        monitor: OnceCell<gio::FileMonitor>,
        /// While the file's values are put in the widgets.
        loading: Cell<bool>,
        /// The last search's number: answers to earlier ones are dropped.
        searched: Cell<u32>,
        watched: RefCell<Option<gio::WatcherId>>,
        actions: RefCell<Option<gio::DBusActionGroup>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WeatherPanel {
        const NAME: &'static str = "CcLuxWeatherPanel";
        type Type = super::WeatherPanel;
        type ParentType = CcPanel;
    }

    impl ObjectImpl for WeatherPanel {
        fn constructed(&self) {
            self.parent_constructed();
            self.build();
            self.load();
            self.follow_source();
            let weak = self.downgrade();
            let monitor = ini::watch(&weather_config::path(), move || {
                if let Some(this) = weak.upgrade() {
                    this.load();
                }
            });
            if let Some(monitor) = monitor {
                let _ = self.monitor.set(monitor);
            }
        }

        fn dispose(&self) {
            if let Some(watched) = self.watched.take() {
                gio::bus_unwatch_name(watched);
            }
        }
    }

    impl WidgetImpl for WeatherPanel {}
    impl NavigationPageImpl for WeatherPanel {}

    impl WeatherPanel {
        fn build(&self) {
            let chosen = adw::ActionRow::builder().title("City").build();
            let here = gtk::Button::builder()
                .label("Use My Location")
                .valign(gtk::Align::Center)
                .build();
            let weak = self.downgrade();
            here.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.choose(Place::Here);
                }
            });
            chosen.add_suffix(&here);
            let off = gtk::Button::builder()
                .label("Turn Off")
                .valign(gtk::Align::Center)
                .build();
            let weak = self.downgrade();
            off.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.choose(Place::Off);
                }
            });
            chosen.add_suffix(&off);

            let units: Vec<&str> = UNITS.iter().map(|(_, name)| *name).collect();
            let unit = adw::ComboRow::builder()
                .title("Temperature")
                .subtitle("Automatic follows the country of your formats")
                .model(&gtk::StringList::new(&units))
                .build();
            let weak = self.downgrade();
            unit.connect_selected_notify(move |row| {
                if let Some(this) = weak.upgrade()
                    && !this.loading.get()
                    && let Some((unit, _)) = UNITS.get(row.selected() as usize)
                    && let Err(err) = weather_config::set_unit(*unit)
                {
                    eprintln!("lux-settings: weather: {err}");
                }
            });

            let shown = adw::PreferencesGroup::builder()
                .description("In the top bar and under the calendar.")
                .build();
            shown.add(&chosen);
            shown.add(&unit);
            // The same switch as GNOME's under Privacy, a page Lux doesn't have.
            let find = adw::SwitchRow::builder()
                .title("Find My Location")
                .subtitle("For Kiwi Weather too, by the network this computer is on")
                .build();
            gio::Settings::new("org.gnome.system.location")
                .bind("enabled", &find, "active")
                .build();
            find.bind_property("active", &here, "sensitive")
                .sync_create()
                .build();
            shown.add(&find);

            let search = gtk::SearchEntry::builder()
                .placeholder_text("Search for a city")
                .build();
            let weak = self.downgrade();
            search.connect_search_changed(move |entry| {
                if let Some(this) = weak.upgrade() {
                    this.search(entry.text().trim().to_owned());
                }
            });
            let found = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .margin_top(12)
                .visible(false)
                .build();
            let hint = gtk::Label::builder()
                .wrap(true)
                .xalign(0.0)
                .margin_top(12)
                .css_classes(["dim-label"])
                .visible(false)
                .build();
            let cities = adw::PreferencesGroup::builder()
                .title("Choose a City")
                .build();
            cities.add(&search);
            cities.add(&found);
            cities.add(&hint);

            let source = gtk::Label::builder()
                .use_markup(true)
                .wrap(true)
                .justify(gtk::Justification::Center)
                .css_classes(["dim-label", "caption"])
                .visible(false)
                .build();
            let from = adw::PreferencesGroup::new();
            from.add(&source);

            let _ = self.rows.set(Rows {
                chosen,
                here,
                off,
                search,
                found,
                hint,
                unit,
                source,
            });
            widgets::set_groups(&*self.obj(), &[&shown, &cities, &from]);
        }

        fn load(&self) {
            let Some(rows) = self.rows.get() else { return };
            let config = weather_config::read();
            self.loading.set(true);
            let name = config.city.as_ref().map(|city| {
                if city.region.is_empty() {
                    city.name.clone()
                } else {
                    format!("{}, {}", city.name, city.region)
                }
            });
            rows.chosen.set_use_markup(false);
            rows.chosen
                .set_subtitle(name.as_deref().unwrap_or(match config.follow {
                    true => "Your location",
                    false => "None: the weather is off",
                }));
            let off = config.city.is_none() && !config.follow;
            rows.here.set_visible(config.city.is_some() || off);
            rows.off.set_visible(!off);
            let unit = UNITS.iter().position(|(unit, _)| *unit == config.unit);
            rows.unit.set_selected(unit.unwrap_or(0) as u32);
            self.loading.set(false);
        }

        fn choose(&self, place: Place) {
            if let Err(err) = weather_config::set_place(place) {
                eprintln!("lux-settings: weather: {err}");
            }
            if let Some(rows) = self.rows.get() {
                rows.search.set_text("");
            }
            self.load();
        }

        fn search(&self, text: String) {
            let number = self.searched.get().wrapping_add(1);
            self.searched.set(number);
            if text.is_empty() {
                self.show_found(Ok(Vec::new()), false);
                return;
            }
            let weak = self.downgrade();
            glib::spawn_future_local(async move {
                let found = ask(&text).await;
                if let Some(this) = weak.upgrade()
                    && this.searched.get() == number
                {
                    this.show_found(found, true);
                }
            });
        }

        fn show_found(&self, found: Result<Vec<City>, glib::Error>, asked: bool) {
            let Some(rows) = self.rows.get() else { return };
            while let Some(row) = rows.found.first_child() {
                rows.found.remove(&row);
            }
            let hint = match &found {
                Ok(cities) if cities.is_empty() && asked => Some(
                    "No city by that name. Some towns are missing from the list: \
                     choose a larger one nearby.",
                ),
                Ok(_) => None,
                Err(err) => {
                    eprintln!("lux-settings: weather: {err}");
                    Some("Cities can't be searched: the weather service isn't running.")
                }
            };
            rows.hint.set_label(hint.unwrap_or_default());
            rows.hint.set_visible(hint.is_some());
            let cities = found.unwrap_or_default();
            rows.found.set_visible(!cities.is_empty());
            for city in cities {
                let row = adw::ActionRow::builder()
                    .use_markup(false)
                    .title(city.name.as_str())
                    .subtitle(city.region.as_str())
                    .activatable(true)
                    .build();
                let weak = self.downgrade();
                row.connect_activated(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.choose(Place::City(&city));
                    }
                });
                rows.found.append(&row);
            }
        }

        /// Show who the data is from, for as long as `lux-weather` says it.
        fn follow_source(&self) {
            let appeared = self.downgrade();
            let vanished = self.downgrade();
            let watched = gio::bus_watch_name(
                gio::BusType::Session,
                SERVICE,
                gio::BusNameWatcherFlags::NONE,
                move |bus, _, owner| {
                    let Some(this) = appeared.upgrade() else {
                        return;
                    };
                    let actions = gio::DBusActionGroup::get(&bus, Some(owner), PATH);
                    let weak = this.downgrade();
                    actions.connect_action_added(Some(ACTION), move |actions, name| {
                        if let Some(this) = weak.upgrade() {
                            this.show_source(&source(actions.action_state(name)));
                        }
                    });
                    let weak = this.downgrade();
                    actions.connect_action_state_changed(Some(ACTION), move |_, _, state| {
                        if let Some(this) = weak.upgrade() {
                            this.show_source(&source(Some(state.clone())));
                        }
                    });
                    // Asks for the action; it arrives as a signal.
                    actions.list_actions();
                    this.actions.replace(Some(actions));
                },
                move |_, _| {
                    if let Some(this) = vanished.upgrade() {
                        this.actions.replace(None);
                        this.show_source("");
                    }
                },
            );
            self.watched.replace(Some(watched));
        }

        fn show_source(&self, markup: &str) {
            if let Some(rows) = self.rows.get() {
                rows.source.set_markup(markup);
                rows.source.set_visible(!markup.is_empty());
            }
        }
    }
}

async fn ask(text: &str) -> Result<Vec<City>, glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let answer = bus
        .call_future(
            Some(SERVICE),
            PATH,
            SERVICE,
            "Search",
            Some(&(text,).to_variant()),
            Some(glib::VariantTy::new("(a(ssdd))").expect("a type")),
            gio::DBusCallFlags::NONE,
            10_000,
        )
        .await?;
    let (cities,): (Vec<(String, String, f64, f64)>,) = answer.get().unwrap_or_default();
    Ok(cities
        .into_iter()
        .map(|(name, region, latitude, longitude)| City {
            name,
            region,
            latitude,
            longitude,
        })
        .collect())
}

glib::wrapper! {
    pub struct WeatherPanel(ObjectSubclass<imp::WeatherPanel>)
        @extends CcPanel, adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[cfg(test)]
mod tests {
    use adw::prelude::*;

    use super::source;

    #[test]
    fn reads_who_the_data_is_from() {
        let now: Vec<(i32, String, String)> = Vec::new();
        let days: Vec<(i64, i32, i32, String, String)> = Vec::new();
        let state = (now, days, "Berlin", "<a href='x'>MET</a>").to_variant();
        assert_eq!(source(Some(state)), "<a href='x'>MET</a>");
        assert_eq!(source(Some("other".to_variant())), "");
        assert_eq!(source(None), "");
    }
}
