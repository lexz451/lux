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

use crate::card::{self, Act, Card, Place, WIDTH};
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
    /// The field for an answer is open: it stays.
    writing: Cell<bool>,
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
        // Exclusive only to begin with (update_keyboard).
        window.connect_is_active_notify(|window| {
            if window.is_active() && window.keyboard_mode() == KeyboardMode::Exclusive {
                window.set_keyboard_mode(KeyboardMode::OnDemand);
            }
        });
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
        let shown = self.find(item.id);
        if let Some(banner) = shown {
            // An open field stays open, if the new version has one too.
            let writing = banner.writing.get() && item.reply.is_some();
            banner.writing.set(writing);
            banner.critical.set(item.critical);
            let card = self.card(item, writing);
            banner.shift.set_child(&card.root);
            if let Some(field) = card.reply.filter(|_| writing) {
                field.focus();
            }
            self.update_keyboard(false);
            return;
        }

        // An answer begun in the pane comes back with "Reply": a new banner
        // never takes the keyboard.
        let shift = Shift::new(&self.card(item, false).root);
        shift.set_offset(AWAY);
        let revealer = gtk::Revealer::new();
        revealer.set_transition_duration(SLIDE);
        revealer.set_child(Some(&shift));
        let banner = Rc::new(Banner {
            id: item.id,
            critical: Cell::new(item.critical),
            leaving: Cell::new(false),
            writing: Cell::new(false),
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

    pub fn is_writing(&self, id: u32) -> bool {
        self.find(id).is_some_and(|banner| banner.writing.get())
    }

    /// The window has the keyboard only while a field for an answer is open.
    /// `take`: the user just opened it. After that a click elsewhere gives the
    /// keyboard to what was clicked.
    fn update_keyboard(self: &Rc<Self>, take: bool) {
        let writing = {
            let banners = self.banners.borrow();
            banners.iter().any(|b| b.writing.get() && !b.leaving.get())
        };
        if !writing {
            self.window.set_keyboard_mode(KeyboardMode::None);
        } else if take {
            self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        }
    }

    /// A button of a banner was pressed.
    fn act(self: &Rc<Self>, id: u32, act: Act) {
        let Some(center) = self.center.upgrade() else {
            return;
        };
        if let Some(banner) = self.find(id) {
            let writing = matches!(act, Act::Write(_));
            if banner.writing.replace(writing) != writing {
                self.update_keyboard(writing);
            }
        }
        center.act(id, act);
    }

    fn card(self: &Rc<Self>, item: &Notification, writing: bool) -> Card {
        let id = item.id;
        let center = self.center.clone();
        let click = move || {
            if let Some(center) = center.upgrade() {
                center.invoke(id, None);
            }
        };
        let draft = self.center.upgrade().and_then(|center| center.draft(id));
        let this = Rc::downgrade(self);
        let card = card::new(
            item,
            0,
            Place::Banner,
            draft.as_ref().filter(|_| writing),
            move |act| {
                if let Some(this) = this.upgrade() {
                    this.act(id, act);
                }
            },
        );
        if let (Some(field), Some(draft)) = (&card.reply, &draft) {
            field.set_draft(draft);
        }
        card.time.set_label("now");
        card.root.set_margin_start(GAP);
        card.root.set_margin_end(GAP);
        card.root.set_margin_top(GAP);
        card.main.connect_clicked(move |_| click());
        let center = self.center.clone();
        card.close.connect_clicked(move |_| {
            if let Some(center) = center.upgrade() {
                center.close(id, Reason::Dismissed);
            }
        });
        card::set_label(&card.close, "Close");
        card
    }

    /// The oldest banner makes way, a critical one only for other critical
    /// ones, and one the user is writing in last. It's still in the pane.
    fn make_room(self: &Rc<Self>) {
        let extra = {
            let banners = self.banners.borrow();
            let shown: Vec<_> = banners.iter().filter(|b| !b.leaving.get()).collect();
            if shown.len() <= MAX {
                return;
            }
            let older = &shown[1..];
            let stays = |b: &&&Rc<Banner>| (b.writing.get(), b.critical.get());
            // The first of the least important, from the oldest on.
            let oldest = older.iter().rev().min_by_key(stays);
            Rc::clone(oldest.expect("more than one"))
        };
        self.leave(&extra);
    }

    fn leave(self: &Rc<Self>, banner: &Rc<Banner>) {
        if banner.leaving.replace(true) {
            return;
        }
        self.update_keyboard(false);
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
        // Not in the field for an answer: there it selects text.
        drag.connect_drag_begin(|drag, x, y| {
            let at = drag
                .widget()
                .and_then(|w| w.pick(x, y, gtk::PickFlags::DEFAULT));
            if at.is_some_and(|at| at.ancestor(gtk::Entry::static_type()).is_some()) {
                drag.set_state(gtk::EventSequenceState::Denied);
            }
        });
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
