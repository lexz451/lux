//! The banners' and the pane's own CSS, on top of what Lux's surfaces share
//! (`lux_shell::surface`).

const CSS: &str = "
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

/* The whole card, also with its actions under what is clicked (card.rs). */
.lux-card.hovered {
  background-color: var(--lux-fill-hover);
}
.lux-card.pressed {
  background-color: var(--lux-fill-active);
}

/* The next cards in a stack, behind the first: its own shape as a shadow,
   narrower and further down. A shadow isn't drawn under the card, which is
   see-through. The second is also under the first, which makes that one the
   stronger of the two. */
.lux-card {
  --outline: 0 0 transparent;
  --behind: 0 0 transparent;
  box-shadow: var(--outline), var(--behind);
}
.lux-card.critical {
  --outline: inset 0 0 0 1.5px var(--error-bg-color);
}
.lux-card.one-behind {
  --behind: 0 10px 0 -4px color-mix(in srgb, var(--window-fg-color) 5%, transparent);
  margin-bottom: 6px;
}
.lux-card.two-behind {
  --behind: 0 10px 0 -4px color-mix(in srgb, var(--window-fg-color) 2%, transparent),
    0 20px 0 -8px color-mix(in srgb, var(--window-fg-color) 3%, transparent);
  margin-bottom: 12px;
}
/* A banner: the shared surface, never a stack. */
.lux-card.lux-surface {
  --outline: var(--lux-edge);
  --behind: var(--lux-shadow);
  background-color: var(--lux-surface);
}
.lux-card.lux-surface.critical {
  --outline: inset 0 0 0 1.5px var(--error-bg-color);
}
.lux-card.lux-surface.hovered {
  background-image: image(var(--lux-fill));
}
.lux-card.lux-surface.pressed {
  background-image: image(var(--lux-fill-hover));
}
.lux-empty {
  padding: 18px;
}

.lux-calendar {
  background: none;
  color: inherit;
  border: none;
}
.lux-calendar > header {
  border: none;
  padding-bottom: 4px;
  font-weight: 600;
}
.lux-calendar > header button {
  min-width: 28px;
  min-height: 28px;
  padding: 0;
  border-radius: var(--lux-button-radius);
}
.lux-calendar > header button:hover {
  background-color: var(--lux-fill-hover);
}
.lux-calendar > header button:active {
  background-color: var(--lux-fill-active);
}
.lux-calendar > grid > label.day-name {
  min-height: 24px;
  margin: 0;
  font-size: 0.818rem;
}
.lux-calendar > grid > label.day-number {
  min-width: 0;
  min-height: 28px;
  padding: 0;
  /* As wide as high: 12px, of a seventh of the pane, which is 52 or 53. Less
     with Large Text, or the calendar would widen the pane. */
  margin: 0 calc(26px - 0.955rem);
  border-radius: var(--lux-button-radius);
}
.lux-calendar > grid > label.day-name,
.lux-calendar > grid > label.day-number.other-month {
  color: inherit;
  opacity: max(75%, var(--dim-opacity));
}
.lux-calendar > grid > label.day-number:selected {
  background-color: var(--lux-fill-hover);
  color: inherit;
}
.lux-calendar > grid > label.day-number.today {
  /* Not a gradient: its shader takes GTK 0.15 seconds to compile. */
  background: var(--accent-bg-color);
  color: var(--accent-fg-color);
  font-weight: bold;
  box-shadow: none;
}
/* On the day the arrow keys are at, or on all of them before that. It would
   also stay there while a button above has the focus. */
.lux-calendar > grid {
  padding: 0;
  border-radius: var(--lux-button-radius);
}
.lux-calendar > grid > label:focus {
  outline-width: 0;
}
.lux-calendar:focus-visible > header:not(:focus-within) ~ grid,
.lux-calendar:focus > header:not(:focus-within) ~ grid > label:focus {
  outline: 2px solid var(--accent-color);
}
.lux-calendar:focus > header:not(:focus-within) ~ grid > label.today:focus {
  outline-offset: 2px;
}
";

pub fn load() {
    lux_shell::surface::load();
    lux_shell::surface::add_css(CSS);
}
