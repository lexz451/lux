//! Command center: the system status icons at the right of the panel
//! (network, battery) are one button, and clicking it opens the
//! command center, as GNOME's quick settings do. None of the icons has a
//! menu of its own.
//!
//! It's a pane like the notifications' (`lux_shell::side_pane`). From the top:
//! round buttons for a screenshot, the settings, locking the screen and the
//! power page; volume (with the list of sound outputs), screen brightness and
//! keyboard backlight sliders; and
//! quick action tiles (Wi-Fi, Bluetooth, power mode, dark style, airplane
//! mode, do not disturb). Each row is followed by the details of what's
//! expanded in it.
//!
//! Each part reads its state when the command center opens. The controls act
//! on the machine for real, in a nested session too (it shares the host's
//! audio, backlights, NetworkManager, BlueZ and power profiles). Dark style
//! changes the nested session's own setting, never the host user's, and do
//! not disturb is only kept in memory there.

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
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::surface::PADDING;

use crate::notifications::Notifications;
use crate::shared::Shared;
use crate::{battery, network, power};

/// Lux's settings (settings/), a program of its own that may be missing.
const SETTINGS: &str = "io.github.lexz451.Lux.Settings.desktop";

/// Reads a part's state again; run each time the command center opens.
pub type Refresh = Rc<dyn Fn()>;

/// One for all screens: it opens on the one whose panel was clicked.
pub struct CommandCenter {
    pane: Rc<SidePane>,
    /// The name of the screen it's open on.
    open_on: Rc<Shared<Option<String>>>,
    network: Rc<network::State>,
    battery: Rc<battery::State>,
}

impl CommandCenter {
    /// The button in the panel of the screen with this name.
    pub fn button(self: &Rc<Self>, screen: &str) -> gtk::ToggleButton {
        let icons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        icons.append(&network::indicator(&self.network));
        icons.append(&battery::indicator(&self.battery));
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&icons));
        button.set_has_frame(false);
        button.add_css_class("lux-status");
        button.set_tooltip_text(Some("System"));
        let name = screen.to_owned();
        let show = move |button: &gtk::ToggleButton, open_on: &Option<String>| {
            button.set_active(open_on.as_ref() == Some(&name));
        };
        self.open_on.show_on(&button, show.clone());
        let (this, screen) = (Rc::clone(self), screen.to_owned());
        button.connect_clicked(move |button| {
            this.pane.toggle(&screen);
            show(button, &this.open_on.get());
        });
        button
    }

    pub fn close(&self) {
        self.pane.close();
    }
}

pub fn new(app: &adw::Application, notifications: &Rc<Notifications>) -> Rc<CommandCenter> {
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

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_margin_top(PADDING);
    content.set_margin_bottom(PADDING);
    content.set_margin_start(PADDING);
    content.set_margin_end(PADDING);
    // Only a small screen with a long list open needs it.
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&content));
    let pane = SidePane::new(app, "lux-command-center", "Command Center", &scroll);

    let (row, refresh) = top_row(&pane, &details);
    content.append(&row);
    content.append(&details.section());
    refreshes.borrow_mut().push(refresh);

    let sliders = gtk::Box::new(gtk::Orientation::Vertical, 0);
    sliders.set_margin_top(6);
    sliders.set_margin_bottom(6);
    let (volume, refresh, watch_sound) = volume::row(&details);
    sliders.append(&volume);
    sliders.append(&details.section());
    refreshes.borrow_mut().push(refresh);
    for (row, refresh) in [brightness::row(), keyboard::row()] {
        sliders.append(&row);
        refreshes.borrow_mut().push(refresh);
    }
    content.append(&sliders);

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
            do_not_disturb::tile(notifications),
        ],
    );
    content.append(&tiles);

    // One pane at a time.
    let open_on = Shared::new(None);
    let (others, shown) = (Rc::clone(notifications), Rc::clone(&open_on));
    let weak = Rc::downgrade(&pane);
    pane.connect_changed(move |change| match change {
        Change::Opening => {
            details.close();
            refresh_all();
        }
        Change::Opened => {
            watch_sound(true);
            shown.set(weak.upgrade().and_then(|pane| pane.open_on()));
            others.close_pane();
        }
        Change::Closing => {
            watch_sound(false);
            shown.set(None);
        }
        Change::Closed => {}
    });
    let was_on = Cell::new(false);
    let (weak, others) = (Rc::downgrade(&pane), Rc::downgrade(notifications));
    notifications.connect_changed(move || {
        let on = others.upgrade().is_some_and(|o| !o.pane.get().is_empty());
        if on
            && !was_on.replace(on)
            && let Some(pane) = weak.upgrade()
        {
            pane.close();
        }
        was_on.set(on);
    });
    pane.prepare();
    Rc::new(CommandCenter {
        pane,
        open_on,
        network: network::watch(),
        battery: battery::watch(),
    })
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

