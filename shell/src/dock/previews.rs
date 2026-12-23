//! Small pictures of an app's windows above its icon, after the pointer has
//! rested on it: a click goes to the window, the button on it closes it.
//!
//! The windows come from Wayfire's IPC when it opens, minimized ones and those of
//! other workspaces too, and are told by their ID there. The cards show the
//! app's icon until their picture is there (`picture.rs`), taken one after the
//! other and again every second. Closed, there is no window, picture or connection.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::wayfire::{self, AppWindow};

use crate::item::Item;
use crate::picture::{Camera, Picture};
use crate::view::Dock;

/// How long the pointer rests on an icon first.
const REST: Duration = Duration::from_millis(400);
/// How long it may be between the icon and the previews.
const LEAVE: Duration = Duration::from_millis(250);
/// From one round of pictures to the next.
const AGAIN: Duration = Duration::from_secs(1);
/// Room for a picture.
const PICTURE: (i32, i32) = (200, 125);
const CARD_PADDING: i32 = 6;
const PADDING: i32 = 8;
/// Left and right of the previews at least, and between them and the icon.
const GAP: i32 = 8;

#[derive(Default)]
pub struct Previews {
    open: RefCell<Option<Open>>,
    timer: RefCell<Option<glib::SourceId>>,
    /// Counts what was asked for, so an answer that comes late is ignored.
    asked: Cell<u32>,
}

struct Open {
    /// The app's, in the dock.
    item: String,
    window: gtk::Window,
    row: gtk::Box,
    cards: Vec<Rc<Card>>,
    /// Ends the taking of pictures.
    cancel: gio::Cancellable,
    inside: Rc<Cell<bool>>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.window.destroy();
    }
}

struct Card {
    /// The window's in Wayfire's IPC.
    id: i64,
    widget: gtk::Box,
    label: gtk::Label,
    picture: gtk::Picture,
    icon: gtk::Image,
}

impl Previews {
    pub fn is_open(&self) -> bool {
        self.open.borrow().is_some()
    }

    fn is_open_for(&self, item: &Item) -> bool {
        self.open
            .borrow()
            .as_ref()
            .is_some_and(|open| open.item == item.id)
    }

    /// Now, and nothing that is still to come.
    pub fn close(&self) {
        self.stop_timer();
        self.asked.set(self.asked.get().wrapping_add(1));
        // Out of the cell first: closing a window calls back.
        let open = self.open.take();
        drop(open);
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }

    fn after(dock: &Rc<Dock>, wait: Duration, run: impl FnOnce(Rc<Dock>) + 'static) {
        dock.previews.stop_timer();
        let weak = Rc::downgrade(dock);
        let timer = glib::timeout_add_local_once(wait, move || {
            if let Some(dock) = weak.upgrade() {
                dock.previews.timer.take();
                run(dock);
            }
        });
        dock.previews.timer.replace(Some(timer));
    }
}

/// The pointer came to an item.
pub fn entered(dock: &Rc<Dock>, item: &Rc<Item>) {
    let previews = &dock.previews;
    if !dock.model.config.borrow().previews || !dock.may_preview() {
        return;
    }
    if item.windows.borrow().is_empty() {
        return left(dock);
    }
    if previews.is_open_for(item) {
        return previews.stop_timer();
    }
    // Along the dock they follow at once.
    let rest = if previews.is_open() {
        Duration::ZERO
    } else {
        REST
    };
    let item = Rc::downgrade(item);
    Previews::after(dock, rest, move |dock| ask(&dock, &item));
}

/// The pointer left an item, or the previews.
pub fn left(dock: &Rc<Dock>) {
    if !dock.previews.is_open() {
        return dock.previews.close();
    }
    Previews::after(dock, LEAVE, |dock| {
        let inside = |open: &Open| open.inside.get();
        if !dock.previews.open.borrow().as_ref().is_some_and(inside) {
            dock.previews.close();
            dock.previews_changed();
        }
    });
}

/// Windows came, went or changed.
pub fn changed(dock: &Rc<Dock>) {
    let id = dock
        .previews
        .open
        .borrow()
        .as_ref()
        .map(|open| open.item.clone());
    let Some(id) = id else { return };
    match dock.item(&id) {
        Some(item) => ask(dock, &Rc::downgrade(&item)),
        None => {
            dock.previews.close();
            dock.previews_changed();
        }
    }
}

