//! One countdown per notification, all of them on hold while the pointer is
//! on the banners.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;

/// The least a banner still stays once the pointer leaves.
const GRACE: Duration = Duration::from_millis(1500);

pub struct Timers {
    timers: RefCell<HashMap<u32, Timer>>,
    paused: Cell<bool>,
    on_end: Box<dyn Fn(u32)>,
}

struct Timer {
    left: Duration,
    running: Option<(glib::SourceId, Instant)>,
}

impl Timers {
    pub fn new(on_end: impl Fn(u32) + 'static) -> Rc<Timers> {
        Rc::new(Timers {
            timers: RefCell::default(),
            paused: Cell::new(false),
            on_end: Box::new(on_end),
        })
    }

    /// Start `id`'s countdown over.
    pub fn start(self: &Rc<Self>, id: u32, left: Duration) {
        self.stop(id);
        let running = (!self.paused.get()).then(|| self.run(id, left));
        self.timers.borrow_mut().insert(id, Timer { left, running });
    }

    pub fn stop(&self, id: u32) {
        let timer = self.timers.borrow_mut().remove(&id);
        if let Some((source, _)) = timer.and_then(|timer| timer.running) {
            source.remove();
        }
    }

    pub fn pause(&self) {
        self.paused.set(true);
        for timer in self.timers.borrow_mut().values_mut() {
            if let Some((source, since)) = timer.running.take() {
                source.remove();
                timer.left = timer.left.saturating_sub(since.elapsed());
            }
        }
    }

    pub fn resume(self: &Rc<Self>) {
        if !self.paused.replace(false) {
            return;
        }
        for (id, timer) in self.timers.borrow_mut().iter_mut() {
            timer.left = timer.left.max(GRACE);
            timer.running = Some(self.run(*id, timer.left));
        }
    }

    fn run(self: &Rc<Self>, id: u32, left: Duration) -> (glib::SourceId, Instant) {
        let this = Rc::clone(self);
        let source = glib::timeout_add_local_once(left, move || {
            // The source is gone by itself; only forget it.
            this.timers.borrow_mut().remove(&id);
            (this.on_end)(id);
        });
        (source, Instant::now())
    }
}
