//! A widget that draws its child moved to the right: for sliding banners and
//! the pane in from the screen's edge, and for dragging a banner away.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    pub struct Shift {
        pub child: RefCell<Option<gtk::Widget>>,
        pub offset: Cell<f64>,
        pub animation: RefCell<Option<adw::TimedAnimation>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shift {
        const NAME: &'static str = "LuxShift";
        type Type = super::Shift;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Shift {
        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Shift {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            match &*self.child.borrow() {
                Some(child) => child.measure(orientation, for_size),
                None => (0, 0, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = &*self.child.borrow() {
                let by = gtk::graphene::Point::new(self.offset.get() as f32, 0.0);
                let transform = gtk::gsk::Transform::new().translate(&by);
                child.allocate(width, height, baseline, Some(transform));
            }
        }
    }
}

glib::wrapper! {
    pub struct Shift(ObjectSubclass<imp::Shift>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Shift {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Shift {
        let shift: Shift = glib::Object::new();
        shift.set_child(child);
        shift
    }

    pub fn set_child(&self, child: &impl IsA<gtk::Widget>) {
        let child = child.clone().upcast();
        child.set_parent(self);
        if let Some(old) = self.imp().child.replace(Some(child)) {
            old.unparent();
        }
    }

    pub fn offset(&self) -> f64 {
        self.imp().offset.get()
    }

    pub fn set_offset(&self, offset: f64) {
        self.imp().offset.set(offset);
        self.queue_allocate();
    }

    /// Slide to an offset, then call `done`, unless another slide takes over.
    pub fn slide(&self, to: f64, milliseconds: u32, done: impl Fn() + 'static) {
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |offset| this.set_offset(offset)
        ));
        let animation = adw::TimedAnimation::new(self, self.offset(), to, milliseconds, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        animation.connect_done(move |_| done());
        if let Some(old) = self.imp().animation.replace(Some(animation.clone())) {
            old.pause();
        }
        animation.play();
    }
}