/// Ask Wayfire for the windows, then show them.
fn ask(dock: &Rc<Dock>, item: &Weak<Item>) {
    let asked = dock.previews.asked.get().wrapping_add(1);
    dock.previews.asked.set(asked);
    let (dock, item) = (Rc::downgrade(dock), item.clone());
    glib::spawn_future_local(async move {
        let windows = gio::spawn_blocking(wayfire::app_windows).await;
        let (Some(dock), Some(item)) = (dock.upgrade(), item.upgrade()) else {
            return;
        };
        if dock.previews.asked.get() != asked || !dock.may_preview() {
            return;
        }
        let windows = match windows {
            Ok(Ok(windows)) => windows,
            Ok(Err(err)) => return eprintln!("lux-dock: previews: {err}"),
            Err(_) => return,
        };
        let windows: Vec<AppWindow> = windows
            .into_iter()
            .filter(|window| dock.model.id_for_window(&window.app_id) == item.id)
            .collect();
        show(&dock, &item, windows);
    });
}

/// Show these windows, in the previews that are open or in new ones. A window
/// that was there keeps its card.
fn show(dock: &Rc<Dock>, item: &Rc<Item>, windows: Vec<AppWindow>) {
    let Some((center, bottom)) = dock.above(item).filter(|_| !windows.is_empty()) else {
        dock.previews.close();
        return dock.previews_changed();
    };
    let mut slot = dock.previews.open.borrow_mut();
    let new = slot.is_none();
    let open = slot.get_or_insert_with(|| open(dock));
    open.item = item.id.clone();

    let width = |cards: usize| cards as i32 * (PICTURE.0 + 2 * CARD_PADDING) + 2 * PADDING;
    let screen = dock.width();
    let most = (1..=windows.len())
        .take_while(|cards| width(*cards) <= screen - 2 * GAP)
        .last()
        .unwrap_or(1);
    let old = std::mem::take(&mut open.cards);
    open.cards = windows
        .iter()
        .take(most)
        .map(|window| {
            let card = old.iter().find(|card| card.id == window.id).cloned();
            let card = card.unwrap_or_else(|| card_for(dock, item, window.id));
            let title = match window.title.is_empty() {
                true => &item.name,
                false => &window.title,
            };
            if card.label.text() != *title {
                card.label.set_text(title);
                let name = gtk::accessible::Property::Label(title);
                card.widget.update_property(&[name]);
            }
            match window.minimized {
                true => card.widget.add_css_class("minimized"),
                false => card.widget.remove_css_class("minimized"),
            }
            card
        })
        .collect();

    let same = |(a, b): (&Rc<Card>, &Rc<Card>)| Rc::ptr_eq(a, b);
    if old.len() != open.cards.len() || !old.iter().zip(&open.cards).all(same) {
        for card in &old {
            open.row.remove(&card.widget);
        }
        for card in &open.cards {
            open.row.append(&card.widget);
        }
        open.cancel.cancel();
        open.cancel = gio::Cancellable::new();
        let scale = dock.scale_factor();
        take_pictures(open.cards.clone(), scale, open.cancel.clone());
    }

    let wide = width(open.cards.len());
    let start = (center - f64::from(wide) / 2.0) as i32;
    let start = start.clamp(GAP, (screen - wide - GAP).max(GAP));
    open.window.set_default_size(wide, -1);
    open.window.set_margin(Edge::Left, start);
    open.window.set_margin(Edge::Bottom, bottom + GAP);
    let window = open.window.clone();
    drop(slot);
    if new {
        window.present();
    }
    dock.previews_changed();
}

