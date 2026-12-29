//! One screen's dock: a layer-shell window along its bottom edge with
//! the pinned and running apps, and everything the pointer does to it.
//!
//! The window is as wide as the screen and tall enough for enlarged icons
//! and name labels, but only takes input where the dock is (`set_input`), so
//! clicks around it reach what's underneath.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::toplevels::Window;
use lux_shell::wayfire;

use crate::badges::Update;
use crate::config::{Hide, SIZES};
use crate::item::Item;
use crate::layout::{self, Slot};
use crate::model::{Drag, Model};
use crate::previews::{self, Previews};
use crate::{apps, menu, trash};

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

pub struct Dock {
    pub model: Rc<Model>,
    /// The name of the screen it's on.
    pub screen: String,
    pub monitor: gdk::Monitor,
    window: gtk::Window,
    stage: gtk::Overlay,
    /// The background with the row of items over it.
    dock: gtk::Overlay,
    bar: gtk::Box,
    row: gtk::Box,
    separator: gtk::Box,
    trash_separator: gtk::Box,
    label: gtk::Label,
    /// The label with the arrow under it.
    bubble: gtk::Box,

    items: RefCell<Vec<Rc<Item>>>,

    pointer: Cell<f64>,
    inside: Cell<bool>,
    hovered: RefCell<Option<Rc<Item>>>,
    /// Magnification, from 0 to 1.
    level: Cell<f64>,
    ticking: Cell<bool>,
    /// Frames left to run after the last change, for the new layout.
    settle: Cell<u32>,
    last_frame: Cell<i64>,

    menu: RefCell<Option<gtk::PopoverMenu>>,
    pub previews: Previews,
    away: Cell<bool>,
    /// Where the dock starts, and its width.
    place: Cell<(i32, i32)>,
    /// Where input was last set to be taken: x, y, width and height.
    input: Cell<(i32, i32, i32, i32)>,
    hide_timer: RefCell<Option<glib::SourceId>>,
    /// What Wayfire was last told (`tell_minimize_targets`).
    minimize_targets: RefCell<Vec<(String, i32, i32)>>,
}

