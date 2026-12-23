//! The field that takes the place of a card's buttons to answer a message,
//! for apps that offer it, as KDE's notification server does it: an action
//! called `inline-reply`, answered by the signal `NotificationReplied`.

use std::cell::OnceCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::card::{Act, set_label};
use crate::markup;

pub const ACTION: &str = "inline-reply";
/// Longest answer, in characters.
const MAX: i32 = 2000;

/// What the app says about its field.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub label: String,
    pub placeholder: String,
}

/// An answer that isn't sent yet. Kept while its notification is there, as
/// cards are built again for every change; never stored in a file.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub text: String,
    pub cursor: i32,
}

#[derive(Clone)]
pub struct Field {
    pub root: gtk::Box,
    entry: gtk::Entry,
    on_stop: Rc<OnceCell<Box<dyn Fn()>>>,
}

impl Field {
    pub fn new(reply: &Reply, draft: &Draft, act: Rc<dyn Fn(Act)>) -> Field {
        let entry = gtk::Entry::new();
        entry.set_max_length(MAX);
        entry.set_hexpand(true);
        entry.set_placeholder_text(Some(&reply.placeholder));
        set_label(&entry, &reply.placeholder);
        let send = gtk::Button::with_label("Send");
        send.add_css_class("lux-button");
        send.set_sensitive(false);
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        root.add_css_class("lux-reply");
        root.append(&entry);
        root.append(&send);

        let write = Rc::clone(&act);
        entry.connect_cursor_position_notify(move |entry| {
            // Not when the card goes, which takes the text away.
            if entry.is_mapped() {
                write(Act::Write(draft_in(entry)));
            }
        });
        let write = Rc::clone(&act);
        entry.connect_changed(glib::clone!(
            #[weak]
            send,
            move |entry| {
                send.set_sensitive(answer(&entry.text()).is_some());
                if entry.is_mapped() {
                    write(Act::Write(draft_in(entry)));
                }
            }
        ));
        entry.connect_activate(glib::clone!(
            #[weak]
            send,
            move |_| {
                send.emit_clicked();
            }
        ));
        send.connect_clicked(glib::clone!(
            #[weak]
            entry,
            move |_| {
                if let Some(answer) = answer(&entry.text()) {
                    act(Act::Send(answer));
                }
            }
        ));
        let field = Field {
            root,
            entry,
            on_stop: Rc::default(),
        };
        field.set_draft(draft);
        field
    }

    pub fn is_open(&self) -> bool {
        self.root.get_visible()
    }

    pub fn draft(&self) -> Draft {
        draft_in(&self.entry)
    }

    pub fn set_draft(&self, draft: &Draft) {
        self.entry.set_text(&draft.text);
        self.entry.set_position(draft.cursor);
    }

    pub fn focus(&self) {
        // Focusing selects all of it, and the next letter would replace it.
        let cursor = self.entry.position();
        self.entry.grab_focus();
        self.entry.select_region(cursor, cursor);
    }

    pub fn has_focus(&self) -> bool {
        let focus = self.entry.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.root))
    }

    /// Back to the buttons, and the text is gone. For Escape.
    pub fn stop(&self) {
        if let Some(stop) = self.on_stop.get() {
            stop();
        }
    }

    /// `stop` must not own the field.
    pub fn connect_stop(&self, stop: impl Fn() + 'static) {
        let entry = self.entry.downgrade();
        let _ = self.on_stop.set(Box::new(move || {
            stop();
            if let Some(entry) = entry.upgrade() {
                entry.set_text("");
            }
        }));
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let on_stop = Rc::downgrade(&self.on_stop);
        keys.connect_key_pressed(move |_, key, _, _| {
            let on_stop = on_stop.upgrade().filter(|_| key == gdk::Key::Escape);
            match on_stop.as_ref().and_then(|stop| stop.get()) {
                Some(stop) => {
                    stop();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        self.root.add_controller(keys);
    }
}

fn draft_in(entry: &gtk::Entry) -> Draft {
    Draft {
        text: entry.text().into(),
        cursor: entry.position(),
    }
}

/// What to send: one line, if there's anything in it.
fn answer(text: &str) -> Option<String> {
    let line = markup::one_line(text).trim().to_owned();
    (!line.is_empty()).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_one_line_with_something_in_it() {
        assert_eq!(answer("  "), None);
        assert_eq!(answer("\n"), None);
        assert_eq!(answer(" on my\nway "), Some("on my way".into()));
        assert_eq!(answer("<b>1 & 2</b>"), Some("<b>1 & 2</b>".into()));
    }
}
