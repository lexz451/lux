//! The face that says what the agents do. It moves only when that changes: a blink, with
//! the new look behind it. In the color of the text around it.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo::{self, LineCap};

pub const WIDTH: i32 = 20;
const HEIGHT: i32 = 16;
/// In milliseconds.
const BLINK: u32 = 240;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mood {
    Resting,
    Working,
    /// Needs the user.
    Asking,
    /// Something got done.
    Happy,
}

#[derive(Clone)]
pub struct Face {
    pub area: gtk::DrawingArea,
    mood: Rc<Cell<Mood>>,
    blink: Rc<RefCell<Option<adw::TimedAnimation>>>,
}

impl Face {
    pub fn new(mood: Mood) -> Face {
        let area = gtk::DrawingArea::new();
        area.set_content_width(WIDTH);
        area.set_content_height(HEIGHT);
        area.add_css_class("lux-face");
        area.set_valign(gtk::Align::Center);
        area.set_accessible_role(gtk::AccessibleRole::Presentation);
        let face = Face {
            area,
            mood: Rc::new(Cell::new(mood)),
            blink: Rc::default(),
        };
        face.draw_as(move |_| (mood, 1.0));
        face
    }

    pub fn set(&self, mood: Mood) {
        let old = self.mood.replace(mood);
        if old == mood {
            return;
        }
        if let Some(blink) = self.blink.take() {
            blink.pause();
        }
        // It jumps to the end by itself where animations are off or it isn't seen.
        let at = Rc::new(Cell::new(0.0));
        let now = Rc::clone(&at);
        self.draw_as(move |_| match now.get() {
            at if at < 0.5 => (old, 1.0 - 2.0 * at),
            at => (mood, 2.0 * at - 1.0),
        });
        let area = self.area.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            at.set(value);
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        });
        let blink = adw::TimedAnimation::new(&self.area, 0.0, 1.0, BLINK, target);
        blink.set_easing(adw::Easing::EaseInOutSine);
        blink.play();
        self.blink.replace(Some(blink));
    }

    /// `now` gives the mood, and how far the eyes are open for it.
    fn draw_as(&self, now: impl Fn(()) -> (Mood, f64) + 'static) {
        self.area.set_draw_func(move |area, cairo, width, height| {
            cairo.translate(
                f64::from(width - WIDTH) / 2.0,
                f64::from(height - HEIGHT) / 2.0,
            );
            cairo.set_source_color(&area.color());
            let (mood, open) = now(());
            // It only fails on a surface that is gone.
            let _ = draw(cairo, mood, open);
        });
    }
}

/// A small screen with two eyes, on `WIDTH` by `HEIGHT`.
fn draw(cairo: &cairo::Context, mood: Mood, open: f64) -> Result<(), cairo::Error> {
    rounded(cairo, 1.25, 1.25, 17.5, 13.5, 4.5);
    cairo.set_line_width(1.5);
    cairo.stroke()?;
    eyes(cairo, mood, open)
}

fn rounded(cairo: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let (right, bottom) = (x + width - radius, y + height - radius);
    cairo.new_sub_path();
    cairo.arc(right, y + radius, radius, -PI / 2.0, 0.0);
    cairo.arc(right, bottom, radius, 0.0, PI / 2.0);
    cairo.arc(x + radius, bottom, radius, PI / 2.0, PI);
    cairo.arc(x + radius, y + radius, radius, PI, 1.5 * PI);
    cairo.close_path();
}

fn eyes(cairo: &cairo::Context, mood: Mood, open: f64) -> Result<(), cairo::Error> {
    // The middle between them, how far they are from it, and their size when wide open.
    let ((x, y), apart) = ((10.0, 8.0), 3.2);
    let (width, height): (f64, f64) = (2.2, 5.0);
    cairo.set_line_cap(LineCap::Round);
    for x in [x - apart, x + apart] {
        if mood == Mood::Happy && open > 0.5 {
            let radius = width * 0.75;
            cairo.set_line_width((width * 0.6).max(1.4));
            cairo.new_sub_path();
            cairo.arc(x, y + radius * 0.6, radius, 1.1 * PI, 1.9 * PI);
            cairo.stroke()?;
            continue;
        }
        let (high, down) = match mood {
            Mood::Resting => (0.3, height * 0.12),
            Mood::Working | Mood::Happy => (1.0, 0.0),
            // At what is under the bar.
            Mood::Asking => (0.8, height * 0.22),
        };
        let high = (height * high * open).max(1.3);
        rounded(
            cairo,
            x - width / 2.0,
            y + down - high / 2.0,
            width,
            high,
            high.min(width) / 2.0,
        );
        cairo.fill()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much of the picture is drawn on, from 0 to 1.
    fn ink(mood: Mood) -> f64 {
        let size = (WIDTH * 4, HEIGHT * 4);
        let mut surface = cairo::ImageSurface::create(cairo::Format::A8, size.0, size.1).unwrap();
        {
            let cairo = cairo::Context::new(&surface).unwrap();
            cairo.scale(4.0, 4.0);
            draw(&cairo, mood, 1.0).unwrap();
        }
        let bytes = surface.data().unwrap();
        bytes.iter().map(|byte| f64::from(*byte)).sum::<f64>() / 255.0 / bytes.len() as f64
    }

    #[test]
    fn every_mood_has_a_look_of_its_own() {
        let moods = [Mood::Resting, Mood::Working, Mood::Asking, Mood::Happy];
        let ink = moods.map(ink);
        assert!(ink.iter().all(|ink| (0.02..0.8).contains(ink)), "{ink:?}");
        for (at, one) in ink.iter().enumerate() {
            for other in &ink[at + 1..] {
                assert!((one - other).abs() > 0.001, "{ink:?}");
            }
        }
    }
}
