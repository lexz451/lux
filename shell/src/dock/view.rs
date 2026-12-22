//! The dock itself: a layer-shell window along the bottom of the screen with
//! the pinned and running apps, and everything the pointer does to it.
//!
//! The window is as wide as the screen and tall enough for enlarged icons
//! and name labels, but only takes input where the dock is (`set_input`), so
//! clicks around it reach what's underneath.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::toplevels::{Toplevels, Window};
use lux_shell::wayfire::{self, View};

use crate::config::{self, Config, Hide, SIZES};
use crate::item::Item;
use crate::layout::{self, Slot};
use crate::{apps, badges, menu};

/// Room above the largest icon for its name.
const LABEL_ROOM: i32 = 48;
/// How long the dock waits before it slides away.
const HIDE_AFTER: Duration = Duration::from_millis(350);
/// How long an app bounces if no window of it appears.
const START_TIMEOUT: Duration = Duration::from_secs(8);
/// How fast magnification comes and goes, in seconds.
const EASE: f64 = 0.055;

/// What a dragged item carries. A type of our own, so other apps can't take
/// it as text.
#[derive(Clone, glib::Boxed)]
#[boxed_type(name = "LuxDockDrag")]
struct DraggedItem;

struct Drag {
    id: String,
    /// The pinned apps when it started, for a cancelled drag.
    pinned: Vec<String>,
    /// Whether the pointer is over the dock.
    over: bool,
}

pub struct Dock {
    window: gtk::Window,
    stage: gtk::Overlay,
    /// The background with the row of items over it.
    dock: gtk::Overlay,
    bar: gtk::Box,
    row: gtk::Box,
    separator: gtk::Box,
    label: gtk::Label,
    /// The label with the arrow under it.
    bubble: gtk::Box,

    config: RefCell<Config>,
    config_monitor: OnceCell<gio::FileMonitor>,
    toplevels: OnceCell<Toplevels>,
    windows: RefCell<Vec<Window>>,
    items: RefCell<Vec<Rc<Item>>>,
    /// How many of `items` are pinned; they come first.
    pinned_count: Cell<usize>,
    /// Apps by window app ID, and by desktop file ID.
    found: RefCell<HashMap<String, Option<DesktopAppInfo>>>,

    pointer: Cell<f64>,
    inside: Cell<bool>,
    hovered: RefCell<Option<Rc<Item>>>,
    /// Magnification, from 0 to 1.
    level: Cell<f64>,
    ticking: Cell<bool>,
    /// Frames left to run after the last change, for the new layout.
    settle: Cell<u32>,
    last_frame: Cell<i64>,

    menu_open: Cell<bool>,
    drag: RefCell<Option<Drag>>,
    /// The shown windows' places, or None without Wayfire's IPC.
    views: RefCell<Option<Vec<View>>>,
    away: Cell<bool>,
    /// Where the dock starts, and its width.
    place: Cell<(i32, i32)>,
    /// Where input was last set to be taken: x, y, width and height.
    input: Cell<(i32, i32, i32, i32)>,
    hide_timer: RefCell<Option<glib::SourceId>>,
}

