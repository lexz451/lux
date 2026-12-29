//! From the services' values, one for each hour or so, to what is shown.

use gtk::glib;
use lux_shell::weather::{Day, Hour, Now};

/// Never show anything older, in seconds.
pub const OLD: i64 = 3 * 3600;
/// The columns under the calendar.
const DAYS: i32 = 5;
/// The columns in the panel's pane, beside the one for now.
const HOURS: usize = 6;

/// The weather at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// Unix time.
    pub time: i64,
    pub temperature: f64,
    pub feels_like: f64,
    pub icon: String,
    pub words: String,
}

/// What the services said last.
#[derive(Default)]
pub struct Known {
    /// Measured at a weather station.
    pub measured: Option<Sample>,
    /// By time.
    forecast: Vec<Sample>,
    /// When the forecast came.
    fetched: i64,
}

impl Known {
    pub fn set_forecast(&mut self, mut forecast: Vec<Sample>, now: i64) {
        forecast.sort_by_key(|sample| sample.time);
        let Some(first) = forecast.first().map(|sample| sample.time) else {
            return;
        };
        // A forecast starts now: today's high may be over. Keep what earlier ones
        // said for the hours since.
        let mut all = std::mem::take(&mut self.forecast);
        all.retain(|sample| sample.time < first && sample.time > now - 24 * 3600);
        all.append(&mut forecast);
        self.forecast = all;
        self.fetched = now;
    }

    pub fn now(&self, now: i64) -> Option<Now> {
        let measured = self.measured.as_ref();
        let sample = measured
            .filter(|sample| is_fresh(sample.time, now))
            .or_else(|| self.expected(now))?;
        Some(Now {
            temperature: whole(sample.temperature),
            feels_like: whole(sample.feels_like),
            icon: sample.icon.clone(),
            words: sample.words.clone(),
        })
    }

    /// The next ones, by the clock of the place.
    pub fn hours(&self, now: i64, zone: &glib::TimeZone) -> Vec<Hour> {
        if !is_fresh(self.fetched, now) {
            return Vec::new();
        }
        let coming = self.forecast.iter().filter(|sample| sample.time > now);
        let hour = |sample: &Sample| {
            let time = glib::DateTime::from_unix_utc(sample.time).ok()?;
            Some(Hour {
                hour: time.to_timezone(zone).ok()?.hour(),
                temperature: whole(sample.temperature),
                icon: sample.icon.clone(),
                words: sample.words.clone(),
            })
        };
        coming.filter_map(hour).take(HOURS).collect()
    }

    /// The forecast for this hour, where no station is near.
    fn expected(&self, now: i64) -> Option<&Sample> {
        if !is_fresh(self.fetched, now) {
            return None;
        }
        let nearest = self.forecast.iter();
        let nearest = nearest.min_by_key(|sample| (sample.time - now).abs())?;
        ((nearest.time - now).abs() < OLD).then_some(nearest)
    }

    /// From today on, by the clock of the place.
    pub fn days(&self, now: i64, zone: &glib::TimeZone) -> Vec<Day> {
        if !is_fresh(self.fetched, now) {
            return Vec::new();
        }
        let local = |time: i64| {
            let time = glib::DateTime::from_unix_utc(time).ok()?;
            time.to_timezone(zone).ok()
        };
        let date = |time: &glib::DateTime| {
            let (year, month, day) = time.ymd();
            glib::DateTime::from_utc(year, month, day, 0, 0, 0.0).ok()
        };
        let Some(today) = local(now).and_then(|now| date(&now)) else {
            return Vec::new();
        };
        let samples = self.forecast.iter().filter_map(|sample| {
            let time = local(sample.time)?;
            Some((date(&time)?, time.hour(), sample))
        });
        let samples: Vec<_> = samples.collect();
        let day = |after: i32| {
            let day = today.add_days(after).ok()?;
            let of_day: Vec<_> = samples.iter().filter(|(date, ..)| *date == day).collect();
            let temperatures = || of_day.iter().map(|(.., sample)| sample.temperature);
            let high = temperatures().reduce(f64::max)?;
            let low = temperatures().reduce(f64::min)?;
            // How it will be, by daylight if there is any left.
            let coming = of_day
                .iter()
                .filter(|(.., sample)| sample.time > now - 3600);
            let coming: Vec<_> = coming.collect();
            let light = coming.iter().filter(|(_, hour, _)| (8..20).contains(hour));
            let light: Vec<&Sample> = light.map(|(.., sample)| *sample).collect();
            let rest = coming.iter().map(|(.., sample)| *sample).collect();
            let sample = typical(if light.is_empty() { rest } else { light })?;
            Some(Day {
                date: day.to_unix(),
                high: whole(high),
                low: whole(low),
                icon: sample.icon.replace("-night", ""),
                words: sample.words.clone(),
            })
        };
        (0..DAYS).map_while(day).collect()
    }
}

fn is_fresh(time: i64, now: i64) -> bool {
    now - time < OLD
}

fn whole(temperature: f64) -> i32 {
    temperature.round() as i32
}

