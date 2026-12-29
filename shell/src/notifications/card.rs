//! A notification as a card: who sent it and when, its title and a line of
//! its text, and small buttons to expand and to close it. Expanded, it shows
//! the whole text and its actions. A banner is one, and stays the same one when
//! the pane opens.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use lux_shell::icons;
use lux_shell::surface::{PADDING, WIDTH as PANE};

use crate::image::Picture;
use crate::markup;
use crate::notification::Notification;
use crate::reply::{Draft, Field};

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
    /// In the pane: expanded with its button.
    Pane,
    /// Expanded while the pointer or the keyboard focus is on it.
    Banner,
}

/// What the user does with a card's buttons.
pub enum Act {
    /// The action with this key.
    Run(String),
    /// Open the field for an answer, or change what's in it.
    Write(Draft),
    /// Leave it, and forget the text.
    StopWriting,
    Send(String),
}

#[derive(Clone)]
pub struct Card {
    pub root: gtk::Overlay,
    pub main: gtk::Button,
    pub expand: gtk::Button,
    pub close: gtk::Button,
    pub time: gtk::Label,
    /// The field for an answer, open or not.
    pub reply: Option<Field>,
    parts: Rc<Parts>,
}

/// What changes in a card.
struct Parts {
    card: gtk::Box,
    main: gtk::Button,
    expand: gtk::Button,
    close: gtk::Button,
    body: Option<gtk::Label>,
    /// The body's text, as Pango markup.
    markup: String,
    actions: Option<gtk::Revealer>,
    app: String,
    /// What a screen reader says.
    spoken: String,
    critical: bool,
    /// There's more to see than when it isn't expanded.
    hides_some: bool,
    place: Cell<Place>,
    open: Cell<bool>,
    more: Cell<usize>,
}

impl Card {
    /// How many others are stacked under this one.
    pub fn more(&self) -> usize {
        self.parts.more.get()
    }

