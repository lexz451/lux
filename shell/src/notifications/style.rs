//! The banners' and the pane's own CSS, on top of what Lux's surfaces share
//! (`lux_shell::surface`).

const CSS: &str = "
.lux-card-main {
  padding: 9px 12px 11px 12px;
  border-radius: inherit;
  font-weight: normal;
}
.lux-card-main:hover {
  background-color: var(--lux-fill);
}
.lux-card-main:active {
  background-color: var(--lux-fill-hover);
}
/* With its actions under it, a fill would end halfway down the card. */
.lux-card-main:not(:last-child) {
  background: none;
}
.lux-card.critical {
  box-shadow: inset 0 0 0 1.5px var(--error-bg-color);
}
.lux-card.lux-surface {
  border-radius: 20px;
}
.lux-card.lux-surface.critical {
  box-shadow: inset 0 0 0 1.5px var(--error-bg-color), 0 3px 12px rgb(0 0 0 / 22%);
}
.lux-app {
  font-weight: bold;
}
.lux-picture {
  border-radius: 10px;
}

.lux-actions {
  padding: 0 12px 12px 12px;
}
.lux-actions flowboxchild {
  padding: 0;
}
.lux-actions button {
  min-height: 30px;
  padding: 0 10px;
  background-color: var(--lux-fill);
  border-radius: var(--lux-round);
}
.lux-actions button:hover {
  background-color: var(--lux-fill-hover);
}
.lux-actions button:active {
  background-color: var(--lux-fill-active);
}

/* The next cards in a stack, peeking out under the first. */
.lux-edge {
  min-height: 7px;
  border-radius: 0 0 14px 14px;
}
.lux-empty {
  padding: 18px;
}

/* A month, with today in a circle. */
.lux-calendar {
  background: none;
  color: inherit;
  border: none;
}
.lux-calendar > header {
  border: none;
  padding-bottom: 4px;
}
.lux-calendar > header button {
  min-width: 26px;
  min-height: 26px;
  padding: 0;
  border-radius: var(--lux-round);
}
.lux-calendar > grid > label.day-number {
  min-width: 0;
  min-height: 28px;
  padding: 0;
  /* What makes it as wide as high, for the circles: a seventh of the pane. */
  margin: 0 11px;
  border-radius: var(--lux-round);
}
.lux-calendar > grid > label.day-number:selected {
  background-color: color-mix(in srgb, currentColor 14%, transparent);
  color: inherit;
}
.lux-calendar > grid > label.day-number.today {
  /* Not a gradient: its shader takes GTK 0.15 seconds to compile. */
  background: var(--accent-bg-color);
  color: var(--accent-fg-color);
  box-shadow: none;
}
.lux-calendar > grid > label.day-name {
  font-size: smaller;
  opacity: 0.75;
}
";

pub fn load() {
    lux_shell::surface::load();
    lux_shell::surface::add_css(CSS);
}
