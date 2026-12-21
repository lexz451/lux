//! Command center: the system status icons at the right of the panel
//! (network, battery) are one button, and clicking it opens the
//! command center, as GNOME's quick settings do. None of the icons has a
//! menu of its own.
//!
//! The command center is an opaque popover, as in GNOME. From the top: the
//! power menu; volume, screen brightness and keyboard backlight sliders; and
//! quick action tiles (Wi-Fi, Bluetooth, power mode, dark style, airplane
//! mode, do not disturb), each row followed by its expanded tile's details.
//!
//! Each part reads its state when the command center opens. The controls act
//! on the machine for real, in a nested session too (it shares the host's
//! audio, backlights, NetworkManager, BlueZ and power profiles), except dark
//! style and do not disturb, which would change the host user's GNOME
//! settings and only print there.

mod airplane;
mod bluetooth;
mod brightness;
mod dark_style;
mod do_not_disturb;
mod keyboard;
mod power_mode;
mod tile;
mod volume;
mod wifi;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::{battery, network, power};

/// Reads a part's state again; run each time the command center opens.
type Refresh = Rc<dyn Fn()>;

pub fn button() -> gtk::MenuButton {
    let icons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    icons.append(&network::indicator());
    icons.append(&battery::indicator());

    let details = Details::new();
    // Shared, so airplane mode can refresh everything it changes.
    let refreshes: Rc<RefCell<Vec<Refresh>>> = Rc::default();
    let refresh_all: Refresh = {
        let refreshes = Rc::clone(&refreshes);
        Rc::new(move || {
            for refresh in refreshes.borrow().iter() {
                refresh();
            }
        })
    };

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_width_request(360);
    // The power menu sits at the top right, as in GNOME.
    content.append(&power_row());

    for (row, refresh) in [volume::row(), brightness::row(), keyboard::row()] {
        content.append(&row);
        refreshes.borrow_mut().push(refresh);
    }

    // Tiles two to a row, each row followed by the details of its tiles, so
    // an expanded tile's list opens right under it.
    // No spacing here: a collapsed details area would still get it. The rows
    // and details areas carry their own 8px gap above instead.
    let tiles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    add_tile_row(
        &tiles,
        &details,
        &refreshes,
        [wifi::tile(&details), bluetooth::tile(&details)],
    );
    add_tile_row(
        &tiles,
        &details,
        &refreshes,
        [power_mode::tile(&details), dark_style::tile()],
    );
    add_tile_row(
        &tiles,
        &details,
        &refreshes,
        [
            airplane::tile(Rc::clone(&refresh_all)),
            do_not_disturb::tile(),
        ],
    );
    content.append(&tiles);

    let popover = gtk::Popover::new();
    popover.add_css_class("lux-command-center");
    // Lux popovers have no arrow pointing at their button.
    popover.set_has_arrow(false);
    popover.set_child(Some(&content));
    popover.connect_show(move |_| {
        details.close();
        refresh_all();
    });

    let button = gtk::MenuButton::new();
    button.set_child(Some(&icons));
    button.set_has_frame(false);
    button.set_tooltip_text(Some("System"));
    button.set_popover(Some(&popover));
    button
}

/// A row of tiles, then the details area for the pages they just added.
fn add_tile_row(
    column: &gtk::Box,
    details: &Details,
    refreshes: &RefCell<Vec<Refresh>>,
    tiles: [(tile::Tile, Refresh); 2],
) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);
    if column.first_child().is_some() {
        row.set_margin_top(8);
    }
    for (tile, refresh) in tiles {
        row.append(tile.widget());
        refreshes.borrow_mut().push(refresh);
    }
    column.append(&row);
    column.append(&details.section());
}

/// The power menu (`power.rs`) behind a button at the top right.
fn power_row() -> gtk::Box {
    let (menu, actions) = power::menu();
    let button = gtk::MenuButton::new();
    button.set_icon_name("system-shutdown-symbolic");
    button.set_tooltip_text(Some("Power"));
    button.add_css_class("circular");
    button.set_menu_model(Some(&menu));
    if let Some(popover) = button.popover() {
        popover.set_has_arrow(false);
    }
    button.insert_action_group("power", Some(&actions));

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_halign(gtk::Align::End);
    row.append(&button);
    row
}

/// The details areas: one under each row of tiles, with a page per
/// expandable tile in that row. At most one page shows at a time.
pub struct Details {
    /// Each row's revealer and the stack of its pages.
    sections: RefCell<Vec<(gtk::Revealer, gtk::Stack)>>,
    /// Pages added since the last section, waiting for their row's section.
    pending: RefCell<Vec<(String, gtk::Box)>>,
    /// Page name -> its section and what to run when it opens.
    pages: RefCell<HashMap<String, (usize, Refresh)>>,
    open: RefCell<Option<String>>,
}

impl Details {
    fn new() -> Rc<Self> {
        Rc::new(Details {
            sections: RefCell::default(),
            pending: RefCell::default(),
            pages: RefCell::default(),
            open: RefCell::default(),
        })
    }

