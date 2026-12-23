//! The look the notification pane, the command center, the banners, the OSD
//! and Lux's dialogs share, after GNOME's: one nearly opaque surface that
//! Wayfire blurs what's behind ([blur] in session/wayfire.ini, by layer-shell
//! namespace), with cards, rows and buttons on it as light fills of the text
//! color. Every size, color and shape they have in common is here.

/// A pane's width.
pub const WIDTH: i32 = 384;
/// Between a pane's edge and what's in it.
pub const PADDING: i32 = 12;
/// From the panel, the screen's edges and one banner to the next.
pub const GAP: i32 = 8;
/// How long a banner slides in, in milliseconds.
pub const SLIDE: u32 = 300;
/// How long a pane takes to open or close: as GNOME Shell's menus.
pub const REVEAL: u32 = 150;

const CSS: &str = "
:root {
  --lux-surface: color-mix(in srgb, var(--window-bg-color) 88%, transparent);
  --lux-line: color-mix(in srgb, var(--window-fg-color) 10%, transparent);
  --lux-fill: color-mix(in srgb, var(--window-fg-color) 7%, transparent);
  --lux-fill-hover: color-mix(in srgb, var(--window-fg-color) 12%, transparent);
  --lux-fill-active: color-mix(in srgb, var(--window-fg-color) 18%, transparent);
  --lux-radius: 26px;
  --lux-card-radius: 17px;
  /* Pills and round buttons: half their height, whatever that is. */
  --lux-round: 999px;
}

/* The windows only hold surfaces: whatever is around those is see-through. */
window.lux-pane {
  background: none;
}

.lux-surface {
  background-color: var(--lux-surface);
  color: var(--window-fg-color);
  border-radius: var(--lux-radius);
  box-shadow: inset 0 0 0 1px var(--lux-line), 0 3px 12px rgb(0 0 0 / 22%);
}

.lux-fill {
  background-color: var(--lux-fill);
  border-radius: var(--lux-card-radius);
}

/* Second lines, times and the like. Still readable where the surface lets
   the most through. */
.lux-dim {
  font-size: smaller;
  font-weight: normal;
  opacity: 0.75;
}

.lux-pill,
.lux-round {
  background-color: var(--lux-fill);
  color: inherit;
  border-radius: var(--lux-round);
  box-shadow: none;
}
.lux-pill {
  min-height: 28px;
  padding: 0 14px;
}
.lux-round {
  min-width: 38px;
  min-height: 38px;
  padding: 0;
}
.lux-round.small {
  min-width: 26px;
  min-height: 26px;
  -gtk-icon-size: 14px;
}
.lux-pill:hover,
.lux-round:hover {
  background-color: var(--lux-fill-hover);
}
.lux-pill:active,
.lux-round:active,
.lux-round.open {
  background-color: var(--lux-fill-active);
}

/* A row that can be clicked: an icon, a title over a second line, and what
   it does at the end. */
.lux-row {
  background: none;
  font-weight: normal;
  min-height: 44px;
  padding: 0 10px 0 6px;
  border-radius: 12px;
}
.lux-row:hover {
  background-color: var(--lux-fill);
}
.lux-row:active {
  background-color: var(--lux-fill-hover);
}
.lux-row-icon {
  background-color: var(--lux-fill);
  border-radius: 10px;
  min-width: 32px;
  min-height: 32px;
}
.lux-row .title {
  font-weight: bold;
}
";

pub fn load() {
    add_css(CSS);
}

/// Add a program's CSS, on top of libadwaita's and the generated gtk.css.
pub fn add_css(css: &str) {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