/// Round buttons, as in GNOME: a screenshot and the settings on the left,
/// locking the screen and the power page on the right. Each is only there
/// when it does something.
fn top_row(pane: &Rc<SidePane>, details: &Rc<Details>) -> (gtk::Box, Refresh) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let round = |icon: &str, name: &str| {
        let button = gtk::Button::from_icon_name(icon);
        button.add_css_class("lux-round");
        button.set_tooltip_text(Some(name));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        row.append(&button);
        button
    };

    let capture = round("applets-screenshooter-symbolic", "Take a Screenshot");
    capture.connect_clicked(glib::clone!(
        #[weak]
        pane,
        move |_| pane.close_then(|| {
            if let Some(capture) = capture_program() {
                run(&capture);
            }
        })
    ));
    let settings = round("emblem-system-symbolic", "Settings");
    settings.connect_clicked(glib::clone!(
        #[weak]
        pane,
        move |button| {
            pane.close();
            let context = button.display().app_launch_context();
            if let Some(app) = DesktopAppInfo::new(SETTINGS)
                && let Err(err) = app.launch(&[], Some(&context))
            {
                eprintln!("lux-shell: settings: {err}");
            }
        }
    ));
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_hexpand(true);
    row.append(&space);
    let lock = round("system-lock-screen-symbolic", "Lock");
    lock.connect_clicked(glib::clone!(
        #[weak]
        pane,
        move |_| {
            pane.close();
            power::lock_screen();
        }
    ));

    let weak = Rc::downgrade(pane);
    let (page, refresh_power) = power::page(Rc::new(move || {
        if let Some(pane) = weak.upgrade() {
            pane.close();
        }
    }));
    let menu = round("system-shutdown-symbolic", "Power");
    details.add("power", "Power", &page, Rc::clone(&refresh_power));
    menu.connect_clicked(glib::clone!(
        #[strong]
        details,
        move |_| details.toggle("power")
    ));
    details.connect_open(glib::clone!(
        #[weak]
        menu,
        move |open| {
            if open == Some("power") {
                menu.add_css_class("open");
            } else {
                menu.remove_css_class("open");
            }
        }
    ));

    // What's installed may change while the shell runs. The power page also
    // reads its state each time it opens; this is so that it's right at once.
    let refresh: Refresh = Rc::new(move || {
        capture.set_visible(
            capture_program().is_some() && glib::find_program_in_path("grim").is_some(),
        );
        settings.set_visible(DesktopAppInfo::new(SETTINGS).is_some());
        lock.set_visible(power::can_lock());
        refresh_power();
    });
    (row, refresh)
}

/// lux-capture, installed or built beside this program.
fn capture_program() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name("lux-capture");
    path.exists().then_some(path)
}

fn run(program: &std::path::Path) {
    match gio::Subprocess::newv(&[program.as_os_str()], gio::SubprocessFlags::NONE) {
        // Reaped when it exits.
        Ok(process) => process.wait_async(None::<&gio::Cancellable>, |_| {}),
        Err(err) => eprintln!("lux-shell: {}: {err}", program.display()),
    }
}

type Listener = Box<dyn Fn(Option<&str>)>;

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
    /// Told which page is open whenever that changes.
    listener: RefCell<Option<Listener>>,
}

impl Details {
    fn new() -> Rc<Self> {
        Rc::new(Details {
            sections: RefCell::default(),
            pending: RefCell::default(),
            pages: RefCell::default(),
            open: RefCell::default(),
            listener: RefCell::default(),
        })
    }

    fn connect_open(&self, f: impl Fn(Option<&str>) + 'static) {
        self.listener.replace(Some(Box::new(f)));
    }

    fn set_open(&self, name: Option<&str>) {
        self.open.replace(name.map(str::to_owned));
        if let Some(listener) = &*self.listener.borrow() {
            listener(name);
        }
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
        stack.add_css_class("lux-fill");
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
        if self.is_open(name) {
            self.close();
            return;
        }
        let Some((section, on_open)) = self.pages.borrow().get(name).cloned() else {
            return;
        };
        self.set_open(Some(name));
        for (i, (revealer, stack)) in self.sections.borrow().iter().enumerate() {
            if i == section {
                stack.set_visible_child_name(name);
            }
            revealer.set_reveal_child(i == section);
        }
        on_open();
    }

    fn is_open(&self, name: &str) -> bool {
        self.open.borrow().as_deref() == Some(name)
    }

    fn close(&self) {
        self.set_open(None);
        for (revealer, _) in self.sections.borrow().iter() {
            revealer.set_reveal_child(false);
        }
    }
}

/// A list for a details page, scrolling past a few rows.
fn details_list() -> (gtk::ScrolledWindow, gtk::Box) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(240);
    scroll.set_child(Some(&list));
    (scroll, list)
}

fn clear(list: &gtk::Box) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// At the end of a row that is one of several to choose from.
fn radio(on: bool) -> &'static str {
    if on {
        "radio-checked-symbolic"
    } else {
        "radio-symbolic"
    }
}

/// A clickable row of a details page: an icon, a title over a dimmed second
/// line, and an optional icon at the end.
#[derive(Clone)]
pub struct Row {
    pub button: gtk::Button,
    content: gtk::Box,
    subtitle: gtk::Label,
}

impl Row {
    pub fn new(icon: &str, title: &str) -> Row {
        let image = gtk::Image::from_icon_name(icon);
        image.add_css_class("lux-row-icon");
        image.set_valign(gtk::Align::Center);
        let label = |text: &str, class: &str| {
            let label = gtk::Label::new(Some(text));
            label.add_css_class(class);
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label
        };
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.set_valign(gtk::Align::Center);
        text.set_hexpand(true);
        text.append(&label(title, "title"));
        let subtitle = label("", "lux-dim");
        subtitle.set_visible(false);
        text.append(&subtitle);

        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        content.append(&image);
        content.append(&text);
        let button = gtk::Button::new();
        button.add_css_class("lux-row");
        button.set_child(Some(&content));
        Row {
            button,
            content,
            subtitle,
        }
    }

    pub fn set_subtitle(&self, text: &str) {
        self.subtitle.set_label(text);
        self.subtitle.set_visible(!text.is_empty());
    }

    fn set_end_icon(&self, icon: &str) {
        self.content.append(&gtk::Image::from_icon_name(icon));
    }
}

/// A note in a details list, for "nothing here" and errors.
fn details_note(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("lux-dim");
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_margin_start(6);
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label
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
    row.set_margin_top(2);
    row.set_margin_bottom(2);
    row.append(&icon_button);
    row.append(&scale);
    (row, icon_button, scale)
}
