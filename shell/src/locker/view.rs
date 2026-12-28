//! The lock screen on one screen. Every screen shows all of it, with the same text
//! in the field, so there's a place to type whichever screens come and go.
//!
//! Nothing here may open a menu or a tooltip: a lock screen can have no other windows,
//! and one that nobody sees would take the keyboard.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::{account_view, layouts};

use crate::lock::{Field, Lock};

pub const CSS: &str = "
/* Until the user's picture is there: not another one first. */
.lux-waiting {
  background-image: none;
}
#finger {
  -gtk-icon-size: 24px;
}
";

pub fn window(lock: &Rc<Lock>) -> gtk::Window {
    let window = gtk::Window::new();
    lock.waiting.show_on(&window, |window, waiting| {
        if *waiting {
            window.add_css_class("lux-waiting");
        } else {
            window.remove_css_class("lux-waiting");
        }
    });

    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_widget_name("body");
    let account = gtk::Box::new(gtk::Orientation::Vertical, 0);
    account.set_halign(gtk::Align::Center);
    account.add_css_class("lux-account");
    // The sizes are here too: without the style it must still work.
    account.set_size_request(120, -1);
    let name = lock.name.clone();
    lock.portrait.show_on(&account, move |account, portrait| {
        if let Some(old) = account.first_child() {
            account.remove(&old);
        }
        account.append(&account_view::face(&name, portrait.as_ref()));
    });
    body.append(&account);

    let (field, entry) = field(lock);
    body.append(&field);
    body.append(&finger(lock));

    let notice = account_view::notice();
    lock.state.show_on(&notice, |notice, state| {
        account_view::tell(notice, &state.notice)
    });
    let said = gtk::Box::new(gtk::Orientation::Vertical, 0);
    said.set_widget_name("said");
    said.append(&notice);
    said.append(&account_view::caps_lock());
    body.append(&said);

    let screen = account_view::screen(&lock.backdrop, &account_view::time(), &body);
    if layouts::several(&gio::Settings::new(layouts::SCHEMA)) {
        let hint = gtk::Label::new(Some("Super+Shift+Space changes the keyboard layout"));
        hint.set_widget_name("layout-label");
        hint.set_halign(gtk::Align::Start);
        hint.set_valign(gtk::Align::End);
        screen.add_overlay(&hint);
    }
    window.set_child(Some(&screen));
    window.add_controller(only_typing(lock));
    entry.grab_focus_without_selecting();
    entry.set_position(-1);
    window
}

fn field(lock: &Rc<Lock>) -> (gtk::Box, gtk::Entry) {
    let (pill, entry, button) = account_view::field(&lock.typed);
    pill.set_size_request(240, -1);
    // The keyboard is always the text field's, and a click there opens no menu.
    entry.set_can_target(false);
    button.set_focusable(false);
    button.update_property(&[gtk::accessible::Property::Label("Unlock")]);
    entry.set_enable_undo(false);
    entry.set_input_hints(gtk::InputHints::NO_EMOJI | gtk::InputHints::NO_SPELLCHECK);

    let submit = glib::clone!(
        #[strong]
        lock,
        move || lock.submit()
    );
    let click = submit.clone();
    entry.connect_activate(move |_| submit());
    button.connect_clicked(move |_| click());
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        lock,
        move |_, key, _, _| {
            if key == gdk::Key::Escape {
                lock.back();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    entry.add_controller(keys);

    lock.state.show_on(&entry, |entry, state| {
        let (label, shown) = match &state.field {
            Field::Password | Field::Empty => ("Enter password", false),
            Field::Question { secret, text } => (text.trim().trim_end_matches(':'), !secret),
            Field::Busy => ("Checking…", false),
        };
        entry.set_placeholder_text(Some(label));
        entry.update_property(&[gtk::accessible::Property::Label(label)]);
        account_view::show_typed(entry, shown);
        // Not insensitive, which would lose the focus.
        entry.set_editable(state.field != Field::Busy);
        // Not before it's in a window.
        if entry.root().is_some() && !entry.has_focus() {
            entry.grab_focus_without_selecting();
        }
    });
    lock.state.show_on(&button, |button, state| {
        button.set_sensitive(state.field != Field::Busy);
    });
    (pill, entry)
}

/// There while the reader waits for a finger.
fn finger(lock: &Rc<Lock>) -> gtk::Box {
    let finger = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    finger.set_widget_name("finger");
    finger.set_halign(gtk::Align::Center);
    finger.append(&gtk::Image::from_icon_name("auth-fingerprint-symbolic"));
    let label = gtk::Label::new(Some("Or use your fingerprint"));
    label.set_widget_name("finger-label");
    finger.append(&label);
    lock.state.show_on(&finger, |finger, state| {
        finger.set_visible(state.finger);
    });
    finger
}

/// Keep from GTK what isn't typing: its menus, its inspector and the list of emoji.
fn only_typing(lock: &Rc<Lock>) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        lock,
        move |_, key, _, held| {
            let shown = matches!(
                lock.state.get().field,
                Field::Question { secret: false, .. }
            );
            match typing(key, held, shown) {
                true => glib::Propagation::Proceed,
                false => glib::Propagation::Stop,
            }
        }
    ));
    keys
}

