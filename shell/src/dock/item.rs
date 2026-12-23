//! One app in the dock: its icon, running dot, badge and progress bar.

use std::cell::{Cell, RefCell};

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use lux_shell::toplevels::Window;

use crate::badges::{Update, count_text};
use crate::{layout, trash};

pub struct Item {
    /// Its desktop file ID, `window:<app ID>` for a window without one, or
    /// `trash::ID`.
    pub id: String,
    pub app: Option<DesktopAppInfo>,
    pub name: String,
    pub widget: gtk::Box,
    pub windows: RefCell<Vec<Window>>,
    image: gtk::Image,
    /// For the trash: whether something is in it.
    pub full: Cell<bool>,
    /// Shown while the app has windows.
    dot: gtk::Box,
    badge: gtk::Label,
    progress: gtk::ProgressBar,
    /// Counts this item's launches, so an old one's timeout is ignored.
    starts: Cell<u32>,
}

impl Item {
    pub fn new(id: &str, app: Option<DesktopAppInfo>, window_name: &str, icon_size: i32) -> Item {
        let name = match &app {
            Some(app) => app.display_name().to_string(),
            None if window_name.is_empty() => "Unknown app".into(),
            None => window_name.into(),
        };

        let image = gtk::Image::new();
        image.add_css_class("app");
        let badge = gtk::Label::new(None);
        badge.add_css_class("lux-dock-badge");
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::Start);
        badge.set_visible(false);
        let progress = gtk::ProgressBar::new();
        progress.set_valign(gtk::Align::End);
        progress.set_visible(false);
        for margin in [
            gtk::prelude::WidgetExt::set_margin_start,
            gtk::prelude::WidgetExt::set_margin_end,
            gtk::prelude::WidgetExt::set_margin_bottom,
        ] {
            margin(&progress, 5);
        }
        let icon = gtk::Overlay::new();
        icon.add_css_class("icon");
        icon.set_child(Some(&image));
        icon.add_overlay(&badge);
        icon.add_overlay(&progress);

        // Transparent rather than hidden without windows, to keep its room.
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("lux-dock-dot");
        dot.set_halign(gtk::Align::Center);
        dot.set_size_request(layout::DOT, layout::DOT);
        dot.set_opacity(0.0);

        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(layout::DOT_MARGIN)
            .accessible_role(gtk::AccessibleRole::Button)
            .margin_start(layout::ITEM_PADDING)
            .margin_end(layout::ITEM_PADDING)
            .margin_bottom(layout::DOT_MARGIN)
            .valign(gtk::Align::End)
            .build();
        widget.add_css_class("lux-dock-item");
        widget.update_property(&[gtk::accessible::Property::Label(&name)]);
        widget.append(&icon);
        widget.append(&dot);

        let item = Item {
            id: id.to_owned(),
            app,
            name,
            widget,
            windows: RefCell::default(),
            image,
            full: Cell::new(false),
            dot,
            badge,
            progress,
            starts: Cell::new(0),
        };
        item.load_icon(icon_size);
        item
    }

    /// Load the icon once, at the largest size it's shown at, so growing it
    /// only scales a texture.
    pub fn load_icon(&self, icon_size: i32) {
        let size = icon_size + layout::growth(icon_size);
        let theme = gtk::IconTheme::for_display(&self.widget.display());
        let icon = self.app.as_ref().and_then(|app| app.icon());
        let paintable = match icon {
            Some(icon) => theme.lookup_by_gicon(
                &icon,
                size,
                self.widget.scale_factor(),
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            ),
            None => theme.lookup_icon(
                match self.id.as_str() {
                    trash::ID if self.full.get() => "user-trash-full",
                    trash::ID => "user-trash",
                    _ => "application-x-executable",
                },
                &[],
                size,
                self.widget.scale_factor(),
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            ),
        };
        self.image.set_paintable(Some(&paintable));
        self.set_size(icon_size);
    }

    pub fn is_trash(&self) -> bool {
        self.id == trash::ID
    }

    pub fn set_full(&self, full: bool, icon_size: i32) {
        if self.full.replace(full) != full {
            self.load_icon(icon_size);
        }
    }

    pub fn set_size(&self, size: i32) {
        self.image.set_pixel_size(size);
    }

    pub fn icon(&self) -> Option<gtk::gdk::Paintable> {
        self.image.paintable()
    }

    pub fn size(&self) -> i32 {
        self.image.pixel_size()
    }

    pub fn set_windows(&self, windows: Vec<Window>) {
        if windows.len() > self.windows.borrow().len() {
            self.widget.remove_css_class("starting");
        }
        if windows.iter().any(Window::is_active) {
            self.widget.remove_css_class("urgent");
        }

        self.dot
            .set_opacity(if windows.is_empty() { 0.0 } else { 1.0 });
        self.windows.replace(windows);
    }

    /// Bounce until a window appears, or for a while if none does.
    pub fn started(&self) {
        self.widget.add_css_class("starting");
        let start = self.starts.get().wrapping_add(1);
        self.starts.set(start);
    }

    /// End the bounce of the launch `started` counted as `start`.
    pub fn start_ended(&self, start: u32) {
        if self.starts.get() == start {
            self.widget.remove_css_class("starting");
        }
    }

    pub fn start_count(&self) -> u32 {
        self.starts.get()
    }

    pub fn update(&self, update: &Update) {
        if let Some(count) = update.count {
            self.badge.set_text(&count_text(count));
        }
        if let Some(visible) = update.count_visible {
            self.badge.set_visible(visible);
        }
        if let Some(progress) = update.progress {
            self.progress.set_fraction(progress.clamp(0.0, 1.0));
        }
        if let Some(visible) = update.progress_visible {
            self.progress.set_visible(visible);
        }
        if let Some(urgent) = update.urgent {
            self.set_class("urgent", urgent);
        }
    }

    pub fn set_class(&self, class: &str, on: bool) {
        if on {
            self.widget.add_css_class(class);
        } else {
            self.widget.remove_css_class(class);
        }
    }
}
