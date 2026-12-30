//! Keeps the panel's text readable on any picture: black or white, by how
//! bright the picture is behind the text, or a solid bar where neither would
//! do. The bar is solid too over a window that reaches under it, and with high
//! contrast. A maximized window ends below the bar and changes nothing.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use lux_shell::luminance::{self, Area, Luminances, contrast};
use lux_shell::notch::panel_height;
use lux_shell::wayfire::View;
use lux_shell::{PANEL_HEIGHT, monitors};

use crate::background;
use crate::panel::Services;

/// Black and white are equally readable on this luminance.
const MIDDLE: f32 = 0.18;
/// The least contrast of text, at the darkest or brightest tenth behind it.
const READABLE: f32 = 4.5;
/// Below this contrast a button's fill in the text's color would make the text
/// hard to read (style.rs), so the fill is the opposite color.
const ROOM: f32 = 7.0;
/// Measured beside the text too, and it may shrink this much and more before
/// it's measured again: the clock and the battery mustn't change the color back
/// and forth.
const SPARE: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Solid,
    Text {
        black: bool,
        /// Fills are the opposite of the text's color.
        opposite: bool,
    },
}

/// For Lux's own wallpaper, and until there is a picture.
const OWN: Look = Look::Text {
    black: false,
    opposite: false,
};

impl Look {
    fn on(behind: &Luminances) -> Look {
        let black = behind.mean() > MIDDLE;
        let worst = if black {
            contrast(0.0, behind.percentile(0.1))
        } else {
            contrast(1.0, behind.percentile(0.9))
        };
        if worst < READABLE {
            return Look::Solid;
        }
        Look::Text {
            black,
            opposite: worst < ROOM,
        }
    }

    fn show(self, window: &gtk::ApplicationWindow) {
        let (black, opposite) = match self {
            Look::Solid => (false, false),
            Look::Text { black, opposite } => (black, opposite),
        };
        for (class, on) in [
            ("solid", self == Look::Solid),
            ("black", black),
            ("opposite", opposite),
        ] {
            if on {
                window.add_css_class(class);
            } else {
                window.remove_css_class(class);
            }
        }
    }
}

/// The bar's left end while music with a long title plays. It's measured up to there
/// also without: the bar mustn't change its look whenever the music does.
const WITH_MUSIC: usize = 320;
/// How much further that is with the agents' face before it.
const FACE: usize = 48;

/// Width and height.
type Size = (usize, usize);
/// From and to, across the screen.
type Span = (usize, usize);

struct Legible {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    monitor: gdk::Monitor,
    /// The left and right ends of the bar. The window's, so weak.
    ends: [glib::WeakRef<gtk::Widget>; 2],
    /// The screen's size and where the picture was measured on it.
    measured: Cell<Option<(Size, [Area; 2])>>,
    look: Cell<Look>,
    /// Solid, whatever the picture.
    under: Cell<bool>,
    high_contrast: Cell<bool>,
    music: Cell<bool>,
    face: Cell<bool>,
}

/// Follow the picture behind the panel in `window`, on the screen `name`.
pub fn follow(
    window: &gtk::ApplicationWindow,
    monitor: &gdk::Monitor,
    name: &str,
    ends: [&gtk::Widget; 2],
    services: &Services,
) {
    let this = Rc::new(Legible {
        window: window.downgrade(),
        monitor: monitor.clone(),
        ends: ends.map(|end| end.downgrade()),
        measured: Cell::new(None),
        look: Cell::new(OWN),
        under: Cell::new(false),
        high_contrast: Cell::new(false),
        music: Cell::new(false),
        face: Cell::new(false),
    });
    let legible = Rc::clone(&this);
    services.media.wanted.show_on(window, move |_, wanted| {
        legible.music.set(*wanted);
        legible.measure();
    });
    let legible = Rc::clone(&this);
    services.agents.there.show_on(window, move |_, there| {
        legible.face.set(*there);
        legible.measure();
    });
    let (screen, legible) = (name.to_owned(), Rc::clone(&this));
    services.under.show_on(window, move |_, under| {
        legible.under.set(under.contains(&screen));
        legible.show();
    });
    let legible = Rc::clone(&this);
    services.high_contrast.show_on(window, move |_, high| {
        legible.high_contrast.set(*high);
        legible.show();
    });
    let legible = Rc::clone(&this);
    background::pixels().show_on(window, move |_, _| {
        legible.measured.set(None);
        legible.measure();
    });
    let weak = Rc::downgrade(&this);
    monitor.connect_geometry_notify(move |_| {
        if let Some(this) = weak.upgrade() {
            this.measure();
        }
    });
    // The window has its surface from here on. GTK has given the widgets their
    // places when this is called: it connected first.
    window.connect_realize(move |window| {
        let legible = Rc::clone(&this);
        if let Some(surface) = window.surface() {
            surface.connect_layout(move |_, _, _| legible.measure());
        }
    });
}

impl Legible {
    fn show(&self) {
        if let Some(window) = self.window.upgrade() {
            if self.under.get() || self.high_contrast.get() {
                Look::Solid.show(&window);
            } else {
                self.look.get().show(&window);
            }
        }
    }