impl Dock {
    pub fn new(app: &adw::Application) -> Rc<Dock> {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("lux-dock-bar");
        bar.set_valign(gtk::Align::End);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.set_valign(gtk::Align::End);
        row.set_margin_start(layout::BAR_PADDING);
        row.set_margin_end(layout::BAR_PADDING);
        let separator = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        separator.add_css_class("lux-dock-separator");
        separator.set_valign(gtk::Align::End);
        row.append(&separator);

        let dock = gtk::Overlay::new();
        dock.add_css_class("lux-dock");
        dock.set_child(Some(&bar));
        dock.add_overlay(&row);
        dock.set_measure_overlay(&row, true);
        // `lay_out` puts it in place.
        dock.set_halign(gtk::Align::Start);
        dock.set_valign(gtk::Align::End);
        dock.set_margin_bottom(layout::MARGIN);

        let label = gtk::Label::new(None);
        label.add_css_class("lux-dock-label");
        let arrow = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        arrow.add_css_class("lux-dock-arrow");
        arrow.set_halign(gtk::Align::Center);
        let bubble = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bubble.set_halign(gtk::Align::Start);
        bubble.set_valign(gtk::Align::End);
        bubble.set_visible(false);
        bubble.set_can_target(false);
        bubble.append(&label);
        bubble.append(&arrow);

        let stage = gtk::Overlay::new();
        stage.set_child(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        stage.add_overlay(&dock);
        stage.add_overlay(&bubble);

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.init_layer_shell();
        window.set_namespace(Some("lux-dock"));
        window.add_css_class("lux-dock-window");
        window.set_layer(Layer::Top);
        window.set_keyboard_mode(KeyboardMode::None);
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_child(Some(&stage));

        let this = Rc::new(Dock {
            window,
            stage,
            dock,
            bar,
            row,
            separator,
            label,
            bubble,
            config: RefCell::new(Config::load()),
            config_monitor: OnceCell::new(),
            toplevels: OnceCell::new(),
            windows: RefCell::default(),
            items: RefCell::default(),
            pinned_count: Cell::new(0),
            found: RefCell::default(),
            pointer: Cell::new(0.0),
            inside: Cell::new(false),
            hovered: RefCell::default(),
            level: Cell::new(0.0),
            ticking: Cell::new(false),
            settle: Cell::new(0),
            last_frame: Cell::new(0),
            menu_open: Cell::new(false),
            drag: RefCell::default(),
            views: RefCell::default(),
            away: Cell::new(false),
            place: Cell::new((0, 0)),
            input: Cell::new((-1, 0, 0, 0)),
            hide_timer: RefCell::default(),
        });
        this.apply_config();
        this.follow_pointer();
        this.accept_drops();
        this.window.present();
        // The window's size is known only now, and changes with the screen's.
        if let Some(surface) = this.window.surface() {
            let weak = Rc::downgrade(&this);
            surface.connect_layout(move |_, _, _| {
                if let Some(this) = weak.upgrade() {
                    this.animate();
                    this.update_away();
                }
            });
        }
        this.follow_windows();
        this.follow_apps(app);
        this.follow_config();
        this
    }

    // ------------------------------------------------- windows and apps

    fn follow_windows(self: &Rc<Self>) {
        let this = self.clone();
        match Toplevels::watch(move |windows| {
            this.windows
                .replace(windows.iter().filter(|w| !w.is_child).cloned().collect());
            this.sync();
            this.update_away();
        }) {
            Ok(toplevels) => {
                let _ = self.toplevels.set(toplevels);
            }
            Err(err) => eprintln!("lux-dock: windows: {err}"),
        }

        let this = self.clone();
        glib::spawn_future_local(async move {
            let result = wayfire::watch_views(|views| {
                this.views.replace(Some(views.to_vec()));
                this.update_away();
            })
            .await;
            if let Err(err) = result {
                eprintln!("lux-dock: window positions: {err}");
            }
            this.views.replace(None);
            this.update_away();
        });
    }

    fn follow_apps(self: &Rc<Self>, app: &adw::Application) {
        // Apps installed, removed or changed.
        let monitor = gio::AppInfoMonitor::get();
        let this = self.clone();
        monitor.connect_changed(move |_| {
            this.found.borrow_mut().clear();
            for item in this.items.take() {
                this.row.remove(&item.widget);
            }
            this.hovered.replace(None);
            this.sync();
        });
        // Kept for the dock's lifetime, or it would stop reporting.
        std::mem::forget(monitor);

        if let Some(connection) = app.dbus_connection() {
            let this = self.clone();
            badges::watch(&connection, move |id, update| {
                if let Some(item) = this.item(id) {
                    item.update(&update);
                }
            });
        }
    }

    fn app_for_window(&self, app_id: &str) -> Option<DesktopAppInfo> {
        let key = format!("window:{app_id}");
        self.found
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| apps::find(app_id))
            .clone()
    }