/// The worst weather that lasts for a third of the time, or else the most common.
fn typical(samples: Vec<&Sample>) -> Option<&Sample> {
    const WORST_FIRST: [&str; 5] = ["storm", "snow", "showers", "fog", "overcast"];
    let of = |kind: &str| samples.iter().filter(|s| s.icon.contains(kind)).count();
    let worst = WORST_FIRST
        .iter()
        .find(|kind| of(kind) > 0 && 3 * of(kind) >= samples.len());
    let same = |sample: &Sample| samples.iter().filter(|s| s.icon == sample.icon).count();
    let mut samples_of = samples
        .iter()
        .filter(|sample| worst.is_none_or(|kind| sample.icon.contains(kind)));
    let first = samples_of.next()?;
    // The first of the most common ones.
    Some(samples_of.fold(
        first,
        |best, next| {
            if same(next) > same(best) { next } else { best }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    /// A Saturday, 10:00 UTC.
    fn morning() -> i64 {
        let time = glib::DateTime::from_utc(2026, 12, 26, 10, 0, 0.0);
        time.unwrap().to_unix()
    }

    fn sample(time: i64, temperature: f64, icon: &str) -> Sample {
        Sample {
            time,
            temperature,
            feels_like: temperature - 2.0,
            icon: format!("weather-{icon}-symbolic"),
            words: icon.into(),
        }
    }

    fn hours(from: i64, count: i64, icon: &str) -> Vec<Sample> {
        let hour = |at| sample(from + at * HOUR, at as f64, icon);
        (0..count).map(hour).collect()
    }

    #[test]
    fn hides_what_is_old() {
        let now = morning();
        let mut known = Known::default();
        assert!(known.now(now).is_none() && known.days(now, &glib::TimeZone::utc()).is_empty());

        known.set_forecast(hours(now, 72, "clear"), now);
        known.measured = Some(sample(now - HOUR, -11.6, "snow"));
        assert_eq!(known.now(now).unwrap().temperature, -12);
        // The station is silent: the forecast for that hour.
        let later = now + 2 * HOUR + 60;
        assert_eq!(known.now(later).unwrap().temperature, 2);
        // Offline: that's old too, though the forecast goes on for days.
        let old = now + OLD;
        assert!(known.now(old).is_none());
        assert!(known.days(old, &glib::TimeZone::utc()).is_empty());
        // Nothing came: what was known stays.
        known.set_forecast(Vec::new(), old);
        assert!(known.now(now).is_some());
    }

    #[test]
    fn the_next_hours() {
        let now = morning();
        let mut known = Known::default();
        let utc = glib::TimeZone::utc();
        assert!(known.hours(now, &utc).is_empty());
        known.set_forecast(hours(now - HOUR, 72, "clear"), now);
        assert_eq!(known.now(now).unwrap().feels_like, -1);
        // Half an hour on: from the next full hour.
        let next = known.hours(now + HOUR / 2, &utc);
        let shown: Vec<_> = next.iter().map(|h| (h.hour, h.temperature)).collect();
        assert_eq!(
            shown,
            [(11, 2), (12, 3), (13, 4), (14, 5), (15, 6), (16, 7)]
        );
        // By the clock there, past midnight.
        let zone = glib::TimeZone::from_offset(10 * 3600);
        let next = known.hours(now, &zone);
        let shown: Vec<_> = next.iter().map(|h| h.hour).collect();
        assert_eq!(shown, [21, 22, 23, 0, 1, 2]);
        // Offline.
        assert!(known.hours(now + OLD, &utc).is_empty());
    }

    #[test]
    fn makes_days_of_hours() {
        let now = morning();
        let mut known = Known::default();
        known.set_forecast(hours(now, 200, "clear-night"), now);
        let days = known.days(now, &glib::TimeZone::utc());
        assert_eq!(days.len(), 5);
        // Until 23:00, then from midnight on.
        assert_eq!((days[0].low, days[0].high), (0, 13));
        assert_eq!((days[1].low, days[1].high), (14, 37));
        assert_eq!(days[0].date % 86400, 0);
        assert_eq!(days[1].date - days[0].date, 86400);
        assert_eq!(days[0].icon, "weather-clear-symbolic");

        // It's Sunday there already.
        let east = glib::TimeZone::from_offset(14 * 3600);
        let there = known.days(now, &east);
        assert_eq!(there[0].date, days[1].date);

        // A short forecast has fewer days, and none after a gap.
        known.set_forecast(hours(now + HOUR, 20, "clear"), now + HOUR);
        assert_eq!(known.days(now + HOUR, &glib::TimeZone::utc()).len(), 2);
    }

    #[test]
    fn remembers_what_today_was() {
        let (now, utc) = (morning(), glib::TimeZone::utc());
        let mut known = Known::default();
        known.set_forecast(vec![sample(now, 20.0, "showers")], now);
        let evening = now + 11 * HOUR;
        known.set_forecast(hours(evening, 3, "clear"), evening);
        let today = &known.days(evening, &utc)[0];
        assert_eq!((today.low, today.high), (0, 20));
        // The rain is over.
        assert_eq!(today.words, "clear");
    }

    #[test]
    fn rain_for_a_third_of_the_day_is_a_rainy_day() {
        let day = |icons: &[&str]| {
            let samples: Vec<Sample> = icons.iter().map(|icon| sample(0, 0.0, icon)).collect();
            typical(samples.iter().collect()).map(|sample| sample.words.clone())
        };
        assert_eq!(day(&["clear", "showers", "clear"]).unwrap(), "showers");
        let sunny = ["clear", "clear", "showers", "clear", "few-clouds"];
        assert_eq!(day(&sunny).unwrap(), "clear");
        assert_eq!(day(&["fog", "snow", "clear"]).unwrap(), "snow");
        assert_eq!(day(&[]), None);
    }
}
