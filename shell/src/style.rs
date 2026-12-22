//! The shell's own CSS, on top of libadwaita's stylesheet and the generated
//! gtk.css (whose CSS variables it uses). Loaded at application priority.

const CSS: &str = "
/* Behind the wallpaper (background.rs): a gradient from the accent color. */
window.lux-background {
  background-color: var(--accent-bg-color);
  background-image: linear-gradient(
    to bottom right,
    var(--accent-bg-color),
    color-mix(in srgb, var(--accent-bg-color) 45%, black)
  );
}

/* Transparent panel over the background. Behind it is always the
   wallpaper's dark sky (windows never go under the panel, it reserves its
   space), so the text and icons are white with a faint shadow. The command center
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

/* The rules for the bar itself name its buttons by their place in the bar
   (.lux-bar > button, .lux-bar > box > menubutton, the tray's buttons, the
   clock),
   because popovers opened from the panel, like the command center, are its
   descendants in CSS too. */

/* The command center button holds the battery percentage: plain text, not
   libadwaita's bold button labels. */
.lux-bar > box > menubutton > button label,
.lux-bar > box > .lux-recording label, .lux-bar > box > .lux-layout label,
.lux-bar > box > .lux-clock label {
  font-weight: normal;
}

/* Panel icons at 14px instead of GTK's 16px. */
.lux-bar > box > menubutton > button image,
.lux-bar > box > .lux-tray > button image,
.lux-bar > box > .lux-recording image,
.lux-bar > button image {
  -gtk-icon-size: 14px;
}

/* Compact panel buttons (Apps, tray icons, command center, clock): libadwaita's are 34px tall,
   more than the panel. The 3px margin above and below keeps the hover
   background thinner than the panel, with a matching smaller radius. */
.lux-bar > box > menubutton > button,
.lux-bar > box > .lux-tray > button,
.lux-bar > box > .lux-recording, .lux-bar > box > .lux-layout,
.lux-bar > box > .lux-clock,
.lux-bar > button {
  min-height: 0;
  min-width: 0;
  padding: 0 6px;
  margin: 3px 0;
  border-radius: 6px;
}

/* The clock's text keeps its place at the end of the bar: only the button's
   background reaches past it. */
.lux-bar > box > .lux-clock {
  margin: 3px -6px;
}

/* A recording (recording.rs): red, to be noticed. */
.lux-bar > box > .lux-recording {
  background-color: var(--error-bg-color);
  color: var(--error-fg-color);
}
.lux-bar > box > .lux-recording:hover {
  background-color: color-mix(in srgb, var(--error-bg-color) 85%, black);
}

/* Popovers from the panel don't inherit its text and icon shadows. */
window.lux-panel popover {
  text-shadow: none;
  -gtk-icon-shadow: none;
}

/* Command center: an opaque popover, as GNOME's quick settings menu is
   (libadwaita's popover color), with rounder corners. */
popover.lux-command-center > contents {
  padding: 14px;
  border-radius: 18px;
  /* Room between the command center and the screen's right edge: the
     popover is pushed against the edge, and this margin stays clear. */
  margin-right: 8px;
}

/* Quick action tiles: pills, accent-colored when on (suggested-action). */
.lux-tile > button {
  min-height: 44px;
  padding-top: 0;
  padding-bottom: 0;
}
.lux-tile > button:first-child {
  border-top-left-radius: 22px;
  border-bottom-left-radius: 22px;
  padding-left: 14px;
}
.lux-tile > button:last-child {
  border-top-right-radius: 22px;
  border-bottom-right-radius: 22px;
}
.lux-tile-subtitle {
  font-size: smaller;
  font-weight: normal;
  opacity: 0.8;
}

/* The expanded tile's details, under the tiles. */
.lux-details {
  background-color: color-mix(in srgb, currentColor 6%, transparent);
  border-radius: 12px;
  padding: 6px;
  margin-top: 8px;
}

/* OSD (osd.rs): a pill in the popover colors, like the command center,
   over a transparent window. */
window.lux-osd-window {
  background: none;
}
.lux-osd {
  background-color: var(--popover-bg-color);
  color: var(--popover-fg-color);
  border-radius: 999px;
  padding: 12px 20px;
  margin: 12px;
  min-width: 220px;
  box-shadow: 0 2px 8px rgb(0 0 0 / 25%), 0 0 0 1px rgb(0 0 0 / 6%);
  transition: opacity 200ms ease-out;
}
.lux-osd.fading {
  opacity: 0;
}
.lux-osd levelbar trough {
  min-height: 6px;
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