    fn app(&self, id: &str) -> Option<DesktopAppInfo> {
        self.found
            .borrow_mut()
            .entry(id.to_owned())
            .or_insert_with(|| apps::by_id(id))
            .clone()
    }

    fn item(&self, id: &str) -> Option<Rc<Item>> {
        self.items
            .borrow()
            .iter()
            .find(|item| item.id == id)
            .cloned()
    }

    /// Make the items match the pinned apps and the open windows: pinned
    /// ones first, then the other running apps in the order they opened.
    fn sync(self: &Rc<Self>) {
        let mut wanted: Vec<(String, Option<DesktopAppInfo>, String, Vec<Window>)> = Vec::new();
        for id in &self.config.borrow().pinned {
            if let Some(app) = self.app(id) {
                wanted.push((id.clone(), Some(app), String::new(), Vec::new()));
            }
        }
        let pinned_count = wanted.len();
        for window in self.windows.borrow().iter() {
            let app = self.app_for_window(&window.app_id);
            let id = app
                .as_ref()
                .and_then(|app| app.id())
                .map_or_else(|| format!("window:{}", window.app_id), |id| id.to_string());
            match wanted.iter_mut().find(|(other, ..)| *other == id) {
                Some((.., windows)) => windows.push(window.clone()),
                None => wanted.push((id, app, window.app_id.clone(), vec![window.clone()])),
            }
        }

        let mut old = self.items.take();
        let mut items = Vec::new();
        let mut previous: Option<gtk::Widget> = None;
        let icon_size = self.config.borrow().icon_size;
        for (index, (id, app, name, windows)) in wanted.into_iter().enumerate() {
            if index == pinned_count {
                self.row
                    .reorder_child_after(&self.separator, previous.as_ref());
                previous = Some(self.separator.clone().upcast());
            }
            let item = match old.iter().position(|item| item.id == id) {
                Some(position) => old.remove(position),
                None => {
                    let item = Rc::new(Item::new(&id, app, &name, icon_size));
                    self.row.append(&item.widget);
                    self.follow_item(&item);
                    item
                }
            };
            item.set_windows(windows);
            self.row
                .reorder_child_after(&item.widget, previous.as_ref());
            previous = Some(item.widget.clone().upcast());
            items.push(item);
        }
        for item in old {
            self.row.remove(&item.widget);
            let mut hovered = self.hovered.borrow_mut();
            if hovered.as_ref().is_some_and(|h| h.id == item.id) {
                *hovered = None;
            }
        }
        self.separator
            .set_visible(pinned_count > 0 && items.len() > pinned_count);
        self.dock.set_visible(!items.is_empty());
        self.pinned_count.set(pinned_count);
        self.items.replace(items);
        self.animate();
    }

    fn slots(&self) -> Vec<Slot> {
        let (pinned, all) = (self.pinned_count.get(), self.items.borrow().len());
        let mut slots = vec![Slot::Item; all];
        if pinned > 0 && all > pinned {
            slots.insert(pinned, Slot::Separator);
        }
        slots
    }

    // ---------------------------------------------------------- actions

    /// A click: start the app, or bring up its window, minimize it if it was
    /// already in front, or go to its next window if it has several.
    fn activate(self: &Rc<Self>, item: &Rc<Item>) {
        let windows = item.windows.borrow().clone();
        let active = windows.iter().position(Window::is_active);
        match (windows.as_slice(), active) {
            ([], _) => self.start(item, |app| apps::launch(app, &[])),
            ([window], Some(_)) => {
                if let Some(toplevels) = self.toplevels.get() {
                    toplevels.minimize(window);
                }
            }
            (windows, active) => {
                self.focus(&windows[active.map_or(0, |active| (active + 1) % windows.len())]);
            }
        }
    }

    /// Super+1 to 9.
    pub fn activate_number(self: &Rc<Self>, number: usize) {
        let item = self.items.borrow().get(number - 1).cloned();
        if let Some(item) = item {
            self.activate(&item);
        }
    }

