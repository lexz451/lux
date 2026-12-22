//! Banners: new notifications, in the top right corner under the panel,
//! newest on top. The window is only as large as they are, and gone when
//! there are none.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::shift::Shift;
use lux_shell::surface::{GAP, SLIDE};

use crate::card::{self, Place, WIDTH};
use crate::center::Center;
use crate::notification::Notification;
use crate::server::Reason;

/// Most banners at a time; the oldest makes way.
const MAX: usize = 4;
/// How far a banner is off the screen.
const AWAY: f64 = (WIDTH + 3 * GAP) as f64;
const LEAVE: u32 = 220;
/// Dragged this far, a banner goes.
const FAR: f64 = 90.0;

pub struct Banners {
    window: gtk::Window,
    list: gtk::Box,
    /// Newest first.
    banners: RefCell<Vec<Rc<Banner>>>,
    center: Weak<Center>,
}

struct Banner {
    id: u32,
    critical: Cell<bool>,
    leaving: Cell<bool>,
    revealer: gtk::Revealer,
    shift: Shift,
}

impl Banners {
    pub fn new(app: &adw::Application, center: &Rc<Center>) -> Rc<Banners> {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.set_valign(gtk::Align::Start);
        // For the last one's shadow.
        list.set_margin_bottom(18);
        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.set_title(Some("Notifications"));
        window.init_layer_shell();
        window.set_namespace(Some("lux-notifications"));
        window.add_css_class("lux-pane");
        // Over fullscreen windows too.
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_child(Some(&list));
        // Always as large as the banners: a resizable one never shrinks.
        window.set_resizable(false);

        let pointer = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(center);
        pointer.connect_contains_pointer_notify(move |pointer| {
            if let Some(center) = weak.upgrade() {
                center.hold(pointer.contains_pointer());
            }
        });
        list.add_controller(pointer);

        Rc::new(Banners {
            window,
            list,
            banners: RefCell::default(),
            center: Rc::downgrade(center),
        })
    }

    /// Slide a banner in, or put the new version in the place of the old.
    pub fn show(self: &Rc<Self>, item: &Notification) {
        let card = self.card(item);
        let shown = self.find(item.id);
        if let Some(banner) = shown {
            banner.critical.set(item.critical);
            banner.shift.set_child(&card);
            return;
        }

        let shift = Shift::new(&card);
        shift.set_offset(AWAY);
        let revealer = gtk::Revealer::new();
        revealer.set_transition_duration(SLIDE);
        revealer.set_child(Some(&shift));
        let banner = Rc::new(Banner {
            id: item.id,
            critical: Cell::new(item.critical),
            leaving: Cell::new(false),
            revealer,
            shift,
        });
        self.follow_drag(&banner);
        self.list.prepend(&banner.revealer);
        self.banners.borrow_mut().insert(0, Rc::clone(&banner));
        self.window.present();
        banner.revealer.set_reveal_child(true);
        banner.shift.slide(0.0, SLIDE, || {});
        self.make_room();
    }

    pub fn hide(self: &Rc<Self>, id: u32) {
        if let Some(banner) = self.find(id) {
            self.leave(&banner);
        }
    }

    pub fn hide_all(self: &Rc<Self>) {
        let all = self.banners.borrow().clone();
        for banner in all {
            self.leave(&banner);
        }
    }

    /// The banner that shows this notification, unless it's on its way out.
    fn find(&self, id: u32) -> Option<Rc<Banner>> {
        let banners = self.banners.borrow();
        let mut shown = banners.iter().filter(|banner| !banner.leaving.get());
        shown.find(|banner| banner.id == id).cloned()
    }

    fn card(&self, item: &Notification) -> gtk::Overlay {
        let id = item.id;
        let center = self.center.clone();
        let act = move |action: Option<&str>| {
            if let Some(center) = center.upgrade() {
                center.invoke(id, action);
            }
        };
        let click = act.clone();
        let card = card::new(item, 0, Place::Banner, move |key| act(Some(key)));
        card.time.set_label("now");
        card.root.set_margin_start(GAP);
        card.root.set_margin_end(GAP);
        card.root.set_margin_top(GAP);
        card.main.connect_clicked(move |_| click(None));
        let center = self.center.clone();
        card.close.connect_clicked(move |_| {
            if let Some(center) = center.upgrade() {
                center.close(id, Reason::Dismissed);
            }
        });
        card::set_label(&card.close, "Close");
        card.root
    }

    /// The oldest banner makes way, a critical one only for other critical
    /// ones. It's still in the pane.
    fn make_room(self: &Rc<Self>) {
        let extra = {
            let banners = self.banners.borrow();
            let shown: Vec<_> = banners.iter().filter(|b| !b.leaving.get()).collect();
            if shown.len() <= MAX {
                return;
            }
            let older = &shown[1..];
            let oldest = older.iter().rev().find(|banner| !banner.critical.get());
            Rc::clone(oldest.unwrap_or(&older[older.len() - 1]))
        };
        self.leave(&extra);
    }

    fn leave(self: &Rc<Self>, banner: &Rc<Banner>) {
        if banner.leaving.replace(true) {
            return;
        }
        // In a flood, no time to slide out.
        let leaving = self.banners.borrow();
        let crowd = leaving.iter().filter(|b| b.leaving.get()).count() > MAX;
        drop(leaving);
        if crowd {
            self.remove(banner);
            return;
        }
        banner.shift.set_can_target(false);
        banner.revealer.set_transition_duration(LEAVE);
        banner.revealer.set_reveal_child(false);
        banner.shift.slide(AWAY, LEAVE, || {});
        let (this, banner) = (Rc::clone(self), Rc::clone(banner));
        glib::timeout_add_local_once(Duration::from_millis(u64::from(LEAVE) + 30), move || {
            this.remove(&banner);
        });
    }

    fn remove(&self, banner: &Rc<Banner>) {
        self.list.remove(&banner.revealer);
        let mut banners = self.banners.borrow_mut();
        banners.retain(|other| !Rc::ptr_eq(other, banner));
        if banners.is_empty() {
            drop(banners);
            self.window.set_visible(false);
            // The pointer can't leave a window that's gone.
            if let Some(center) = self.center.upgrade() {
                center.hold(false);
            }
        }
    }

    /// Dragged to the right, a banner follows; far enough, it's dismissed.
    fn follow_drag(self: &Rc<Self>, banner: &Rc<Banner>) {
        let drag = gtk::GestureDrag::new();
        // Before the button in the card, which would keep the click.
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let shift = banner.shift.downgrade();
        let moved = Rc::new(Cell::new(false));
        let moving = Rc::clone(&moved);
        // The gesture's coordinates are its widget's, which stays in place.
        drag.connect_drag_update(move |drag, x, _| {
            let Some(shift) = shift.upgrade() else {
                return;
            };
            if x > 8.0 && !moving.replace(true) {
                drag.set_state(gtk::EventSequenceState::Claimed);
            }
            if moving.get() {
                shift.set_offset(x.max(0.0));
            }
        });
        let (center, id) = (self.center.clone(), banner.id);
        let shift = banner.shift.downgrade();
        drag.connect_drag_end(move |_, x, _| {
            let (Some(center), Some(shift)) = (center.upgrade(), shift.upgrade()) else {
                return;
            };
            if moved.replace(false) {
                if x > FAR {
                    center.close(id, Reason::Dismissed);
                } else {
                    shift.slide(0.0, LEAVE, || {});
                }
            }
        });
        banner.revealer.add_controller(drag);
    }
}
