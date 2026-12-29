//! Command center: the system status icons at the right of the panel
//! (network, battery, and always the one for the controls) are one button, and
//! clicking it opens the command center, as GNOME's quick settings do. None of
//! the icons has a menu of its own; a right click on the button opens the one
//! with Settings, Lock and what ends the session (`power::menu`).
//!
//! It's a pane like the notifications' (`lux_shell::side_pane`). From the top:
//! buttons for a screenshot, the settings, locking the screen and the
//! power page; volume (with the list of sound outputs), screen brightness and
//! keyboard backlight sliders; and
//! quick action tiles (Wi-Fi, Bluetooth, power mode, airplane mode,
//! do not disturb). Each row is followed by the details of what's
//! expanded in it. Last, while there is something, what's playing: there
//! nothing else moves when it comes and goes.
//!
//! Each part reads its state when the command center opens. The controls act
//! on the machine for real, in a nested session too (it shares the host's
//! audio, backlights, NetworkManager, BlueZ and power profiles). Do not
//! disturb is only kept in memory there.

mod airplane;
mod bluetooth;
mod brightness;
mod do_not_disturb;
mod keyboard;
mod media;
mod power_mode;
mod tile;
mod volume;
mod wifi;
mod wifi_join;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::settings_app;
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::surface::{GAP, PADDING};

use crate::notifications::Notifications;
use crate::shared::Shared;
use crate::style::asset_icon;
use crate::{battery, menus, network, power};

static CONTROLS: &[u8] = include_bytes!("../../assets/controls-symbolic.svg");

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
        // The same on every computer: without Wi-Fi and a battery it's all there is.
        icons.append(&asset_icon(CONTROLS));
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&icons));
        button.set_has_frame(false);
        button.add_css_class("lux-status");
        let name = gtk::accessible::Property::Label("Command Center");
        button.update_property(&[name]);
        let tell = {
            let (network, battery) = (Rc::clone(&self.network), Rc::clone(&self.battery));
            move |button: &gtk::ToggleButton| {
                let battery = battery.get().map(|(_, level)| level);
                button.set_tooltip_text(Some(&state(network.get().words, battery.as_deref())));
            }
        };
        let told = tell.clone();
        self.network.show_on(&button, move |button, _| told(button));
        self.battery.show_on(&button, move |button, _| tell(button));
        self.add_menu(&button);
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

    fn add_menu(self: &Rc<Self>, button: &gtk::ToggleButton) {
        let (model, actions, refresh) = power::menu();
        button.insert_action_group("power", Some(&actions));
        let menu = gtk::PopoverMenu::from_model(Some(&model));
        menu.set_has_arrow(false);
        menu.set_halign(gtk::Align::End);
        menu.set_parent(button);
        menus::watch(&menu);
        // Parented by hand, so it doesn't go with the button by itself.
        let gone = menu.clone();
        button.connect_destroy(move |_| gone.unparent());
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let this = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            if let Some(this) = this.upgrade() {
                this.close();
            }
            refresh();
            menu.popup();
        });
        button.add_controller(click);
    }

    pub fn close(&self) {
        self.pane.close();
    }
}

