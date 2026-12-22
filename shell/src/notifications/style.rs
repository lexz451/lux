//! The banners' and the pane's own CSS, on top of libadwaita's (and the
//! generated gtk.css). Glass, as the dock is (dock/style.rs): Wayfire blurs
//! what's behind it ([blur] in session/wayfire.ini). More opaque than the
//! dock, since it holds text.

const CSS: &str = "
window.lux-notifications {
  background: none;
}

.lux-card,
.lux-pill,
.lux-close {
  background-color: color-mix(in srgb, var(--window-bg-color) 72%, transparent);
  color: var(--window-fg-color);
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 22%), 0 0 0 1px rgb(0 0 0 / 14%),
    0 4px 14px rgb(0 0 0 / 14%);
}
.lux-card {
  border-radius: 18px;
}
.lux-card.critical {
  box-shadow: inset 0 0 0 1.5px var(--error-bg-color), 0 4px 14px rgb(0 0 0 / 14%);
}

.lux-card-main {
  padding: 10px 14px 10px 12px;
  border-radius: 18px;
  font-weight: normal;
  min-height: 40px;
}
.lux-card-main:hover {
  background-color: color-mix(in srgb, currentColor 5%, transparent);
}
.lux-card-main:active {
  background-color: color-mix(in srgb, currentColor 10%, transparent);
}
.lux-caption {
  font-size: smaller;
  font-weight: normal;
  opacity: 0.65;
}
.lux-picture {
  border-radius: 7px;
}
.lux-no-icon {
  background-color: color-mix(in srgb, currentColor 10%, transparent);
  border-radius: 9px;
}

.lux-actions {
  padding: 2px 12px 12px 12px;
}
.lux-actions flowboxchild {
  padding: 0;
}
.lux-actions button {
  min-height: 28px;
  padding: 0 10px;
  border-radius: 9px;
}

/* On the card's corner, while the card is in use. */
.lux-close {
  min-width: 22px;
  min-height: 22px;
  padding: 0;
  margin: 0;
  border-radius: 999px;
  background-color: color-mix(in srgb, var(--window-bg-color) 94%, var(--window-fg-color));
  -gtk-icon-size: 12px;
  transform: translate(-6px, -6px);
  opacity: 0;
  transition: opacity 120ms ease-out;
}
.lux-close.shown {
  opacity: 1;
}
.lux-close:hover {
  background-color: color-mix(in srgb, var(--window-bg-color) 82%, var(--window-fg-color));
}

/* The next cards in a stack, peeking out under the first. */
.lux-edge {
  min-height: 7px;
  border-radius: 0 0 14px 14px;
}

.lux-pill {
  min-height: 26px;
  padding: 0 12px;
  border-radius: 999px;
}
button.lux-pill:hover {
  background-color: color-mix(in srgb, var(--window-bg-color) 82%, var(--window-fg-color));
}
.lux-empty {
  padding: 18px;
}

/* A month, with today in a circle. */
.lux-calendar {
  border: none;
  padding: 8px 10px 12px 10px;
}
.lux-calendar > header {
  border: none;
  padding-bottom: 4px;
}
.lux-calendar > header button {
  min-width: 26px;
  min-height: 26px;
  padding: 0;
  border-radius: 999px;
}
.lux-calendar > grid > label.day-number {
  min-width: 0;
  min-height: 28px;
  padding: 0;
  margin: 0 5px;
  border-radius: 999px;
}
.lux-calendar > grid > label.day-number:selected {
  background-color: color-mix(in srgb, currentColor 14%, transparent);
  color: inherit;
}
.lux-calendar > grid > label.day-number.today {
  /* A circle, whatever the label's shape. */
  background: radial-gradient(circle closest-side, var(--accent-bg-color) 95%, transparent)
    center / 28px 28px no-repeat;
  color: var(--accent-fg-color);
  box-shadow: none;
}
.lux-calendar > grid > label.day-name {
  font-size: smaller;
  opacity: 0.65;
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
