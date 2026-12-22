//! The pane, like macOS's Notification Center: cards over the desktop along
//! the right edge, with the notifications by app and a calendar below them.
//!
//! Its window covers the screen under the panel, invisible, to catch the
//! click outside that closes it.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::PANEL_HEIGHT;

use crate::card::{self, Card, GAP, WIDTH};
use crate::center::Center;
use crate::notification::{Notification, ago};
use crate::server::Reason;
use crate::shift::Shift;
use crate::store::Group;

const AWAY: f64 = (WIDTH + 2 * GAP) as f64;
const SLIDE: u32 = 300;
/// Most edges that peek out under a stack's first card.
const PEEK: usize = 2;

pub struct Pane {
    window: gtk::Window,
    shift: Shift,
    list: gtk::Box,
    calendar: gtk::Calendar,
    open: Cell<bool>,
    /// Had the keyboard focus since it opened; losing it closes the pane.
    focused: Cell<bool>,
    /// Groups that show all their notifications.
    expanded: RefCell<HashSet<String>>,
    /// The cards there are, top to bottom, with when they came.
    cards: RefCell<Vec<(Notification, Card)>>,
    refresh_waits: Cell<bool>,
    center: Weak<Center>,
}

impl Pane {
    pub fn new(app: &adw::Application, center: &Rc<Center>) -> Rc<Pane> {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let calendar = gtk::Calendar::new();
        calendar.add_css_class("lux-card");
        calendar.add_css_class("lux-calendar");
        calendar.set_margin_top(GAP);
        card::set_label(&calendar, "Calendar");

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_size_request(WIDTH, -1);
        content.set_margin_start(GAP);
        content.set_margin_end(GAP);
        content.set_margin_bottom(GAP);
        content.append(&list);
        content.append(&calendar);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_child(Some(&content));
        let shift = Shift::new(&scroll);
        shift.set_halign(gtk::Align::End);
        shift.set_offset(AWAY);

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.set_title(Some("Notification Center"));
        window.init_layer_shell();
        window.set_namespace(Some("lux-notifications"));
        window.add_css_class("lux-notifications");
        window.set_layer(Layer::Overlay);
        // Over the dock too, but not over the panel, whose date closes it.
        window.set_exclusive_zone(-1);
        window.set_margin(Edge::Top, PANEL_HEIGHT);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_child(Some(&shift));

        let this = Rc::new(Pane {
            window,
            shift,
            list,
            calendar,
            open: Cell::new(false),
            focused: Cell::new(false),
            expanded: RefCell::default(),
            cards: RefCell::default(),
            refresh_waits: Cell::new(false),
            center: Rc::downgrade(center),
        });
        this.close_on_leaving();
        this
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    pub fn open(self: &Rc<Self>) {
        if self.open.replace(true) {
            return;
        }
        self.focused.set(false);
        self.expanded.borrow_mut().clear();
        self.build();
        if let Ok(today) = glib::DateTime::now_local() {
            self.calendar.set_date(Some(&today));
        }
        self.set_input(true);
        self.window.set_keyboard_mode(KeyboardMode::OnDemand);
        self.window.present();
        self.window.set_focus_visible(false);
        self.focus_card(0);
        self.shift.slide(0.0, SLIDE, || {});
        self.tell(true);

        // Keep "5m ago" right.
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(20, move || match weak.upgrade() {
            Some(this) if this.open.get() => {
                this.update_times();
                glib::ControlFlow::Continue
            }
            _ => glib::ControlFlow::Break,
        });
    }

    pub fn close(self: &Rc<Self>) {
        if !self.open.replace(false) {
            return;
        }
        // The desktop gets the pointer and the keyboard back right away.
        self.set_input(false);
        self.window.set_keyboard_mode(KeyboardMode::None);
        let weak = Rc::downgrade(self);
        self.shift.slide(AWAY, SLIDE, move || {
            if let Some(this) = weak.upgrade()
                && !this.open.get()
            {
                this.window.set_visible(false);
                this.clear();
            }
        });
        self.tell(false);
    }

    /// Show what changed, once for any number of changes at a time.
    pub fn refresh(self: &Rc<Self>) {
        if !self.open.get() || self.refresh_waits.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::timeout_add_local_once(Duration::from_millis(16), move || {
            this.refresh_waits.set(false);
            if this.open.get() {
                this.rebuild();
            }
        });
    }

    fn tell(&self, open: bool) {
        if let Some(center) = self.center.upgrade() {
            center.pane_changed(open);
        }
    }

    // ---------------------------------------------------------- closing

    /// Escape, a click outside the cards, or the focus going elsewhere (to
    /// the launcher, or a menu of the panel).
    fn close_on_leaving(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let handled = match key {
                gdk::Key::Escape => {
                    this.close();
                    true
                }
                gdk::Key::Down => this.move_focus(1),
                gdk::Key::Up => this.move_focus(-1),
                _ => false,
            };
            if handled {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(keys);

        let click = gtk::GestureClick::new();
        click.set_button(0);
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, _, x, y| {
            if let Some(this) = weak.upgrade()
                && !this.is_card(x, y)
            {
                this.close();
            }
        });
        self.window.add_controller(click);

        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            let Some(this) = weak.upgrade() else { return };
            if window.is_active() {
                this.focused.set(true);
            } else if this.focused.get() {
                this.close();
            }
        });
    }

    fn is_card(&self, x: f64, y: f64) -> bool {
        let mut widget = self.window.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(current) = widget {
            if ["lux-card", "lux-pill", "lux-close"]
                .iter()
                .any(|class| current.has_css_class(class))
                || current.is::<gtk::Scrollbar>()
            {
                return true;
            }
            widget = current.parent();
        }
        false
    }

    fn set_input(&self, on: bool) {
        if let Some(surface) = self.window.surface() {
            let nothing = gtk::cairo::Region::create();
            surface.set_input_region((!on).then_some(&nothing));
            // GTK sends the region along with the next frame.
            self.shift.queue_draw();
        }
    }

    // ------------------------------------------------------------ cards

    /// Build the list again, and keep the focus where it was.
    fn rebuild(self: &Rc<Self>) {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window);
        let at = focus.as_ref().and_then(|focus| {
            let cards = self.cards.borrow();
            let at = cards
                .iter()
                .position(|(_, card)| focus.is_ancestor(&card.root))?;
            Some((at, cards[at].0.id))
        });
        let in_list = focus.is_none_or(|focus| focus.is_ancestor(&self.list));
        self.build();
        if in_list {
            let same = at.and_then(|(_, id)| {
                let cards = self.cards.borrow();
                cards.iter().position(|(item, _)| item.id == id)
            });
            self.focus_card(same.or(at.map(|(at, _)| at)).unwrap_or(0));
        }
    }

    /// From a card to the next or the one before, instead of whichever
    /// button is nearest. False outside the cards, or past the first or last.
    fn move_focus(&self, by: isize) -> bool {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window);
        let next = focus.and_then(|focus| {
            let cards = self.cards.borrow();
            let mut cards = cards.iter();
            let at = cards.position(|(_, card)| focus.is_ancestor(&card.root))?;
            at.checked_add_signed(by)
        });
        match next {
            Some(at) if at < self.cards.borrow().len() => {
                self.window.set_focus_visible(true);
                self.focus_card(at);
                true
            }
            _ => false,
        }
    }

    /// Focus the card at this place, or the last one.
    fn focus_card(&self, at: usize) {
        let card = {
            let cards = self.cards.borrow();
            let at = at.min(cards.len().saturating_sub(1));
            cards.get(at).map(|(_, card)| card.main.clone())
        };
        match card {
            Some(card) => card.grab_focus(),
            None => self.calendar.grab_focus(),
        };
    }

    fn clear(&self) {
        self.cards.borrow_mut().clear();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
    }

    fn build(self: &Rc<Self>) {
        self.clear();
        let Some(center) = self.center.upgrade() else {
            return;
        };
        let groups = center.groups();
        if groups.is_empty() {
            let empty = gtk::Label::new(Some("No Notifications"));
            empty.add_css_class("lux-card");
            empty.add_css_class("lux-empty");
            empty.set_margin_top(GAP);
            self.list.append(&empty);
            return;
        }

        let all: Vec<u32> = groups.iter().flat_map(ids).collect();
        let clear = pill("Clear All");
        self.on_click_close(&clear, all);
        self.list.append(&header("Notifications", &[clear]));
        for group in &groups {
            if group.items.len() > 1 && self.expanded.borrow().contains(&group.key) {
                self.add_open_group(group);
            } else {
                self.add_stack(group);
            }
        }
        self.update_times();
    }

    /// One notification, or several of an app as a stack: the newest one
    /// with the edges of others under it.
    fn add_stack(self: &Rc<Self>, group: &Group) {
        let more = group.items.len() - 1;
        let card = self.add_card(&group.items[0], more);
        if more == 0 {
            return;
        }
        let weak = Rc::downgrade(self);
        let key = group.key.clone();
        card.main.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.expanded.borrow_mut().insert(key.clone());
                this.rebuild();
            }
        });
        for depth in 1..=more.min(PEEK) as i32 {
            let edge = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            edge.add_css_class("lux-card");
            edge.add_css_class("lux-edge");
            edge.set_margin_start(12 * depth);
            edge.set_margin_end(12 * depth);
            self.list.append(&edge);
        }
    }

    fn add_open_group(self: &Rc<Self>, group: &Group) {
        let less = pill("Show Less");
        let weak = Rc::downgrade(self);
        let key = group.key.clone();
        less.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.expanded.borrow_mut().remove(&key);
                this.rebuild();
            }
        });
        let clear = pill("Clear");
        let name = &group.items[0].app.name;
        card::set_label(&clear, &format!("Clear {name}"));
        self.on_click_close(&clear, ids(group));
        self.list.append(&header(name, &[less, clear]));
        for item in &group.items {
            self.add_card(item, 0);
        }
    }

    fn add_card(self: &Rc<Self>, item: &Notification, more: usize) -> Card {
        let id = item.id;
        let center = self.center.clone();
        let act = move |action: Option<&str>| {
            if let Some(center) = center.upgrade() {
                center.invoke(id, action);
            }
        };
        let click = act.clone();
        let card = card::new(item, more, more > 0, move |key| act(Some(key)));
        card.root.set_margin_top(GAP);
        if more == 0 {
            card.main.connect_clicked(move |_| click(None));
            card::set_label(&card.close, "Close");
            self.on_click_close(&card.close, vec![id]);
        } else {
            card::set_label(&card.close, &format!("Clear {}", item.app.name));
            let (center, key) = (self.center.clone(), item.app.key.clone());
            card.close.connect_clicked(move |_| {
                if let Some(center) = center.upgrade() {
                    let groups = center.groups();
                    for id in groups.iter().filter(|g| g.key == key).flat_map(ids) {
                        center.close(id, Reason::Dismissed);
                    }
                }
            });
        }
        self.list.append(&card.root);
        self.cards.borrow_mut().push((item.clone(), card.clone()));
        card
    }

    fn on_click_close(&self, button: &gtk::Button, ids: Vec<u32>) {
        let center = self.center.clone();
        button.connect_clicked(move |_| {
            if let Some(center) = center.upgrade() {
                for id in &ids {
                    center.close(*id, Reason::Dismissed);
                }
            }
        });
    }

    fn update_times(&self) {
        let Ok(now) = glib::DateTime::now_local() else {
            return;
        };
        for (item, card) in self.cards.borrow().iter() {
            card.time.set_label(&ago(item.time, &now));
        }
    }
}

fn ids(group: &Group) -> Vec<u32> {
    group.items.iter().map(|item| item.id).collect()
}

fn pill(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("lux-pill");
    button
}

/// A title with buttons at the end, each a pill of glass of its own.
fn header(title: &str, buttons: &[gtk::Button]) -> gtk::Box {
    let label = gtk::Label::builder()
        .label(title)
        .accessible_role(gtk::AccessibleRole::Heading)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    label.add_css_class("lux-pill");
    label.add_css_class("heading");
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_hexpand(true);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.set_margin_top(GAP);
    header.append(&label);
    header.append(&space);
    for button in buttons {
        header.append(button);
    }
    header
}
