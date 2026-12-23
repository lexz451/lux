//! The pane, one surface under the date (`lux_shell::side_pane`): the
//! notifications by app as cards, a button that clears them, and a calendar.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::surface::{GAP, PADDING};

use crate::card::{self, Card, Place};
use crate::center::Center;
use crate::notification::{Notification, ago};
use crate::reply::Field;
use crate::server::Reason;
use crate::store::Group;

pub struct Pane {
    side: Rc<SidePane>,
    list: gtk::Box,
    clear: gtk::Button,
    calendar: gtk::Calendar,
    /// Groups that show all their notifications.
    expanded: RefCell<HashSet<String>>,
    /// The cards there are, top to bottom, with when they came.
    cards: RefCell<Vec<(Notification, Card)>>,
    refresh_waits: Cell<bool>,
    /// Runs while it's open (`keep_times`).
    times: RefCell<Option<glib::SourceId>>,
    center: Weak<Center>,
}

impl Pane {
    pub fn new(app: &adw::Application, center: &Rc<Center>) -> Rc<Pane> {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.set_margin_start(PADDING);
        list.set_margin_end(PADDING);
        // The first card brings the gap above it.
        list.set_margin_top(PADDING - GAP);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        scroll.set_vexpand(true);
        // Not a stop of its own for Tab when nothing in it is.
        scroll.set_focusable(false);
        scroll.set_child(Some(&list));

        let clear = button("Clear All");
        clear.set_halign(gtk::Align::End);
        clear.set_margin_end(PADDING);
        clear.set_margin_top(GAP);

        let calendar = gtk::Calendar::new();
        calendar.add_css_class("lux-calendar");
        calendar.set_margin_start(PADDING);
        calendar.set_margin_end(PADDING);
        calendar.set_margin_top(PADDING);
        calendar.set_margin_bottom(PADDING);
        card::set_label(&calendar, "Calendar");

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&scroll);
        content.append(&clear);
        content.append(&calendar);

