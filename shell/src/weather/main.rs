//! lux-weather: the weather for the panel and the notification pane, in a process
//! of its own, so that a slow network or a bad answer can't hold them up. It
//! asks nothing until the user has picked a city (`weather_config.rs`), or Kiwi Weather,
//! which may ask for the location, says where the computer is.
//!
//! On D-Bus: the GApplication action `weather`, whose state is what there is to
//! show (`src/weather.rs`), for the settings the search for a city, and for Kiwi Weather
//! (apps/patches/kiwi) the place.

mod cities;
mod days;
mod source;

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use libgweather::Info;
use lux_shell::ini;
use lux_shell::weather::{WEATHER_ACTION, WEATHER_ID, Weather};
use lux_shell::weather_config::{self, City, Config};

use cities::Cities;
use days::Known;

/// In seconds. Stations report once an hour, some twice.
const EVERY: i64 = 30 * 60;
const AFTER_FAILURE: i64 = 5 * 60;

const PATH: &str = "/io/github/lexz451/Lux/Weather";
/// `Search`: name, region, latitude and longitude of the cities that fit. `SetHere`: where
/// the computer is, to about 1 km, or that nobody may know.
const XML: &str = "
<node>
  <interface name='io.github.lexz451.Lux.Weather'>
    <method name='Search'>
      <arg name='text' type='s' direction='in'/>
      <arg name='cities' type='a(ssdd)' direction='out'/>
    </method>
    <method name='SetHere'>
      <arg name='known' type='b' direction='in'/>
      <arg name='latitude' type='d' direction='in'/>
      <arg name='longitude' type='d' direction='in'/>
    </method>
  </interface>
</node>";

struct Service {
    action: gio::SimpleAction,
    network: gio::NetworkMonitor,
    /// With the place where the computer is as its city, if the user chose none.
    config: RefCell<Config>,
    here: RefCell<Option<City>>,
    /// None without a city.
    info: RefCell<Option<Info>>,
    known: RefCell<Known>,
    /// When to ask again, in Unix time, which goes on during sleep.
    next: Cell<i64>,
}

fn main() -> glib::ExitCode {
    // The unit of temperature and the names of cities are the user's.
    // SAFETY: nothing else runs yet, and the string ends with a zero.
    unsafe { libc::setlocale(libc::LC_ALL, c"".as_ptr()) };

    let app = gio::Application::builder()
        .application_id(WEATHER_ID)
        .build();
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-weather: could not register: {err}");
        return glib::ExitCode::FAILURE;
    }
    if app.is_remote() {
        eprintln!("lux-weather: already running on this D-Bus session bus");
        return glib::ExitCode::SUCCESS;
    }
    let Some(bus) = app.dbus_connection() else {
        eprintln!("lux-weather: no D-Bus session bus");
        return glib::ExitCode::FAILURE;
    };

    let state = Weather::default().to_variant();
    let service = Rc::new(Service {
        action: gio::SimpleAction::new_stateful(WEATHER_ACTION, None, &state),
        network: gio::NetworkMonitor::default(),
        config: RefCell::default(),
        here: RefCell::default(),
        info: RefCell::default(),
        known: RefCell::default(),
        next: Cell::new(0),
    });
    app.add_action(&service.action);
    if let Err(err) = answer(&bus, &service) {
        eprintln!("lux-weather: {err}");
        return glib::ExitCode::FAILURE;
    }
    let changed = Rc::clone(&service);
    let _watch = ini::watch(&weather_config::path(), move || changed.configure());
    service.configure();
    let online = Rc::clone(&service);
    service
        .network
        .connect_network_changed(move |_, _| online.tick());
    let ticking = Rc::clone(&service);
    glib::timeout_add_seconds_local(60, move || {
        ticking.tick();
        glib::ControlFlow::Continue
    });

    app.connect_activate(|_| {});
    let _running = app.hold();
    app.run()
}

