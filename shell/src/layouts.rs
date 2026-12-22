//! The user's keyboard layouts and which of them is active, in the settings
//! GNOME keeps them in (`org.gnome.desktop.input-sources`): `sources` is the
//! list, and the first of `mru-sources` (most recently used) is the active
//! one. `lux-bridge` hands the active one to Wayfire; the panel shows it.

use gtk::gio;
use gtk::prelude::*;

pub const SCHEMA: &str = "org.gnome.desktop.input-sources";

/// A type, "xkb" for a layout, and its name: "es" or, with a variant,
/// "es+nodeadkeys".
pub type Source = (String, String);

fn read(settings: &gio::Settings, key: &str) -> Vec<Source> {
    settings.value(key).get().unwrap_or_default()
}

/// The layouts. Not the input methods (IBus), which don't run on Lux.
pub fn all(settings: &gio::Settings) -> Vec<Source> {
    let mut sources = read(settings, "sources");
    sources.retain(|(kind, _)| kind == "xkb");
    sources
}

/// Where in `all` the active layout is.
pub fn active(settings: &gio::Settings) -> usize {
    find_active(&all(settings), &read(settings, "mru-sources"))
}

/// Make the next layout in the list the active one.
pub fn switch(settings: &gio::Settings) {
    let sources = all(settings);
    if sources.len() < 2 {
        return;
    }
    let recent = read(settings, "mru-sources");
    let next = (find_active(&sources, &recent) + 1) % sources.len();
    let recent = most_recent_first(&sources[next], recent);
    if let Err(err) = settings.set_value("mru-sources", &recent.to_variant()) {
        eprintln!("lux: keyboard layout: {err}");
    }
    // `lux-bridge switch-layout` ends right after this.
    gio::Settings::sync();
}

fn find_active(sources: &[Source], recent: &[Source]) -> usize {
    recent
        .iter()
        .find_map(|used| sources.iter().position(|source| source == used))
        .unwrap_or(0)
}

fn most_recent_first(source: &Source, mut recent: Vec<Source>) -> Vec<Source> {
    recent.retain(|used| used != source);
    recent.insert(0, source.clone());
    recent
}

/// A layout's name in two parts: "es+nodeadkeys" is ("es", "nodeadkeys").
pub fn parts(source: &Source) -> (&str, &str) {
    source.1.split_once('+').unwrap_or((&source.1, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xkb(names: &[&str]) -> Vec<Source> {
        let source = |name: &&str| ("xkb".to_owned(), (*name).to_owned());
        names.iter().map(source).collect()
    }

    #[test]
    fn the_most_recent_one_in_the_list_is_active() {
        let sources = xkb(&["us", "es", "de"]);
        assert_eq!(find_active(&sources, &[]), 0);
        assert_eq!(find_active(&sources, &xkb(&["es", "us"])), 1);
        // "fr" was removed since.
        assert_eq!(find_active(&sources, &xkb(&["fr", "de", "us"])), 2);
        assert_eq!(find_active(&[], &xkb(&["es"])), 0);
    }

    #[test]
    fn switching_keeps_the_rest_in_order() {
        let recent = most_recent_first(&xkb(&["de"])[0], xkb(&["us", "de", "es"]));
        assert_eq!(recent, xkb(&["de", "us", "es"]));
    }

    #[test]
    fn splits_the_variant_off() {
        assert_eq!(parts(&xkb(&["es+nodeadkeys"])[0]), ("es", "nodeadkeys"));
        assert_eq!(parts(&xkb(&["us"])[0]), ("us", ""));
    }
}