    /// The next window of the app, or the one before.
    fn cycle(&self, item: &Item, back: bool) {
        let windows = item.windows.borrow().clone();
        if windows.is_empty() {
            return;
        }
        let last = windows.len() - 1;
        let next = match windows.iter().position(Window::is_active) {
            None => 0,
            Some(0) if back => last,
            Some(active) if back => active - 1,
            Some(active) => (active + 1) % windows.len(),
        };
        self.focus(&windows[next]);
    }

    pub fn focus(&self, window: &Window) {
        if let Some(toplevels) = self.toplevels.get() {
            toplevels.activate(window);
        }
    }

    pub fn new_window(self: &Rc<Self>, item: &Rc<Item>) {
        self.start(item, apps::new_window);
    }

    pub fn close_windows(&self, item: &Item) {
        if let Some(toplevels) = self.toplevels.get() {
            for window in item.windows.borrow().iter() {
                toplevels.close(window);
            }
        }
    }

    fn start(&self, item: &Rc<Item>, launch: impl Fn(&DesktopAppInfo)) {
        let Some(app) = &item.app else { return };
        launch(app);
        item.started();
        let (item, start) = (item.clone(), item.start_count());
        glib::timeout_add_local_once(START_TIMEOUT, move || item.start_ended(start));
    }

    // --------------------------------------------------------- settings

    pub fn config(&self) -> Config {
        self.config.borrow().clone()
    }

    pub fn configure(self: &Rc<Self>, change: impl FnOnce(&mut Config)) {
        change(&mut self.config.borrow_mut());
        self.config.borrow().save();
        self.config_changed();
    }

    /// Take up what another program (Lux's settings) wrote in the file. Not
    /// during a drag, which saves its own order when it ends.
    fn follow_config(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let monitor = config::watch(move || {
            let Some(this) = weak.upgrade() else { return };
            let config = Config::load();
            if this.drag.borrow().is_none() && config != *this.config.borrow() {
                this.config.replace(config);
                this.config_changed();
            }
        });
        if let Some(monitor) = monitor {
            let _ = self.config_monitor.set(monitor);
        }
    }

    fn config_changed(self: &Rc<Self>) {
        self.apply_config();
        self.sync();
        self.update_away();
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.config
            .borrow()
            .pinned
            .iter()
            .any(|pinned| pinned == id)
    }

    pub fn set_pinned(self: &Rc<Self>, id: &str, pinned: bool) {
        self.configure(|config| {
            config.pinned.retain(|other| other != id);
            if pinned {
                config.pinned.push(id.to_owned());
            }
        });
    }

    fn apply_config(&self) {
        let config = self.config.borrow();
        let height = layout::bar_height(config.icon_size);
        self.bar.set_height_request(height);
        self.separator.set_height_request(config.icon_size - 8);
        self.stage.set_height_request(
            layout::MARGIN + height + layout::growth(config.icon_size) + LABEL_ROOM,
        );
        // Without hiding, maximized windows end right at the dock's top.
        self.window.set_exclusive_zone(match config.hide {
            Hide::Never => height + layout::MARGIN,
            _ => 0,
        });
        // Rounder the larger it is.
        for (_, size) in SIZES {
            self.bar.remove_css_class(&format!("size-{size}"));
        }
        self.bar
            .add_css_class(&format!("size-{}", config.icon_size));
        for item in self.items.borrow().iter() {
            item.load_icon(config.icon_size);
        }
    }

    // ---------------------------------------------------------- pointer

    fn follow_pointer(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        let this = self.clone();
        motion.connect_enter(move |_, x, _| this.pointer_at(x));
        let this = self.clone();
        motion.connect_motion(move |_, x, _| this.pointer_at(x));
        let this = self.clone();
        motion.connect_leave(move |_| {
            if !this.menu_open.get() {
                this.pointer_left();
            }
        });
        self.stage.add_controller(motion);

        // The dock's own menu, from the parts that aren't an item.
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let this = self.clone();
        click.connect_pressed(move |_, _, x, _| this.open_menu(None, x));
        self.dock.add_controller(click);
    }

