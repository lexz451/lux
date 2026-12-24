//! Lets a list that scrolls fade out where it goes on, at its top and bottom.
//! There is no panel behind the cards that could cut them off.
//!
//! With banners only, it's also what makes the window's height a whole number
//! of the screen's pixels. Otherwise the compositor stretches it by a part of
//! one, and the text would change as the pane opens.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, graphene, gsk};

/// How much of the list fades.
const FADE: f64 = 16.0;

mod imp {
    use super::*;
    use std::cell::{Cell, OnceCell};

    #[derive(Default)]
    pub struct Edges {
        pub scroll: OnceCell<gtk::ScrolledWindow>,
        pub whole: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Edges {
        const NAME: &'static str = "LuxEdges";
        type Type = super::Edges;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Edges {
        fn dispose(&self) {
            if let Some(scroll) = self.scroll.get() {
                scroll.unparent();
            }
        }
    }

    impl WidgetImpl for Edges {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(scroll) = self.scroll.get() else {
                return (0, 0, -1, -1);
            };
            let (least, mut natural, _, _) = scroll.measure(orientation, for_size);
            if self.whole.get() && orientation == gtk::Orientation::Vertical {
                let step = whole_step(self.obj().scale());
                natural += (step - natural % step) % step;
            }
            (least, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(scroll) = self.scroll.get() {
                scroll.allocate(width, height, baseline, None);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(scroll) = self.scroll.get() else {
                return;
            };
            let there = scroll.vadjustment();
            let above = there.value() - there.lower();
            let below = there.upper() - there.page_size() - there.value();
            let (width, height) = (widget.width() as f32, f64::from(widget.height()));
            // On whole pixels of the screen, or the seams would show.
            let scale = widget.scale();
            let whole = |y: f64| (y * scale).round() / scale;
            let top = if above > 0.5 { whole(FADE) } else { 0.0 };
            let bottom = if below > 0.5 {
                whole(height - FADE)
            } else {
                height
            };
            if bottom <= top || (top == 0.0 && bottom == height) {
                widget.snapshot_child(scroll, snapshot);
                return;
            }

            let list = gtk::Snapshot::new();
            widget.snapshot_child(scroll, &list);
            let Some(list) = list.to_node() else {
                return;
            };
            let part = |from: f64, to: f64| {
                graphene::Rect::new(0.0, from as f32, width, (to - from) as f32)
            };
            // Only the edges go through a mask: the rest is drawn as ever, so
            // that it doesn't change when the list begins to scroll.
            snapshot.push_clip(&part(top, bottom));
            snapshot.append_node(&list);
            snapshot.pop();
            for (from, to, gone, beyond) in
                [(0.0, top, 0.0, above), (bottom, height, height, below)]
            {
                if from == to {
                    continue;
                }
                let area = part(from, to);
                let stays = if gone == from { to } else { from };
                let least = (1.0 - beyond / FADE).max(0.0) as f32;
                let point = |y: f64| graphene::Point::new(0.0, y as f32);
                let color = |alpha: f32| gtk::gdk::RGBA::new(0.0, 0.0, 0.0, alpha);
                snapshot.push_mask(gsk::MaskMode::Alpha);
                snapshot.append_linear_gradient(
                    &area,
                    &point(gone),
                    &point(stays),
                    &[
                        gsk::ColorStop::new(0.0, color(least)),
                        gsk::ColorStop::new(1.0, color(1.0)),
                    ],
                );
                snapshot.pop();
                snapshot.push_clip(&area);
                snapshot.append_node(&list);
                snapshot.pop();
                snapshot.pop();
            }
        }
    }
}

glib::wrapper! {
    pub struct Edges(ObjectSubclass<imp::Edges>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// Lengths that are a multiple of this are a whole number of pixels at this
/// scale, which Wayland gives in 120ths. 1 for a scale where that's far apart.
pub fn whole_step(scale: f64) -> i32 {
    let scale = (scale * 120.0).round() as i32;
    let steps = (1..=16).find(|step| (step * scale) % 120 == 0);
    steps.unwrap_or(1)
}

impl Edges {
    pub fn new(scroll: &gtk::ScrolledWindow) -> Edges {
        let edges: Edges = glib::Object::new();
        scroll.set_parent(&edges);
        let _ = edges.imp().scroll.set(scroll.clone());
        let there = scroll.vadjustment();
        let draw = glib::clone!(
            #[weak]
            edges,
            move |_: &gtk::Adjustment| edges.queue_draw()
        );
        there.connect_value_changed(draw.clone());
        there.connect_changed(draw);
        edges.set_vexpand(true);
        edges.set_whole(true);
        edges
    }

    /// Whether its height is a whole number of pixels. For banners only: in
    /// the pane that would leave a gap below it.
    pub fn set_whole(&self, whole: bool) {
        self.imp().whole.set(whole);
        self.queue_resize();
    }

    fn scale(&self) -> f64 {
        let surface = self.native().and_then(|native| native.surface());
        surface.map_or(1.0, |surface| surface.scale())
    }
}

#[cfg(test)]
mod tests {
    use super::whole_step;

    #[test]
    fn whole_pixels() {
        assert_eq!(whole_step(1.0), 1);
        assert_eq!(whole_step(1.25), 4);
        assert_eq!(whole_step(1.5), 2);
        assert_eq!(whole_step(5.0 / 3.0), 3);
        assert_eq!(whole_step(2.0), 1);
        // 0.75% steps: nothing near.
        assert_eq!(whole_step(1.0083), 1);
    }
}
