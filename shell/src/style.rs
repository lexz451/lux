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

/* Transparent panel over the background. The background is always the
   accent gradient (windows never go under the panel, it reserves its space),
   so the text and icons are white with a faint shadow. The power menu's
   popover keeps libadwaita's popover colors. */
window.lux-panel {
  background: none;
  color: white;
  text-shadow: 0 1px 2px rgb(0 0 0 / 30%);
  -gtk-icon-shadow: 0 1px 2px rgb(0 0 0 / 30%);
  transition: background-color 200ms ease-out, color 200ms ease-out;
}

/* Solid while a window is maximized or fullscreen (toplevels.rs): the
   header bar colors, so it joins the maximized window's header bar. */
window.lux-panel.solid {
  background-color: var(--headerbar-bg-color);
  color: var(--headerbar-fg-color);
  text-shadow: none;
  -gtk-icon-shadow: none;
}

/* Launcher: only the card shows, with a shadow in the clear margin. */
window.lux-launcher {
  background: none;
}
window.lux-launcher .lux-launcher-card {
  padding: 6px;
  box-shadow: 0 2px 12px rgb(0 0 0 / 30%);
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