impl Service {
    fn configure(self: &Rc<Self>) {
        let mut config = weather_config::read();
        if config.city.is_none() && config.follow {
            config.city = self.here.borrow().clone();
        }
        if *self.config.borrow() == config {
            return;
        }
        if let Some(old) = self.info.take() {
            old.abort();
        }
        self.known.take();
        self.next.set(0);
        let info = config.city.as_ref().map(source::new);
        self.config.replace(config);
        if let Some(info) = &info {
            let this = Rc::downgrade(self);
            info.connect_updated(move |info| {
                if let Some(this) = this.upgrade() {
                    this.updated(info);
                }
            });
        }
        self.info.replace(info);
        self.tick();
    }

    fn set_here(self: &Rc<Self>, place: Option<(f64, f64)>) {
        let fits =
            |(latitude, longitude): &(f64, f64)| latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
        let here = place.filter(fits).map(|(latitude, longitude)| City {
            name: source::nearest(latitude, longitude),
            region: String::new(),
            latitude,
            longitude,
        });
        self.here.replace(here);
        self.configure();
    }

    /// Ask if it's time to, and hide what got old.
    fn tick(&self) {
        let now = now();
        let info = self.info.borrow().clone();
        if let Some(info) = info
            && self.network.is_network_available()
            // Or the clock was set back.
            && (now >= self.next.get() || self.next.get() > now + EVERY)
        {
            self.next.set(now + AFTER_FAILURE);
            info.update();
        }
        self.show();
    }

    fn updated(&self, info: &Info) {
        // An answer for the city before.
        if self.info.borrow().as_ref() != Some(info) {
            return;
        }
        let (now, unit) = (now(), self.config.borrow().unit);
        let measured = source::measured(info, unit);
        let forecast = source::forecast(info, unit);
        if !forecast.is_empty() {
            self.next.set(now + EVERY);
        } else {
            eprintln!("lux-weather: no forecast came");
        }
        let mut known = self.known.borrow_mut();
        if measured.is_some() {
            known.measured = measured;
        }
        known.set_forecast(forecast, now);
        drop(known);
        self.show();
    }

    fn show(&self) {
        let mut weather = Weather::default();
        if let Some(info) = &*self.info.borrow() {
            let (now, known) = (now(), self.known.borrow());
            weather.now = known.now(now).into_iter().collect();
            let zone = source::zone(info);
            weather.hours = known.hours(now, &zone);
            weather.days = known.days(now, &zone);
            if !(weather.now.is_empty() && weather.days.is_empty()) {
                let config = self.config.borrow();
                weather.city = config
                    .city
                    .as_ref()
                    .map_or_else(String::new, |c| c.name.clone());
                weather.source = source::attribution(info).unwrap_or_default();
            }
        }
        let state = weather.to_variant();
        if self.action.state().as_ref() != Some(&state) {
            self.action.set_state(&state);
        }
    }
}

fn answer(bus: &gio::DBusConnection, service: &Rc<Service>) -> Result<(), glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(WEATHER_ID).expect("interface in XML");
    // Read at the first search.
    let cities = OnceCell::new();
    let service = Rc::clone(service);
    bus.register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, arguments, invocation| {
            if method == "SetHere" {
                let (known, latitude, longitude): (bool, f64, f64) =
                    arguments.get().unwrap_or_default();
                service.set_here(known.then_some((latitude, longitude)));
                invocation.return_value(None);
                return;
            }
            let (text,): (String,) = arguments.get().unwrap_or_default();
            let found = cities.get_or_init(Cities::load).search(&text);
            let found: Vec<_> = found
                .into_iter()
                .map(|city| (&*city.name, &*city.region, city.latitude, city.longitude))
                .collect();
            invocation.return_value(Some(&(found,).to_variant()));
        })
        .build()?;
    Ok(())
}

/// Unix time.
fn now() -> i64 {
    glib::real_time() / 1_000_000
}

#[cfg(test)]
mod tests {
    #[test]
    fn path_is_the_apps() {
        let path = format!("/{}", super::WEATHER_ID.replace('.', "/"));
        assert_eq!(super::PATH, path);
        assert!(super::XML.contains(super::WEATHER_ID));
    }
}