/// The button's tooltip: "Wired, connected", and the battery's level under it.
fn state(network: &str, battery: Option<&str>) -> String {
    let battery = battery.map(|level| format!("Battery {level}"));
    let known = [network, battery.as_deref().unwrap_or_default()];
    let known: Vec<&str> = known.into_iter().filter(|text| !text.is_empty()).collect();
    match known.is_empty() {
        true => "Command Center".into(),
        false => known.join("\n"),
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

    // No spacing: a closed details area would still get it. Everything brings
    // the gap above it instead, the first one with the padding's help.
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_margin_top(PADDING - GAP);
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

    let (volume, refresh, watch_sound) = volume::row(&details);
    content.append(&volume);
    content.append(&details.section());
    refreshes.borrow_mut().push(refresh);
    for (row, refresh) in [brightness::row(), keyboard::row()] {
        content.append(&row);
        refreshes.borrow_mut().push(refresh);
    }

    // Tiles two to a row, each row followed by the details of its tiles, so
    // an expanded tile's list opens right under it.
    let tiles = [
        wifi::tile(&details, open_settings(&pane)),
        bluetooth::tile(&details),
        power_mode::tile(&details),
        airplane::tile(Rc::clone(&refresh_all)),
        do_not_disturb::tile(notifications),
    ];
    for tiles in tiles.chunks(2) {
        add_tile_row(&content, &details, &refreshes, tiles);
    }

    content.append(&media::card());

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
    tiles: &[(tile::Tile, Refresh)],
) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    row.set_homogeneous(true);
    row.set_margin_top(GAP);
    for (tile, refresh) in tiles {
        row.append(tile.widget());
        refreshes.borrow_mut().push(Rc::clone(refresh));
    }
    // One by itself is no wider than the others.
    if tiles.len() == 1 {
        row.append(&gtk::Box::new(gtk::Orientation::Horizontal, 0));
    }
    column.append(&row);
    column.append(&details.section());
}

/// Large buttons, as in GNOME: a screenshot and the settings on the left,
/// locking the screen and the power page on the right. Each is only there
/// when it does something.
fn top_row(pane: &Rc<SidePane>, details: &Rc<Details>) -> (gtk::Box, Refresh) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    row.set_margin_top(GAP);
    let add = |icon: &str, name: &str| {
        let button = icon_button(icon, name, "icon");
        row.append(&button);
        button
    };

    let capture = add("applets-screenshooter-symbolic", "Take a Screenshot");
    capture.connect_clicked(glib::clone!(
        #[weak]
        pane,
        move |_| pane.close_then(|| {
            if let Some(capture) = capture_program() {
                run(&capture);
            }
        })
    ));
    let settings = add("emblem-system-symbolic", "Settings");
    settings.connect_clicked(glib::clone!(
        #[weak]
        pane,
        move |_| {
            pane.close();
            settings_app::launch();
        }
    ));
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_hexpand(true);
    row.append(&space);
    let lock = add("system-lock-screen-symbolic", "Lock");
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
    let menu = add("system-shutdown-symbolic", "Power");
    details.add("power", "Power", &page, Rc::clone(&refresh_power));
    details.open_with("power", &menu);

    // What's installed may change while the shell runs. The power page also
    // reads its state each time it opens; this is so that it's right at once.
    let refresh: Refresh = Rc::new(move || {
        capture.set_visible(
            capture_program().is_some() && glib::find_program_in_path("grim").is_some(),
        );
        settings.set_visible(settings_app::find().is_some());
        lock.set_visible(power::can_lock());
        refresh_power();
    });
    (row, refresh)
}

/// Closes the command center and opens a page of Lux's settings.
fn open_settings(pane: &Rc<SidePane>) -> Rc<dyn Fn(&str)> {
    let pane = Rc::downgrade(pane);
    Rc::new(move |page| {
        let Some(pane) = pane.upgrade() else { return };
        let context = WidgetExt::display(&pane.window).app_launch_context();
        pane.close();
        settings_app::open(page, context.upcast_ref());
    })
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
    /// The buttons that show their page's state, by its name.
    buttons: RefCell<Vec<(String, gtk::Button)>>,
}

impl Details {
    fn new() -> Rc<Self> {
        Rc::new(Details {
            sections: RefCell::default(),
            pending: RefCell::default(),
            pages: RefCell::default(),
            open: RefCell::default(),
            buttons: RefCell::default(),
        })
    }

    /// The button opens and closes this page, and shows which it is.
    pub fn open_with(self: &Rc<Self>, name: &str, button: &gtk::Button) {
        button.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
        self.buttons
            .borrow_mut()
            .push((name.to_owned(), button.clone()));
        let (details, name) = (Rc::downgrade(self), name.to_owned());
        button.connect_clicked(move |_| {
            if let Some(details) = details.upgrade() {
                details.toggle(&name);
            }
        });
    }

