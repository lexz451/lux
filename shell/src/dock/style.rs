//! The dock's own CSS, on top of libadwaita's (and the generated gtk.css).

const CSS: &str = "
window.lux-dock-window {
  background: none;
}

/* Slides down off the screen and back. */
.lux-dock {
  transition: transform 220ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 220ms ease-out;
}
.lux-dock.away {
  transform: translateY(140px);
  opacity: 0;
}

.lux-dock-bar {
  background-color: color-mix(in srgb, var(--popover-bg-color) 82%, transparent);
  border-radius: 20px;
  box-shadow: 0 2px 10px rgb(0 0 0 / 25%), 0 0 0 1px rgb(0 0 0 / 8%),
    inset 0 0 0 1px rgb(255 255 255 / 12%);
}

.lux-dock-separator {
  min-width: 1px;
  margin: 0 6px 18px 6px;
  background-color: color-mix(in srgb, var(--popover-fg-color) 22%, transparent);
}

.lux-dock-item image.app {
  transition: filter 120ms ease-out;
}
.lux-dock-item:active image.app {
  filter: brightness(0.75);
}
.lux-dock-item.dragged {
  opacity: 0.35;
}
.lux-dock-item.drop image.app {
  filter: brightness(1.25);
}

/* Bounces while the app starts, and a few times when it wants attention. */
@keyframes lux-dock-bounce {
  from { transform: none; }
  45% { transform: translateY(-14px); }
  90%, to { transform: none; }
}
.lux-dock-item.starting image.app {
  animation: lux-dock-bounce 700ms ease-in-out infinite;
}
.lux-dock-item.urgent image.app {
  animation: lux-dock-bounce 700ms ease-in-out 4;
}

/* One dot per window (at most three), a pill for the active app. */
.lux-dock-dot {
  min-width: 4px;
  min-height: 4px;
  border-radius: 2px;
  background-color: color-mix(in srgb, var(--popover-fg-color) 55%, transparent);
}
.lux-dock-item.active .lux-dock-dot {
  background-color: var(--accent-bg-color);
}
.lux-dock-item.active .lux-dock-dot:first-child {
  min-width: 12px;
}

.lux-dock-badge {
  background-color: var(--error-bg-color);
  color: var(--error-fg-color);
  border-radius: 999px;
  font-size: 11px;
  font-weight: bold;
  min-width: 10px;
  padding: 1px 4px;
}
.lux-dock-item progressbar trough,
.lux-dock-item progressbar progress {
  min-height: 5px;
  min-width: 0;
}
.lux-dock-item progressbar trough {
  background-color: rgb(0 0 0 / 55%);
}

.lux-dock-label {
  background-color: var(--popover-bg-color);
  color: var(--popover-fg-color);
  border-radius: 8px;
  padding: 4px 10px;
  box-shadow: 0 1px 5px rgb(0 0 0 / 25%), 0 0 0 1px rgb(0 0 0 / 6%);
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
