//! The user's keyboard layouts and which of them is active, in the settings
//! GNOME keeps them in (`org.gnome.desktop.input-sources`): `sources` is the
//! list, and the first of `mru-sources` (most recently used) is the active
//! one. `lux-bridge` hands the active one to Wayfire; the panel shows it. The
//! login screen, which has no user's settings, takes the system's layouts.

use gtk::prelude::*;
use gtk::{gio, glib};

/// XKB's list of layouts and variants, with their names.
const NAMES: &str = "/usr/share/X11/xkb/rules/evdev.lst";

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

/// "ES", or "US₂" for the second of several with the same layout.
pub fn short(sources: &[Source], index: usize) -> String {
    let name = parts(&sources[index]).0;
    let same = |sources: &[Source]| {
        let layouts = sources.iter().map(|source| parts(source).0);
        layouts.filter(|layout| *layout == name).count()
    };
    let mut text = name.to_uppercase();
    if same(sources) > 1 {
        let number = same(&sources[..=index]) as u32;
        text.extend(char::from_u32('₀' as u32 + number.min(9)));
    }
    text
}

/// The layout's name, "Spanish".
pub fn full(source: &Source) -> String {
    full_in(&std::fs::read_to_string(NAMES).unwrap_or_default(), source)
}

/// The layout's name in `names`: "  es   Spanish", or for a variant
/// "  nodeadkeys   es: Spanish (no dead keys)".
fn full_in(names: &str, source: &Source) -> String {
    let (layout, variant) = parts(source);
    let (section, key, prefix) = match variant {
        "" => ("! layout", layout, String::new()),
        variant => ("! variant", variant, format!("{layout}: ")),
    };
    names
        .lines()
        .skip_while(|line| *line != section)
        .skip(1)
        .take_while(|line| !line.starts_with('!'))
        .filter_map(|line| line.trim().split_once(' '))
        .filter(|(name, _)| *name == key)
        .find_map(|(_, text)| text.trim().strip_prefix(&prefix))
        .unwrap_or(&source.1)
        .to_owned()
}

/// Wayfire gets the active layout alone, not the whole list: it goes back to
/// the first one whenever any option changes, and each keyboard would have an
/// active one of its own. US follows it, as in GNOME: apps look there for
/// their Ctrl+C when the active layout has no Latin letters.
pub fn xkb(active: Option<&Source>) -> (String, String) {
    match active.map(parts) {
        None | Some(("us", "")) => ("us".into(), String::new()),
        Some((layout, variant)) => (format!("{layout},us"), format!("{variant},")),
    }
}

/// XKB's own keys to change the layout (`grp:`) would switch to that US one,
/// and the panel wouldn't know.
pub fn without_switching<'a>(options: impl Iterator<Item = &'a str>) -> String {
    let kept: Vec<_> = options.filter(|name| !name.starts_with("grp:")).collect();
    kept.join(",")
}

/// The system's layouts and XKB options (`localectl`).
pub async fn system() -> Result<(Vec<Source>, Vec<String>), glib::Error> {
    const NAME: &str = "org.freedesktop.locale1";
    let reply = gio::bus_get_future(gio::BusType::System)
        .await?
        .call_future(
            Some(NAME),
            "/org/freedesktop/locale1",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(NAME,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await?;
    let properties = glib::VariantDict::new(Some(&reply.child_value(0)));
    let get = |name: &str| {
        let value = properties.lookup::<String>(name);
        value.ok().flatten().unwrap_or_default()
    };
    let options = get("X11Options");
    Ok((
        system_sources(&get("X11Layout"), &get("X11Variant")),
        options
            .split(',')
            .filter(|option| !option.is_empty())
            .map(str::to_owned)
            .collect(),
    ))
}

/// "us,es" and ",nodeadkeys" as sources.
fn system_sources(layouts: &str, variants: &str) -> Vec<Source> {
    let mut variants = variants.split(',');
    let mut sources = Vec::new();
    for layout in layouts.split(',').map(str::trim) {
        let variant = variants.next().unwrap_or_default().trim();
        if layout.is_empty() {
            continue;
        }
        let name = match variant {
            "" => layout.to_owned(),
            variant => format!("{layout}+{variant}"),
        };
        sources.push(("xkb".to_owned(), name));
    }
    if sources.is_empty() {
        sources.push(("xkb".to_owned(), "us".to_owned()));
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(names: &[&str]) -> Vec<Source> {
        let source = |name: &&str| ("xkb".to_owned(), (*name).to_owned());
        names.iter().map(source).collect()
    }

    #[test]
    fn the_most_recent_one_in_the_list_is_active() {
        let sources = named(&["us", "es", "de"]);
        assert_eq!(find_active(&sources, &[]), 0);
        assert_eq!(find_active(&sources, &named(&["es", "us"])), 1);
        // "fr" was removed since.
        assert_eq!(find_active(&sources, &named(&["fr", "de", "us"])), 2);
        assert_eq!(find_active(&[], &named(&["es"])), 0);
    }

    #[test]
    fn switching_keeps_the_rest_in_order() {
        let recent = most_recent_first(&named(&["de"])[0], named(&["us", "de", "es"]));
        assert_eq!(recent, named(&["de", "us", "es"]));
    }

    #[test]
    fn splits_the_variant_off() {
        assert_eq!(parts(&named(&["es+nodeadkeys"])[0]), ("es", "nodeadkeys"));
        assert_eq!(parts(&named(&["us"])[0]), ("us", ""));
    }

    const LIST: &str = "! model\n  es   Not this\n\n! layout\n  us              English (US)\n  es              Spanish\n\n! variant\n  nodeadkeys      de: German (no dead keys)\n  nodeadkeys      es: Spanish (no dead keys)\n\n! option\n";

    fn source(name: &str) -> Source {
        ("xkb".to_owned(), name.to_owned())
    }

    #[test]
    fn numbers_the_same_layout() {
        let sources = [source("us"), source("es"), source("us+dvorak")];
        assert_eq!(short(&sources, 0), "US₁");
        assert_eq!(short(&sources, 1), "ES");
        assert_eq!(short(&sources, 2), "US₂");
    }

    #[test]
    fn finds_full_names() {
        assert_eq!(full_in(LIST, &source("es")), "Spanish");
        assert_eq!(
            full_in(LIST, &source("es+nodeadkeys")),
            "Spanish (no dead keys)"
        );
        assert_eq!(full_in(LIST, &source("xx")), "xx");
    }

    #[test]
    fn us_follows_the_active_layout() {
        let pair = |layout: &str, variant: &str| (layout.to_owned(), variant.to_owned());
        assert_eq!(xkb(None), pair("us", ""));
        assert_eq!(xkb(Some(&source("us"))), pair("us", ""));
        assert_eq!(xkb(Some(&source("us+dvorak"))), pair("us,us", "dvorak,"));
        assert_eq!(xkb(Some(&source("ru"))), pair("ru,us", ","));
    }

    #[test]
    fn leaves_out_xkb_keys_that_switch() {
        let options = ["compose:ralt", "grp:alt_shift_toggle", "lv3:menu_switch"];
        assert_eq!(
            without_switching(options.into_iter()),
            "compose:ralt,lv3:menu_switch"
        );
    }

    #[test]
    fn reads_the_systems_layouts() {
        assert_eq!(
            system_sources("us,es", ",nodeadkeys"),
            [source("us"), source("es+nodeadkeys")]
        );
        assert_eq!(system_sources("de", ""), [source("de")]);
        assert_eq!(system_sources("", ""), [source("us")]);
    }
}
