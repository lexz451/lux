//! A notification as a card: who sent it and when, its title and a line of
//! its text, and small buttons to expand and to close it. Expanded, it shows
//! the whole text and its actions. Banners and the pane both use it.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use lux_shell::surface::{PADDING, WIDTH as PANE};

use crate::image::Picture;
use crate::markup;
use crate::notification::Notification;

/// A card's width: a pane's, without the room at its sides.
pub const WIDTH: i32 = PANE - 2 * PADDING;
/// Between a card's edge and its text.
const INSET: i32 = 12;
/// Of the app's icon before its name.
const ICON: i32 = 14;
/// Of a picture next to the text.
const PICTURE: i32 = 40;

/// Where a card is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On the pane's surface, expanded with its button.
    Pane,
    /// A surface of its own, expanded while the pointer or the keyboard focus
    /// is on it.
    Banner,
}

#[derive(Clone)]
pub struct Card {
    pub root: gtk::Overlay,
    pub main: gtk::Button,
    pub expand: gtk::Button,
    pub close: gtk::Button,
    pub time: gtk::Label,
}

/// `more`: how many others are stacked under this one. Then expanding is up
/// to the caller: it shows the others.
pub fn new(item: &Notification, more: usize, place: Place, act: impl Fn(&str) + 'static) -> Card {
    let main = gtk::Button::new();
    let expand = small("pan-down-symbolic");
    let close = small("window-close-symbolic");
    let time = label("", "lux-dim");

    let name = label(&item.app.name, "lux-dim");
    name.add_css_class("lux-app");
    name.set_ellipsize(pango::EllipsizeMode::End);
    let first = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    first.append(&icon(item));
    first.append(&name);
    first.append(&time);
    // Room for the small buttons, which lie over the card.
    first.set_margin_end(56);

    let title = label(&item.title, "heading");
    title.set_ellipsize(pango::EllipsizeMode::End);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    text.append(&title);
    let body = (!item.body.is_empty()).then(|| {
        let body = label("", "lux-body");
        body.set_wrap_mode(pango::WrapMode::WordChar);
        body.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        body.set_max_width_chars(1);
        body.set_hexpand(true);
        body.set_ellipsize(pango::EllipsizeMode::End);
        text.append(&body);
        body
    });

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let mut room = WIDTH - 2 * INSET;
    if let Some(picture) = &item.image {
        let image = image(picture, PICTURE);
        image.add_css_class("lux-picture");
        image.set_overflow(gtk::Overflow::Hidden);
        image.set_valign(gtk::Align::Start);
        row.append(&image);
        room -= PICTURE + 10;
    }
    row.append(&text);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 5);
    content.append(&first);
    content.append(&row);

    main.add_css_class("flat");
    main.add_css_class("lux-card-main");
    main.set_child(Some(&content));
    let mut spoken = format!("{}: {}", item.app.name, item.title);
    let plain = markup::plain(&item.body);
    if !plain.is_empty() {
        spoken = format!("{spoken}. {plain}");
    }
    if more > 0 {
        spoken = format!("{spoken}. {more} more, press to show them");
    }
    set_label(&main, &spoken);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("lux-card");
    card.add_css_class(match place {
        Place::Pane => "lux-fill",
        Place::Banner => "lux-surface",
    });
    if item.critical {
        card.add_css_class("critical");
    }
    // The others' edges peek out under it, two at most.
    match more {
        0 => {}
        1 => card.add_css_class("one-behind"),
        _ => card.add_css_class("two-behind"),
    }
    card.set_size_request(WIDTH, -1);
    card.append(&main);
    // What the pointer does to the notification shows on the whole card.
    main.connect_state_flags_changed(glib::clone!(
        #[weak]
        card,
        move |main, _| {
            for (flag, class) in [
                (gtk::StateFlags::PRELIGHT, "hovered"),
                (gtk::StateFlags::ACTIVE, "pressed"),
            ] {
                if main.state_flags().contains(flag) {
                    card.add_css_class(class);
                } else {
                    card.remove_css_class(class);
                }
            }
        }
    ));
    let actions = actions(item, act).filter(|_| more == 0);
    if let Some(actions) = &actions {
        card.append(actions);
    }

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.set_valign(gtk::Align::Start);
    buttons.set_margin_top(7);
    buttons.set_margin_end(7);
    buttons.append(&expand);
    buttons.append(&close);

    // An alert, so that screen readers read a banner when it shows.
    let root = gtk::Overlay::builder()
        .accessible_role(gtk::AccessibleRole::Alert)
        .build();
    set_label(&root, &item.title);
    // Labels ask for room for all of their text: never more than the card's
    // width, or a long one would widen it. They end in dots instead.
    let clamp = adw::Clamp::new();
    clamp.set_unit(adw::LengthUnit::Px);
    clamp.set_maximum_size(WIDTH);
    clamp.set_child(Some(&card));
    root.set_child(Some(&clamp));
    root.add_overlay(&buttons);

    // One line, or all of it.
    let markup = item.body.clone();
    let show = Rc::new(glib::clone!(
        #[weak]
        expand,
        move |all: bool| {
            if let Some(body) = &body {
                body.set_wrap(all);
                body.set_lines(if all { 10 } else { 1 });
                if all {
                    body.set_markup(&markup);
                } else {
                    body.set_markup(&markup.replace('\n', " "));
                }
            }
            if let Some(actions) = &actions {
                actions.set_reveal_child(all);
            }
            expand.set_icon_name(if all {
                "pan-up-symbolic"
            } else {
                "pan-down-symbolic"
            });
            set_label(&expand, if all { "Show Less" } else { "Show More" });
        }
    ));
    show(item.critical && more == 0);
    let hides_some = item.live && !item.actions.is_empty()
        || plain.contains('\n')
        || main.create_pango_layout(Some(&plain)).pixel_size().0 > room;
    expand.set_visible(more > 0 || hides_some);
    if more == 0 && hides_some {
        let all = Rc::new(Cell::new(item.critical));
        match place {
            Place::Pane => {
                expand.connect_clicked(move |_| {
                    all.set(!all.get());
                    show(all.get());
                });
            }
            Place::Banner => {
                expand.set_visible(false);
                if !item.critical {
                    while_in_use(&root, move |on| show(on));
                }
            }
        }
    }
    delete_closes(&root, &close);
    Card {
        root,
        main,
        expand,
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

fn small(icon: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("lux-button");
    button.add_css_class("small");
    button
}

pub fn set_label(widget: &impl IsA<gtk::Accessible>, text: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(text)]);
}

