//! The shade over a screen while picking: all of it dimmed, except for what
//! would be captured, which has a border in the widget's CSS color.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

const BORDER: f32 = 2.0;

mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    pub struct Shade {
        pub hole: Cell<Option<graphene::Rect>>,
        pub label: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shade {
        const NAME: &'static str = "LuxShade";
        type Type = super::Shade;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Shade {}

    impl WidgetImpl for Shade {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (width, height) = (widget.width() as f32, widget.height() as f32);
            let dim = gdk::RGBA::new(0.0, 0.0, 0.0, 0.35);
            let Some(hole) = self.hole.get() else {
                snapshot.append_color(&dim, &graphene::Rect::new(0.0, 0.0, width, height));
                return;
            };
            let (x, y, w, h) = (hole.x(), hole.y(), hole.width(), hole.height());
            for (x, y, w, h) in [
                (0.0, 0.0, width, y),
                (0.0, y + h, width, height - y - h),
                (0.0, y, x, h),
                (x + w, y, width - x - w, h),
            ] {
                if w > 0.0 && h > 0.0 {
                    snapshot.append_color(&dim, &graphene::Rect::new(x, y, w, h));
                }
            }
            let outline = gsk::RoundedRect::from_rect(hole, 0.0);
            snapshot.append_border(&outline, &[BORDER; 4], &[widget.color(); 4]);

            let label = self.label.borrow();
            if !label.is_empty() {
                let layout = widget.create_pango_layout(Some(&label));
                let (text_width, text_height) = layout.pixel_size();
                let (box_width, box_height) = (text_width as f32 + 16.0, text_height as f32 + 6.0);
                // Under the area, or in it where there's no room.
                let below = y + h + 8.0;
                let top = if below + box_height > height {
                    y + h - box_height - 8.0
                } else {
                    below
                };
                let left = (x + (w - box_width) / 2.0).clamp(0.0, (width - box_width).max(0.0));
                let bounds = graphene::Rect::new(left, top, box_width, box_height);
                snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, 7.0));
                snapshot.append_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.7), &bounds);
                snapshot.pop();
                snapshot.save();
                snapshot.translate(&graphene::Point::new(left + 8.0, top + 3.0));
                snapshot.append_layout(&layout, &gdk::RGBA::WHITE);
                snapshot.restore();
            }
        }
    }
}

glib::wrapper! {
    pub struct Shade(ObjectSubclass<imp::Shade>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Shade {
    pub fn new() -> Shade {
        let shade: Shade = glib::Object::new();
        shade.add_css_class("lux-shade");
        shade
    }

    /// What isn't dimmed, in the widget's coordinates, and a label for it.
    pub fn set_hole(&self, hole: Option<(f64, f64, f64, f64)>, label: &str) {
        let hole =
            hole.map(|(x, y, w, h)| graphene::Rect::new(x as f32, y as f32, w as f32, h as f32));
        self.imp().hole.set(hole);
        self.imp().label.replace(label.to_owned());
        self.queue_draw();
    }
}
