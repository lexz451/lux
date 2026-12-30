//! Tells the compositor where the window's surfaces are, for its blur: all of them at
//! once, before anything is drawn.
//!
//! `backdrop-filter` in CSS (`--lux-glass`) says the same for one surface. But GTK also
//! blurs what the window itself has there, and for each surface that is all that was drawn
//! before it, with the blur of the others. With twelve notifications a picture took the
//! graphics card up to 0.16 seconds. Before anything is drawn there is nothing to blur:
//! GTK leaves the drawing out, and still names the places (`gsk/gskblurutils.c`).
//!
//! While surfaces move or grow, it's the whole window instead: the compositor keeps its
//! blurred picture as long as the place is the same (compositor/plugins/lux-glass), and
//! only shows it where something is drawn.

use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};

/// Twice what CSS calls it. GTK passes on 20 and more.
const BLUR: f64 = 24.0;
/// Without a change for this long, nothing moves any more.
const STILL: Duration = Duration::from_millis(100);

mod imp {
    use super::*;
    use std::cell::{OnceCell, RefCell};

    #[derive(Default)]
    pub struct Glass {
        pub child: OnceCell<gtk::Widget>,
        /// Where the surfaces were in the last picture.
        pub last: RefCell<Vec<graphene::Rect>>,
        /// Runs while they move.
        pub moving: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Glass {
        const NAME: &'static str = "LuxGlass";
        type Type = super::Glass;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Glass {
        fn dispose(&self) {
            if let Some(timer) = self.moving.take() {
                timer.remove();
            }
            if let Some(child) = self.child.get() {
                child.unparent();
            }
        }
    }

    impl Glass {
        fn wait_until_still(&self) {
            let widget = self.obj().downgrade();
            let timer = glib::timeout_add_local_once(STILL, move || {
                if let Some(widget) = widget.upgrade() {
                    widget.imp().moving.take();
                    widget.queue_draw();
                }
            });
            if let Some(old) = self.moving.replace(Some(timer)) {
                old.remove();
            }
        }
    }

    impl WidgetImpl for Glass {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let child = self.child.get();
            child.map_or((0, 0, -1, -1), |it| it.measure(orientation, for_size))
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.child.get() {
                child.allocate(width, height, baseline, None);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(child) = self.child.get() else {
                return;
            };
            let mut places = Vec::new();
            let all = graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32);
            find(child, widget.upcast_ref(), &all, &mut places);
            if *self.last.borrow() != places {
                // The first picture is of something that just appeared.
                if !self.last.replace(places.clone()).is_empty() {
                    self.wait_until_still();
                }
            }
            if !places.is_empty() && self.moving.borrow().is_some() {
                places = vec![all];
            }
            if !places.is_empty() {
                snapshot.push_copy();
                snapshot.push_blur(BLUR);
                for place in &places {
                    snapshot.append_paste(place, 0);
                }
                snapshot.pop();
                snapshot.pop();
            }
            widget.snapshot_child(child, snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Glass(ObjectSubclass<imp::Glass>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Glass {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Glass {
        let glass: Glass = glib::Object::new();
        child.set_parent(&glass);
        let _ = glass.imp().child.set(child.clone().upcast());
        glass
    }
}

/// The surfaces in `widget`, as far as they can be seen.
fn find(
    widget: &gtk::Widget,
    root: &gtk::Widget,
    seen: &graphene::Rect,
    places: &mut Vec<graphene::Rect>,
) {
    // Also not on the screen: a child of a revealer that is closed.
    if !widget.is_mapped() || !widget.is_child_visible() {
        return;
    }
    let surface = widget.has_css_class("lux-surface");
    let cuts = widget.overflow() == gtk::Overflow::Hidden;
    let mut seen = *seen;
    if surface || cuts {
        let place = widget.compute_bounds(root);
        let Some(part) = place.and_then(|place| place.intersection(&seen)) else {
            return;
        };
        seen = part;
    }
    if surface {
        places.push(seen);
        return;
    }
    let mut child = widget.first_child();
    while let Some(it) = child {
        find(&it, root, &seen, places);
        child = it.next_sibling();
    }
}