    /// Add a page with a title over its content; `on_open` runs when shown.
    /// It goes into the next `section`, the one under its tile's row.
    fn add(&self, name: &str, title: &str, content: &impl IsA<gtk::Widget>, on_open: Refresh) {
        let heading = gtk::Label::new(Some(title));
        heading.add_css_class("heading");
        heading.set_xalign(0.0);
        heading.set_margin_start(6);
        heading.set_margin_top(3);
        let page = gtk::Box::new(gtk::Orientation::Vertical, 6);
        page.append(&heading);
        page.append(content);
        self.pending.borrow_mut().push((name.to_owned(), page));
        let section = self.sections.borrow().len();
        self.pages
            .borrow_mut()
            .insert(name.to_owned(), (section, on_open));
    }

    /// A details area holding the pages added since the last one.
    fn section(&self) -> gtk::Revealer {
        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        stack.add_css_class("lux-details");
        for (name, page) in self.pending.borrow_mut().drain(..) {
            stack.add_named(&page, Some(&name));
        }
        let revealer = gtk::Revealer::new();
        revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        revealer.set_child(Some(&stack));
        self.sections.borrow_mut().push((revealer.clone(), stack));
        revealer
    }

    /// Show the page under its row, or hide it if it's the one showing.
    fn toggle(&self, name: &str) {
        if self.open.borrow().as_deref() == Some(name) {
            self.close();
            return;
        }
        let Some((section, on_open)) = self.pages.borrow().get(name).cloned() else {
            return;
        };
        self.open.replace(Some(name.to_owned()));
        for (i, (revealer, stack)) in self.sections.borrow().iter().enumerate() {
            if i == section {
                stack.set_visible_child_name(name);
            }
            revealer.set_reveal_child(i == section);
        }
        on_open();
    }

    fn close(&self) {
        self.open.replace(None);
        for (revealer, _) in self.sections.borrow().iter() {
            revealer.set_reveal_child(false);
        }
    }
}

/// A list for a details page, scrolling past a few rows.
fn details_list() -> (gtk::ScrolledWindow, gtk::ListBox) {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("navigation-sidebar");
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(220);
    scroll.set_child(Some(&list));
    (scroll, list)
}

fn clear(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// A clickable row for a details list: icon, label, and an optional icon at
/// the end (e.g. a check mark).
fn details_row(icon: &str, label: &str, end_icon: Option<&str>) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&gtk::Image::from_icon_name(icon));
    let text = gtk::Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_hexpand(true);
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&text);
    if let Some(end_icon) = end_icon {
        content.append(&gtk::Image::from_icon_name(end_icon));
    }
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    row
}

/// A note in a details list, for "nothing here" and errors.
fn details_note(text: &str) -> gtk::ListBoxRow {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_wrap(true);
    label.set_xalign(0.0);
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_child(Some(&label));
    row
}

/// Run a command and return its standard output.
async fn run(argv: &[&str]) -> Result<String, glib::Error> {
    let argv: Vec<&std::ffi::OsStr> = argv.iter().map(std::ffi::OsStr::new).collect();
    let process = gio::Subprocess::newv(&argv, gio::SubprocessFlags::STDOUT_PIPE)?;
    let (stdout, _) = process.communicate_utf8_future(None).await?;
    if !process.is_successful() {
        return Err(glib::Error::new(
            gio::IOErrorEnum::Failed,
            &format!("{} failed", argv[0].to_string_lossy()),
        ));
    }
    Ok(stdout.map(|s| s.to_string()).unwrap_or_default())
}

/// Applies a value, asynchronously.
type Apply<T> = Box<dyn Fn(T) -> Pin<Box<dyn Future<Output = ()>>>>;

/// Applies only the latest value while a slider moves: one apply at a time,
/// and values that arrive meanwhile replace each other.
struct Latest<T> {
    pending: Cell<Option<T>>,
    busy: Cell<bool>,
    apply: Apply<T>,
}

impl<T: Copy + 'static> Latest<T> {
    fn new<F, Fut>(apply: F) -> Rc<Self>
    where
        F: Fn(T) -> Fut + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        Rc::new(Latest {
            pending: Cell::new(None),
            busy: Cell::new(false),
            apply: Box::new(move |value| Box::pin(apply(value))),
        })
    }

    fn set(self: &Rc<Self>, value: T) {
        self.pending.set(Some(value));
        if self.busy.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            while let Some(value) = this.pending.take() {
                (this.apply)(value).await;
            }
            this.busy.set(false);
        });
    }
}

/// A slider row: an icon (a button when `icon_action` is given) and a scale
/// from 0 to 1.
fn slider_row(icon: &str, tooltip: &str) -> (gtk::Box, gtk::Button, gtk::Scale) {
    let icon_button = gtk::Button::from_icon_name(icon);
    icon_button.add_css_class("flat");
    icon_button.add_css_class("circular");
    icon_button.set_tooltip_text(Some(tooltip));
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
    scale.set_hexpand(true);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&icon_button);
    row.append(&scale);
    (row, icon_button, scale)
}
