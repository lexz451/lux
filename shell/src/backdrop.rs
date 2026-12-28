//! The picture behind the login and lock screens, darkened for the white text on
//! it. Without one Lux's own shows, which is the window's background.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::shared::Shared;

/// From one picture to the next, in milliseconds.
const FADE: u32 = 250;

#[derive(Clone, PartialEq)]
pub struct Backdrop {
    pub texture: gdk::Texture,
    /// By how many percent it's darkened.
    pub veil: u32,
}

/// The picture on one screen. It fades to the next one.
pub fn view(shown: &Rc<Shared<Option<Backdrop>>>) -> gtk::Stack {
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(FADE);
    shown.show_on(&stack, |stack, backdrop| {
        let page = page(backdrop.as_ref());
        stack.add_child(&page);
        stack.set_visible_child(&page);
        // The one before stays for the fade, no longer: it's large.
        let mut child = stack.first_child();
        while let Some(old) = child {
            child = old.next_sibling();
            if old != page {
                let stack = stack.downgrade();
                glib::timeout_add_local_once(
                    std::time::Duration::from_millis(u64::from(FADE) * 2),
                    move || {
                        if let Some(stack) = stack.upgrade()
                            && old.parent().is_some()
                        {
                            stack.remove(&old);
                        }
                    },
                );
            }
        }
    });
    stack
}

/// Nothing for Lux's own, which is behind it.
fn page(backdrop: Option<&Backdrop>) -> gtk::Widget {
    let Some(backdrop) = backdrop else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let picture = gtk::Picture::for_paintable(&backdrop.texture);
    picture.set_content_fit(gtk::ContentFit::Cover);
    let dark = gtk::Box::new(gtk::Orientation::Vertical, 0);
    dark.add_css_class("lux-veil");
    dark.set_opacity(f64::from(backdrop.veil) / 100.0);
    let both = gtk::Overlay::new();
    both.set_child(Some(&picture));
    both.add_overlay(&dark);
    both.upcast()
}
