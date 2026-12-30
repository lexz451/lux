//! The list of banners and of the pane, one row under the other: how a row
//! comes, moves and goes. What's in them is `pane.rs`'s.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use lux_shell::shift::Shift;
use lux_shell::surface::{GAP, REVEAL, SLIDE};

use crate::card::{Card, WIDTH};
use crate::notification::Notification;
use crate::stack::RADIUS;

/// How far a row is off the screen.
const AWAY: f64 = (WIDTH + 3 * GAP) as f64;
const LEAVE: u32 = 220;
/// How long a stack takes to open or close, in milliseconds.
pub const UNFOLD: u32 = 250;
/// More rows than fit on most screens: any others are just there, or gone.
const SEEN: usize = 24;
/// Dragged this far, a card goes.
const FAR: f64 = 90.0;

/// How a row comes or goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// It's just there.
    None,
    /// From the screen's edge or to it, while the others move: a notification
    /// that is new or done with.
    Slide,
    /// It appears or disappears in its place, while the others move: a
    /// notification that goes into a stack or comes out of it.
    Fade,
    /// As a pane opens, in its place from the start.
    Reveal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Card(u32),
    /// Over an app's cards when they aren't stacked, with the app's key.
    Title(String),
    /// "No Notifications".
    Empty,
}

pub struct Row {
    pub key: Key,
    /// What it shows, when it's a card.
    pub card: RefCell<Option<(Notification, Card)>>,
    /// The field for an answer is open in a banner: it stays.
    pub writing: Cell<bool>,
    leaving: Cell<bool>,
    revealer: gtk::Revealer,
    shift: Shift,
}

impl Row {
    pub fn new(key: Key, child: &impl IsA<gtk::Widget>) -> Rc<Row> {
        space(child);
        let shift = Shift::new(child);
        shift.set_shape(GAP, RADIUS);
        let revealer = gtk::Revealer::new();
        revealer.set_child(Some(&shift));
        Rc::new(Row {
            key,
            card: RefCell::default(),
            writing: Cell::new(false),
            leaving: Cell::new(false),
            revealer,
            shift,
        })
    }

    pub fn of_card(item: &Notification, card: Card) -> Rc<Row> {
        let row = Row::new(Key::Card(item.id), &card.root);
        row.follow_drag();
        row.card.replace(Some((item.clone(), card)));
        row
    }

    pub fn card(&self) -> Option<Card> {
        self.card.borrow().as_ref().map(|(_, card)| card.clone())
    }

    /// Put the new version in the place of the old.
    pub fn set_card(&self, item: &Notification, card: Card) {
        space(&card.root);
        self.shift.set_child(&card.root);
        self.card.replace(Some((item.clone(), card)));
    }

    fn come(&self, motion: Motion) {
        let time = match motion {
            // They do it themselves.
            Motion::None | Motion::Fade | Motion::Reveal => 0,
            Motion::Slide => SLIDE,
        };
        // First: what isn't on the screen isn't animated.
        self.revealer.set_transition_duration(time);
        self.revealer.set_reveal_child(true);
        match motion {
            Motion::None => {}
            Motion::Slide => {
                self.shift.set_offset(AWAY);
                self.shift.slide(0.0, SLIDE, || {});
            }
            Motion::Fade => {
                self.shift.set_folded(1.0);
                self.shift.unfold(true, UNFOLD);
            }
            Motion::Reveal => {
                self.shift.set_hidden(1.0);
                self.shift.reveal(true, REVEAL, || {});
            }
        }
    }

    /// Dragged to the right, a card follows; far enough, it's as if its
    /// button to close was pressed.
    fn follow_drag(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        // Before the button in the card, which would keep the click.
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let shift = self.shift.downgrade();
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
        let row = Rc::downgrade(self);
        drag.connect_drag_end(move |_, x, _| {
            let Some(row) = row.upgrade() else {
                return;
            };
            if moved.replace(false) {
                match row.card().filter(|_| x > FAR) {
                    Some(card) => card.close.emit_clicked(),
                    None => row.shift.slide(0.0, LEAVE, || {}),
                }
            }
        });
        self.revealer.add_controller(drag);
    }
}

/// The room around a surface: for the screen's edge, its shadow, and the next.
fn space(child: &impl IsA<gtk::Widget>) {
    child.set_margin_start(GAP);
    child.set_margin_end(GAP);
    child.set_margin_top(GAP);
}

pub struct Rows {
    pub list: gtk::Box,
    /// Top to bottom, with the ones on their way out.
    rows: RefCell<Vec<Rc<Row>>>,
    on_empty: Box<dyn Fn()>,
}

impl Rows {
    /// `on_empty` is called when the last row has left.
    pub fn new(on_empty: impl Fn() + 'static) -> Rc<Rows> {
        Rc::new(Rows {
            list: gtk::Box::new(gtk::Orientation::Vertical, 0),
            rows: RefCell::default(),
            on_empty: Box::new(on_empty),
        })
    }

    /// Without the ones on their way out.
    pub fn shown(&self) -> Vec<Rc<Row>> {
        let rows = self.rows.borrow();
        rows.iter().filter(|r| !r.leaving.get()).cloned().collect()
    }

    pub fn find(&self, id: u32) -> Option<Rc<Row>> {
        let rows = self.rows.borrow();
        let mut shown = rows.iter().filter(|row| !row.leaving.get());
        shown.find(|row| row.key == Key::Card(id)).cloned()
    }