/// `shown` while the field shows its text: a paste would tell anyone what was copied last.
fn typing(key: gdk::Key, held: gdk::ModifierType, shown: bool) -> bool {
    use gdk::{Key, ModifierType};
    // Moving the focus would select what was typed, and the next key replace it.
    if matches!(
        key,
        Key::Menu | Key::F10 | Key::Tab | Key::ISO_Left_Tab | Key::KP_Tab
    ) {
        return false;
    }
    let paste = matches!(key.to_lower(), Key::v if held.contains(ModifierType::CONTROL_MASK))
        || matches!(key, Key::Insert | Key::KP_Insert | Key::Paste);
    if paste && shown {
        return false;
    }
    let command = ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SUPER_MASK;
    // Selecting, pasting and taking away all of it or a word.
    let editing = matches!(
        key.to_lower(),
        gdk::Key::a | gdk::Key::v | gdk::Key::BackSpace | gdk::Key::Delete
    );
    !held.intersects(command) || editing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_typing_gets_to_gtk() {
        use gdk::ModifierType as Held;
        for key in [
            gdk::Key::a,
            gdk::Key::at,
            gdk::Key::Return,
            gdk::Key::ntilde,
        ] {
            assert!(typing(key, Held::empty(), false));
            assert!(typing(key, Held::SHIFT_MASK | Held::LOCK_MASK, false));
        }
        assert!(typing(gdk::Key::v, Held::CONTROL_MASK, false));
        // The inspector, the menu and the list of emoji.
        let both = Held::CONTROL_MASK | Held::SHIFT_MASK;
        assert!(!typing(gdk::Key::D, both, false));
        assert!(!typing(gdk::Key::I, both, false));
        assert!(!typing(gdk::Key::F10, Held::SHIFT_MASK, false));
        assert!(!typing(gdk::Key::Menu, Held::empty(), false));
        assert!(!typing(gdk::Key::period, Held::CONTROL_MASK, false));
    }

    #[test]
    fn nothing_is_pasted_where_it_can_be_read() {
        use gdk::ModifierType as Held;
        for (key, held) in [
            (gdk::Key::v, Held::CONTROL_MASK),
            (gdk::Key::V, Held::CONTROL_MASK | Held::SHIFT_MASK),
            (gdk::Key::Insert, Held::SHIFT_MASK),
            (gdk::Key::KP_Insert, Held::SHIFT_MASK),
            (gdk::Key::Paste, Held::empty()),
        ] {
            assert!(typing(key, held, false), "{key:?}");
            assert!(!typing(key, held, true), "{key:?}");
        }
        assert!(typing(gdk::Key::v, Held::empty(), true));
    }

    #[test]
    fn the_focus_stays() {
        for key in [gdk::Key::Tab, gdk::Key::ISO_Left_Tab, gdk::Key::KP_Tab] {
            assert!(
                !typing(key, gdk::ModifierType::SHIFT_MASK, false),
                "{key:?}"
            );
        }
    }
}
