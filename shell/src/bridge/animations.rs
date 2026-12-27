//! Wayfire's animations, off with GNOME's `enable-animations`, which GTK apps
//! follow by themselves.

use std::io;

use gtk::gio;
use gtk::prelude::*;
use lux_shell::wayfire;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "enable-animations";

/// How long each takes: windows and overlays, minimizing, and the plugins' own.
const DURATIONS: &[&str] = &[
    "animate/duration",
    "animate/fade_duration",
    "animate/squeezimize_duration",
    "expo/duration",
    "grid/duration",
    "lux-unlock/duration",
    "scale/duration",
    "switcher/speed",
    "vswitch/duration",
];

/// What to put back: Lux's own durations, or Wayfire's where it has none.
/// Not what Wayfire had before, which is 0 if lux-bridge restarted meanwhile.
const CONFIG: &str = include_str!("../../../session/wayfire.ini");

/// Runs until the process ends.
pub async fn run() {
    let settings = gio::Settings::new(SCHEMA);
    if !settings.boolean(KEY) {
        apply(&settings);
    }
    settings.connect_changed(Some(KEY), |settings, _| apply(settings));
    std::future::pending::<()>().await;
}

fn apply(settings: &gio::Settings) {
    if let Err(err) = set(settings.boolean(KEY)) {
        eprintln!("lux-bridge: animations: {err}");
    }
}

fn set(on: bool) -> io::Result<()> {
    let mut values = Vec::new();
    for name in DURATIONS {
        // A plugin that isn't there doesn't keep the others from following.
        let (value, default) = match wayfire::option(name) {
            Ok(option) => option,
            Err(err) => {
                eprintln!("lux-bridge: animations: {name}: {err}");
                continue;
            }
        };
        let from = match on {
            true => configured(name).unwrap_or(&default),
            false => "0ms",
        };
        values.push((*name, with_length(&value, from)));
    }
    let values: Vec<_> = values
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    wayfire::set_options(&values)
}

/// An option's value in session/wayfire.ini.
fn configured(option: &str) -> Option<&'static str> {
    let (section, key) = option.split_once('/')?;
    CONFIG
        .lines()
        .skip_while(|line| {
            line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) != Some(section)
        })
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim())
}

/// `value` ("200ms circle") with the length of `from`. The curve stays: Wayfire
/// 0.11 takes a cubic-bezier for equal to any other curve and drops the change.
fn with_length(value: &str, from: &str) -> String {
    let length = from.split(' ').next().unwrap_or(from);
    match value.split_once(' ') {
        Some((_, curve)) => format!("{length} {curve}"),
        None => length.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_lux_durations_back() {
        let fade = configured("animate/fade_duration").unwrap();
        assert!(fade.contains("ms cubic-bezier"), "{fade}");
        assert!(configured("animate/duration").is_some());
        // Wayfire's own.
        assert_eq!(configured("animate/squeezimize_duration"), None);

        let off = with_length("120ms cubic-bezier 0.25 0.46 0.45 0.94", "0ms");
        assert_eq!(off, "0ms cubic-bezier 0.25 0.46 0.45 0.94");
        assert_eq!(with_length("0ms circle", "300ms linear"), "300ms circle");
    }
}
