//! Banners: new notifications, in the top right corner under the panel,
//! newest on top. They are rows of the pane's own list, while the pane isn't
//! open. The window is only as large as they are, and gone when there are none.

use std::rc::Rc;

use crate::card::Act;
use crate::notification::Notification;
use crate::pane::Pane;
use crate::rows::{Motion, Row};
use crate::window::State;

/// Most banners at a time; the oldest makes way.
const MAX: usize = 4;

impl Pane {
    /// Slide a banner in, or put the new version in the place of the old.
    pub fn show_banner(self: &Rc<Self>, item: &Notification) {
        if !self.window.ready_for_banners() {
            self.waiting.borrow_mut().push(item.id);
            return;
        }
        if let Some(row) = self.rows.find(item.id) {
            // An open field stays open, if the new version has one too.
            let writing = row.writing.get() && item.reply.is_some();
            row.writing.set(writing);
            let card = self.banner(item, writing);
            row.set_card(item, card.clone());
            if let Some(field) = card.reply.filter(|_| writing) {
                field.focus();
            }
            self.update_keyboard(false);
            return;
        }

        // An answer begun in the pane comes back with "Reply": a new banner
        // never takes the keyboard.
        let row = Row::of_card(item, self.banner(item, false));
        // First the window: with the card in it, it would give that the focus,
        // and what isn't on the screen isn't animated.
        self.window.show_banners();
        self.rows.insert(&row, None, Motion::Slide);
        self.make_room();
    }

    /// The banner goes; in the pane the notification stays.
    pub fn hide_banner(self: &Rc<Self>, id: u32) {
        self.waiting.borrow_mut().retain(|waiting| *waiting != id);
        if self.window.state() != State::Banners {
            return;
        }
        if let Some(row) = self.rows.find(id) {
            self.leave(&row);
        }
    }

    /// The user writes an answer in this banner.
    pub fn is_writing(&self, id: u32) -> bool {
        self.window.state() == State::Banners
            && self.rows.find(id).is_some_and(|row| row.writing.get())
    }

    /// The ones that came while the pane was closing.
    pub fn show_waiting(self: &Rc<Self>) {
        for id in self.waiting.take() {
            let item = self.center.upgrade().and_then(|center| center.get(id));
            if let Some(item) = item {
                self.show_banner(&item);
            }
        }
    }

    /// A button of a banner was pressed.
    pub fn act_in_banner(&self, id: u32, act: &Act) {
        if let Some(row) = self.rows.find(id) {
            let writing = matches!(act, Act::Write(_));
            if row.writing.replace(writing) != writing {
                self.update_keyboard(writing);
            }
        }
    }

    fn update_keyboard(&self, take: bool) {
        let writing = self.rows.shown().iter().any(|row| row.writing.get());
        self.window.use_keyboard(writing, take);
    }

    /// The oldest banner makes way, a critical one only for other critical
    /// ones, and one the user is writing in last. It's still in the pane.
    fn make_room(self: &Rc<Self>) {
        let shown = self.rows.shown();
        if shown.len() <= MAX {
            return;
        }
        let stays = |row: &&Rc<Row>| {
            let card = row.card.borrow();
            let critical = card.as_ref().is_some_and(|(item, _)| item.critical);
            (row.writing.get(), critical)
        };
        // The first of the least important, from the oldest on.
        let oldest = shown[1..].iter().rev().min_by_key(stays);
        self.leave(oldest.expect("more than one"));
    }

    fn leave(self: &Rc<Self>, row: &Rc<Row>) {
        self.rows.leave(row, Motion::Slide);
        self.update_keyboard(false);
    }
}
