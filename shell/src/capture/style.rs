//! The picker's and the thumbnail's own CSS, on top of what Lux's surfaces
//! share (`lux_shell::surface`).

const CSS: &str = "
window.lux-capture,
window.lux-thumbnail {
  background: none;
  /* Nothing is blurred behind these: without that, 92% would show it sharp. */
  --lux-surface: var(--lux-base);
}

/* What the shade draws its border with. */
.lux-shade {
  color: var(--accent-bg-color);
}
.lux-shade.record {
  color: var(--error-bg-color);
}

.lux-capture-bar {
  /* With the buttons' corner it makes the bar's. */
  padding: 11px;
  /* Where the dock is, under the shade. */
  margin-bottom: 96px;
}

/* The picture in a thin frame. The margin is room for the shadow. */
.lux-thumbnail-card {
  margin: 18px;
  padding: 3px;
  border-radius: var(--lux-card-radius);
}
.lux-thumbnail-card picture {
  border-radius: var(--lux-button-radius);
}
.lux-thumbnail-card .play {
  background-color: rgb(0 0 0 / 60%);
  color: white;
  border-radius: var(--lux-round);
  padding: 10px;
}
.lux-thumbnail-card .close {
  min-width: 24px;
  min-height: 24px;
  padding: 0;
  margin: 3px;
  border-radius: var(--lux-small-radius);
  -gtk-icon-size: 14px;
}
";

pub fn load() {
    lux_shell::surface::load();
    lux_shell::surface::add_css(CSS);
}
