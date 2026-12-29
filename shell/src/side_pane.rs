//! A pane under the panel, at the right edge of the screen as the command center,
//! or under the button that opens it. It opens and closes like the menus of GNOME
//! Shell's panel, one at a time. The notifications' pane does the same in a window
//! of its own (notifications/window.rs).
//!
//! Its window covers the screen under the panel, invisible, to catch the
//! click outside that closes it. A popover can't do that: on Wayfire it gets
//! no keyboard, and clicks on the program's own windows don't close it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::monitors;
use crate::notch::{highest_panel, panel_height};
use crate::shared::Shared;
use crate::shift::Shift;
use crate::surface::{GAP, REVEAL, WIDTH};

/// The width of the window while it's beside the screen: the pane, none is wider
/// than the command center, and its shadow.
const ASIDE: i32 = WIDTH + 3 * GAP;
/// How long after the start a pane is drawn for the first time, out of sight.
const PREPARE_AFTER: Duration = Duration::from_secs(2);

/// What a pane is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// About to show: time to fill it.
    Opening,
    Opened,
    /// Starting to fade away.
    Closing,
    /// Gone from the screen.
    Closed,
}

type Listener = Rc<dyn Fn(Change)>;

thread_local! {
    /// The one that is open.
    static OPEN: RefCell<Weak<SidePane>> = const { RefCell::new(Weak::new()) };
}

/// The screen a pane is on, its name, and the handler for when it goes.
type Screen = (gdk::Monitor, String, glib::SignalHandlerId);

pub struct SidePane {
    pub window: gtk::Window,
    shift: Shift,
    surface: gtk::Box,
    open: Cell<bool>,
    screen: RefCell<Option<Screen>>,
    /// Had the keyboard focus since it opened; losing it closes the pane.
    focused: Cell<bool>,
    listeners: RefCell<Vec<Listener>>,
    width: i32,
    /// The name of the screen it's open on, for the buttons.
    open_on: Rc<Shared<Option<String>>>,
}

impl SidePane {
    /// `name` is the window's layer-shell namespace, which Wayfire blurs by,
    /// and its CSS class.
    pub fn new(
        app: &impl IsA<gtk::Application>,
        name: &str,
        title: &str,
        width: i32,
        content: &impl IsA<gtk::Widget>,
    ) -> Rc<SidePane> {
        let surface = gtk::Box::new(gtk::Orientation::Vertical, 0);
        surface.add_css_class("lux-surface");
        surface.set_size_request(width, -1);
        surface.set_margin_top(GAP);
        surface.set_margin_end(GAP);
        surface.set_margin_bottom(GAP);
        surface.set_overflow(gtk::Overflow::Hidden);
        surface.append(content);

        let shift = Shift::new(&surface);
        shift.set_halign(gtk::Align::End);
        shift.set_valign(gtk::Align::Start);
        shift.set_hidden(1.0);

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.set_title(Some(title));
        window.init_layer_shell();
        window.set_namespace(Some(name));
        window.add_css_class("lux-pane");
        window.add_css_class(name);
        window.set_layer(Layer::Overlay);
        // Over the dock too, but not over the panel, whose buttons close it.
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_child(Some(&shift));

        let this = Rc::new(SidePane {
            window,
            shift,
            surface,
            open: Cell::new(false),
            screen: RefCell::default(),
            focused: Cell::new(false),
            listeners: RefCell::default(),
            width,
            open_on: Shared::new(None),
        });
        this.close_on_leaving();
        this
    }

    /// Call `f` when the pane opens and closes.
    pub fn connect_changed(&self, f: impl Fn(Change) + 'static) {
        self.listeners.borrow_mut().push(Rc::new(f));
    }