    /// Stack so many others under it. Then the button to expand and a click
    /// are up to the caller: they show the others.
    pub fn set_more(&self, more: usize) {
        let before = self.more();
        if before != more {
            self.parts.set_more(more);
            if more == 0 && self.parts.critical {
                self.parts.show(true);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.parts.open.get()
    }

    /// Show one line, or all of it.
    pub fn show(&self, all: bool) {
        self.parts.show(all);
    }

    /// It was a banner and is in the pane now. It stays as it is, with the
    /// pointer on it or not, and gets the button to expand.
    pub fn settle(&self) {
        self.parts.place.set(Place::Pane);
        self.parts.update_expand();
    }
}

impl Parts {
    /// One line, or all of it.
    fn show(&self, all: bool) {
        self.set_open(all);
        self.update_expand();
    }

    fn set_open(&self, all: bool) {
        self.open.set(all);
        if let Some(body) = &self.body {
            body.set_wrap(all);
            body.set_lines(if all { 10 } else { 1 });
            // Cut to a natural width, one line would be as high as the font's own.
            body.set_max_width_chars(if all { 1 } else { -1 });
            if all {
                body.set_markup(&self.markup);
            } else {
                body.set_markup(&self.markup.replace('\n', " "));
            }
        }
        if let Some(actions) = &self.actions {
            actions.set_reveal_child(all);
        }
    }

    fn update_expand(&self) {
        let more = self.more.get() > 0;
        let less = self.open.get() && !more;
        self.expand.set_icon_name(if less {
            "pan-up-symbolic"
        } else {
            "pan-down-symbolic"
        });
        set_label(&self.expand, if less { "Show Less" } else { "Show More" });
        let in_pane = self.place.get() == Place::Pane;
        self.expand
            .set_visible(in_pane && (more || self.hides_some));
    }

    fn set_more(&self, more: usize) {
        self.more.set(more);
        // The others' edges peek out under it, two at most.
        for (class, on) in [("one-behind", more == 1), ("two-behind", more > 1)] {
            if on {
                self.card.add_css_class(class);
            } else {
                self.card.remove_css_class(class);
            }
        }
        if more > 0 {
            let spoken = format!("{}. {more} more, press to show them", self.spoken);
            set_label(&self.main, &spoken);
            set_label(&self.close, &format!("Clear {}", self.app));
        } else {
            set_label(&self.main, &self.spoken);
            set_label(&self.close, "Close");
        }
        self.update_expand();
    }
}

/// `more`: see `Card::set_more`. `draft`: an answer the user is writing.
pub fn new(
    item: &Notification,
    more: usize,
    place: Place,
    draft: Option<&Draft>,
    act: impl Fn(Act) + 'static,
) -> Card {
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

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("lux-card");
    card.add_css_class("lux-surface");
    if item.critical {
        card.add_css_class("critical");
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
    let actions = item.live.then(|| actions(item, draft, Rc::new(act)));
    let (actions, field) = match actions {
        Some(actions) => (Some(actions.root), actions.field),
        None => (None, None),
    };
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

    let hides_some = item.live && (!item.actions.is_empty() || item.reply.is_some())
        || plain.contains('\n')
        || main.create_pango_layout(Some(&plain)).pixel_size().0 > room;
    let parts = Rc::new(Parts {
        card,
        main: main.clone(),
        expand: expand.clone(),
        close: close.clone(),
        body,
        markup: item.body.clone(),
        actions,
        app: item.app.name.clone(),
        spoken,
        critical: item.critical,
        hides_some,
        place: Cell::new(place),
        open: Cell::new(false),
        more: Cell::new(0),
    });
    let writing = field.as_ref().is_some_and(Field::is_open);
    parts.set_open(writing || item.critical && more == 0);
    parts.set_more(more);
    let weak = Rc::downgrade(&parts);
    expand.connect_clicked(move |_| {
        if let Some(parts) = weak.upgrade().filter(|parts| parts.more.get() == 0) {
            parts.show(!parts.open.get());
        }
    });
    if place == Place::Banner && hides_some && !item.critical {
        let (weak, field) = (Rc::downgrade(&parts), field.clone());
        while_in_use(&root, move |on| {
            let banner = |parts: &Rc<Parts>| parts.place.get() == Place::Banner;
            if let Some(parts) = weak.upgrade().filter(banner) {
                parts.show(on || field.as_ref().is_some_and(Field::is_open));
            }
        });
    }
    delete_closes(&root, &close);
    Card {
        root,
        main,
        expand,
        close,
        time,
        reply: field,
        parts,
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
        Picture::Icon(icon) => gtk::Image::from_gicon(&icons::app_icon(icon)),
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

struct Actions {
    root: gtk::Revealer,
    field: Option<Field>,
}

/// The action buttons, in a row that slides open. "Reply" puts a field in
/// their place.
fn actions(item: &Notification, draft: Option<&Draft>, act: Rc<dyn Fn(Act)>) -> Actions {
    let count = item.actions.len() + usize::from(item.reply.is_some());
    let row = gtk::FlowBox::new();
    row.add_css_class("lux-actions");
    row.set_selection_mode(gtk::SelectionMode::None);
    row.set_homogeneous(true);
    row.set_max_children_per_line(count.clamp(1, 3) as u32);
    row.set_min_children_per_line(count.clamp(1, 2) as u32);
    row.set_column_spacing(6);
    row.set_row_spacing(6);
    let add = |text: &str| {
        let label = gtk::Label::new(Some(text));
        label.set_ellipsize(pango::EllipsizeMode::End);
        let button = gtk::Button::new();
        button.add_css_class("lux-button");
        button.set_child(Some(&label));
        // The focus goes to the button, not to the box around it.
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&button));
        row.append(&child);
        button
    };
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let field = item.reply.as_ref().map(|reply| {
        let button = add(&reply.label);
        let field = Field::new(reply, draft.unwrap_or(&Draft::default()), Rc::clone(&act));
        field.root.set_visible(draft.is_some());
        row.set_visible(draft.is_none());
        content.append(&field.root);
        let (open, start) = (field.clone(), Rc::clone(&act));
        button.connect_clicked(glib::clone!(
            #[weak]
            row,
            move |_| {
                // First, so that the window can have the keyboard.
                start(Act::Write(open.draft()));
                open.root.set_visible(true);
                row.set_visible(false);
                open.focus();
            }
        ));
        let (stop, root) = (Rc::clone(&act), &field.root);
        field.connect_stop(glib::clone!(
            #[weak]
            row,
            #[weak]
            root,
            #[weak]
            button,
            move || {
                row.set_visible(true);
                root.set_visible(false);
                button.grab_focus();
                stop(Act::StopWriting);
            }
        ));
        field
    });
    for (key, text) in &item.actions {
        let button = add(if text.is_empty() { key } else { text });
        let (act, key) = (Rc::clone(&act), key.clone());
        button.connect_clicked(move |_| act(Act::Run(key.clone())));
    }
    row.set_visible(row.is_visible() && count > 0);
    content.append(&row);
    let root = gtk::Revealer::new();
    root.set_child(Some(&content));
    Actions { root, field }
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
        move |keys, key, _, _| {
            let focus = keys.widget().and_then(|card| card.root()?.focus());
            let writing = focus.is_some_and(|focus| focus.is::<gtk::Text>());
            if !writing && matches!(key, gdk::Key::Delete | gdk::Key::BackSpace) {
                close.emit_clicked();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    root.add_controller(keys);
}
