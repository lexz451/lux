//! The user's keyboard layouts and input methods, and which of them is active, in
//! the settings GNOME keeps them in (`org.gnome.desktop.input-sources`): `sources`
//! is the list, and the first of `mru-sources` (most recently used) is the active
//! one. `lux-bridge` hands it to Wayfire, or to IBus (bridge/input_method.rs); the
//! panel shows it. The login screen, which has no user's settings, takes the
//! system's layouts.

use gtk::prelude::*;
use gtk::{gio, glib};

/// XKB's list of layouts and variants, with their names.
const NAMES: &str = "/usr/share/X11/xkb/rules/evdev.lst";

pub const SCHEMA: &str = "org.gnome.desktop.input-sources";

const LAYOUT: &str = "xkb";
const INPUT_METHOD: &str = "ibus";

/// The input methods on the image, by IBus's names for them, with its symbols.
const INPUT_METHODS: [(&str, &str, &str); 4] = [
    ("libpinyin", "拼", "Chinese (Intelligent Pinyin)"),
    ("libbopomofo", "ㄅ", "Chinese (Bopomofo)"),
    ("anthy", "あ", "Japanese (Anthy)"),
    ("hangul", "한", "Korean (Hangul)"),
];

/// A type, "xkb" for a layout, and its name: "es" or, with a variant,
/// "es+nodeadkeys". Or "ibus", and the input method's name: "libpinyin".
pub type Source = (String, String);

fn read(settings: &gio::Settings, key: &str) -> Vec<Source> {
    settings.value(key).get().unwrap_or_default()
}

/// The layouts and, if IBus is installed, the input methods.
pub fn all(settings: &gio::Settings) -> Vec<Source> {
    let ibus = glib::find_program_in_path("ibus").is_some();
    let mut sources = read(settings, "sources");
    sources.retain(|(kind, _)| kind == LAYOUT || (ibus && kind == INPUT_METHOD));
    sources
}

fn only_layouts(mut sources: Vec<Source>) -> Vec<Source> {
    sources.retain(|(kind, _)| kind == LAYOUT);
    sources
}

/// Whether there's another keyboard layout to change to, while the screen is locked.
pub fn several(settings: &gio::Settings) -> bool {
    only_layouts(all(settings)).len() > 1
}

/// The keyboard's layout: the active one, or the last one before the input
/// method that is. That gets its keys from it.
pub fn layout(settings: &gio::Settings) -> Option<Source> {
    let mut layouts = only_layouts(all(settings));
    let active = find_active(&layouts, &read(settings, "mru-sources"));
    (active < layouts.len()).then(|| layouts.swap_remove(active))
}

/// The name of the active input method, if it's not a layout.
pub fn input_method(settings: &gio::Settings) -> Option<String> {
    let mut sources = all(settings);
    let active = find_active(&sources, &read(settings, "mru-sources"));
    if active >= sources.len() {
        return None;
    }
    let (kind, name) = sources.swap_remove(active);
    (kind == INPUT_METHOD).then_some(name)
}

pub fn has_input_method(settings: &gio::Settings) -> bool {
    all(settings).iter().any(|(kind, _)| kind == INPUT_METHOD)
}

/// Where in `all` the active one is.
pub fn active(settings: &gio::Settings) -> usize {
    find_active(&all(settings), &read(settings, "mru-sources"))
}

/// Make the next one in the list the active one. While the screen is locked, the
/// next layout: the password never goes through an input method.
pub fn switch(settings: &gio::Settings, locked: bool) {
    let mut sources = all(settings);
    if locked {
        sources = only_layouts(sources);
    }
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

fn known(source: &Source) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let mut known = INPUT_METHODS.iter();
    known.find(|(name, ..)| source.0 == INPUT_METHOD && source.1 == *name)
}

/// "ES", or "US₂" for the second of several with the same layout. An input
/// method's symbol, or its first letters: "拼".
pub fn short(sources: &[Source], index: usize) -> String {
    let source = &sources[index];
    if let Some((_, symbol, _)) = known(source) {
        return (*symbol).to_owned();
    }
    if source.0 == INPUT_METHOD {
        return source.1.chars().take(2).collect::<String>().to_uppercase();
    }
    let name = parts(source).0;
    let same = |sources: &[Source]| {
        let layouts = sources.iter().filter(|(kind, _)| kind == LAYOUT);
        let layouts = layouts.map(|source| parts(source).0);
        layouts.filter(|layout| *layout == name).count()
    };
    let mut text = name.to_uppercase();
    if same(sources) > 1 {
        let number = same(&sources[..=index]) as u32;
        text.extend(char::from_u32('₀' as u32 + number.min(9)));
    }
    text
}

/// The name, "Spanish".
pub fn full(source: &Source) -> String {
    if source.0 == INPUT_METHOD {
        return known(source)
            .map_or(source.1.as_str(), |it| it.2)
            .to_owned();
    }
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
        sources.push((LAYOUT.to_owned(), name));
    }
    if sources.is_empty() {
        sources.push((LAYOUT.to_owned(), "us".to_owned()));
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

    fn method(name: &str) -> Source {
        (INPUT_METHOD.to_owned(), name.to_owned())
    }

    #[test]
    fn input_methods_keep_the_layout_before_them() {
        let sources = [source("us"), source("de"), method("libpinyin")];
        let mut recent = Vec::new();
        let layouts = only_layouts(sources.to_vec());
        let mut seen = Vec::new();
        for _ in 0..4 {
            let next = (find_active(&sources, &recent) + 1) % sources.len();
            recent = most_recent_first(&sources[next], recent);
            seen.push((
                sources[next].1.as_str(),
                layouts[find_active(&layouts, &recent)].1.as_str(),
            ));
        }
        let expected = [
            ("de", "de"),
            ("libpinyin", "de"),
            ("us", "us"),
            ("de", "de"),
        ];
        assert_eq!(seen, expected);
        // None in the list.
        assert_eq!(only_layouts(vec![method("anthy")]), []);
    }

    #[test]
    fn names_input_methods() {
        let sources = [
            method("libpinyin"),
            source("us"),
            method("us"),
            method("rime"),
        ];
        assert_eq!(short(&sources, 0), "拼");
        assert_eq!(short(&sources, 1), "US");
        assert_eq!(short(&sources, 2), "US");
        assert_eq!(short(&sources, 3), "RI");
        assert_eq!(full(&sources[0]), "Chinese (Intelligent Pinyin)");
        assert_eq!(full(&sources[3]), "rime");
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
