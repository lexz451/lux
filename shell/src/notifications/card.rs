//! A notification as a card of glass: a button (the icon, the text, the
//! picture), its actions, and a close button on the corner. The last two show
//! while the pointer or the keyboard focus is on the card. Banners and the
//! pane both use it.

use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use crate::image::Picture;
use crate::markup;
use crate::notification::Notification;

/// A card's width, and the room around it: for its shadow, and for the close
/// button, which sticks out.
pub const WIDTH: i32 = 344;
pub const GAP: i32 = 10;

#[derive(Clone)]
pub struct Card {
    pub root: gtk::Overlay,
    pub main: gtk::Button,
    pub close: gtk::Button,
    pub time: gtk::Label,
}

/// `more`: how many others are stacked under this one. `brief`: the body is
/// one paragraph of a few lines.
pub fn new(item: &Notification, more: usize, brief: bool, act: impl Fn(&str) + 'static) -> Card {
    let title = label(&item.title, "heading");
    title.set_ellipsize(pango::EllipsizeMode::End);
    title.set_hexpand(true);
    let time = label("", "lux-caption");
    let first = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    first.append(&title);
    first.append(&time);

    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_valign(gtk::Align::Center);
    text.append(&first);
    if !item.body.is_empty() {
        let body = label("", "lux-body");
        if brief {
            body.set_markup(&item.body.replace('\n', " "));
        } else {
            body.set_markup(&item.body);
        }
        body.set_wrap(true);
        body.set_wrap_mode(pango::WrapMode::WordChar);
        body.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        body.set_max_width_chars(1);
        body.set_hexpand(true);
        body.set_ellipsize(pango::EllipsizeMode::End);
        body.set_lines(if brief { 4 } else { 10 });
        text.append(&body);
    }
    if more > 0 {
        text.append(&label(&format!("{more} more"), "lux-caption"));
    }

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&icon(item));
    content.append(&text);
    if let Some(picture) = &item.image {
        let image = image(picture, 40);
        image.add_css_class("lux-picture");
        image.set_overflow(gtk::Overflow::Hidden);
        image.set_valign(gtk::Align::Center);
        content.append(&image);
    }

    let main = gtk::Button::new();
    main.add_css_class("flat");
    main.add_css_class("lux-card-main");
    main.set_child(Some(&content));
    let mut spoken = format!("{}: {}", item.app.name, item.title);
    let body = markup::plain(&item.body);
    if !body.is_empty() {
        spoken = format!("{spoken}. {body}");
    }
    if more > 0 {
        spoken = format!("{spoken}. {more} more, press to show them");
    }
    set_label(&main, &spoken);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("lux-card");
    if item.critical {
        card.add_css_class("critical");
    }
    card.set_size_request(WIDTH, -1);
    card.append(&main);

    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("lux-close");
    close.set_halign(gtk::Align::Start);
    close.set_valign(gtk::Align::Start);

    // An alert, so that screen readers read a banner when it shows.
    let root = gtk::Overlay::builder()
        .accessible_role(gtk::AccessibleRole::Alert)
        .build();
    set_label(&root, &item.title);
    root.set_child(Some(&card));
    root.add_overlay(&close);

    let actions = actions(item, act).filter(|_| more == 0);
    if let Some(actions) = &actions {
        card.append(actions);
    }
    reveal(&root, &close, actions, item.critical);
    delete_closes(&root, &close);
    Card {
        root,
        main,
        close,
        time,
    }
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

pub fn set_label(widget: &impl IsA<gtk::Accessible>, text: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(text)]);
}

fn icon(item: &Notification) -> gtk::Image {
    let image = match &item.icon {
        Some(picture) => image(picture, 36),
        None => {
            let name = if item.critical {
                "dialog-warning-symbolic"
            } else {
                "preferences-system-notifications-symbolic"
            };
            let image = gtk::Image::from_icon_name(name);
            image.set_pixel_size(20);
            image.set_size_request(36, 36);
            image.add_css_class("lux-no-icon");
            image
        }
    };
    image.set_valign(gtk::Align::Center);
    image
}