    fn tell(&self, change: Change) {
        let listeners = self.listeners.borrow().clone();
        for listener in listeners {
            listener(change);
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// Have a button of the panel on this screen open and close it, and be on while
    /// it's open there. With `under` it opens under the button, else at the right.
    pub fn follow(self: &Rc<Self>, button: &gtk::ToggleButton, screen: &str, under: bool) {
        let name = screen.to_owned();
        let show = move |button: &gtk::ToggleButton, open_on: &Option<String>| {
            button.set_active(open_on.as_ref() == Some(&name));
        };
        self.open_on.show_on(button, show.clone());
        let (this, screen) = (Rc::clone(self), screen.to_owned());
        button.connect_clicked(move |button| {
            if this.open_on().as_deref() == Some(&screen) {
                this.close();
            } else {
                this.open(&screen, under.then(|| middle(button)).flatten());
            }
            show(button, &this.open_on.get());
        });
    }

    /// Without its button: open it at the right of this screen, or close it, wherever it is.
    pub fn toggle(self: &Rc<Self>, screen: &str) {
        if self.is_open() {
            self.close();
        } else {
            self.open(screen, None);
        }
    }

    /// Close the one that is open.
    pub fn close_open() {
        let open = OPEN.with_borrow(Weak::upgrade);
        if let Some(open) = open {
            open.close();
        }
    }

    /// The name of the screen it's open on.
    pub fn open_on(&self) -> Option<String> {
        let screen = self.screen.borrow();
        let name = screen.as_ref().map(|(_, name, _)| name.clone());
        name.filter(|_| self.is_open())
    }

    /// `middle` is where on the screen the middle of its button is.
    fn open(self: &Rc<Self>, screen: &str, middle: Option<i32>) {
        let Some(monitor) = monitors::named(screen) else {
            return;
        };
        Self::close_open();
        OPEN.set(Rc::downgrade(self));
        self.place(middle.map(|middle| left(middle, self.width, monitor.geometry().width())));
        self.window.set_margin(Edge::Top, panel_height(&monitor));
        self.move_to(monitor, screen);
        self.open.set(true);
        self.focused.set(false);
        self.tell(Change::Opening);
        // In case it's still being prepared.
        self.set_aside(false);
        self.set_input(true);
        // Exclusive to begin with: while the window is still there, fading out
        // or being prepared, Wayfire gives it the keyboard for nothing less.
        self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        self.window.present();
        self.window.set_focus_visible(false);
        let weak = Rc::downgrade(self);
        self.shift.reveal(true, REVEAL, move || {
            if let Some(this) = weak.upgrade()
                && this.is_open()
            {
                this.window.set_keyboard_mode(KeyboardMode::OnDemand);
            }
        });
        self.open_on.set(self.open_on());
        self.tell(Change::Opened);
    }

    pub fn close(self: &Rc<Self>) {
        if !self.open.replace(false) {
            return;
        }
        self.open_on.set(None);
        // The desktop gets the pointer and the keyboard back right away.
        self.set_input(false);
        self.window.set_keyboard_mode(KeyboardMode::None);
        let weak = Rc::downgrade(self);
        self.shift.reveal(false, REVEAL, move || {
            if let Some(this) = weak.upgrade()
                && !this.is_open()
            {
                this.window.set_visible(false);
                this.tell(Change::Closed);
                give_back_memory();
            }
        });
        self.tell(Change::Closing);
    }

    /// Go to a screen, closed. From another one at once, without the animation.
    fn move_to(self: &Rc<Self>, monitor: gdk::Monitor, name: &str) {
        let same = |(old, _, _): &Screen| *old == monitor;
        if self.screen.borrow().as_ref().is_some_and(same) {
            return;
        }
        self.leave_screen();
        self.window.set_monitor(Some(&monitor));
        let weak = Rc::downgrade(self);
        let gone = monitor.connect_invalidate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.leave_screen();
            }
        });
        self.screen.replace(Some((monitor, name.to_owned(), gone)));
    }

    fn leave_screen(self: &Rc<Self>) {
        self.close();
        // Ends the animation too.
        self.window.set_visible(false);
        if let Some((monitor, _, gone)) = self.screen.take() {
            monitor.disconnect(gone);
        }
        self.window.set_monitor(None);
    }

    /// Close it, and run `f` once it's off the screen.
    pub fn close_then(self: &Rc<Self>, f: impl FnOnce() + 'static) {
        self.close();
        glib::timeout_add_local_once(Duration::from_millis(u64::from(REVEAL) + 60), f);
    }

    /// Open and close the pane once while nothing else happens, beside the
    /// screen, so that the first opening doesn't have to load icons and fonts
    /// and compile shaders, which holds it up for a fifth of a second. It has
    /// to be the real thing: drawn see-through or without the animation,
    /// GTK compiles other shaders.
    pub fn prepare(self: &Rc<Self>) {
        let this = Rc::clone(self);
        glib::timeout_add_local_once(PREPARE_AFTER, move || {
            glib::idle_add_local_full(glib::Priority::LOW, move || {
                if !this.window.is_visible() {
                    this.draw_unseen();
                }
                glib::ControlFlow::Break
            });
        });
    }

    fn draw_unseen(self: &Rc<Self>) {
        self.tell(Change::Opening);
        self.window.set_margin(Edge::Top, highest_panel());
        self.place(None);
        self.set_aside(true);
        self.window.set_keyboard_mode(KeyboardMode::None);
        WidgetExt::realize(&self.window);
        self.set_input(false);
        self.window.set_visible(true);
        let weak = Rc::downgrade(self);
        self.shift.reveal(true, REVEAL, move || {
            // Opened by the user meanwhile, that goes on instead.
            let Some(this) = weak.upgrade().filter(|this| !this.is_open()) else {
                return;
            };
            let weak = Rc::downgrade(&this);
            this.shift.reveal(false, REVEAL, move || {
                if let Some(this) = weak.upgrade()
                    && !this.is_open()
                {
                    this.window.set_visible(false);
                    this.set_aside(false);
                    this.tell(Change::Closed);
                    give_back_memory();
                }
            });
        });
    }

    /// This far from the left edge of its window, or at the right.
    fn place(&self, left: Option<i32>) {
        self.shift.set_halign(match left {
            Some(_) => gtk::Align::Start,
            None => gtk::Align::End,
        });
        self.shift.set_margin_start(left.unwrap_or(0));
    }

    /// Move the window beside the screen, or back. Its first column, which is
    /// empty, stays on the screen: Wayfire doesn't let a window draw that
    /// isn't on one at all.
    fn set_aside(&self, aside: bool) {
        self.window.set_anchor(Edge::Left, !aside);
        self.window
            .set_default_width(if aside { ASIDE } else { -1 });
        let by = if aside { 1 - ASIDE } else { 0 };
        self.window.set_margin(Edge::Right, by);
    }

    // ---------------------------------------------------------- closing

    /// Escape, a click outside the pane, or the focus going elsewhere (to the
    /// launcher, or a menu of the panel).
    fn close_on_leaving(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
            Some(this) if key == gdk::Key::Escape => {
                this.close();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.window.add_controller(keys);

        let click = gtk::GestureClick::new();
        click.set_button(0);
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, _, x, y| {
            if let Some(this) = weak.upgrade()
                && !this.is_inside(x, y)
            {
                this.close();
            }
        });
        self.window.add_controller(click);

        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            let Some(this) = weak.upgrade() else { return };
            if window.is_active() {
                this.focused.set(true);
            } else if this.focused.get() {
                this.close();
            }
        });
    }

    fn is_inside(&self, x: f64, y: f64) -> bool {
        self.window
            .pick(x, y, gtk::PickFlags::DEFAULT)
            .is_some_and(|widget| widget == self.surface || widget.is_ancestor(&self.surface))
    }

    fn set_input(&self, on: bool) {
        if let Some(surface) = self.window.surface() {
            let nothing = gtk::cairo::Region::create();
            surface.set_input_region((!on).then_some(&nothing));
            // GTK sends the region along with the next frame.
            self.shift.queue_draw();
        }
    }
}

