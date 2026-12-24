//! The screens go dark after a while without input. What wakes them, a key or a
//! click, does nothing else: nobody saw what it would have done.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use lux_shell::screen;

/// Without input for this long. `LUX_LOGIN_SCREEN_OFF`, in seconds, is another
/// time, to try it.
const AFTER: Duration = Duration::from_secs(5 * 60);
/// The key that woke the screens comes to the window by another way than the
/// news that there was input, a little earlier or later.
const LATE: Duration = Duration::from_millis(300);

#[derive(Clone)]
pub struct Rest {
    /// The next key or click only wakes the screens.
    dark: Arc<AtomicBool>,
    /// The key that did. While it's held, it repeats.
    held: Rc<Cell<Option<u32>>>,
}

impl Rest {
    pub fn start() -> Rest {
        let rest = Rest {
            dark: Arc::default(),
            held: Rc::default(),
        };
        let dark = Arc::clone(&rest.dark);
        // It has a connection of its own to the compositor, and waits on it.
        std::thread::spawn(move || {
            let result = screen::rest(after(), |off| {
                if !off {
                    std::thread::sleep(LATE);
                }
                dark.store(off, Ordering::Relaxed);
            });
            if let Err(err) = result {
                eprintln!("lux-greeter: the screens stay on: {err}");
            }
            dark.store(false, Ordering::Relaxed);
        });
        rest
    }

    /// Keep from this window what only wakes the screens.
    pub fn guard(&self, window: &gtk::Window) {
        let events = gtk::EventControllerLegacy::new();
        events.set_propagation_phase(gtk::PropagationPhase::Capture);
        let rest = self.clone();
        events.connect_event(move |_, event| {
            let key = event.downcast_ref::<gdk::KeyEvent>();
            if rest.keeps(event.event_type(), key.map(|key| key.keycode())) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(events);
    }

    fn keeps(&self, event: gdk::EventType, key: Option<u32>) -> bool {
        use gdk::EventType::{ButtonPress, KeyPress, KeyRelease, TouchBegin};
        match event {
            KeyPress if self.dark.swap(false, Ordering::Relaxed) => {
                self.held.set(key);
                true
            }
            KeyPress => key.is_some() && self.held.get() == key,
            KeyRelease => {
                if self.held.get() == key {
                    self.held.set(None);
                }
                false
            }
            ButtonPress | TouchBegin => self.dark.swap(false, Ordering::Relaxed),
            _ => false,
        }
    }
}

fn after() -> Duration {
    let seconds = std::env::var("LUX_LOGIN_SCREEN_OFF").ok();
    seconds
        .and_then(|seconds| seconds.parse().ok())
        .map_or(AFTER, Duration::from_secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::EventType::{ButtonPress, KeyPress, KeyRelease, MotionNotify};

    #[test]
    fn only_what_wakes_the_screens_is_kept() {
        let rest = Rest {
            dark: Arc::default(),
            held: Rc::default(),
        };
        assert!(!rest.keeps(KeyPress, Some(38)));
        rest.dark.store(true, Ordering::Relaxed);
        assert!(!rest.keeps(MotionNotify, None));
        // Held for a while.
        assert!(rest.keeps(KeyPress, Some(38)));
        assert!(rest.keeps(KeyPress, Some(38)));
        // The next key is typed, also before the first is let go.
        assert!(!rest.keeps(KeyPress, Some(39)));
        rest.keeps(KeyRelease, Some(38));
        assert!(!rest.keeps(KeyPress, Some(38)));
        rest.dark.store(true, Ordering::Relaxed);
        assert!(rest.keeps(ButtonPress, None));
        assert!(!rest.keeps(ButtonPress, None));
    }
}
