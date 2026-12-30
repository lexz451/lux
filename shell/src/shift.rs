//! A widget that draws its child moved to the right, for sliding banners in
//! from the screen's edge and dragging them away, or partly shown, for opening
//! and closing the panes as GNOME Shell does its panel's menus, or folded up, for
//! stacks of notifications.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

/// GNOME Shell's numbers (js/ui/boxpointer.js, and `-arrow-rise` in its CSS):
/// a menu starts this much smaller and higher.
const SCALE: f64 = 0.96;
const RISE: f64 = 6.0;

mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    pub struct Shift {
        pub child: RefCell<Option<gtk::Widget>>,
        pub offset: Cell<f64>,
        /// From 0, all there, to 1, gone.
        pub hidden: Cell<f64>,
        /// How much of its height is folded away, and the room at its sides and the
        /// corners it has then (`Shift::unfold`).
        pub folded: Cell<f64>,
        pub shape: Cell<(f32, f32)>,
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
            let Some(child) = &*self.child.borrow() else {
                return (0, 0, -1, -1);
            };
            let (least, natural, above, below) = child.measure(orientation, for_size);
            let folded = self.folded.get();
            if folded == 0.0 || orientation == gtk::Orientation::Horizontal {
                return (least, natural, above, below);
            }
            let part = |height: i32| (f64::from(height) * (1.0 - folded)).round() as i32;
            (part(least), part(natural), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = &*self.child.borrow() {
                let hidden = self.hidden.get();
                // Smaller around the middle of its top edge.
                let scale = 1.0 - (1.0 - SCALE) * hidden;
                let x = self.offset.get() + f64::from(width) * (1.0 - scale) / 2.0;
                let by = gtk::graphene::Point::new(x as f32, (-RISE * hidden) as f32);
                let transform = gtk::gsk::Transform::new()
                    .translate(&by)
                    .scale(scale as f32, scale as f32);
                // Folded, it's cut off at the bottom.
                let full = child.measure(gtk::Orientation::Vertical, width).1;
                let height = if self.folded.get() > 0.0 {
                    full
                } else {
                    height
                };
                child.allocate(width, height, baseline, Some(transform));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(child) = &*self.child.borrow() else {
                return;
            };
            if self.folded.get() == 0.0 {
                widget.snapshot_child(child, snapshot);
                return;
            }
            let (side, radius) = self.shape.get();
            let (width, height) = (widget.width() as f32, widget.height() as f32);
            let part = gtk::graphene::Rect::new(side, 0.0, width - 2.0 * side, height);
            let square = gtk::graphene::Size::zero();
            let round = gtk::graphene::Size::new(radius, radius);
            let part = gtk::gsk::RoundedRect::new(part, square, square, round, round);
            snapshot.push_rounded_clip(&part);
            widget.snapshot_child(child, snapshot);
            snapshot.pop();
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

    /// How it looks while it's folded: a lower card, this far from the sides and with
    /// these corners at the bottom.
    pub fn set_shape(&self, side: i32, radius: f32) {
        self.imp().shape.set((side as f32, radius));
    }

    /// How much of its height is folded away, from 0 to 1. The first strip of a card has
    /// nothing on it, so it only shows from a tenth on.
    pub fn set_folded(&self, folded: f64) {
        self.imp().folded.set(folded);
        self.set_opacity(((0.9 - folded) * 2.0).clamp(0.0, 1.0));
        self.set_overflow(if folded > 0.0 {
            gtk::Overflow::Hidden
        } else {
            gtk::Overflow::Visible
        });
        self.queue_resize();
        self.queue_draw();
    }

    /// Fold it up or open.
    pub fn unfold(&self, open: bool, milliseconds: u32) {
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |folded| this.set_folded(folded)
        ));
        let from = self.imp().folded.get();
        let to = if open { 0.0 } else { 1.0 };
        let animation = adw::TimedAnimation::new(self, from, to, milliseconds, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        self.play(animation, || {});
    }

    /// How much of it is hidden, from 0 to 1.
    pub fn set_hidden(&self, hidden: f64) {
        self.imp().hidden.set(hidden);
        self.set_opacity(1.0 - hidden);
        self.queue_allocate();
    }

    /// Slide to an offset, then call `done`, unless another animation takes over.
    pub fn slide(&self, to: f64, milliseconds: u32, done: impl Fn() + 'static) {
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |offset| this.set_offset(offset)
        ));
        let animation = adw::TimedAnimation::new(self, self.offset(), to, milliseconds, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        self.play(animation, done);
    }

    /// Show or hide it, then call `done`, unless another animation takes over.
    pub fn reveal(&self, show: bool, milliseconds: u32, done: impl Fn() + 'static) {
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |hidden| this.set_hidden(hidden)
        ));
        let from = self.imp().hidden.get();
        let to = if show { 0.0 } else { 1.0 };
        let animation = adw::TimedAnimation::new(self, from, to, milliseconds, target);
        animation.set_easing(adw::Easing::EaseOutQuad);
        self.play(animation, done);
    }

    fn play(&self, animation: adw::TimedAnimation, done: impl Fn() + 'static) {
        animation.connect_done(move |_| done());
        if let Some(old) = self.imp().animation.replace(Some(animation.clone())) {
            old.pause();
        }
        animation.play();
    }
}