impl Dock {
    pub fn new(
        app: &adw::Application,
        model: &Rc<Model>,
        monitor: &gdk::Monitor,
        screen: &str,
    ) -> Rc<Dock> {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("lux-dock-bar");
        bar.set_valign(gtk::Align::End);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.set_valign(gtk::Align::End);
        row.set_margin_start(layout::BAR_PADDING);
        row.set_margin_end(layout::BAR_PADDING);
        let [separator, trash_separator] = std::array::from_fn(|_| {
            let separator = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            separator.add_css_class("lux-dock-separator");
            separator.set_valign(gtk::Align::End);
            row.append(&separator);
            separator
        });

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
        stage.add_css_class("lux-dock-stage");
        stage.set_child(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        stage.add_overlay(&dock);
        stage.add_overlay(&bubble);

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.init_layer_shell();
        window.set_monitor(Some(monitor));
        window.set_namespace(Some("lux-dock"));
        window.add_css_class("lux-dock-window");
        window.set_layer(Layer::Top);
        window.set_keyboard_mode(KeyboardMode::None);
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_child(Some(&stage));

        let this = Rc::new(Dock {
            model: model.clone(),
            screen: screen.to_owned(),
            monitor: monitor.clone(),
            window,
            stage,
            dock,
            bar,
            row,
            separator,
            trash_separator,
            label,
            bubble,
            items: RefCell::default(),
            pointer: Cell::new(0.0),
            inside: Cell::new(false),
            hovered: RefCell::default(),
            level: Cell::new(0.0),
            ticking: Cell::new(false),
            settle: Cell::new(0),
            last_frame: Cell::new(0),
            menu: RefCell::default(),
            previews: Previews::default(),
            away: Cell::new(false),
            place: Cell::new((0, 0)),
            input: Cell::new((-1, 0, 0, 0)),
            hide_timer: RefCell::default(),
            minimize_targets: RefCell::default(),
        });
        this.apply_config();
        this.follow_pointer();
        this.accept_drops();
        this.follow_window();
        this.sync();
        // In its place from the first frame.
        this.lay_out();
        this.window.present();
        this
    }

    fn follow_window(self: &Rc<Self>) {
        // The window's size is known only once it's laid out, and changes with
        // the screen's.
        let weak = Rc::downgrade(self);
        self.window.connect_realize(move |window| {
            let weak = weak.clone();
            if let Some(this) = weak.upgrade() {
                // A new surface takes input everywhere.
                this.input.set((-1, 0, 0, 0));
                this.tell_switcher();
            }
            if let Some(surface) = window.surface() {
                surface.connect_layout(move |_, _, _| {
                    if let Some(this) = weak.upgrade() {
                        this.animate();
                        this.update_away();
                    }
                });
            }
        });
        // Sharp icons on a screen with another scale.
        let weak = Rc::downgrade(self);
        self.window.connect_scale_factor_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.load_icons();
            }
        });
    }

    /// Its screen is gone.
    pub fn close(&self) {
        self.model.forget_drag(&self.screen);
        self.previews.close();
        if let Some(timer) = self.hide_timer.take() {
            timer.remove();
        }
        if let Some(menu) = self.menu.take() {
            menu.unparent();
        }
        // The menu's actions hold the dock.
        self.stage
            .insert_action_group(menu::GROUP, None::<&gio::ActionGroup>);
        self.window.destroy();
    }

    pub fn item(&self, id: &str) -> Option<Rc<Item>> {
        self.items
            .borrow()
            .iter()
            .find(|item| item.id == id)
            .cloned()
    }

    pub fn update_badge(&self, id: &str, update: &Update) {
        if let Some(item) = self.item(id) {
            item.update(update);
        }
    }

    /// Take all items out; `sync` makes new ones.
    pub fn clear(&self) {
        for item in self.items.take() {
            self.row.remove(&item.widget);
        }
        self.hovered.replace(None);
    }

    /// Make the items match the model's entries.
    pub fn sync(self: &Rc<Self>) {
        let pinned_count = self.model.pinned_count.get();
        let mut old = self.items.take();
        let old_trash = old
            .iter()
            .position(|item| item.is_trash() && self.model.trash().is_some())
            .map(|position| old.remove(position));
        let mut items = Vec::new();
        let mut previous: Option<gtk::Widget> = None;
        let icon_size = self.model.config.borrow().icon_size;
        for (index, entry) in self.model.entries.borrow().iter().enumerate() {
            if index == pinned_count {
                self.row
                    .reorder_child_after(&self.separator, previous.as_ref());
                previous = Some(self.separator.clone().upcast());
            }
            let item = match old.iter().position(|item| item.id == entry.id) {
                Some(position) => old.remove(position),
                None => {
                    let (app, name) = (entry.app.clone(), &entry.window_name);
                    let item = Rc::new(Item::new(&entry.id, app, name, icon_size));
                    if let Some(badge) = self.model.badge(&entry.id) {
                        item.update(&badge);
                    }
                    self.row.append(&item.widget);
                    self.follow_item(&item);
                    item
                }
            };
            item.set_windows(entry.windows.clone());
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
        self.trash_separator.set_visible(!items.is_empty());
        if let Some(full) = self.model.trash() {
            let item = match old_trash {
                Some(item) => item,
                None => {
                    let item = Rc::new(Item::new(trash::ID, None, "Trash", icon_size));
                    self.row.append(&item.widget);
                    self.follow_item(&item);
                    item
                }
            };
            item.set_full(full, icon_size);
            self.row
                .reorder_child_after(&self.trash_separator, previous.as_ref());
            self.row
                .reorder_child_after(&item.widget, Some(&self.trash_separator));
            items.push(item);
        } else {
            self.trash_separator.set_visible(false);
        }
        self.dock.set_visible(!items.is_empty());
        self.items.replace(items);
        previews::changed(self);
        self.animate();
        self.tell_switcher();
    }

    /// Once the window can draw.
    fn tell_switcher(&self) {
        if let Some(renderer) = self.window.renderer() {
            let items = self.items.borrow();
            let apps = items.iter().filter(|item| !item.is_trash());
            self.model.switcher.tell(apps.map(Rc::as_ref), &renderer);
        }
    }

    fn slots(&self) -> Vec<Slot> {
        let items = self.items.borrow();
        let trash = items.last().is_some_and(|item| item.is_trash());
        let apps = items.len() - usize::from(trash);
        layout::slots(self.model.pinned_count.get(), apps, trash)
    }

    // ---------------------------------------------------------- actions

    /// A click: start the app, or bring up its window, minimize it if it was
    /// already in front, or go to its next window if it has several.
    fn activate(self: &Rc<Self>, item: &Rc<Item>) {
        if item.is_trash() {
            return trash::open(apps::context().as_ref());
        }
        let windows = item.windows.borrow().clone();
        let active = windows.iter().position(Window::is_active);
        match (windows.as_slice(), active) {
            ([], _) => self.start(item, |app| apps::launch(app, &[])),
            ([window], Some(_)) => self.model.minimize(window),
            (windows, active) => {
                self.model
                    .focus(&windows[active.map_or(0, |active| (active + 1) % windows.len())]);
            }
        }
    }

    /// The nth app, from 1.
    pub fn activate_number(self: &Rc<Self>, number: usize) {
        let item = self.items.borrow().get(number - 1).cloned();
        if let Some(item) = item.filter(|item| !item.is_trash()) {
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
        self.model.focus(&windows[next]);
    }

    pub fn new_window(self: &Rc<Self>, item: &Rc<Item>) {
        self.start(item, apps::new_window);
    }

    fn start(&self, item: &Rc<Item>, launch: impl Fn(&DesktopAppInfo)) {
        let Some(app) = &item.app else { return };
        launch(app);
        item.started();
        let (item, start) = (item.clone(), item.start_count());
        glib::timeout_add_local_once(START_TIMEOUT, move || item.start_ended(start));
    }

    pub fn apply_config(&self) {
        let config = self.model.config.borrow().clone();
        let height = layout::bar_height(config.icon_size);
        self.bar.set_height_request(height);
        for separator in [&self.separator, &self.trash_separator] {
            separator.set_height_request(config.icon_size - 8);
        }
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
        self.load_icons();
    }

    pub fn load_icons(&self) {
        let icon_size = self.model.config.borrow().icon_size;
        for item in self.items.borrow().iter() {
            item.load_icon(icon_size);
        }
    }

    // ---------------------------------------------------------- pointer

    fn follow_pointer(self: &Rc<Self>) {
        let motion = gtk::EventControllerMotion::new();
        let dock = Rc::downgrade(self);
        motion.connect_enter(move |_, x, _| {
            if let Some(this) = dock.upgrade() {
                this.pointer_at(x);
            }
        });
        let dock = Rc::downgrade(self);
        motion.connect_motion(move |_, x, _| {
            if let Some(this) = dock.upgrade() {
                this.pointer_at(x);
            }
        });
        let dock = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(this) = dock.upgrade()
                && this.menu.borrow().is_none()
            {
                this.pointer_left();
            }
        });
        self.stage.add_controller(motion);

        // The dock's own menu, from the parts that aren't an item.
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let dock = Rc::downgrade(self);
        click.connect_pressed(move |_, _, x, _| {
            if let Some(this) = dock.upgrade() {
                // From the dock's own start to the window's.
                this.open_menu(None, f64::from(this.place.get().0) + x);
            }
        });
        self.dock.add_controller(click);
    }

    fn pointer_at(self: &Rc<Self>, x: f64) {
        self.pointer.set(x);
        if !self.inside.replace(true) {
            self.update_away();
        }
        self.animate();
    }

    pub fn pointer_left(self: &Rc<Self>) {
        self.inside.set(false);
        self.hovered.replace(None);
        self.update_away();
        self.animate();
    }

    fn follow_item(self: &Rc<Self>, item: &Rc<Item>) {
        let motion = gtk::EventControllerMotion::new();
        let (dock, hovered) = (Rc::downgrade(self), Rc::downgrade(item));
        motion.connect_enter(move |_, _, _| {
            let Some(this) = dock.upgrade() else { return };
            this.hovered.replace(hovered.upgrade());
            if let Some(item) = hovered.upgrade() {
                previews::entered(&this, &item);
            }
            this.animate();
        });
        let (dock, left) = (Rc::downgrade(self), Rc::downgrade(item));
        motion.connect_leave(move |_| {
            let Some(this) = dock.upgrade() else { return };
            let left = left.upgrade().map(|item| item.id.clone());
            let mut hovered = this.hovered.borrow_mut();
            if hovered.as_ref().map(|item| item.id.clone()) == left {
                *hovered = None;
            }
            drop(hovered);
            previews::left(&this);
            this.animate();
        });
        item.widget.add_controller(motion);

        let click = gtk::GestureClick::new();
        click.set_button(0);
        let (dock, weak) = (Rc::downgrade(self), Rc::downgrade(item));
        click.connect_pressed(move |click, _, _, _| {
            let (Some(this), Some(item)) = (dock.upgrade(), weak.upgrade()) else {
                return;
            };
            if click.current_button() == gdk::BUTTON_SECONDARY {
                click.set_state(gtk::EventSequenceState::Claimed);
                let x = item
                    .widget
                    .compute_bounds(&this.stage)
                    .map_or(0.0, |bounds| f64::from(bounds.x() + bounds.width() / 2.0));
                this.open_menu(Some(&item), x);
            }
        });
        let (dock, weak) = (Rc::downgrade(self), Rc::downgrade(item));
        click.connect_released(move |click, _, _, _| {
            let (Some(this), Some(item)) = (dock.upgrade(), weak.upgrade()) else {
                return;
            };
            this.previews.close();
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
        let (dock, weak) = (Rc::downgrade(self), Rc::downgrade(item));
        scroll.connect_scroll(move |_, _, dy| {
            if let (Some(this), Some(item)) = (dock.upgrade(), weak.upgrade())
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
        if self.menu.borrow().is_some() {
            return;
        }
        self.previews.close();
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
        let icon = item.map_or(self.model.config.borrow().icon_size, |item| item.size());
        let top = self.stage.height() - layout::MARGIN - layout::BELOW_ICON - icon - 4;
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, top, 1, 1)));
        let weak = Rc::downgrade(self);
        popover.connect_closed(move |popover| {
            if let Some(this) = weak.upgrade() {
                this.menu.replace(None);
                this.window.set_keyboard_mode(KeyboardMode::None);
                this.pointer_left();
            }
            // After the chosen entry's action has run.
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        self.menu.replace(Some(popover.clone()));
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
        let dock = Rc::downgrade(self);
        self.stage.add_tick_callback(move |_, clock| {
            let Some(this) = dock.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let last = this.last_frame.replace(now);
            let seconds = if last == 0 {
                0.016
            } else {
                (now - last) as f64 / 1e6
            };
            let magnify = this.model.config.borrow().magnify
                && this.inside.get()
                && this.model.drag.borrow().is_none();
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
            this.tell_minimize_targets();
            glib::ControlFlow::Break
        });
    }

    /// Tell Wayfire where minimized windows go, when that changed. Where the icons
    /// rest: not enlarged, and also while the dock is away.
    fn tell_minimize_targets(&self) {
        let size = self.model.config.borrow().icon_size;
        let up = layout::MARGIN + layout::BELOW_ICON + size / 2;
        let mut targets = Vec::new();
        for (item, center) in self.items.borrow().iter().zip(self.centers()) {
            for window in item.windows.borrow().iter() {
                let target = (window.app_id.clone(), center.round() as i32, up);
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        if *self.minimize_targets.borrow() == targets {
            return;
        }
        if let Err(err) = wayfire::set_minimize_targets(&self.screen, size, &targets) {
            eprintln!("lux-dock: where windows are minimized to: {err}");
        }
        self.minimize_targets.replace(targets);
    }

    /// The window's width, which is the screen's: also before it's laid out.
    pub fn width(&self) -> i32 {
        match self.stage.width() {
            0 => self.monitor.geometry().width(),
            width => width,
        }
    }

    fn centers(&self) -> Vec<f64> {
        let icon_size = self.model.config.borrow().icon_size;
        layout::centers(&self.slots(), icon_size, self.width())
    }

    fn lay_out(&self) {
        let icon_size = self.model.config.borrow().icon_size;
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
            self.width(),
            self.pointer.get(),
        );
        self.place.set(place);
        self.dock.set_margin_start(place.0.max(0));
        self.place_label();
        self.set_input();
    }

    pub fn scale_factor(&self) -> i32 {
        self.window.scale_factor()
    }

    /// Where an item's middle is, and how far above the screen's edge it ends.
    pub fn above(&self, item: &Item) -> Option<(f64, i32)> {
        let bounds = item.widget.compute_bounds(&self.stage)?;
        let center = f64::from(bounds.x() + bounds.width() / 2.0);
        let top = layout::MARGIN + layout::bar_height(item.size());
        Some((center, top))
    }

    /// Whether nothing else is going on that previews would be in the way of.
    pub fn may_preview(&self) -> bool {
        self.menu.borrow().is_none() && self.model.drag.borrow().is_none() && !self.away.get()
    }

    /// They opened or closed.
    pub fn previews_changed(self: &Rc<Self>) {
        self.update_away();
        self.animate();
    }

    /// The name of the item under the pointer, above it.
    fn place_label(&self) {
        let hovered = self.hovered.borrow();
        let item = hovered
            .as_ref()
            .filter(|_| self.may_preview() && !self.previews.is_open());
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
        let config = self.model.config.borrow();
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
        let views = self.model.views.borrow();
        let Some(views) = views.as_ref() else {
            // No positions: at least make room for maximized windows.
            let windows = self.model.windows.borrow();
            let here = |w: &&Window| w.screens.contains(&self.screen);
            return windows.iter().filter(here).any(Window::covers_panel);
        };
        let icon_size = self.model.config.borrow().icon_size;
        layout::overlapped(
            views,
            &self.screen,
            {
                let area = self.monitor.geometry();
                (area.width(), area.height())
            },
            (
                layout::bar_width(&self.slots(), icon_size),
                layout::bar_height(icon_size),
            ),
        )
    }

    pub fn update_away(self: &Rc<Self>) {
        let busy = self.previews.is_open()
            || self.inside.get()
            || self.menu.borrow().is_some()
            || self.model.drag.borrow().is_some();
        let away = !busy
            && match self.model.config.borrow().hide {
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
            let dock = Rc::downgrade(self);
            let timer = glib::timeout_add_local_once(HIDE_AFTER, move || {
                let Some(this) = dock.upgrade() else { return };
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
        let (dock, weak) = (Rc::downgrade(self), Rc::downgrade(item));
        source.connect_drag_begin(move |source, _| {
            let (Some(this), Some(item)) = (dock.upgrade(), weak.upgrade()) else {
                return;
            };
            let half = this.model.config.borrow().icon_size / 2;
            source.set_icon(item.icon().as_ref(), half, half);
            item.set_class("dragged", true);
            this.previews.close();
            this.model.drag.replace(Some(Drag {
                id: item.id.clone(),
                from: this.screen.clone(),
                pinned: this.model.config.borrow().pinned.clone(),
                over: true,
            }));
            this.animate();
        });
        let dock = Rc::downgrade(self);
        source.connect_drag_cancel(move |_, _, _| {
            // True: no animation of it flying back.
            dock.upgrade().is_some_and(|this| this.model.cancel_drag())
        });
        let (dock, weak) = (Rc::downgrade(self), Rc::downgrade(item));
        source.connect_drag_end(move |_, _, _| {
            if let Some(item) = weak.upgrade() {
                item.set_class("dragged", false);
            }
            if let Some(this) = dock.upgrade() {
                this.model.end_drag();
            }
        });
        item.widget.add_controller(source);
    }

    /// Move the dragged item to where the pointer is among the pinned ones.
    fn drag_to(self: &Rc<Self>, x: f64) {
        let Some(id) = self
            .model
            .drag
            .borrow()
            .as_ref()
            .map(|drag| drag.id.clone())
        else {
            return;
        };
        let pinned = self.model.pinned_count.get();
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
        if !self.model.is_pinned(&id) && index == others.len() {
            return;
        }
        let mut order = self.model.config.borrow().pinned.clone();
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
        if order != self.model.config.borrow().pinned {
            self.model.config.borrow_mut().pinned = order;
            self.model.sync();
        }
    }

    /// Take our own items, and files: onto an app to open them with it, onto
    /// the trash, or a desktop file anywhere else to pin it.
    fn accept_drops(self: &Rc<Self>) {
        let offered = |target: &gtk::DropTarget| {
            target
                .current_drop()
                .map_or(gdk::DragAction::empty(), |drop| drop.actions())
        };
        let target = gtk::DropTarget::new(
            glib::Type::INVALID,
            gdk::DragAction::COPY | gdk::DragAction::MOVE,
        );
        target.set_types(&[DraggedItem::static_type(), gdk::FileList::static_type()]);
        let dock = Rc::downgrade(self);
        target.connect_enter(move |target, x, _| {
            dock.upgrade().map_or(gdk::DragAction::empty(), |this| {
                this.drop_at(x, offered(target))
            })
        });
        let dock = Rc::downgrade(self);
        target.connect_motion(move |target, x, _| {
            dock.upgrade().map_or(gdk::DragAction::empty(), |this| {
                this.drop_at(x, offered(target))
            })
        });
        let dock = Rc::downgrade(self);
        target.connect_leave(move |_| {
            let Some(this) = dock.upgrade() else { return };
            this.mark_drop(None);
            if let Some(drag) = this.model.drag.borrow_mut().as_mut() {
                drag.over = false;
                return;
            }
            this.pointer_left();
        });
        let dock = Rc::downgrade(self);
        target.connect_drop(move |_, value, x, _| {
            let Some(this) = dock.upgrade() else {
                return false;
            };
            this.mark_drop(None);
            match value.get::<gdk::FileList>() {
                Ok(files) => this.drop_files(&files.files(), x),
                // Already moved while it was dragged; drag-end saves it.
                Err(_) => this.model.drag.borrow().is_some(),
            }
        });
        self.stage.add_controller(target);
    }

    fn drop_at(self: &Rc<Self>, x: f64, offered: gdk::DragAction) -> gdk::DragAction {
        self.inside.set(true);
        self.pointer.set(x);
        self.update_away();
        if self.model.drag.borrow().is_some() {
            if let Some(drag) = self.model.drag.borrow_mut().as_mut() {
                drag.over = true;
            }
            self.drag_to(x);
            return gdk::DragAction::MOVE;
        }
        let item = self.item_at(x);
        let trash = item.as_ref().is_some_and(|item| item.is_trash());
        self.mark_drop(item);
        // What only lets itself be copied can go to the trash too.
        match trash && offered.contains(gdk::DragAction::MOVE) {
            true => gdk::DragAction::MOVE,
            false => gdk::DragAction::COPY,
        }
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
        if self.item_at(x).is_some_and(|item| item.is_trash()) {
            trash::take(files);
            return true;
        }
        // Desktop files the system knows by their name.
        let ids: Vec<String> = files
            .iter()
            .filter_map(|file| file.basename()?.to_str().map(String::from))
            .filter(|name| name.ends_with(".desktop") && self.model.app(name).is_some())
            .collect();
        if !files.is_empty() && ids.len() == files.len() {
            for id in ids.iter().filter(|id| !self.model.is_pinned(id)) {
                self.model.set_pinned(id, true);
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
