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

/* Under the panel, when the user's picture is bright there. */
.lux-shade {
  min-height: 72px;
  background-image: linear-gradient(to bottom, rgb(0 0 0 / 55%), rgb(0 0 0 / 40%) 26px, transparent);
}

/* Transparent panel over the background. Behind it is always the wallpaper
   (windows never go under the panel, it reserves its space), dark there or
   under .lux-shade, so the text and icons are white with a faint shadow. */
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
   (.lux-bar > button, .lux-bar > box > button, the tray's buttons), because
   popovers opened from the panel, like the tray's menus, are its descendants
   in CSS too. */

/* The command center button holds the battery percentage: plain text, not
   libadwaita's bold button labels. */
.lux-bar > box > button label {
  font-weight: normal;
}

/* Panel icons at 14px instead of GTK's 16px. */
.lux-bar > box > button image,
.lux-bar > box > .lux-tray > button image,
.lux-bar > button image {
  -gtk-icon-size: 14px;
}

/* Compact panel buttons (Apps, tray icons, recording, command center, clock):
   libadwaita's are 34px tall, more than the panel. The 3px margin above and
   below keeps the hover background thinner than the panel. That background is
   a pill in every state, and so is the focus outline around it. */
.lux-bar > box > button,
.lux-bar > box > .lux-tray > button,
.lux-bar > button {
  min-height: 0;
  min-width: 0;
  padding: 0 8px;
  margin: 3px 0;
  border-radius: var(--lux-round);
  outline-offset: -2px;
}

/* The clock's text keeps its place at the end of the bar: only the button's
   background reaches past it. */
.lux-bar > box > .lux-clock {
  margin: 3px -8px;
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

/* A slider: its icon over the tiles', its arrow over theirs. */
.lux-slider {
  min-height: 32px;
  padding: 0 3px 0 8px;
}
.lux-slider > scale {
  padding: 0 9px;
}
.lux-slider > scale > trough > slider {
  min-width: 18px;
  min-height: 18px;
  margin: -7px;
}
.lux-slider > scale:focus:focus-visible > trough > slider {
  outline-color: var(--accent-color);
}

/* Quick action tiles, accent-colored when on. Then the color is behind both
   parts, or a pale seam shows between them on a scaled screen. */
.lux-tile {
  border-radius: var(--lux-card-radius);
}
.lux-tile.on {
  background-color: var(--accent-bg-color);
  color: var(--accent-fg-color);
}
.lux-tile > button {
  min-height: 48px;
  padding: 0;
  background-color: var(--lux-fill);
  border-radius: 0;
  color: inherit;
  font-size: 0.955rem;
  font-weight: 600;
}
.lux-tile > button:hover {
  background-color: var(--lux-fill-hover);
}
.lux-tile > button:active {
  background-color: var(--lux-fill-active);
}
.lux-tile.on > button {
  background-color: transparent;
}
.lux-tile.on > button:hover {
  background-color: var(--lux-shade-hover);
}
.lux-tile.on > button:active {
  background-color: var(--lux-shade-active);
}
/* White, with the color still around it: at the edge it's lost on a light
   pane. */
.lux-tile.on > button:focus:focus-visible,
.lux-dialog .destructive-action:focus:focus-visible {
  outline-color: white;
  outline-offset: -4px;
}
.lux-tile.on .lux-dim {
  opacity: 1;
}
.lux-tile > button:first-child {
  padding: 0 4px 0 13px;
  border-top-left-radius: var(--lux-card-radius);
  border-bottom-left-radius: var(--lux-card-radius);
}
.lux-tile > button:last-child {
  border-top-right-radius: var(--lux-card-radius);
  border-bottom-right-radius: var(--lux-card-radius);
}
/* The arrow is a part of its own, with a line before it. */
.lux-tile > .lux-arrow {
  min-width: 32px;
  background-image: image(var(--lux-line));
  background-size: 1px 28px;
  background-position: left center;
  background-repeat: no-repeat;
}
.lux-tile.on > .lux-arrow {
  background-image: image(rgb(255 255 255 / 35%));
}

/* Points down while what it opens is open. */
.lux-arrow > image {
  transition: -gtk-icon-transform 200ms cubic-bezier(0.25, 0.46, 0.45, 0.94);
}
.lux-arrow.open > image {
  -gtk-icon-transform: rotate(90deg);
}

/* What a tile or button opens, under it. */
.lux-details {
  padding: 3px;
  margin-top: 8px;
}
.lux-details .heading {
  font-size: 0.886rem;
}
.lux-details separator {
  margin: 0 9px 0 10px;
  background-color: var(--lux-line);
}

/* dialog.rs */
.lux-dialog {
  min-width: 340px;
  padding: 20px;
  margin: 24px;
}
.lux-dialog > .lux-fill {
  padding: 9px 12px;
}
.lux-dialog .lux-button {
  min-height: 34px;
}
.lux-dialog .destructive-action {
  background-color: var(--destructive-bg-color);
  color: var(--destructive-fg-color);
}
.lux-dialog .destructive-action:hover {
  background-image: image(var(--lux-shade-hover));
}
.lux-dialog .destructive-action:active {
  background-image: image(var(--lux-shade-active));
}

/* OSD (osd.rs): a pill of the shared surface over a transparent window. */
.lux-osd {
  border-radius: var(--lux-round);
  padding: 12px 20px;
  margin: 16px;
  min-width: 220px;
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
    lux_shell::surface::load();
    lux_shell::surface::add_css(CSS);
}
