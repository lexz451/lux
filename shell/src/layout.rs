//! The panel's keyboard layout button, there only with more than one layout:
//! it shows the active one, and a click switches to the next, as
//! Super+Shift+Space does (session/wayfire.ini). lux-bridge does the switching.

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::layouts::{self, Source};

/// XKB's list of layouts and variants, with their names.
const NAMES: &str = "/usr/share/X11/xkb/rules/evdev.lst";

pub fn button() -> gtk::Button {
    let button = gtk::Button::with_label("");
    button.set_has_frame(false);
    button.add_css_class("lux-layout");
    button.set_visible(false);
    // Otherwise the settings are the host user's, and nothing applies them.
    if !crate::own_settings() {
        return button;
    }

    let settings = gio::Settings::new(layouts::SCHEMA);
    let show = glib::clone!(
        #[weak]
        button,
        move |settings: &gio::Settings| {
            let sources = layouts::all(settings);
            button.set_visible(sources.len() > 1);
            if sources.len() > 1 {
                let active = layouts::active(settings);
                button.set_label(&short(&sources, active));
                let names = std::fs::read_to_string(NAMES).unwrap_or_default();
                button.set_tooltip_text(Some(&full(&names, &sources[active])));
            }
        }
    );
    show(&settings);
    settings.connect_changed(None, move |settings, _| show(settings));
    button.connect_clicked(move |_| layouts::switch(&settings));
    button
}

/// "ES", or "US₂" for the second of several with the same layout.
fn short(sources: &[Source], index: usize) -> String {
    let name = layouts::parts(&sources[index]).0;
    let same = |sources: &[Source]| {
        let layouts = sources.iter().map(|source| layouts::parts(source).0);
        layouts.filter(|layout| *layout == name).count()
    };
    let mut text = name.to_uppercase();
    if same(sources) > 1 {
        let number = same(&sources[..=index]) as u32;
        text.extend(char::from_u32('₀' as u32 + number.min(9)));
    }
    text
}

/// The layout's name in `names`: "  es   Spanish", or for a variant
/// "  nodeadkeys   es: Spanish (no dead keys)".
fn full(names: &str, source: &Source) -> String {
    let (layout, variant) = layouts::parts(source);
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(full(LIST, &source("es")), "Spanish");
        assert_eq!(
            full(LIST, &source("es+nodeadkeys")),
            "Spanish (no dead keys)"
        );
        assert_eq!(full(LIST, &source("xx")), "xx");
    }
}