    /// The cards, top to bottom, with what they show.
    pub fn cards(&self) -> Vec<(Notification, Card)> {
        let shown = self.shown();
        shown
            .iter()
            .filter_map(|r| r.card.borrow().clone())
            .collect()
    }

    /// Add a row under another one, or at the top.
    pub fn insert(&self, row: &Rc<Row>, after: Option<&Rc<Row>>, motion: Motion) {
        let at = after
            .and_then(|after| self.place(after))
            .map_or(0, |at| at + 1);
        self.list
            .insert_child_after(&row.revealer, after.map(|after| &after.revealer));
        self.rows.borrow_mut().insert(at, Rc::clone(row));
        row.come(motion);
    }

    fn place(&self, row: &Rc<Row>) -> Option<usize> {
        self.rows.borrow().iter().position(|it| Rc::ptr_eq(it, row))
    }

    pub fn leave(self: &Rc<Self>, row: &Rc<Row>, motion: Motion) {
        if row.leaving.replace(true) {
            return;
        }
        let crowd = {
            let rows = self.rows.borrow();
            rows.iter().filter(|row| row.leaving.get()).count() > SEEN
        };
        // In a flood, no time to slide out.
        if crowd || motion == Motion::None {
            self.remove(row);
            return;
        }
        let time = if motion == Motion::Slide {
            LEAVE
        } else {
            UNFOLD
        };
        row.shift.set_can_target(false);
        if motion == Motion::Slide {
            row.revealer.set_transition_duration(time);
            row.revealer.set_reveal_child(false);
            row.shift.slide(AWAY, LEAVE, || {});
        } else {
            row.shift.unfold(false, UNFOLD);
        }
        let (this, row) = (Rc::clone(self), Rc::clone(row));
        glib::timeout_add_local_once(Duration::from_millis(u64::from(time) + 30), move || {
            this.remove(&row);
        });
    }

    /// The last of the rows under this one that are on their way out, or this
    /// one: what goes into a stack does so right under it.
    fn last_leaving(&self, row: Option<Rc<Row>>) -> Option<Rc<Row>> {
        let at = self.place(row.as_ref()?)?;
        let rows = self.rows.borrow();
        let leaving = rows[at + 1..].iter().take_while(|row| row.leaving.get());
        leaving.last().cloned().or(row)
    }

    fn remove(&self, row: &Rc<Row>) {
        // Not when `clear` was first.
        let Some(at) = self.place(row) else {
            return;
        };
        self.rows.borrow_mut().remove(at);
        self.list.remove(&row.revealer);
        if self.rows.borrow().is_empty() {
            (self.on_empty)();
        }
    }

    pub fn clear(&self) {
        for row in self.rows.take() {
            self.list.remove(&row.revealer);
        }
    }

    /// Show these rows, in this order: keep the ones that are there, and let
    /// the others come and go. `make` builds a row, and `motion` says how one
    /// that isn't there yet comes, or one that isn't wanted goes.
    pub fn arrange(
        self: &Rc<Self>,
        wanted: &[Key],
        make: impl Fn(&Key) -> Rc<Row>,
        motion: impl Fn(&Row, bool) -> Motion,
    ) {
        let shown = self.shown();
        let kept = kept(
            &shown.iter().map(|row| &row.key).collect::<Vec<_>>(),
            wanted,
        );
        for (at, row) in shown.iter().enumerate() {
            if !kept.contains(&Some(at)) {
                self.leave(row, motion(row, false));
            }
        }
        let mut after: Option<Rc<Row>> = None;
        for (place, (key, at)) in wanted.iter().zip(kept).enumerate() {
            let row = match at {
                Some(at) => Rc::clone(&shown[at]),
                None => {
                    let row = make(key);
                    // Not out of sight, below the screen.
                    let motion = match motion(&row, true) {
                        Motion::Reveal | Motion::Fade if place >= SEEN => Motion::None,
                        motion => motion,
                    };
                    self.insert(&row, self.last_leaving(after).as_ref(), motion);
                    row
                }
            };
            after = Some(row);
        }
    }
}

/// Where each wanted row is now, if it can stay there. Found from the bottom,
/// as rows only move up: then the one that moved is a new one, not all it
/// moved past.
fn kept<K: PartialEq>(shown: &[&K], wanted: &[K]) -> Vec<Option<usize>> {
    let mut end = shown.len();
    let mut kept: Vec<Option<usize>> = wanted
        .iter()
        .rev()
        .map(|key| {
            let at = shown[..end].iter().rposition(|it| *it == key)?;
            end = at;
            Some(at)
        })
        .collect();
    kept.reverse();
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(shown: &[u32], wanted: &[u32]) -> Vec<Option<usize>> {
        kept(&shown.iter().collect::<Vec<_>>(), wanted)
    }

    #[test]
    fn what_stays_keeps_its_row() {
        assert_eq!(places(&[1, 2], &[1, 2]), [Some(0), Some(1)]);
        assert_eq!(places(&[1, 2], &[3, 1, 2]), [None, Some(0), Some(1)]);
        assert_eq!(places(&[1, 2, 3], &[1, 3]), [Some(0), Some(2)]);
        assert_eq!(places(&[], &[1]), [None]);
    }

    #[test]
    fn only_what_moved_up_is_new() {
        assert_eq!(places(&[1, 2, 3], &[3, 1, 2]), [None, Some(0), Some(1)]);
        assert_eq!(
            places(&[1, 2, 3, 4], &[3, 4, 1, 2]),
            [None, None, Some(0), Some(1)]
        );
    }
}
