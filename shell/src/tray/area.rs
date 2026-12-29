//! The tray's place on one panel. Icons that don't fit (../fit.rs) go behind an arrow.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::menus;

/// How wide an icon is in the bar, as style.rs has it: 20px, 9 beside it, and 2
/// of the see-through border that aren't shared with the next.
pub const ICON: i32 = 42;

pub struct Area {
    pub root: gtk::Box,
    arrow: gtk::ToggleButton,
    folded: gtk::Box,
    popover: gtk::Popover,
    /// In the order they came, wherever they are now.
    buttons: RefCell<Vec<glib::WeakRef<gtk::Button>>>,
}

impl Area {
    pub fn new() -> Rc<Area> {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("lux-tray");
        let arrow = gtk::ToggleButton::new();
        arrow.set_child(Some(&gtk::Image::from_icon_name("pan-down-symbolic")));
        arrow.set_has_frame(false);
        arrow.set_visible(false);
        arrow.set_tooltip_text(Some("More Icons"));
        arrow.update_property(&[gtk::accessible::Property::Label("More Icons")]);
        root.append(&arrow);

        let folded = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        folded.add_css_class("lux-folded");
        let popover = gtk::Popover::new();
        popover.set_has_arrow(false);
        popover.set_child(Some(&folded));
        popover.set_parent(&arrow);
        menus::watch(&popover);
        // Parented by hand, so it doesn't go with the button by itself.
        let menu = popover.clone();
        arrow.connect_destroy(move |_| menu.unparent());
        let menu = popover.downgrade();
        arrow.connect_clicked(move |arrow| {
            if let Some(menu) = menu.upgrade().filter(|_| arrow.is_active()) {
                menu.popup();
            }
        });
        let button = arrow.downgrade();
        popover.connect_closed(move |_| {
            if let Some(button) = button.upgrade() {
                button.set_active(false);
            }
        });
        Rc::new(Area {
            root,
            arrow,
            folded,
            popover,
            buttons: RefCell::default(),
        })
    }

    pub fn add(&self, button: &gtk::Button) {
        self.buttons.borrow_mut().push(button.downgrade());
        self.root.append(button);
        // One behind the arrow comes or goes without the bar getting wider.
        let root = self.root.downgrade();
        button.connect_visible_notify(move |_| {
            if let Some(root) = root.upgrade() {
                root.queue_resize();
            }
        });
    }

    /// Those that show themselves.
    fn visible(&self) -> Vec<gtk::Button> {
        let mut buttons = self.buttons.borrow_mut();
        // One that was removed has no parent any more.
        buttons.retain(|button| button.upgrade().is_some_and(|b| b.parent().is_some()));
        let buttons = buttons.iter().filter_map(|button| button.upgrade());
        buttons.filter(|button| button.get_visible()).collect()
    }

    pub fn icons(&self) -> i32 {
        self.visible().len() as i32
    }

    /// How wide it is now.
    pub fn width(&self) -> i32 {
        self.root.measure(gtk::Orientation::Horizontal, -1).1
    }

    /// Show the first so many in the bar, and the others behind the arrow.
    pub fn show_icons(&self, room: i32) {
        let visible = self.visible();
        let (shown, folded) = visible.split_at(visible.len().min(room.max(0) as usize));
        put(shown, &self.root);
        put(folded, &self.folded);
        self.arrow.set_visible(!folded.is_empty());
        if folded.is_empty() {
            self.popover.popdown();
        }
    }
}

/// Have these buttons in this box, in this order, after what is no icon.
fn put(buttons: &[gtk::Button], place: &gtk::Box) {
    for button in buttons {
        if button.parent().as_ref() != Some(place.upcast_ref()) {
            if let Some(old) = button.parent().and_downcast::<gtk::Box>() {
                old.remove(button);
            }
            place.append(button);
        }
    }
    for pair in buttons.windows(2) {
        if pair[1].prev_sibling().as_ref() != Some(pair[0].upcast_ref()) {
            place.reorder_child_after(&pair[1], Some(&pair[0]));
        }
    }
}