/// The app's icon, small, before its name.
fn icon(item: &Notification) -> gtk::Image {
    if let Some(picture) = &item.icon {
        return image(picture, ICON);
    }
    let icon = gtk::Image::from_icon_name(if item.critical {
        "dialog-warning-symbolic"
    } else {
        "preferences-system-notifications-symbolic"
    });
    icon.set_pixel_size(ICON);
    icon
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
    let act = Rc::new(act);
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
        button.add_css_class("lux-button");
        button.set_child(Some(&label));
        let (act, key) = (Rc::clone(&act), key.clone());
        button.connect_clicked(move |_| act(&key));
        // The focus goes to the button, not to the box around it.
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&button));
        row.append(&child);
    }
    let revealer = gtk::Revealer::new();
    revealer.set_child(Some(&row));
    Some(revealer)
}

/// Tell whether the pointer or the keyboard focus is on the card.
fn while_in_use(root: &gtk::Overlay, tell: impl Fn(bool) + 'static) {
    let pointer = gtk::EventControllerMotion::new();
    let focus = gtk::EventControllerFocus::new();
    let update = Rc::new(glib::clone!(
        #[weak]
        pointer,
        #[weak]
        focus,
        move || tell(pointer.contains_pointer() || focus.contains_focus())
    ));
    let again = Rc::clone(&update);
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
