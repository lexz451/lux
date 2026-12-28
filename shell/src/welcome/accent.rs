//! The accent colors as dots to click. They set what the Appearance page in Settings
//! does: GNOME's `accent-color`.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::{Property, Relation};
use gtk::{gio, glib};

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "accent-color";

/// libadwaita's nine, in the order Settings has them.
const COLORS: [(&str, &str); 9] = [
    ("blue", "Blue"),
    ("teal", "Teal"),
    ("green", "Green"),
    ("yellow", "Yellow"),
    ("orange", "Orange"),
    ("red", "Red"),
    ("pink", "Pink"),
    ("purple", "Purple"),
    ("slate", "Slate"),
];

/// The dots are the round marks of radio buttons, which already have the keys and the
/// words for a screen reader. The pastel is `PASTEL_LIGHTNESS` and `PASTEL_CHROMA` in
/// theme/generate.py.
pub fn css() -> String {
    let mut css = String::from(
        ".accents checkbutton { padding: 3px; border-radius: 99px; }
.accents radio { min-width: 14px; min-height: 14px; padding: 7px; margin: 0; border: none;
  box-shadow: none; color: #0a0a0a; -gtk-icon-size: 14px; }
.accents radio:checked { -gtk-icon-source: -gtk-icontheme(\"object-select-symbolic\"); }\n",
    );
    for (name, _) in COLORS {
        css += &format!(
            ".accents .{name} radio {{ background: oklch(from var(--accent-{name}) 0.80 min(c, 0.09) h); }}\n"
        );
    }
    css
}

pub fn row() -> adw::PreferencesRow {
    let title = gtk::Label::builder()
        .label("Accent Color")
        .xalign(0.0)
        .build();
    let dots = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::RadioGroup)
        .build();
    dots.add_css_class("accents");
    dots.update_relation(&[Relation::LabelledBy(&[title.upcast_ref()])]);

    let settings = gio::Settings::new(SCHEMA);
    // While the setting's value is put in the dots.
    let loading = Rc::new(Cell::new(false));
    let mut buttons: Vec<gtk::CheckButton> = Vec::new();
    for (name, title) in COLORS {
        let button = gtk::CheckButton::builder()
            .tooltip_text(title)
            .css_classes([name])
            .build();
        button.update_property(&[Property::Label(title)]);
        button.set_group(buttons.first());
        button.connect_toggled(glib::clone!(
            #[strong]
            settings,
            #[strong]
            loading,
            move |button| {
                if !button.is_active() || loading.get() {
                    return;
                }
                if !lux_shell::own_settings() {
                    eprintln!("lux-welcome: accent color: the settings are the host user's");
                } else if let Err(err) = settings.set_string(KEY, name) {
                    eprintln!("lux-welcome: accent color: {err}");
                }
            }
        ));
        dots.append(&button);
        buttons.push(button);
    }
    let load = move |settings: &gio::Settings| {
        let chosen = settings.string(KEY);
        loading.set(true);
        for ((name, _), button) in COLORS.iter().zip(&buttons) {
            if *name == chosen {
                button.set_active(true);
            }
        }
        loading.set(false);
    };
    load(&settings);
    // The handler keeps the settings, and so itself, for as long as the program runs.
    settings.connect_changed(
        Some(KEY),
        glib::clone!(
            #[strong]
            settings,
            move |_, _| load(&settings)
        ),
    );

    let content = gtk::Box::new(gtk::Orientation::Vertical, 9);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&title);
    content.append(&dots);
    adw::PreferencesRow::builder()
        .title("Accent Color")
        .activatable(false)
        .focusable(false)
        .child(&content)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colors and the pastel are the theme's.
    #[test]
    fn as_in_the_theme() {
        let theme = include_str!("../../../theme/generate.py");
        let colors = theme.split_once("ACCENTS = {").unwrap().1;
        let colors = colors.split_once('}').unwrap().0;
        assert_eq!(colors.matches(": \"#").count(), COLORS.len());
        for (name, _) in COLORS {
            assert!(colors.contains(&format!("\"{name}\":")), "{name}");
        }
        assert!(theme.contains("\nPASTEL_LIGHTNESS = 0.80\n"));
        assert!(theme.contains("\nPASTEL_CHROMA = 0.09\n"));
    }
}