    fn pointer_at(self: &Rc<Self>, x: f64) {
        self.pointer.set(x);
        if !self.inside.replace(true) {
            self.update_away();
        }
        self.animate();
    }

    fn pointer_left(self: &Rc<Self>) {
        self.inside.set(false);
        self.hovered.replace(None);
        self.update_away();
        self.animate();
    }

    fn follow_item(self: &Rc<Self>, item: &Rc<Item>) {
        let motion = gtk::EventControllerMotion::new();
        let (this, hovered) = (self.clone(), Rc::downgrade(item));
        motion.connect_enter(move |_, _, _| {
            this.hovered.replace(hovered.upgrade());
            this.animate();
        });
        let (this, left) = (self.clone(), Rc::downgrade(item));
        motion.connect_leave(move |_| {
            let left = left.upgrade().map(|item| item.id.clone());
            let mut hovered = this.hovered.borrow_mut();
            if hovered.as_ref().map(|item| item.id.clone()) == left {
                *hovered = None;
            }
            drop(hovered);
            this.animate();
        });
        item.widget.add_controller(motion);

        let click = gtk::GestureClick::new();
        click.set_button(0);
        let (this, weak) = (self.clone(), Rc::downgrade(item));
        click.connect_pressed(move |click, _, _, _| {
            let Some(item) = weak.upgrade() else { return };
            if click.current_button() == gdk::BUTTON_SECONDARY {
                click.set_state(gtk::EventSequenceState::Claimed);
                let x = item
                    .widget
                    .compute_bounds(&this.stage)
                    .map_or(0.0, |bounds| f64::from(bounds.x() + bounds.width() / 2.0));
                this.open_menu(Some(&item), x);
            }
        });
        let (this, weak) = (self.clone(), Rc::downgrade(item));
        click.connect_released(move |click, _, _, _| {
            let Some(item) = weak.upgrade() else { return };
            let control = click
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            match click.current_button() {
                gdk::BUTTON_PRIMARY if !control => this.activate(&item),
                gdk::BUTTON_PRIMARY | gdk::BUTTON_MIDDLE => this.new_window(&item),
                _ => {}
            }
        });
        item.widget.add_controller(click);

        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        let (this, weak) = (self.clone(), Rc::downgrade(item));
        scroll.connect_scroll(move |_, _, dy| {
            if let Some(item) = weak.upgrade()
                && dy != 0.0
            {
                this.cycle(&item, dy < 0.0);
            }
            glib::Propagation::Stop
        });
        item.widget.add_controller(scroll);

        self.drag_item(item);
    }

