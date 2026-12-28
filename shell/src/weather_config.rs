//! Where the weather is for, `~/.config/lux/weather.ini`, which Lux's settings write
//! (`settings/pages` builds this same file) and lux-weather follows. Without a
//! city it's for where the computer is, when Kiwi Weather may know that. Turned off
//! (`location=false`), nothing is asked of any service.

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::ini;

const GROUP: &str = "weather";

#[derive(Clone, Debug, PartialEq)]
pub struct City {
    pub name: String,
    /// What tells it from others of its name: the country, or a state too.
    pub region: String,
    /// In degrees.
    pub latitude: f64,
    pub longitude: f64,
}

/// What the weather is for.
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    /// Where the computer is.
    Here,
    City(&'a City),
    /// No weather.
    Off,
}

/// What temperatures are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Unit {
    /// The one of the country the user's formats are from.
    #[default]
    Automatic,
    Celsius,
    Fahrenheit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub city: Option<City>,
    /// Without a city: the weather of where the computer is.
    pub follow: bool,
    pub unit: Unit,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            city: None,
            follow: true,
            unit: Unit::default(),
        }
    }
}

pub fn path() -> PathBuf {
    ini::path("weather.ini")
}

pub fn read() -> Config {
    std::fs::read_to_string(path()).map_or_else(|_| Config::default(), |text| parse(&text))
}

pub fn set_place(place: Place) -> Result<(), String> {
    write_place(&path(), place)
}

pub fn set_unit(unit: Unit) -> Result<(), String> {
    let unit = match unit {
        Unit::Automatic => "automatic",
        Unit::Celsius => "celsius",
        Unit::Fahrenheit => "fahrenheit",
    };
    ini::edit(&path(), |file| file.set_string(GROUP, "unit", unit))
}

fn write_place(path: &Path, place: Place) -> Result<(), String> {
    ini::edit(path, |file| match place {
        Place::City(city) => {
            file.set_string(GROUP, "city", &city.name);
            file.set_string(GROUP, "region", &city.region);
            file.set_double(GROUP, "latitude", city.latitude);
            file.set_double(GROUP, "longitude", city.longitude);
        }
        Place::Here | Place::Off => {
            for key in ["city", "region", "latitude", "longitude"] {
                // It may not be there.
                let _ = file.remove_key(GROUP, key);
            }
            file.set_boolean(GROUP, "location", matches!(place, Place::Here));
        }
    })
}

fn parse(text: &str) -> Config {
    let file = glib::KeyFile::new();
    if file.load_from_data(text, glib::KeyFileFlags::NONE).is_err() {
        return Config::default();
    }
    let string = |key| file.string(GROUP, key).map(String::from);
    let degrees = |key, most: f64| {
        let value = file.double(GROUP, key).ok()?;
        (value.abs() <= most).then_some(value)
    };
    let city = || {
        Some(City {
            name: string("city").ok().filter(|name| !name.is_empty())?,
            region: string("region").unwrap_or_default(),
            latitude: degrees("latitude", 90.0)?,
            longitude: degrees("longitude", 180.0)?,
        })
    };
    Config {
        city: city(),
        follow: file.boolean(GROUP, "location").unwrap_or(true),
        unit: match string("unit").as_deref() {
            Ok("celsius") => Unit::Celsius,
            Ok("fahrenheit") => Unit::Fahrenheit,
            _ => Unit::Automatic,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_a_whole_city() {
        let place = "[weather]\ncity=Berlin\nlatitude=52.5\nlongitude=13.4\n";
        assert!(parse(place).city.is_some());
        assert_eq!(parse(""), Config::default());
        assert_eq!(parse("[weather]\ncity=Berlin\nlatitude=52.5\n").city, None);
        assert_eq!(parse(&place.replace("52.5", "152.5")).city, None);
        assert_eq!(parse(&place.replace("52.5", "nan")).city, None);
        assert_eq!(parse(&place.replace("Berlin", "")).city, None);
        assert_eq!(parse("[weather]\nunit=fahrenheit\n").unit, Unit::Fahrenheit);
        assert_eq!(parse("[weather]\nunit=kelvin\n").unit, Unit::Automatic);
    }

    #[test]
    fn turning_it_off_keeps_the_unit() {
        let name = format!("lux-weather-{}.ini", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, "[weather]\nunit=celsius\n").unwrap();
        let city = City {
            name: "São Paulo".into(),
            region: "Brazil".into(),
            latitude: -23.5333,
            longitude: -46.6167,
        };
        let read = || parse(&std::fs::read_to_string(&path).unwrap());
        write_place(&path, Place::City(&city)).unwrap();
        assert_eq!(read().city, Some(city));
        write_place(&path, Place::Off).unwrap();
        assert_eq!((read().city, read().follow), (None, false));
        assert_eq!(read().unit, Unit::Celsius);
        write_place(&path, Place::Here).unwrap();
        assert_eq!((read().city, read().follow), (None, true));
        std::fs::remove_file(&path).unwrap();
    }
}
