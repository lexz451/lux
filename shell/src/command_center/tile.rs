//! A quick action tile: a pill with an icon, a title and a subtitle, that
//! turns accent-colored when on. Expandable tiles have an arrow button on
//! the right that opens their details.

use gtk::prelude::*;

#[derive(Clone)]
pub struct Tile {
    root: gtk::Box,
    main: gtk::Button,
    arrow: Option<gtk::Button>,
    icon: gtk::Image,
    subtitle: gtk::Label,
}

impl Tile {
    pub fn new(icon: &str, title: &str, expandable: bool) -> Self {
        let image = gtk::Image::from_icon_name(icon);
        let title = gtk::Label::new(Some(title));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let subtitle = gtk::Label::new(None);
        subtitle.add_css_class("lux-tile-subtitle");
        subtitle.set_xalign(0.0);
        subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);

        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.set_valign(gtk::Align::Center);
        text.append(&title);
        text.append(&subtitle);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        content.append(&image);
        content.append(&text);

        let main = gtk::Button::new();
        main.set_child(Some(&content));
        main.set_hexpand(true);

        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("lux-tile");
        root.add_css_class("linked");
        root.append(&main);

        let arrow = expandable.then(|| {
            let arrow = gtk::Button::from_icon_name("pan-end-symbolic");
            arrow.set_tooltip_text(Some("Show more"));
            root.append(&arrow);
            arrow
        });

        Tile {
            root,
            main,
            arrow,
            icon: image,
            subtitle,
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn set_active(&self, active: bool) {
        for button in std::iter::once(&self.main).chain(&self.arrow) {
            if active {
                button.add_css_class("suggested-action");
            } else {
                button.remove_css_class("suggested-action");
            }
        }
    }

    pub fn set_icon(&self, icon: &str) {
        self.icon.set_icon_name(Some(icon));
    }

    pub fn set_subtitle(&self, text: &str) {
        self.subtitle.set_label(text);
    }

    pub fn set_sensitive(&self, sensitive: bool) {
        self.root.set_sensitive(sensitive);
    }

    pub fn connect_clicked<F: Fn() + 'static>(&self, f: F) {
        self.main.connect_clicked(move |_| f());
    }

    /// The arrow; does nothing on a tile that isn't expandable.
    pub fn connect_expand<F: Fn() + 'static>(&self, f: F) {
        if let Some(arrow) = &self.arrow {
            arrow.connect_clicked(move |_| f());
        }
    }
}
