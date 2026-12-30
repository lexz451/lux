//! The shell's own CSS, on top of libadwaita's stylesheet and the generated
//! gtk.css (whose CSS variables it uses). Loaded at application priority.

use gtk::glib;

/// One of the panel's own symbols (`assets/`), in the color of its text.
pub fn asset_icon(svg: &'static [u8]) -> gtk::Image {
    let icon = gtk::Svg::from_bytes(&glib::Bytes::from_static(svg));
    gtk::Image::from_paintable(Some(&icon))
}

const CSS: &str = "
/* Behind the wallpaper (background.rs): a gradient from the accent color, dark
   enough for the panel's white text. */
window.lux-background {
  background-color: black;
  background-image: linear-gradient(
    to bottom right,
    color-mix(in srgb, var(--accent-bg-color) 45%, black),
    color-mix(in srgb, var(--accent-bg-color) 20%, black)
  );
}

/* Transparent panel over the background. legible.rs picks its look by the
   wallpaper behind it: white text, .black, or .solid, which it also is over
   a window under it. The fills are for buttons under the pointer and open ones. */
window.lux-panel {
  --lux-bar-hover: color-mix(in srgb, currentColor 12%, transparent);
  --lux-bar-open: color-mix(in srgb, currentColor 18%, transparent);
  background: none;
  color: white;
  text-shadow: 0 1px 2px rgb(0 0 0 / 30%);
  -gtk-icon-shadow: 0 1px 2px rgb(0 0 0 / 30%);
  transition: background-color 200ms ease-out, color 200ms ease-out;
}
window.lux-panel.black,
window.lux-panel.solid {
  --lux-bar-hover: color-mix(in srgb, currentColor 8%, transparent);
  --lux-bar-open: color-mix(in srgb, currentColor 12%, transparent);
  text-shadow: none;
  -gtk-icon-shadow: none;
}
window.lux-panel.black {
  color: rgb(0 0 6);
}
/* On a picture that is neither dark nor bright, fills of the text's color
   would make the text hard to read. */
window.lux-panel.opposite {
  --lux-bar-hover: rgb(0 0 6 / 12%);
  --lux-bar-open: rgb(0 0 6 / 18%);
}
window.lux-panel.black.opposite {
  --lux-bar-hover: rgb(255 255 255 / 12%);
  --lux-bar-open: rgb(255 255 255 / 18%);
}

/* A surface like the others while what's behind can be blurred, else a header
   bar's color. */
window.lux-panel.solid {
  background-color: var(--lux-bar-surface);
  backdrop-filter: var(--lux-glass);
  color: var(--window-fg-color);
}

/* The rules for the bar itself name its buttons by their place in the bar
   (.lux-bar > box > button, the tray's buttons), because
   popovers opened from the panel, like the tray's menus, are its descendants
   in CSS too. */

/* The command center button holds the battery percentage: plain text, not
   libadwaita's bold button labels. */
.lux-bar > box > button label {
  font-weight: normal;
}

/* All icons in the bar alike, also beside text. Below the button's own box, so not
   in menus that open from it. */
.lux-bar > box > button > image,
.lux-bar > box > button > box image,
.lux-bar > box > .lux-tray > button image {
  -gtk-icon-size: 18px;
}
/* The battery, in a box with its percentage: lower than the others at the same width. */
.lux-bar > box > .lux-status > box > box > image {
  -gtk-icon-size: 20px;
}
/* Apps' own have space around them in the picture: at 20px they look as large. */
.lux-bar > box > .lux-tray > button:not(.toggle) > image {
  -gtk-icon-size: 20px;
}

/* Panel buttons: 24px high, 4px apart and 6px from the bar's ends. The 3px
   around them are a see-through border, so that a click at the screen's edge
   counts; the corner is that border's, and 9px inside it. */
.lux-bar > box > button,
.lux-bar > box > .lux-tray > button {
  min-height: 24px;
  min-width: 0;
  padding: 0 9px;
  margin: 0 -1px;
  border: 3px solid transparent;
  border-radius: 12px;
  background-clip: padding-box;
  outline-offset: -5px;
}
/* The first and the last reach the screen's edge, and its corners (corner.rs). */
.lux-bar > box > .lux-apps {
  margin-left: 0;
  border-left-width: 6px;
  border-radius: 15px 12px 12px 15px / 12px;
}
.lux-bar > box > .lux-clock {
  margin-right: 0;
  border-right-width: 6px;
  border-radius: 12px 15px 15px 12px / 12px;
}
/* What's playing (media/item.rs), with its picture closer to the edge. */
.lux-bar > box > .lux-playing {
  padding: 0 8px 0 4px;
}
.lux-bar > box > .lux-playing .lux-small-cover {
  -gtk-icon-size: 18px;
  border-radius: 4px;
}
/* The agents' face (agents_pane/), in the accent color when one needs the user. */
.lux-bar > box > .lux-agents {
  padding: 0 7px;
}
.lux-bar > box > .lux-agents.asking {
  background-color: var(--accent-bg-color);
  color: var(--lux-on-accent);
  text-shadow: none;
}
.lux-bar > box > .lux-agents.asking:hover {
  background-color: color-mix(in srgb, var(--accent-bg-color) 85%, black);
}
.lux-bar > box > button:hover,
.lux-bar > box > .lux-tray > button:hover {
  background-color: var(--lux-bar-hover);
}
.lux-bar > box > button:active,
.lux-bar > box > button:checked,
.lux-bar > box > .lux-tray > button:active,
.lux-bar > box > .lux-tray > button:checked {
  background-color: var(--lux-bar-open);
}

