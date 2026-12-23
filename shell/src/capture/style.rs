//! The picker's and the thumbnail's own CSS, on top of libadwaita's and the
//! generated gtk.css.

const CSS: &str = "
window.lux-capture,
window.lux-thumbnail {
  background: none;
}

/* What the shade draws its border with. */
.lux-shade {
  color: var(--accent-bg-color);
}
.lux-shade.record {
  color: var(--error-bg-color);
}

.lux-capture-bar {
  background-color: var(--popover-bg-color);
  color: var(--popover-fg-color);
  border-radius: 18px;
  padding: 10px 12px;
  /* Where the dock is, under the shade. */
  margin-bottom: 96px;
  box-shadow: 0 2px 8px rgb(0 0 0 / 25%), 0 0 0 1px rgb(0 0 0 / 6%);
}

/* The picture in a thin frame. The margin is room for the shadow. */
.lux-thumbnail-card {
  margin: 18px;
  padding: 4px;
  border-radius: 12px;
  background-color: var(--popover-bg-color);
  box-shadow: 0 3px 12px rgb(0 0 0 / 35%), 0 0 0 1px rgb(0 0 0 / 10%);
}
.lux-thumbnail-card picture {
  border-radius: 8px;
}
.lux-thumbnail-card .play {
  background-color: rgb(0 0 0 / 60%);
  color: white;
  border-radius: 999px;
  padding: 10px;
}
.lux-thumbnail-card .close {
  min-width: 22px;
  min-height: 22px;
  padding: 0;
  margin: 4px;
  -gtk-icon-size: 12px;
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