fn open(dock: &Rc<Dock>) -> Open {
    let window = gtk::Window::new();
    if let Some(app) = gio::Application::default().and_downcast::<gtk::Application>() {
        window.set_application(Some(&app));
    }
    window.init_layer_shell();
    window.set_monitor(Some(&dock.monitor));
    // The dock's: Wayfire blurs what's behind it.
    window.set_namespace(Some("lux-dock"));
    window.add_css_class("lux-dock-window");
    window.set_layer(Layer::Top);
    window.set_keyboard_mode(KeyboardMode::None);
    // From the screen's edges, not from what the dock keeps free.
    window.set_exclusive_zone(-1);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("lux-dock-previews");
    window.set_child(Some(&row));

    let inside = Rc::new(Cell::new(false));
    let motion = gtk::EventControllerMotion::new();
    let (weak, over) = (Rc::downgrade(dock), inside.clone());
    motion.connect_enter(move |_, _, _| {
        over.set(true);
        if let Some(dock) = weak.upgrade() {
            dock.previews.stop_timer();
        }
    });
    let (weak, over) = (Rc::downgrade(dock), inside.clone());
    motion.connect_leave(move |_| {
        over.set(false);
        if let Some(dock) = weak.upgrade() {
            left(&dock);
        }
    });
    window.add_controller(motion);
    Open {
        item: String::new(),
        window,
        row,
        cards: Vec::new(),
        cancel: gio::Cancellable::new(),
        inside,
    }
}

fn card_for(dock: &Rc<Dock>, item: &Item, id: i64) -> Rc<Card> {
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::ScaleDown);
    picture.set_can_shrink(true);
    let icon = gtk::Image::new();
    icon.set_paintable(item.icon().as_ref());
    icon.set_pixel_size(48);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("circular");
    close.set_halign(gtk::Align::End);
    close.set_valign(gtk::Align::Start);
    close.set_tooltip_text(Some("Close"));

    let stage = gtk::Overlay::new();
    stage.set_size_request(PICTURE.0, PICTURE.1);
    stage.set_child(Some(&icon));
    stage.add_overlay(&picture);
    stage.add_overlay(&close);

    let label = gtk::Label::new(None);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(1);
    label.set_hexpand(true);

    let widget = gtk::Box::new(gtk::Orientation::Vertical, 4);
    widget.set_accessible_role(gtk::AccessibleRole::Button);
    widget.add_css_class("lux-dock-preview");
    widget.append(&stage);
    widget.append(&label);

    close.connect_clicked(move |_| tell(move || wayfire::close_window(id)));
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    let dock = Rc::downgrade(dock);
    click.connect_released(move |_, _, _, _| {
        tell(move || wayfire::focus_window(id));
        if let Some(dock) = dock.upgrade() {
            // Not from inside its own click.
            glib::idle_add_local_once(move || {
                dock.previews.close();
                dock.previews_changed();
            });
        }
    });
    widget.add_controller(click);
    Rc::new(Card {
        id,
        widget,
        label,
        picture,
        icon,
    })
}

/// Ask Wayfire for something, off the main thread.
fn tell(ask: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    glib::spawn_future_local(async move {
        if let Ok(Err(err)) = gio::spawn_blocking(ask).await {
            eprintln!("lux-dock: previews: {err}");
        }
    });
}

/// One window after the other, so that no two full-size copies are in memory,
/// until it's cancelled.
fn take_pictures(cards: Vec<Rc<Card>>, scale: i32, cancel: gio::Cancellable) {
    let room = ((PICTURE.0 * scale) as usize, (PICTURE.1 * scale) as usize);
    glib::spawn_future_local(async move {
        let mut camera: Option<Camera> = None;
        let mut said = false;
        loop {
            for card in &cards {
                let (used, id, stop) = (camera.take(), card.id, cancel.clone());
                let taken = gio::spawn_blocking(move || {
                    let mut camera = match used {
                        Some(camera) => camera,
                        None => Camera::new()?,
                    };
                    let picture = camera.take(id, room, &stop)?;
                    Ok::<_, Box<dyn std::error::Error + Send + Sync>>((camera, picture))
                })
                .await;
                if cancel.is_cancelled() {
                    return;
                }
                match taken {
                    Ok(Ok((used, picture))) => {
                        camera = Some(used);
                        card.icon.set_visible(false);
                        card.picture.set_paintable(Some(&texture(picture)));
                    }
                    // It keeps its icon, or the picture it had.
                    Ok(Err(err)) if !said => {
                        said = true;
                        eprintln!("lux-dock: a window's picture: {err}");
                    }
                    _ => {}
                }
            }
            glib::timeout_future(AGAIN).await;
            if cancel.is_cancelled() {
                return;
            }
        }
    });
}

fn texture(picture: Picture) -> gdk::MemoryTexture {
    gdk::MemoryTexture::new(
        picture.width as i32,
        picture.height as i32,
        gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &glib::Bytes::from_owned(picture.pixels),
        picture.width * 4,
    )
}