        let this = Rc::new(Pane {
            side: SidePane::new(
                app,
                "lux-notification-center",
                "Notification Center",
                &content,
            ),
            list,
            clear,
            calendar,
            expanded: RefCell::default(),
            cards: RefCell::default(),
            refresh_waits: Cell::new(false),
            times: RefCell::default(),
            center: Rc::downgrade(center),
        });
        let weak = Rc::downgrade(&this);
        this.side.connect_changed(move |change| {
            if let Some(this) = weak.upgrade() {
                this.changed(change);
            }
        });
        let weak = Rc::downgrade(center);
        this.clear.connect_clicked(move |_| {
            if let Some(center) = weak.upgrade() {
                for id in center.groups().iter().flat_map(ids) {
                    center.close(id, Reason::Dismissed);
                }
            }
        });
        this.move_with_arrows();
        this.side.prepare();
        this
    }

    pub fn is_open(&self) -> bool {
        self.side.is_open()
    }

    /// Open on the screen with this name, or close if that's where it is.
    pub fn toggle(&self, screen: &str) {
        self.side.toggle(screen);
    }

    pub fn close(&self) {
        self.side.close();
    }

    fn changed(self: &Rc<Self>, change: Change) {
        match change {
            Change::Opening => {
                self.expanded.borrow_mut().clear();
                self.build();
                if let Ok(today) = glib::DateTime::now_local() {
                    self.calendar.set_date(&today);
                }
            }
            Change::Opened => {
                self.focus_card(0);
                self.tell();
                self.keep_times();
            }
            Change::Closing => {
                if let Some(timer) = self.times.take() {
                    timer.remove();
                }
                self.tell();
            }
            Change::Closed => self.clear(),
        }
    }

    /// Keep "5m ago" right, until it closes.
    fn keep_times(self: &Rc<Self>) {
        let this = Rc::clone(self);
        let timer = glib::timeout_add_seconds_local(20, move || {
            this.update_times();
            glib::ControlFlow::Continue
        });
        self.times.replace(Some(timer));
    }

    /// Show what changed, once for any number of changes at a time.
    pub fn refresh(self: &Rc<Self>) {
        if !self.is_open() || self.refresh_waits.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::timeout_add_local_once(Duration::from_millis(16), move || {
            this.refresh_waits.set(false);
            if this.is_open() {
                this.rebuild();
            }
        });
    }

    fn tell(&self) {
        if let Some(center) = self.center.upgrade() {
            center.pane_changed(&self.side.open_on().unwrap_or_default());
        }
    }

    fn move_with_arrows(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let by = match key {
                gdk::Key::Down => 1,
                gdk::Key::Up => -1,
                // Before the pane itself gets it, and closes.
                gdk::Key::Escape => {
                    let field = weak.upgrade().and_then(|this| this.writing());
                    let Some(field) = field else {
                        return glib::Propagation::Proceed;
                    };
                    field.stop();
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            match weak.upgrade() {
                Some(this) if this.move_focus(by) => glib::Propagation::Stop,
                _ => glib::Propagation::Proceed,
            }
        });
        self.side.window.add_controller(keys);
    }

    // ------------------------------------------------------------ cards

    /// Build the list again, and keep the focus where it was.
    fn rebuild(self: &Rc<Self>) {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.side.window);
        let at = focus.as_ref().and_then(|focus| {
            let cards = self.cards.borrow();
            let at = cards
                .iter()
                .position(|(_, card)| focus.is_ancestor(&card.root))?;
            Some((at, cards[at].0.id))
        });
        let writing = self.writing().is_some();
        let in_list = focus.is_none_or(|focus| focus.is_ancestor(&self.list));
        self.build();
        if in_list {
            let same = at.and_then(|(_, id)| {
                let cards = self.cards.borrow();
                cards.iter().position(|(item, _)| item.id == id)
            });
            self.focus_card(same.or(at.map(|(at, _)| at)).unwrap_or(0));
            // Go on writing.
            let field = same.and_then(|at| self.cards.borrow()[at].1.reply.clone());
            if let Some(field) = field.filter(|field| writing && field.is_open()) {
                field.focus();
            }
        }
    }

    /// The field for an answer that has the focus.
    fn writing(&self) -> Option<Field> {
        let cards = self.cards.borrow();
        let mut fields = cards.iter().filter_map(|(_, card)| card.reply.as_ref());
        fields.find(|field| field.has_focus()).cloned()
    }

    /// From a card to the next or the one before, instead of whichever
    /// button is nearest. False outside the cards, or past the first or last.
    fn move_focus(&self, by: isize) -> bool {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.side.window);
        let next = focus.and_then(|focus| {
            let cards = self.cards.borrow();
            let mut cards = cards.iter();
            let at = cards.position(|(_, card)| focus.is_ancestor(&card.root))?;
            at.checked_add_signed(by)
        });
        match next {
            Some(at) if at < self.cards.borrow().len() => {
                self.side.window.set_focus_visible(true);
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
        self.clear.set_visible(!groups.is_empty());
        if groups.is_empty() {
            let empty = gtk::Label::new(Some("No Notifications"));
            empty.add_css_class("lux-dim");
            empty.add_css_class("lux-empty");
            self.list.append(&empty);
            return;
        }
        for group in &groups {
            // Also one with an answer the user is writing: in a stack it would
            // be out of sight.
            let writing = group
                .items
                .iter()
                .any(|item| center.draft(item.id).is_some());
            let open = writing || self.expanded.borrow().contains(&group.key);
            if group.items.len() > 1 && open {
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
        let expand = move |_: &gtk::Button| {
            if let Some(this) = weak.upgrade() {
                this.expanded.borrow_mut().insert(key.clone());
                this.rebuild();
            }
        };
        card.main.connect_clicked(expand.clone());
        card.expand.connect_clicked(expand);
    }

    fn add_open_group(self: &Rc<Self>, group: &Group) {
        let less = button("Show Less");
        let weak = Rc::downgrade(self);
        let key = group.key.clone();
        less.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.expanded.borrow_mut().remove(&key);
                this.rebuild();
            }
        });
        let clear = button("Clear");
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
        let click = move || {
            if let Some(center) = center.upgrade() {
                center.invoke(id, None);
            }
        };
        let center = self.center.clone();
        let draft = center.upgrade().and_then(|center| center.draft(id));
        let card = card::new(item, more, Place::Pane, draft.as_ref(), move |act| {
            if let Some(center) = center.upgrade() {
                center.act(id, act);
            }
        });
        card.root.set_margin_top(GAP);
        if more == 0 {
            card.main.connect_clicked(move |_| click());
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

fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("lux-button");
    button
}

/// A title with buttons at the end.
fn header(title: &str, buttons: &[gtk::Button]) -> gtk::Box {
    let label = gtk::Label::builder()
        .label(title)
        .accessible_role(gtk::AccessibleRole::Heading)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    label.add_css_class("heading");
    label.set_margin_start(12);
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_hexpand(true);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    header.set_margin_top(GAP);
    header.append(&label);
    header.append(&space);
    for button in buttons {
        header.append(button);
    }
    header
}
