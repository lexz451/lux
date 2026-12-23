//! The dock's own CSS, on top of libadwaita's (and the generated gtk.css).

const CSS: &str = "
window.lux-dock-window {
  background: none;
}

/* Slides down off the screen and back. */
.lux-dock {
  transition: transform 260ms cubic-bezier(0.25, 0.1, 0.25, 1), opacity 60ms linear;
}
/* One pixel no one can see: with nothing at all to draw, as when the dock is away,
   GTK makes no frame, and what goes along with one, such as where the dock takes
   input, waits for the next. */
.lux-dock-stage {
  background: linear-gradient(rgb(0 0 0 / 0.5%), rgb(0 0 0 / 0.5%)) left bottom / 1px 1px no-repeat;
}
.lux-dock.away {
  transform: translateY(130px);
  /* Once it's off the screen. Without it GTK leaves out the last frame, and
     a strip of the dock stays along the edge. */
  opacity: 0;
  transition: transform 260ms cubic-bezier(0.25, 0.1, 0.25, 1), opacity 60ms linear 220ms;
}

/* Glass: Wayfire blurs what's behind it ([blur] in session/wayfire.ini). */
.lux-dock-bar {
  background-color: color-mix(in srgb, var(--window-bg-color) 42%, transparent);
  border-radius: 18px;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 22%), 0 0 0 1px rgb(0 0 0 / 14%),
    0 4px 14px rgb(0 0 0 / 14%);
}
.lux-dock-bar.size-36 { border-radius: 16px; }
.lux-dock-bar.size-64 { border-radius: 22px; }

.lux-dock-separator {
  min-width: 1px;
  margin: 0 5px 12px 5px;
  background-color: color-mix(in srgb, var(--window-fg-color) 28%, transparent);
}

.lux-dock-item image.app {
  transition: filter 200ms cubic-bezier(0.25, 0.46, 0.45, 0.94);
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
  12% { transform: translateY(-13px); }
  25% { transform: translateY(-22px); }
  37% { transform: translateY(-28px); }
  50% { transform: translateY(-30px); }
  63% { transform: translateY(-28px); }
  75% { transform: translateY(-22px); }
  88% { transform: translateY(-13px); }
  to { transform: none; }
}
.lux-dock-item.starting .icon {
  animation: lux-dock-bounce 700ms linear infinite;
}
.lux-dock-item.urgent .icon {
  animation: lux-dock-bounce 700ms linear 4;
}

/* Under the apps that are running. */
.lux-dock-dot {
  border-radius: 2px;
  background-color: color-mix(in srgb, var(--window-fg-color) 80%, transparent);
}

.lux-dock-badge {
  background-color: var(--error-bg-color);
  color: var(--error-fg-color);
  border-radius: 999px;
  font-size: 12px;
  min-width: 10px;
  padding: 1px 5px;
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
  background-color: color-mix(in srgb, var(--window-bg-color) 80%, transparent);
  color: var(--window-fg-color);
  border-radius: 7px;
  padding: 3px 11px;
}
/* Of the dock's glass, a little denser for the text on it. */
.lux-dock-previews {
  background-color: color-mix(in srgb, var(--window-bg-color) 62%, transparent);
  color: var(--window-fg-color);
  border-radius: 18px;
  padding: 8px;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 22%), 0 0 0 1px rgb(0 0 0 / 14%);
}
.lux-dock-preview {
  padding: 6px;
  border-radius: 10px;
  font-size: 0.886rem;
}
.lux-dock-preview:hover {
  background-color: color-mix(in srgb, var(--window-fg-color) 10%, transparent);
}
.lux-dock-preview:active {
  background-color: color-mix(in srgb, var(--window-fg-color) 16%, transparent);
}
.lux-dock-preview.minimized picture,
.lux-dock-preview.minimized image {
  opacity: 0.55;
}
/* On top of any picture. */
.lux-dock-preview button {
  min-width: 24px;
  min-height: 24px;
  padding: 0;
  margin: 4px;
  opacity: 0;
  color: var(--window-fg-color);
  background-color: var(--window-bg-color);
  box-shadow: 0 1px 4px rgb(0 0 0 / 30%);
}
.lux-dock-preview:hover button {
  opacity: 1;
}
.lux-dock-preview button:hover {
  background-color: color-mix(in srgb, var(--window-fg-color) 14%, var(--window-bg-color));
}

/* A triangle pointing down, in two halves. */
.lux-dock-arrow {
  --bubble: color-mix(in srgb, var(--window-bg-color) 80%, transparent);
  min-width: 14px;
  min-height: 7px;
  background-image:
    linear-gradient(to bottom left, var(--bubble) 48%, transparent 52%),
    linear-gradient(to bottom right, var(--bubble) 48%, transparent 52%);
  background-size: 7px 7px;
  background-position: left top, right top;
  background-repeat: no-repeat;
}
";

pub fn load() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
