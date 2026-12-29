//! The panel's own menus (the tray's), closed as menus are elsewhere: by
//! Escape and by a click anywhere. Wayfire gives a menu of a window that
//! takes no keyboard none either, and doesn't close one for a click on
//! another window of the same program, which the wallpaper is.

use std::cell::RefCell;

use gtk::glib;
use gtk::prelude::*;
use gtk4_layer_shell::{KeyboardMode, LayerShell};

thread_local! {
    /// The open ones: a tray icon's opens from the one that has the icons without room.
    static OPEN: RefCell<Vec<glib::WeakRef<gtk::Popover>>> = RefCell::default();
}

/// Look after a menu of the panel, once it has its parent.
pub fn watch(menu: &impl IsA<gtk::Popover>) {
    let set_keyboard = |menu: &gtk::Popover, mode| {
        if let Some(panel) = menu.root().and_downcast::<gtk::Window>() {
            panel.set_keyboard_mode(mode);
        }
    };
    let menu: &gtk::Popover = menu.upcast_ref();
    menu.connect_show(move |menu| {
        set_keyboard(menu, KeyboardMode::Exclusive);
        OPEN.with_borrow_mut(|open| open.push(menu.downgrade()));
    });
    menu.connect_closed(move |menu| {
        let none_left = OPEN.with_borrow_mut(|open| {
            open.retain(|other| other.upgrade().is_some_and(|other| other != *menu));
            open.is_empty()
        });
        if none_left {
            set_keyboard(menu, KeyboardMode::None);
        }
    });
}

/// Close the open menus: a pane opens without a click.
pub fn close() {
    let open = OPEN.with_borrow(Clone::clone);
    for menu in open.iter().rev().filter_map(|menu| menu.upgrade()) {
        menu.popdown();
    }
}

/// Close the open menus, unless they are this window's own: GTK does that.
pub fn close_others(window: &impl IsA<gtk::Root>) {
    let open = OPEN.with_borrow(Clone::clone);
    for menu in open.iter().rev().filter_map(|menu| menu.upgrade()) {
        if menu.root().as_ref() != Some(window.upcast_ref()) {
            menu.popdown();
        }
    }
}
