//! Where the weather is for, `~/.config/lux/weather.ini`, which Lux's settings write
//! (`settings/pages` builds this same file) and lux-weather follows. Without a
//! city there is no weather, and nothing is asked of any service.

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

/// What temperatures are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Unit {
    /// The one of the country the user's formats are from.
    #[default]
    Automatic,
    Celsius,
    Fahrenheit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub city: Option<City>,
    pub unit: Unit,
}

pub fn path() -> PathBuf {
    ini::path("weather.ini")
}

pub fn read() -> Config {
    std::fs::read_to_string(path()).map_or_else(|_| Config::default(), |text| parse(&text))
}

/// None turns the weather off.
pub fn set_city(city: Option<&City>) -> Result<(), String> {
    write_city(&path(), city)
}

pub fn set_unit(unit: Unit) -> Result<(), String> {
    let unit = match unit {
        Unit::Automatic => "automatic",
        Unit::Celsius => "celsius",
        Unit::Fahrenheit => "fahrenheit",
    };
    ini::edit(&path(), |file| file.set_string(GROUP, "unit", unit))
}

fn write_city(path: &Path, city: Option<&City>) -> Result<(), String> {
    ini::edit(path, |file| match city {
        Some(city) => {
            file.set_string(GROUP, "city", &city.name);
            file.set_string(GROUP, "region", &city.region);
            file.set_double(GROUP, "latitude", city.latitude);
            file.set_double(GROUP, "longitude", city.longitude);
        }
        None => {
            for key in ["city", "region", "latitude", "longitude"] {
                // It may not be there.
                let _ = file.remove_key(GROUP, key);
            }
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
    fn is_off_without_a_whole_city() {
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
        write_city(&path, Some(&city)).unwrap();
        assert_eq!(read().city, Some(city));
        write_city(&path, None).unwrap();
        assert_eq!(read().city, None);
        assert_eq!(read().unit, Unit::Celsius);
        std::fs::remove_file(&path).unwrap();
    }
}
