//! The desktop's font, from the one place it is chosen: `[font]` in theme/palette.toml.
//! Programs that have settings follow those, whose defaults theme/generate.py writes
//! from the same place.

use gtk::prelude::*;

const PALETTE: &str = include_str!("../../theme/palette.toml");

/// A value of `[font]`, as it's written there.
fn value(key: &str) -> &'static str {
    let font = PALETTE
        .split_once("\n[font]\n")
        .map_or("", |(_, rest)| rest);
    font.lines()
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim() == key)
        .map_or("", |(_, value)| value.trim().trim_matches('"'))
}

/// For programs without settings to take it from, as on the login screen: the font, and
/// the one in its place where it isn't installed.
pub fn interface() -> String {
    format!("{},{} 11", value("sans"), value("sans_fallback"))
}

/// Lines as high as the sizes here were made for, whatever the font's own height
/// (`line_height` in the palette). Only with the desktop's font: one that the user picked,
/// or the one in its place, keeps its own.
pub fn even_lines(priority: u32) {
    let (Some(display), Some(settings)) = (gtk::gdk::Display::default(), gtk::Settings::default())
    else {
        return;
    };
    let provider = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(&display, &provider, priority);
    let show = move |settings: &gtk::Settings| {
        let chosen = settings.gtk_font_name().unwrap_or_default();
        let family = gtk::pango::FontDescription::from_string(&chosen).family();
        let first = family
            .as_deref()
            .and_then(|family| family.split(',').next());
        let installed = || {
            let fonts = gtk::Label::new(None).pango_context();
            fonts
                .list_families()
                .iter()
                .any(|family| family.name() == value("sans"))
        };
        provider.load_from_string(&if first == Some(value("sans")) && installed() {
            format!(
                ":root {{ --lux-line-height: {0}; line-height: {0}; }}",
                value("line_height")
            )
        } else {
            String::new()
        });
    };
    show(&settings);
    settings.connect_gtk_font_name_notify(show);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_palette_has_them() {
        for key in ["sans", "sans_fallback"] {
            assert!(!value(key).is_empty(), "{key}");
        }
        assert!(
            value("line_height")
                .parse::<f64>()
                .is_ok_and(|part| part > 0.5)
        );
        assert_eq!(value("window_bg"), "");
    }
}
