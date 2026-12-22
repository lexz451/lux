//! The panel's own menus (the tray's), closed as menus are elsewhere: by
//! Escape and by a click anywhere. Wayfire gives a menu of a window that
//! takes no keyboard none either, and doesn't close one for a click on
//! another window of the same program, which the wallpaper is.

use std::cell::RefCell;

use gtk::glib;
use gtk::prelude::*;
use gtk4_layer_shell::{KeyboardMode, LayerShell};

thread_local! {
    static OPEN: RefCell<glib::WeakRef<gtk::PopoverMenu>> = RefCell::default();
}

/// Look after a menu of the panel, once it has its parent.
pub fn watch(menu: &gtk::PopoverMenu) {
    let set_keyboard = |menu: &gtk::PopoverMenu, mode| {
        if let Some(panel) = menu.root().and_downcast::<gtk::Window>() {
            panel.set_keyboard_mode(mode);
        }
    };
    menu.connect_show(move |menu| {
        set_keyboard(menu, KeyboardMode::Exclusive);
        OPEN.with_borrow(|open| open.set(Some(menu)));
    });
    menu.connect_closed(move |menu| {
        set_keyboard(menu, KeyboardMode::None);
        OPEN.with_borrow(|open| open.set(None));
    });
}

/// Close the open menu when this window is clicked.
pub fn close_on_click(window: &impl IsA<gtk::Widget>) {
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.connect_pressed(|_, _, _, _| {
        let open = OPEN.with_borrow(|open| open.upgrade());
        if let Some(menu) = open {
            menu.popdown();
        }
    });
    window.add_controller(click);
}
