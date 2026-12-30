//! The banners' and the pane's own CSS, on top of what Lux's surfaces share
//! (`lux_shell::surface`).

const CSS: &str = "
.lux-dot {
  background: rgb(0 0 0 / 1%);
}
.lux-card-main {
  padding: 9px 12px 10px 12px;
  background: none;
  border-radius: inherit;
  font-weight: normal;
}
.lux-app {
  font-weight: 600;
}
.lux-picture {
  border-radius: var(--lux-button-radius);
}

.lux-actions {
  padding: 0 12px 12px 12px;
}
.lux-actions flowboxchild {
  padding: 0;
}

.lux-reply {
  padding: 0 12px 12px 12px;
}
.lux-reply > button {
  min-width: 56px;
}

/* A card is a surface by itself, over whatever the desktop shows. The next
   ones in a stack are behind it: its own shape as a shadow, narrower and
   further down, each a little darker. A shadow isn't drawn under the card,
   which is see-through. */
.lux-card {
  --outline: var(--lux-edge);
  --second: 0 0 transparent;
  --third: 0 0 transparent;
  box-shadow: var(--outline), var(--second), var(--third), var(--lux-shadow);
  transition: box-shadow 150ms ease-out, margin-bottom 150ms ease-out;
}
.lux-card.critical {
  --outline: inset 0 0 0 1.5px var(--error-bg-color);
}
.lux-card.one-behind,
.lux-card.two-behind {
  --second: 0 10px 0 -4px color-mix(in srgb, var(--window-fg-color) 10%, var(--lux-surface));
  margin-bottom: 6px;
}
.lux-card.two-behind {
  --third: 0 20px 0 -8px color-mix(in srgb, var(--window-fg-color) 20%, var(--lux-surface));
  margin-bottom: 12px;
}
/* The whole card, also with its actions under what is clicked (card.rs). */
.lux-card.hovered,
.lux-button.lux-surface:hover {
  background-image: image(var(--lux-fill));
}
.lux-card.pressed,
.lux-button.lux-surface:active {
  background-image: image(var(--lux-fill-hover));
}

.lux-button.lux-surface {
  background-color: var(--lux-surface);
  border-radius: var(--lux-card-radius);
}
.lux-title {
  padding: 8px 8px 8px 16px;
}
.lux-empty {
  padding: 16px;
  color: color-mix(in srgb, currentColor 75%, transparent);
}

.lux-calendar {
  padding: 8px;
}
.lux-calendar > .header {
  padding-bottom: 4px;
  font-weight: 600;
}
.lux-calendar button {
  min-width: 28px;
  min-height: 28px;
  padding: 0;
  background: none;
  box-shadow: none;
  border-radius: var(--lux-button-radius);
}
.lux-calendar .day-name {
  min-height: 24px;
}
.lux-calendar .day {
  font-weight: normal;
}
/* The columns are 50px wide: the number has the middle 28, and the icon what is left of it,
   up to the digits. */
.lux-calendar .day {
  margin-right: 11px;
}
.lux-calendar .day label {
  min-width: 28px;
}
.lux-calendar .day image {
  -gtk-icon-size: 12px;
  margin: 0 -4px 0 3px;
}
.lux-calendar .day.other-month label,
.lux-calendar .day.other-month image {
  opacity: max(75%, var(--dim-opacity));
}
.lux-calendar .day.chosen {
  background: var(--lux-fill);
}
.lux-calendar button:hover {
  background: var(--lux-fill-hover);
}
.lux-calendar button:active {
  background: var(--lux-fill-active);
}
.lux-calendar .day.today {
  /* Not a gradient: its shader takes GTK 0.15 seconds to compile. */
  background: var(--accent-bg-color);
  color: var(--lux-on-accent);
  font-weight: bold;
}
.lux-calendar .day.today:hover {
  background: color-mix(in srgb, var(--accent-bg-color), #0a0a0a 10%);
}
.lux-calendar .day.today:active {
  background: color-mix(in srgb, var(--accent-bg-color), rgb(0 0 6) 20%);
}
.lux-calendar .dot {
  min-width: 4px;
  min-height: 4px;
  margin-bottom: 2px;
  border-radius: 2px;
  background: var(--accent-bg-color);
}
.lux-calendar .day.chosen .dot {
  background: var(--window-fg-color);
}
.lux-calendar .day.today .dot {
  background: var(--lux-on-accent);
}
/* Inside, it would be lost on the accent color. */
.lux-calendar .day.today:focus:focus-visible {
  outline-offset: 2px;
}

.lux-forecast {
  font-feature-settings: \"tnum\";
  font-weight: normal;
}
.lux-forecast label {
  font-size: 1rem;
}
.lux-forecast .high {
  font-weight: 600;
}

.lux-events {
  margin-top: 8px;
}
.lux-events > .heading {
  margin: 0 6px;
}
.lux-events .none {
  margin: 0 6px 6px 6px;
  opacity: max(75%, var(--dim-opacity));
}
.lux-event {
  background: var(--lux-fill);
  border-radius: var(--lux-card-radius);
}
.lux-calendar .lux-event > button {
  min-height: 48px;
  padding: 0 12px 0 13px;
  border-radius: var(--lux-card-radius);
  font-weight: normal;
}
.lux-calendar .lux-event > button:hover {
  background: var(--lux-fill);
}
.lux-calendar .lux-event > button:active {
  background: var(--lux-fill-hover);
}
.lux-event .title {
  font-size: 0.886rem;
  font-weight: 600;
}
.lux-event .arrow {
  -gtk-icon-size: 14px;
}
.lux-event .details {
  margin: 0 12px 0 13px;
  padding: 10px 0 12px 0;
  border-top: 1px solid var(--lux-line);
}
.lux-event .details .none {
  margin: 0;
}
.lux-calendar .lux-event .lux-button {
  min-height: 30px;
  padding: 0 14px;
  background: var(--lux-fill);
  font-weight: 600;
}
.lux-calendar .lux-event .lux-button:hover {
  background: var(--lux-fill-hover);
}
.lux-calendar .lux-event .lux-button:active {
  background: var(--lux-fill-active);
}
";

pub fn load() {
    lux_shell::surface::load();
    lux_shell::surface::follow_glass();
    lux_shell::surface::add_css(CSS);
}