fn image(picture: &Picture, size: i32) -> gtk::Image {
    let image = match picture {
        Picture::Icon(icon) => gtk::Image::from_gicon(icon),
        Picture::Pixels(pixels) => {
            let format = if pixels.has_alpha() {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            };
            gtk::Image::from_paintable(Some(&gdk::MemoryTexture::new(
                pixels.width(),
                pixels.height(),
                format,
                &pixels.read_pixel_bytes(),
                pixels.rowstride() as usize,
            )))
        }
    };
    image.set_pixel_size(size);
    image
}

/// The action buttons, in a row that slides open.
fn actions(item: &Notification, act: impl Fn(&str) + 'static) -> Option<gtk::Revealer> {
    // One that expired has no app waiting for them.
    if item.actions.is_empty() || !item.live {
        return None;
    }
    let act = std::rc::Rc::new(act);
    let row = gtk::FlowBox::new();
    row.add_css_class("lux-actions");
    row.set_selection_mode(gtk::SelectionMode::None);
    row.set_homogeneous(true);
    row.set_max_children_per_line(item.actions.len().min(3) as u32);
    row.set_min_children_per_line(item.actions.len().min(2) as u32);
    row.set_column_spacing(6);
    row.set_row_spacing(6);
    for (key, text) in &item.actions {
        let text = if text.is_empty() { key } else { text };
        let label = gtk::Label::new(Some(text));
        label.set_ellipsize(pango::EllipsizeMode::End);
        let button = gtk::Button::new();
        button.set_child(Some(&label));
        let (act, key) = (std::rc::Rc::clone(&act), key.clone());
        button.connect_clicked(move |_| act(&key));
        // The focus goes to the button, not to the box around it.
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&button));
        row.append(&child);
    }
    // The row asks for room for its whole labels: never more than the card's
    // width, or a long one would widen the card. They end in dots instead.
    let clamp = adw::Clamp::new();
    clamp.set_unit(adw::LengthUnit::Px);
    clamp.set_maximum_size(WIDTH);
    clamp.set_child(Some(&row));
    let revealer = gtk::Revealer::new();
    revealer.set_child(Some(&clamp));
    Some(revealer)
}

/// Show the close button and the actions while the card is in use; a
/// critical one always shows its actions.
fn reveal(
    root: &gtk::Overlay,
    close: &gtk::Button,
    actions: Option<gtk::Revealer>,
    critical: bool,
) {
    let pointer = gtk::EventControllerMotion::new();
    let focus = gtk::EventControllerFocus::new();
    let update = std::rc::Rc::new(glib::clone!(
        #[weak]
        root,
        #[weak]
        close,
        #[weak]
        pointer,
        #[weak]
        focus,
        move || {
            // Opening the pane focuses a card too; only the keyboard counts.
            let keyboard = root
                .root()
                .and_downcast::<gtk::Window>()
                .is_some_and(|window| window.gets_focus_visible());
            let on = pointer.contains_pointer() || (focus.contains_focus() && keyboard);
            if on {
                close.add_css_class("shown");
            } else {
                close.remove_css_class("shown");
            }
            if let Some(actions) = &actions {
                actions.set_reveal_child(on || critical);
            }
        }
    ));
    update();
    let again = std::rc::Rc::clone(&update);
    pointer.connect_contains_pointer_notify(move |_| again());
    focus.connect_contains_focus_notify(move |_| update());
    root.add_controller(pointer);
    root.add_controller(focus);
}

fn delete_closes(root: &gtk::Overlay, close: &gtk::Button) {
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        close,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            if matches!(key, gdk::Key::Delete | gdk::Key::BackSpace) {
                close.emit_clicked();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    root.add_controller(keys);
}
