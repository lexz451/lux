//! A value that widgets on every screen's panel show: what's behind it (a
//! D-Bus service, another program) is followed once, however many screens
//! there are.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

pub struct Shared<T> {
    value: RefCell<T>,
    shown: RefCell<Vec<Shown<T>>>,
}

/// A widget, and what shows the value on it.
type Shown<T> = (glib::WeakRef<gtk::Widget>, Rc<dyn Fn(&T)>);

impl<T: Clone + PartialEq + 'static> Shared<T> {
    pub fn new(value: T) -> Rc<Shared<T>> {
        Rc::new(Shared {
            value: RefCell::new(value),
            shown: RefCell::default(),
        })
    }

    pub fn get(&self) -> T {
        self.value.borrow().clone()
    }

    pub fn set(&self, value: T) {
        if *self.value.borrow() == value {
            return;
        }
        self.value.replace(value.clone());
        self.forget_gone();
        let shown = self.shown.borrow().clone();
        for (_, show) in shown {
            show(&value);
        }
    }

    /// Call `show` with the value, now and when it changes, for as long as the
    /// widget lives. The widget is passed along so that `show` needn't hold it.
    pub fn show_on<W: IsA<gtk::Widget>>(&self, widget: &W, show: impl Fn(&W, &T) + 'static) {
        show(widget, &self.get());
        self.forget_gone();
        let weak = widget.downgrade();
        let show = Rc::new(move |value: &T| {
            if let Some(widget) = weak.upgrade() {
                show(&widget, value);
            }
        });
        let widget = widget.upcast_ref::<gtk::Widget>().downgrade();
        self.shown.borrow_mut().push((widget, show));
    }

    /// Drop the widgets of screens that are gone.
    fn forget_gone(&self) {
        let mut shown = self.shown.borrow_mut();
        shown.retain(|(widget, _)| widget.upgrade().is_some());
    }
}