    /// Measure, if the text or the screen changed enough for it.
    fn measure(&self) {
        let geometry = self.monitor.geometry();
        let screen = (geometry.width() as usize, geometry.height() as usize);
        let Some(now) = self.spans(screen.0) else {
            return;
        };
        if let Some((size, areas)) = self.measured.get()
            && size == screen
            && still_fits(areas[0], now[0])
            && still_fits(areas[1], now[1])
        {
            return;
        }
        let areas = now.map(|now| around(now, screen.0, panel_height(&self.monitor)));
        self.measured.set(Some((screen, areas)));
        let look = match &background::pixels().get() {
            Some(pixels) => luminance::measure(&pixels.picture(), screen, &areas)
                .map_or(Look::Solid, |behind| Look::on(&behind)),
            None => OWN,
        };
        self.look.set(look);
        self.show();
    }

    /// Where the two ends of the bar are, from left to right.
    fn spans(&self, width: usize) -> Option<[Span; 2]> {
        let window = self.window.upgrade()?;
        let span = |end: &glib::WeakRef<gtk::Widget>| {
            let bounds = end.upgrade()?.compute_bounds(&window)?;
            let start = bounds.x().max(0.0) as usize;
            let end = ((bounds.x() + bounds.width()).ceil() as usize).min(width);
            (end > start).then_some((start, end))
        };
        let (mut left, right) = (span(&self.ends[0])?, span(&self.ends[1])?);
        if self.music.get() {
            let end = WITH_MUSIC + if self.face.get() { FACE } else { 0 };
            left.1 = left.1.max(end.min(right.0));
        }
        Some([left, right])
    }
}

/// The names of the screens where a window reaches under the panel. Dragged ones stop
/// at its edge (compositor/plugins/lux-move), but not one made taller at its top or
/// placed there by its app.
pub fn under_panel(views: &[View]) -> BTreeSet<String> {
    // How high it is takes reading files, so not for each window that moves.
    let near = |view: &&View| view.y < i64::from(2 * PANEL_HEIGHT);
    let reaches = |view: &&View| {
        monitors::named(&view.output).is_some_and(|monitor| {
            let size = (monitor.geometry().width(), panel_height(&monitor));
            is_under(view, size)
        })
    };
    let under = views.iter().filter(near).filter(reaches);
    under.map(|view| view.output.clone()).collect()
}

/// Whether a window is behind a panel of this width and height.
fn is_under(view: &View, (width, height): (i32, i32)) -> bool {
    view.y < i64::from(height)
        && view.y + view.height > 0
        && view.x < i64::from(width)
        && view.x + view.width > 0
}

/// What to measure for text there.
fn around((start, end): Span, screen: usize, height: i32) -> Area {
    let x = start.saturating_sub(SPARE);
    Area {
        x,
        y: 0,
        width: (end + SPARE).min(screen) - x,
        height: height as usize,
    }
}

/// Whether what was measured does for text that is here now.
fn still_fits(area: Area, (start, end): Span) -> bool {
    let covers = area.x <= start && end <= area.x + area.width;
    covers && area.width - (end - start) <= 3 * SPARE
}

#[cfg(test)]
mod tests {
    use super::*;
    use lux_shell::luminance::Picture;

    /// The look on a picture of these grays, side by side.
    fn on(grays: &[u8]) -> Look {
        let bytes: Vec<u8> = grays.iter().flat_map(|gray| [*gray; 3]).collect();
        let picture = Picture {
            width: grays.len(),
            height: 1,
            stride: bytes.len(),
            alpha: false,
            bytes: &bytes,
        };
        let all = Area {
            x: 0,
            y: 0,
            width: grays.len(),
            height: 1,
        };
        Look::on(&luminance::measure(&picture, (grays.len(), 1), &[all]).unwrap())
    }

    #[test]
    fn picks_the_color_that_can_be_read() {
        let text = |black, opposite| Look::Text { black, opposite };
        assert_eq!(on(&[0]), text(false, false));
        assert_eq!(on(&[255]), text(true, false));
        // Readable, with little room for a fill.
        assert_eq!(on(&[110]), text(false, true));
        assert_eq!(on(&[130]), text(true, true));
        assert_eq!(on(&[0, 255]), Look::Solid);
        // A few bright or dark pixels don't matter.
        assert_eq!(
            on(&[[0; 19].as_slice(), &[255]].concat()),
            text(false, false)
        );
    }

    #[test]
    fn a_window_under_the_panel() {
        let at = |x, y| View {
            output: "A".into(),
            x,
            y,
            width: 600,
            height: 400,
        };
        let under = |x, y| is_under(&at(x, y), (1280, 30));
        assert!(under(100, 0) && under(100, 29) && under(-599, 10));
        // Below it, as far up as they can be dragged.
        assert!(!under(100, 30));
        // On the workspaces around.
        assert!(!under(1280, 0) && !under(-600, 0) && !under(100, -400));
    }

    #[test]
    fn measures_again_only_after_a_real_change() {
        let area = around((1000, 1270), 1280, 30);
        assert_eq!((area.x, area.width), (976, 304));
        // The clock's text, a little wider and narrower.
        assert!(still_fits(area, (980, 1270)) && still_fits(area, (1030, 1270)));
        // An icon came, and several went.
        assert!(!still_fits(area, (970, 1270)) && !still_fits(area, (1100, 1270)));
    }
}