/* A recording (recording.rs) or a capture (sharing.rs): red, to be noticed. */
.lux-bar > box > .lux-recording {
  background-color: var(--error-bg-color);
  color: var(--lux-on-accent);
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
  color: var(--lux-on-accent);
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
/* Dark, with the color still around it: at the edge it's lost on the pane. */
.lux-tile.on > button:focus:focus-visible,
.lux-dialog .destructive-action:focus:focus-visible {
  outline-color: var(--lux-on-accent);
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
  background-image: image(color-mix(in srgb, var(--lux-on-accent) 35%, transparent));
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

/* One of a few, side by side: the noise control of AirPods (command_center/pods.rs). */
.lux-choices {
  margin: 2px 7px 7px 7px;
  background-color: var(--lux-fill);
  border-radius: var(--lux-button-radius);
}
.lux-choices > button {
  min-height: 30px;
  min-width: 0;
  padding: 0 8px;
  background: none;
  box-shadow: none;
  border-radius: var(--lux-button-radius);
  font-size: 0.886rem;
  font-weight: normal;
}
.lux-choices > button:hover {
  background-color: var(--lux-fill);
}
.lux-choices > button:checked {
  background-color: var(--accent-bg-color);
  color: var(--lux-on-accent);
}

/* Tray icons without room in the bar (tray/area.rs). */
.lux-folded > button {
  min-width: 32px;
  min-height: 32px;
  padding: 0;
}

/* What's playing: its pane (media/pane.rs), and the command center's card. */
.lux-music {
  padding: 10px;
}
.lux-music .title {
  font-weight: 600;
  font-size: 1rem;
}
.lux-music > scale {
  padding: 6px 0 0;
}
.lux-music > scale > trough > slider {
  min-width: 12px;
  min-height: 12px;
  margin: -5px;
}
.lux-music > scale:focus:focus-visible > trough > slider {
  outline-color: var(--accent-color);
}
.lux-music .lux-button.flat {
  min-width: 36px;
  min-height: 36px;
}
.lux-other-player {
  padding: 6px 8px 6px 14px;
}
.lux-other-player .title {
  font-size: 0.886rem;
  font-weight: 600;
}
.lux-other-player .lux-button.flat {
  min-width: 32px;
  min-height: 32px;
}
.lux-media {
  padding: 8px;
}
.lux-media .title {
  font-size: 0.955rem;
  font-weight: 600;
}
.lux-cover {
  border-radius: var(--lux-button-radius);
}
.lux-media .lux-button.flat {
  min-width: 32px;
  min-height: 32px;
}

/* The agents' pane (agents_pane/). */
.lux-agents-list > .lux-row {
  min-height: 48px;
}
.lux-agents-list .title {
  font-weight: 600;
}
.lux-agents-list .asking .lux-face {
  color: var(--accent-color);
}

/* The weather's pane (weather_pane.rs). */
.lux-weather-now {
  padding: 6px 8px 4px;
}
.lux-weather-now .large {
  font-size: 2.4rem;
  font-weight: 300;
}
.lux-weather-now .heading {
  font-size: 1rem;
}
.lux-weather-hours {
  padding: 9px 4px;
  font-size: 0.886rem;
}
.lux-weather-days {
  padding: 5px 12px;
  font-size: 0.886rem;
}
.lux-weather-days > box {
  min-height: 28px;
}
.lux-weather-foot {
  padding-left: 10px;
}
.lux-weather-foot link {
  color: inherit;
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
.lux-dialog .lux-names .lux-button {
  min-height: 26px;
}
.lux-dialog .destructive-action {
  background-color: var(--destructive-bg-color);
  color: var(--lux-on-accent);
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
    lux_shell::surface::follow_glass();
    lux_shell::surface::add_css(CSS);
}

#[cfg(test)]
mod tests {
    use super::CSS;
    use crate::tray;

    /// Or the bar gets wider than a narrow screen, instead of folding the tray.
    #[test]
    fn the_tray_knows_its_icons_size() {
        let size = tray::ICON - 22;
        let rule = format!("button:not(.toggle) > image {{\n  -gtk-icon-size: {size}px;");
        assert!(CSS.contains(&rule));
    }
}
