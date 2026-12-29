//! What the bar leaves out when it gets too narrow, or a notch is in its middle: first
//! the text of what's playing, then tray icons, which go behind an arrow.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use lux_shell::notch;

use crate::media::item::MusicItem;
use crate::tray;

/// Kept free between the two ends, at least.
const BETWEEN: i32 = 24;

/// How much room there is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Room {
    /// For both ends together.
    Shared(i32),
    /// For each, beside a notch.
    Each(i32),
}

/// How wide everything would like to be.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wishes {
    /// The left end without the text, and the text.
    start: i32,
    text: i32,
    /// The right end without the tray, and how many icons that has.
    end: i32,
    icons: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    text: bool,
    /// How many tray icons show, the arrow not counted.
    icons: i32,
}

fn fit(room: Room, wishes: Wishes) -> Fit {
    let Wishes {
        start,
        text,
        end,
        icons,
    } = wishes;
    let all = end + icons * tray::ICON;
    let (shows_text, for_end) = match room {
        Room::Shared(width) => (start + text + all <= width, width - start),
        Room::Each(half) => (start + text <= half, half),
    };
    let fits = all <= for_end;
    Fit {
        text: shows_text,
        icons: if fits {
            icons
        } else {
            // One place goes to the arrow.
            ((for_end - end) / tray::ICON - 1).clamp(0, icons)
        },
    }
}

/// The parts of one panel.
struct Bar {
    start: gtk::Box,
    end: gtk::Box,
    music: MusicItem,
    tray: Rc<tray::Area>,
    monitor: gdk::Monitor,
    last: Cell<Option<(Room, Wishes)>>,
}

/// Keep the bar in `window` from getting wider than its screen.
pub fn follow(
    window: &gtk::ApplicationWindow,
    monitor: &gdk::Monitor,
    (start, end): (&gtk::Box, &gtk::Box),
    music: MusicItem,
    tray: Rc<tray::Area>,
) {
    let bar = Rc::new(Bar {
        start: start.clone(),
        end: end.clone(),
        music,
        tray,
        monitor: monitor.clone(),
        last: Cell::new(None),
    });
    window.connect_realize(move |window| {
        let bar = Rc::clone(&bar);
        if let Some(surface) = window.surface() {
            surface.connect_layout(move |_, width, _| bar.update(width));
        }
    });
}

impl Bar {
    fn update(&self, width: i32) {
        let room = if notch::beside(&self.monitor) {
            Room::Each((f64::from(width) * (1.0 - notch::WIDTH) / 2.0) as i32)
        } else {
            Room::Shared(width - BETWEEN)
        };
        let natural = |end: &gtk::Box| end.measure(gtk::Orientation::Horizontal, -1).1;
        let text = self.music.text_width();
        let shown = if self.music.shows_text() { text } else { 0 };
        let wishes = Wishes {
            start: natural(&self.start) - shown,
            text,
            end: natural(&self.end) - self.tray.width(),
            icons: self.tray.icons(),
        };
        if self.last.replace(Some((room, wishes))) == Some((room, wishes)) {
            return;
        }
        let fit = fit(room, wishes);
        self.music.show_text(fit.text);
        self.tray.show_icons(fit.icons);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const I: i32 = tray::ICON;
    const WISHES: Wishes = Wishes {
        start: 100,
        text: 220,
        end: 300,
        icons: 4,
    };

    fn at(room: Room) -> (bool, i32) {
        let fit = fit(room, WISHES);
        (fit.text, fit.icons)
    }

    #[test]
    fn the_text_goes_first() {
        let all = 100 + 220 + 300 + 4 * I;
        assert_eq!(at(Room::Shared(all)), (true, 4));
        assert_eq!(at(Room::Shared(all - 1)), (false, 4));
        assert_eq!(at(Room::Shared(all - 220)), (false, 4));
    }

    #[test]
    fn then_the_tray_folds() {
        let without = 100 + 300;
        // The arrow takes the place of one.
        assert_eq!(at(Room::Shared(without + 4 * I - 1)), (false, 2));
        assert_eq!(at(Room::Shared(without + 2 * I)), (false, 1));
        assert_eq!(at(Room::Shared(without + I)), (false, 0));
        assert_eq!(at(Room::Shared(100)), (false, 0));
    }

    #[test]
    fn each_side_of_a_notch_by_itself() {
        assert_eq!(at(Room::Each(300 + 4 * I)), (true, 4));
        // No room on the right doesn't take the text on the left.
        assert_eq!(at(Room::Each(300 + 4 * I - 1)), (true, 2));
        assert_eq!(at(Room::Each(319)), (false, 0));
    }
}