    fn open_menu(self: &Rc<Self>, item: Option<&Rc<Item>>, x: f64) {
        if self.menu_open.replace(true) {
            return;
        }
        self.hovered.replace(None);
        // For the arrow keys and Escape; the rest of the time the dock never
        // takes the focus from the windows.
        self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        let (model, actions) = menu::build(self, item);
        self.stage.insert_action_group(menu::GROUP, Some(&actions));
        let popover = gtk::PopoverMenu::from_model(Some(&model));
        // On the stage, not the item, which may go while the menu is open.
        popover.set_parent(&self.stage);
        popover.set_position(gtk::PositionType::Top);
        let icon = item.map_or(self.config.borrow().icon_size, |item| item.size());
        let top = self.stage.height() - layout::MARGIN - layout::BELOW_ICON - icon - 4;
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, top, 1, 1)));
        let this = self.clone();
        popover.connect_closed(move |popover| {
            this.menu_open.set(false);
            this.window.set_keyboard_mode(KeyboardMode::None);
            this.pointer_left();
            // After the chosen entry's action has run.
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
        self.animate();
    }

    // -------------------------------------------------------- animation

    /// Work out sizes, the label and the input region again, over the next
    /// frames.
    fn animate(self: &Rc<Self>) {
        self.settle.set(3);
        if self.ticking.replace(true) {
            return;
        }
        self.last_frame.set(0);
        let this = self.clone();
        self.stage.add_tick_callback(move |_, clock| {
            let now = clock.frame_time();
            let last = this.last_frame.replace(now);
            let seconds = if last == 0 {
                0.016
            } else {
                (now - last) as f64 / 1e6
            };
            let magnify =
                this.config.borrow().magnify && this.inside.get() && this.drag.borrow().is_none();
            let target = if magnify { 1.0 } else { 0.0 };
            let level = this.level.get();
            let next = target + (level - target) * (-seconds / EASE).exp();
            let moving = (next - target).abs() > 0.004;
            this.level.set(if moving { next } else { target });
            this.lay_out();
            if moving {
                return glib::ControlFlow::Continue;
            }
            let settle = this.settle.get();
            this.settle.set(settle.saturating_sub(1));
            if settle > 0 {
                return glib::ControlFlow::Continue;
            }
            this.ticking.set(false);
            glib::ControlFlow::Break
        });
    }

    fn centers(&self) -> Vec<f64> {
        let icon_size = self.config.borrow().icon_size;
        layout::centers(&self.slots(), icon_size, self.stage.width())
    }

    fn lay_out(&self) {
        let icon_size = self.config.borrow().icon_size;
        let mut sizes = Vec::new();
        for (item, center) in self.items.borrow().iter().zip(self.centers()) {
            let distance = self.pointer.get() - center;
            let scale = layout::scale(distance, icon_size, self.level.get());
            let size = (f64::from(icon_size) * scale).round() as i32;
            item.set_size(size);
            sizes.push(size);
        }
        let place = layout::placement(
            &self.slots(),
            &sizes,
            icon_size,
            self.stage.width(),
            self.pointer.get(),
        );
        self.place.set(place);
        self.dock.set_margin_start(place.0.max(0));
        self.place_label();
        self.set_input();
    }

    /// The name of the item under the pointer, above it.
    fn place_label(&self) {
        let hovered = self.hovered.borrow();
        let item = hovered
            .as_ref()
            .filter(|_| !self.menu_open.get() && !self.away.get() && self.drag.borrow().is_none());
        let Some(item) = item else {
            self.bubble.set_visible(false);
            return;
        };
        let Some(bounds) = item.widget.compute_bounds(&self.stage) else {
            return;
        };
        if self.label.text() != item.name {
            self.label.set_text(&item.name);
        }
        self.bubble.set_visible(true);
        // A widget's measured size includes its margins.
        let (_, width, _, _) = self.bubble.measure(gtk::Orientation::Horizontal, -1);
        let width = width - self.bubble.margin_start();
        let center = f64::from(bounds.x() + bounds.width() / 2.0);
        let start = (center - f64::from(width) / 2.0)
            .clamp(4.0, f64::from((self.stage.width() - width - 4).max(4)));
        self.bubble.set_margin_start(start as i32);
        self.bubble
            .set_margin_bottom(layout::MARGIN + layout::BELOW_ICON + item.size() + 6);
    }

    /// Take input only where the dock is, down to the screen's edge; while
    /// it's away, only along that edge, to bring it back.
    fn set_input(&self) {
        let Some(surface) = self.window.surface() else {
            return;
        };
        let height = self.stage.height();
        let config = self.config.borrow();
        let (start, width) = self.place.get();
        let mut tall = 2;
        if !self.away.get() {
            let largest = self.items.borrow().iter().map(|item| item.size()).max();
            let growth = largest.map_or(0, |size| (size - config.icon_size).max(0));
            tall = layout::MARGIN + layout::bar_height(config.icon_size) + growth;
        }
        let area = match self.dock.is_visible() {
            true => (start, height - tall, width, tall),
            false => (0, 0, 0, 0),
        };
        if self.input.replace(area) == area {
            return;
        }
        let (x, y, width, height) = area;
        let area = gtk::cairo::RectangleInt::new(x, y, width, height);
        surface.set_input_region(Some(&gtk::cairo::Region::create_rectangle(&area)));
        // GTK sends the region along with the next frame, so ask for one.
        self.stage.queue_draw();
    }

    // ----------------------------------------------------------- hiding

    /// Whether the dock is in a window's way.
    fn in_the_way(&self) -> bool {
        let views = self.views.borrow();
        let Some(views) = views.as_ref() else {
            // No positions: at least make room for maximized windows.
            return self.windows.borrow().iter().any(Window::covers_panel);
        };
        let monitor = self
            .window
            .surface()
            .and_then(|surface| self.stage.display().monitor_at_surface(&surface));
        let Some(monitor) = monitor else { return false };
        let icon_size = self.config.borrow().icon_size;
        layout::overlapped(
            views,
            &monitor.connector().unwrap_or_default(),
            (monitor.geometry().width(), monitor.geometry().height()),
            (
                layout::bar_width(&self.slots(), icon_size),
                layout::bar_height(icon_size),
            ),
        )
    }

    fn update_away(self: &Rc<Self>) {
        let busy = self.inside.get() || self.menu_open.get() || self.drag.borrow().is_some();
        let away = !busy
            && match self.config.borrow().hide {
                Hide::Never => false,
                Hide::Dodge => self.in_the_way(),
                Hide::Always => true,
            };
        if !away {
            if let Some(timer) = self.hide_timer.take() {
                timer.remove();
            }
            self.set_away(false);
        } else if !self.away.get() && self.hide_timer.borrow().is_none() {
            let this = self.clone();
            let timer = glib::timeout_add_local_once(HIDE_AFTER, move || {
                this.hide_timer.take();
                this.set_away(true);
            });
            self.hide_timer.replace(Some(timer));
        }
    }

    fn set_away(self: &Rc<Self>, away: bool) {
        if self.away.replace(away) == away {
            return;
        }
        if away {
            self.dock.add_css_class("away");
        } else {
            self.dock.remove_css_class("away");
        }
        self.animate();
    }

    // --------------------------------------------------------- dragging

    /// Drag an item along the dock to move it (or pin it, among the pinned
    /// ones), or off the dock to unpin it.
    fn drag_item(self: &Rc<Self>, item: &Rc<Item>) {
        if item.app.is_none() {
            return;
        }
        let source = gtk::DragSource::new();
        source.set_actions(gdk::DragAction::MOVE);
        source.connect_prepare(|_, _, _| {
            Some(gdk::ContentProvider::for_value(&DraggedItem.to_value()))
        });
        let (this, weak) = (self.clone(), Rc::downgrade(item));
        source.connect_drag_begin(move |source, _| {
            let Some(item) = weak.upgrade() else { return };
            let half = this.config.borrow().icon_size / 2;
            source.set_icon(item.icon().as_ref(), half, half);
            item.set_class("dragged", true);
            this.drag.replace(Some(Drag {
                id: item.id.clone(),
                pinned: this.config.borrow().pinned.clone(),
                over: true,
            }));
            this.animate();
        });
        let this = self.clone();
        source.connect_drag_cancel(move |_, _, _| {
            let Some(drag) = this.drag.take() else {
                return false;
            };
            // Not from the reason: Wayland gives the same one for every drag
            // that nothing took.
            let off_the_dock = !drag.over;
            this.config.borrow_mut().pinned = drag.pinned;
            if off_the_dock {
                this.set_pinned(&drag.id, false);
            } else {
                this.sync();
            }
            // True: no animation of it flying back.
            off_the_dock
        });
        let (this, weak) = (self.clone(), Rc::downgrade(item));
        source.connect_drag_end(move |_, _, _| {
            if let Some(item) = weak.upgrade() {
                item.set_class("dragged", false);
            }
            if this.drag.take().is_some() {
                this.config.borrow().save();
            }
            this.pointer_left();
        });
        item.widget.add_controller(source);
    }

    /// Move the dragged item to where the pointer is among the pinned ones.
    fn drag_to(self: &Rc<Self>, x: f64) {
        let Some(id) = self.drag.borrow().as_ref().map(|drag| drag.id.clone()) else {
            return;
        };
        let pinned = self.pinned_count.get();
        let others: Vec<(String, f64)> = self
            .items
            .borrow()
            .iter()
            .zip(self.centers())
            .take(pinned)
            .filter(|(item, _)| item.id != id)
            .map(|(item, center)| (item.id.clone(), center))
            .collect();
        let centers: Vec<f64> = others.iter().map(|(_, center)| *center).collect();
        let index = layout::insert_index(&centers, x);
        // A running app past the last pinned one stays where it is.
        if !self.is_pinned(&id) && index == others.len() {
            return;
        }
        let mut order = self.config.borrow().pinned.clone();
        order.retain(|other| *other != id);
        // Pinned apps that aren't installed have no item but keep their place.
        let place = match others.get(index) {
            Some((next, _)) => order.iter().position(|other| other == next),
            None => others
                .last()
                .and_then(|(last, _)| order.iter().position(|other| other == last))
                .map(|last| last + 1),
        };
        order.insert(place.unwrap_or(order.len()), id);
        if order != self.config.borrow().pinned {
            self.config.borrow_mut().pinned = order;
            self.sync();
        }
    }

    /// Take our own items, and files: onto an app to open them with it, or a
    /// desktop file anywhere to pin it.
    fn accept_drops(self: &Rc<Self>) {
        let target = gtk::DropTarget::new(
            glib::Type::INVALID,
            gdk::DragAction::COPY | gdk::DragAction::MOVE,
        );
        target.set_types(&[DraggedItem::static_type(), gdk::FileList::static_type()]);
        let this = self.clone();
        target.connect_enter(move |_, x, _| this.drop_at(x));
        let this = self.clone();
        target.connect_motion(move |_, x, _| this.drop_at(x));
        let this = self.clone();
        target.connect_leave(move |_| {
            this.mark_drop(None);
            if let Some(drag) = this.drag.borrow_mut().as_mut() {
                drag.over = false;
                return;
            }
            this.pointer_left();
        });
        let this = self.clone();
        target.connect_drop(move |_, value, x, _| {
            this.mark_drop(None);
            match value.get::<gdk::FileList>() {
                Ok(files) => this.drop_files(&files.files(), x),
                // Already moved while it was dragged; drag-end saves it.
                Err(_) => this.drag.borrow().is_some(),
            }
        });
        self.stage.add_controller(target);
    }

    fn drop_at(self: &Rc<Self>, x: f64) -> gdk::DragAction {
        self.inside.set(true);
        self.pointer.set(x);
        self.update_away();
        if self.drag.borrow().is_some() {
            if let Some(drag) = self.drag.borrow_mut().as_mut() {
                drag.over = true;
            }
            self.drag_to(x);
            return gdk::DragAction::MOVE;
        }
        self.mark_drop(self.item_at(x));
        gdk::DragAction::COPY
    }

    fn mark_drop(&self, on: Option<Rc<Item>>) {
        for item in self.items.borrow().iter() {
            item.set_class("drop", on.as_ref().is_some_and(|on| on.id == item.id));
        }
    }

    fn item_at(&self, x: f64) -> Option<Rc<Item>> {
        self.items
            .borrow()
            .iter()
            .find(|item| {
                item.widget
                    .compute_bounds(&self.stage)
                    .is_some_and(|bounds| {
                        let start = f64::from(bounds.x());
                        (start..start + f64::from(bounds.width())).contains(&x)
                    })
            })
            .cloned()
    }

    fn drop_files(self: &Rc<Self>, files: &[gio::File], x: f64) -> bool {
        // Desktop files the system knows by their name.
        let ids: Vec<String> = files
            .iter()
            .filter_map(|file| file.basename()?.to_str().map(String::from))
            .filter(|name| name.ends_with(".desktop") && self.app(name).is_some())
            .collect();
        if !files.is_empty() && ids.len() == files.len() {
            for id in ids.iter().filter(|id| !self.is_pinned(id)) {
                self.set_pinned(id, true);
            }
            return true;
        }
        let Some(item) = self.item_at(x).filter(|item| item.app.is_some()) else {
            return false;
        };
        self.start(&item, |app| apps::launch(app, files));
        true
    }
}