/// Where on its screen the middle of a button is: the panel is as wide.
fn middle(button: &gtk::ToggleButton) -> Option<i32> {
    let bounds = button.compute_bounds(&button.root()?)?;
    Some((bounds.x() + bounds.width() / 2.0) as i32)
}

/// Where a pane under a button begins: with its middle under the button's, but not
/// closer to the screen's edges than `GAP`.
fn left(middle: i32, width: i32, screen: i32) -> i32 {
    let last = screen - width - GAP;
    (middle - width / 2).min(last).max(GAP)
}

/// Compiling shaders leaves over 100 MB of freed memory that the C library
/// would keep for itself.
pub fn give_back_memory() {
    unsafe extern "C" {
        fn malloc_trim(keep: usize) -> std::ffi::c_int;
    }
    // SAFETY: glibc's, callable at any time from any thread.
    unsafe { malloc_trim(0) };
}

#[cfg(test)]
mod tests {
    use super::{GAP, left};

    #[test]
    fn under_its_button_but_on_the_screen() {
        assert_eq!(left(700, 352, 1440), 524);
        assert_eq!(left(60, 352, 1440), GAP);
        assert_eq!(left(1400, 352, 1440), 1440 - 352 - GAP);
        // A screen narrower than the pane.
        assert_eq!(left(100, 352, 300), GAP);
    }
}
