//! A card with the edges of others under it: each of those narrower and further down, and
//! a surface like the card itself. Surfaces are see-through, so of each only what the ones
//! above it leave free is drawn: where two lay over each other, it would be darker.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

/// Most cards that show under the first.
pub const MOST: usize = 2;
/// How much further down each is, and how much narrower on each side.
const DOWN: f64 = 6.0;
const IN: f64 = 4.0;
/// `--lux-radius`.
pub const RADIUS: f32 = 20.0;
/// How high the ones under it are: enough for their corners.
const HEIGHT: i32 = 2 * RADIUS as i32;
/// As far as `--lux-shadow` goes.
const SHADOW: f32 = 20.0;

mod imp {
    use super::*;
    use std::cell::{Cell, OnceCell, RefCell};

    #[derive(Default)]
    pub struct Stack {
        pub card: OnceCell<gtk::Widget>,
        /// From the top down.
        pub behind: OnceCell<Vec<gtk::Widget>>,
        /// How many show; in between while that changes.
        pub shown: Cell<f64>,
        pub animation: RefCell<Option<adw::TimedAnimation>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stack {
        const NAME: &'static str = "LuxStack";
        type Type = super::Stack;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Stack {
        fn dispose(&self) {
            for child in self
                .behind
                .get()
                .into_iter()
                .flatten()
                .chain(self.card.get())
            {
                child.unparent();
            }
        }
    }

    impl Stack {
        fn room(&self) -> i32 {
            (DOWN * self.shown.get()).round() as i32
        }
    }

    impl WidgetImpl for Stack {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(card) = self.card.get() else {
                return (0, 0, -1, -1);
            };
            let vertical = orientation == gtk::Orientation::Vertical;
            let room = if vertical { self.room() } else { 0 };
            let (least, natural, _, _) = card.measure(orientation, for_size);
            (least + room, natural + room, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let height = height - self.room();
            if let Some(card) = self.card.get() {
                card.allocate(width, height, -1, None);
            }
            for (at, behind) in self.behind.get().into_iter().flatten().enumerate() {
                // Right under the one above it until its turn comes.
                let by = self.shown.get().min(at as f64 + 1.0);
                let narrower = 2 * (IN * by).round() as i32;
                let x = f64::from(narrower) / 2.0;
                let y = f64::from(height - HEIGHT) + DOWN * by;
                let place = graphene::Point::new(x as f32, y as f32);
                let place = gsk::Transform::new().translate(&place);
                let width = (width - narrower).max(0);
                // GTK wants to be asked first.
                behind.measure(gtk::Orientation::Vertical, width);
                behind.allocate(width, HEIGHT, -1, Some(place));
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(card) = self.card.get() else {
                return;
            };
            let mut above = vec![card];
            for (at, behind) in self.behind.get().into_iter().flatten().enumerate() {
                if self.shown.get() <= at as f64 {
                    break;
                }
                let bottom = card.height() as f32;
                let area = graphene::Rect::new(
                    -SHADOW,
                    bottom - RADIUS,
                    widget.width() as f32 + 2.0 * SHADOW,
                    RADIUS + DOWN as f32 * MOST as f32 + SHADOW,
                );
                snapshot.push_clip(&area);
                snapshot.push_mask(gsk::MaskMode::InvertedAlpha);
                for it in &above {
                    let Some(place) = it.compute_bounds(&*widget) else {
                        continue;
                    };
                    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(place, RADIUS));
                    snapshot.append_color(&gdk::RGBA::BLACK, &place);
                    snapshot.pop();
                }
                snapshot.pop();
                widget.snapshot_child(behind, snapshot);
                snapshot.pop();
                snapshot.pop();
                above.push(behind);
            }
            widget.snapshot_child(card, snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Stack(ObjectSubclass<imp::Stack>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Stack {
    /// A click on what shows under the card is one on `main`.
    pub fn new(card: &impl IsA<gtk::Widget>, main: &gtk::Button) -> Stack {
        let stack: Stack = glib::Object::new();
        let behind = (0..MOST).map(|_| {
            let behind = gtk::Box::new(gtk::Orientation::Vertical, 0);
            behind.add_css_class("lux-surface");
            behind.set_accessible_role(gtk::AccessibleRole::Presentation);
            behind.set_visible(false);
            let click = gtk::GestureClick::new();
            click.connect_released(glib::clone!(
                #[weak]
                main,
                move |_, _, _, _| main.emit_clicked()
            ));
            behind.add_controller(click);
            behind.upcast::<gtk::Widget>()
        });
        let behind: Vec<_> = behind.collect();
        // The first is over the second, and the card over both, for the pointer too.
        for child in behind.iter().rev() {
            child.set_parent(&stack);
        }
        card.set_parent(&stack);
        let _ = stack.imp().behind.set(behind);
        let _ = stack.imp().card.set(card.clone().upcast());
        stack
    }

    /// How many cards show under it, `MOST` at most. They come out from under it and go
    /// back in this time.
    pub fn show(&self, count: usize, milliseconds: u32) {
        let to = count.min(MOST) as f64;
        // What isn't on the screen isn't animated.
        let time = if self.is_mapped() { milliseconds } else { 0 };
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |shown| this.set_shown(shown)
        ));
        let animation = adw::TimedAnimation::new(self, self.imp().shown.get(), to, time, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        if let Some(old) = self.imp().animation.replace(Some(animation.clone())) {
            old.pause();
        }
        if time == 0 {
            self.set_shown(to);
        } else {
            animation.play();
        }
    }

    fn set_shown(&self, shown: f64) {
        self.imp().shown.set(shown);
        for (at, behind) in self.imp().behind.get().into_iter().flatten().enumerate() {
            behind.set_visible(shown > at as f64);
        }
        self.queue_resize();
    }
}
