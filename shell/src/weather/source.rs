//! Asks the weather services, through libgweather: the nearest airport for the
//! weather now, and for the forecast the US weather service there and MET
//! Norway elsewhere. libgweather keeps their answers for as long as they say.

use gtk::glib;
use gtk::glib::translate::{ToGlibPtr, from_glib_none};
use libgweather::{Info, Location, LocationLevel, Provider, Sky, TemperatureUnit};
use lux_shell::weather::WEATHER_ID;
use lux_shell::weather_config::{City, Unit};

use crate::days::Sample;

/// Sent to the services with each request, together with `WEATHER_ID`: they want to
/// know whom to write to when a program asks too much.
const CONTACT: &str = "https://github.com/lexz451/lux";
/// As far from the city of the list as rounding puts it, in km.
const SAME: f64 = 1.0;

/// Asks nothing yet.
pub fn new(city: &City) -> Info {
    let place = place(city);
    // libgweather asks only the first one that covers the place, and takes the US
    // service for one that covers the world.
    let forecast = match place.country().as_deref() {
        Some("US") => Provider::NWS,
        _ => Provider::MET_NO,
    };
    let info = Info::new(Some(&place));
    info.set_application_id(WEATHER_ID);
    info.set_contact_info(CONTACT);
    info.set_enabled_providers(Provider::METAR | forecast);
    info
}

/// The city in libgweather's list, which knows the weather stations near it, or
/// else just the place.
fn place(city: &City) -> Location {
    let (latitude, longitude) = (rounded(city.latitude), rounded(city.longitude));
    let detached = Location::new_detached(&city.name, None, latitude, longitude);
    let Some(world) = Location::world() else {
        return detached;
    };
    let nearest = world.find_nearest_city(city.latitude, city.longitude);
    if nearest.level() == LocationLevel::City && nearest.distance(&detached) < SAME {
        nearest
    } else {
        detached
    }
}

/// The city this is in or near.
pub fn nearest(latitude: f64, longitude: f64) -> String {
    let city = Location::world().map(|world| world.find_nearest_city(latitude, longitude));
    let name = city.and_then(|city| city.city_name().or_else(|| city.name()));
    name.map_or_else(|| "Here".into(), String::from)
}

/// To four decimals, about 10 m: MET Norway wants no more.
fn rounded(degrees: f64) -> f64 {
    (degrees * 10_000.0).round() / 10_000.0
}

/// The clock of the place.
pub fn zone(info: &Info) -> glib::TimeZone {
    let zone = info.location().timezone();
    zone.unwrap_or_else(glib::TimeZone::local)
}

pub fn measured(info: &Info, unit: Unit) -> Option<Sample> {
    if info.is_valid() {
        sample(info, unit)
    } else {
        None
    }
}

pub fn forecast(info: &Info, unit: Unit) -> Vec<Sample> {
    let list = info.forecast_list();
    list.iter().filter_map(|info| sample(info, unit)).collect()
}

fn sample(info: &Info, unit: Unit) -> Option<Sample> {
    let unit = match unit {
        Unit::Automatic => TemperatureUnit::Default,
        Unit::Celsius => TemperatureUnit::Centigrade,
        Unit::Fahrenheit => TemperatureUnit::Fahrenheit,
    };
    let temperature = info.value_temp(unit).filter(|value| value.is_finite())?;
    let feels_like = info.value_apparent(unit).filter(|value| value.is_finite());
    let known = |text: glib::GString| (text != "-").then(|| text.to_string());
    let sky = || match info.value_sky() {
        Some(Sky::Invalid) | None => None,
        Some(_) => known(info.sky()),
    };
    Some(Sample {
        time: info.value_update()?,
        temperature,
        feels_like: feels_like.unwrap_or(temperature),
        icon: icon(info).unwrap_or_default(),
        words: known(info.conditions()).or_else(sky).unwrap_or_default(),
    })
}

/// Who the forecast is from, as the service wants to be named.
pub fn attribution(info: &Info) -> Option<String> {
    // SAFETY: the string is libgweather's own or null, and copied. The crate's
    // function takes it for never null, and aborts.
    unsafe {
        from_glib_none(libgweather::ffi::gweather_info_get_attribution(
            info.to_glib_none().0,
        ))
    }
}

fn icon(info: &Info) -> Option<String> {
    // SAFETY: as above.
    unsafe {
        from_glib_none(libgweather::ffi::gweather_info_get_symbolic_icon_name(
            info.to_glib_none().0,
        ))
    }
}