    fn set_open(&self, name: Option<&str>) {
        self.open.replace(name.map(str::to_owned));
        for (page, button) in self.buttons.borrow().iter() {
            let open = name == Some(page);
            if open {
                button.add_css_class("open");
            } else {
                button.remove_css_class("open");
            }
            button.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
        }
    }

    /// Add a page with a title over its content; `on_open` runs when shown.
    /// It goes into the next `section`, the one under its tile's row.
    fn add(&self, name: &str, title: &str, content: &impl IsA<gtk::Widget>, on_open: Refresh) {
        let heading = gtk::Label::new(Some(title));
        heading.add_css_class("heading");
        heading.set_xalign(0.0);
        heading.set_margin_start(INSET);
        heading.set_margin_top(7);
        heading.set_margin_bottom(3);
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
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
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(240);
    // Not a stop of its own for Tab when nothing in it is.
    scroll.set_focusable(false);
    scroll.set_child(Some(&list));
    (scroll, list)
}

fn clear(list: &gtk::Box) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// From the edge of a details page's rows to their icons.
const INSET: i32 = 10;

/// A button with only an icon; `kind` is one of `.lux-button`'s in surface.rs.
fn icon_button(icon: &str, name: &str, kind: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("lux-button");
    button.add_css_class(kind);
    button.set_tooltip_text(Some(name));
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// A clickable row of a details page: an icon, a title over a dimmed second
/// line, and an optional icon at the end.
#[derive(Clone)]
pub struct Row {
    pub button: gtk::Button,
    subtitle: gtk::Label,
    end: gtk::Image,
}

impl Row {
    pub fn new(icon: &str, title: &str) -> Row {
        let image = gtk::Image::from_icon_name(icon);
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

        let content = gtk::Box::new(gtk::Orientation::Horizontal, 11);
        content.append(&image);
        content.append(&text);
        let end = gtk::Image::new();
        end.set_pixel_size(14);
        end.set_visible(false);
        content.append(&end);
        let button = gtk::Button::new();
        button.add_css_class("lux-row");
        button.set_child(Some(&content));
        Row {
            button,
            subtitle,
            end,
        }
    }

    pub fn set_subtitle(&self, text: &str) {
        self.subtitle.set_label(text);
        self.subtitle.set_visible(!text.is_empty());
    }

    fn set_end_icon(&self, icon: Option<&str>) {
        self.end.set_icon_name(icon);
        self.end.set_visible(icon.is_some());
    }

    /// It's the one that is chosen or connected.
    fn set_current(&self) {
        self.button.add_css_class("current");
        self.set_end_icon(Some("object-select-symbolic"));
    }
}

/// A note in a details list, for "nothing here" and errors.
fn details_note(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("lux-dim");
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_margin_start(INSET);
    label.set_margin_end(INSET);
    label.set_margin_top(6);
    label.set_margin_bottom(9);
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

/// A slider row: an icon, which may be a button, and a scale from 0 to 1.
fn slider_row(icon: &impl IsA<gtk::Widget>, name: &str) -> (gtk::Box, gtk::Scale) {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
    scale.set_hexpand(true);
    scale.update_property(&[gtk::accessible::Property::Label(name)]);
    icon.set_valign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("lux-slider");
    row.set_margin_top(GAP);
    row.append(icon);
    row.append(&scale);
    (row, scale)
}

/// The icon of a slider that only names it.
fn slider_icon(icon: &str, name: &str) -> gtk::Image {
    let image = gtk::Image::from_icon_name(icon);
    // As wide as the volume's button.
    image.set_size_request(26, -1);
    image.set_tooltip_text(Some(name));
    image
}

#[cfg(test)]
mod tests {
    #[test]
    fn says_what_the_icons_mean() {
        let state = super::state;
        assert_eq!(state("Wired, connected", None), "Wired, connected");
        let laptop = "Wi-Fi, connected\nBattery 82%";
        assert_eq!(state("Wi-Fi, connected", Some("82%")), laptop);
        assert_eq!(state("", Some("82%")), "Battery 82%");
        assert_eq!(state("", None), "Command Center");
    }
}
