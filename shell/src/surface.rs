//! The look the notification pane, the command center, the banners, the dock,
//! the OSD, Lux's dialogs and lux-capture share, with Adwaita's corners, shadow
//! and curves: a near black surface that Wayfire blurs what's behind ([blur]
//! in session/wayfire.ini, by layer-shell namespace), with cards, rows and
//! buttons on it as light fills of the text color. Every size, color and shape
//! they have in common is here. Text sizes are in rem, for Large Text.
//!
//! The surface is at 70% while the compositor holds back how bright the blur
//! gets (compositor/plugins/lux-glass), at 92% otherwise: over a white picture
//! 70% alone would leave the small text unreadable. So it starts at 92%, and
//! goes back to it when the plugin or the connection goes.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;

use crate::fonts;
use crate::wayfire;

/// A pane's width.
pub const WIDTH: i32 = 384;
/// Between a pane's edge and what's in it: a card's corner and this make the
/// pane's.
pub const PADDING: i32 = 8;
/// From the panel, the screen's edges, and one card, tile or banner to the
/// next.
pub const GAP: i32 = 8;
/// How long a banner slides in, in milliseconds.
pub const SLIDE: u32 = 300;
/// How long a pane takes to open or close: as GNOME Shell's menus.
pub const REVEAL: u32 = 150;

const CSS: &str = "
:root {
  /* libadwaita's --window-bg-color as Lux has it (theme/palette.toml). Not that
     one: with see-through app windows (bridge/windows.rs) it is, too. */
  --lux-base: #171717;
  --lux-surface: color-mix(in srgb, var(--lux-base) 92%, transparent);
  /* The panel, where it isn't see-through. */
  --lux-bar-surface: var(--lux-base);
  /* Tells the compositor to blur what's behind: GTK passes on where, not how
     much (ext-background-effect), and only from 10px (BACKGROUND_BLUR_THRESHOLD
     in its gsk/gskblurutils.c). Whatever has --lux-surface needs it. */
  --lux-glass: blur(12px);
  /* 14%, and more with high contrast. */
  --lux-line: color-mix(in srgb, var(--window-fg-color) calc(var(--border-opacity) * 14 / 15), transparent);
  --lux-fill: color-mix(in srgb, var(--window-fg-color) 8%, transparent);
  --lux-fill-hover: color-mix(in srgb, var(--window-fg-color) 12%, transparent);
  --lux-fill-active: color-mix(in srgb, var(--window-fg-color) 20%, transparent);
  /* What's drawn on an accent color, and what darkens one under the pointer
     and pressed. libadwaita's --accent-fg-color is white, for its switches. */
  --lux-on-accent: #0a0a0a;
  --lux-shade-hover: rgb(10 10 10 / 10%);
  --lux-shade-active: rgb(0 0 6 / 20%);
  /* A pane, a card or tile in it, a button, and a small button. */
  --lux-radius: 20px;
  --lux-card-radius: 12px;
  --lux-button-radius: 9px;
  --lux-small-radius: 6px;
  /* Pills: half their height, whatever that is. */
  --lux-round: 999px;
  /* The edge is inside: outside, a dark pane's would be lost on a bright
     picture. The shadow is the one of libadwaita's menus. */
  --lux-edge: inset 0 0 0 1px var(--lux-line);
  --lux-shadow: 0 1px 5px 1px rgb(0 0 0 / 9%), 0 2px 14px 3px rgb(0 0 0 / 5%);
}

/* The windows only hold surfaces: whatever is around those is see-through. */
window.lux-pane {
  background: none;
}

.lux-surface {
  background-color: var(--lux-surface);
  color: var(--window-fg-color);
  border-radius: var(--lux-radius);
  box-shadow: var(--lux-edge), var(--lux-shadow);
  backdrop-filter: var(--lux-glass);
}
.lux-surface button:focus:focus-visible {
  outline: 2px solid var(--accent-color);
  outline-offset: -2px;
}

.lux-fill {
  background-color: var(--lux-fill);
  border-radius: var(--lux-card-radius);
}

/* Second lines, times and the like. Still readable where the surface lets
   the most through. */
.lux-dim {
  font-size: 0.818rem;
  font-weight: normal;
  opacity: max(75%, var(--dim-opacity));
}

/* A button with text. With .icon, one of a pane's large ones; with .small, a
   card's; with .flat, one without a fill until it's used. */
.lux-button {
  min-height: 30px;
  min-width: 0;
  padding: 0 12px;
  background-color: var(--lux-fill);
  color: inherit;
  border-radius: var(--lux-button-radius);
}
.lux-button.icon {
  min-width: 36px;
  min-height: 36px;
  padding: 0;
  border-radius: var(--lux-card-radius);
}
.lux-button.small {
  min-width: 24px;
  min-height: 24px;
  padding: 0;
  border-radius: var(--lux-small-radius);
  -gtk-icon-size: 14px;
}
.lux-button.flat {
  min-width: 26px;
  min-height: 26px;
  padding: 0;
  background-color: transparent;
}
.lux-button:hover {
  background-color: var(--lux-fill-hover);
}
.lux-button:active,
.lux-button.icon.open {
  background-color: var(--lux-fill-active);
}

/* A row that can be clicked: an icon, a title over a second line, and what
   it does at the end. */
.lux-row {
  min-height: 40px;
  padding: 0 9px 0 10px;
  background: none;
  box-shadow: none;
  border-radius: var(--lux-button-radius);
  font-size: 0.886rem;
  font-weight: normal;
}
.lux-row:hover {
  background-color: var(--lux-fill);
}
.lux-row:active {
  background-color: var(--lux-fill-hover);
}
.lux-row.current .title {
  font-weight: 600;
}
";

/// Over blur that is held back in brightness. At a higher priority than `CSS`.
const GLASS: &str = "
:root {
  --lux-surface: color-mix(in srgb, var(--lux-base) 70%, transparent);
  --lux-bar-surface: var(--lux-surface);
}
";

/// The shared look, always dark, also when no portal says so.
pub fn load() {
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    add_css(CSS);
    fonts::even_lines(gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

/// See-through surfaces, for as long as they can be read. For programs whose
/// windows Wayfire blurs.
pub fn follow_glass() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    let limited = Rc::new(Cell::new(false));
    let show = {
        let limited = Rc::clone(&limited);
        move || {
            // Who asked for more contrast gets less of what's behind.
            let glass = limited.get() && !adw::StyleManager::default().is_high_contrast();
            provider.load_from_string(if glass { GLASS } else { "" });
        }
    };
    adw::StyleManager::default().connect_high_contrast_notify({
        let show = show.clone();
        move |_| show()
    });
    glib::spawn_future_local(async move {
        let result = wayfire::watch_glass(|glass| {
            if limited.replace(glass.limit) != glass.limit {
                show();
            }
        })
        .await;
        if let Err(err) = result {
            eprintln!("surfaces at 92%: {err}");
        }
        limited.set(false);
        show();
    });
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
