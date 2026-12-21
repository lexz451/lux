//! The shell's own CSS, on top of libadwaita's stylesheet and the generated
//! gtk.css (whose CSS variables it uses). Loaded at application priority.

/// Panel height in pixels. Later this comes from the theme palette.
pub const PANEL_HEIGHT: i32 = 26;

const CSS: &str = "
/* Desktop background: a gradient from the accent color. */
window.lux-background {
  background-color: var(--accent-bg-color);
  background-image: linear-gradient(
    to bottom right,
    var(--accent-bg-color),
    color-mix(in srgb, var(--accent-bg-color) 45%, black)
  );
}

/* Compact panel buttons: libadwaita's are 34px tall, more than the panel. */
window.lux-panel menubutton > button {
  min-height: 0;
  min-width: 0;
  padding: 0 6px;
}
";

pub fn load() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_data(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
