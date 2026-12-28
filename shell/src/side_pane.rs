//! A pane at the right edge of the screen, under the panel: the command
//! center. It opens and closes like the menus of GNOME Shell's panel. The
//! notifications' pane does the same in a window of its own
//! (notifications/window.rs).
//!
//! Its window covers the screen under the panel, invisible, to catch the
//! click outside that closes it. A popover can't do that: on Wayfire it gets
//! no keyboard, and clicks on the program's own windows don't close it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::monitors;
use crate::notch::{highest_panel, panel_height};
use crate::shift::Shift;
use crate::surface::{GAP, REVEAL, WIDTH};

/// The width of the window while it's beside the screen: the pane and its
/// shadow.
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
    listener: RefCell<Option<Listener>>,
}

impl SidePane {
    /// `name` is the window's layer-shell namespace, which Wayfire blurs by,
    /// and its CSS class.
    pub fn new(
        app: &impl IsA<gtk::Application>,
        name: &str,
        title: &str,
        content: &impl IsA<gtk::Widget>,
    ) -> Rc<SidePane> {
        let surface = gtk::Box::new(gtk::Orientation::Vertical, 0);
        surface.add_css_class("lux-surface");
        surface.set_size_request(WIDTH, -1);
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
            listener: RefCell::default(),
        });
        this.close_on_leaving();
        this
    }

    /// Call `f` when the pane opens and closes.
    pub fn connect_changed(&self, f: impl Fn(Change) + 'static) {
        self.listener.replace(Some(Rc::new(f)));
    }

    fn tell(&self, change: Change) {
        let listener = self.listener.borrow().clone();
        if let Some(listener) = listener {
            listener(change);
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// The name of the screen it's open on.
    pub fn open_on(&self) -> Option<String> {
        let screen = self.screen.borrow();
        let name = screen.as_ref().map(|(_, name, _)| name.clone());
        name.filter(|_| self.is_open())
    }

    /// Open it on the screen with this name, or close it if that's where it is.
    pub fn toggle(self: &Rc<Self>, screen: &str) {
        if self.open_on().as_deref() == Some(screen) {
            self.close();
        } else {
            self.open(screen);
        }
    }

    fn open(self: &Rc<Self>, screen: &str) {
        let Some(monitor) = monitors::named(screen) else {
            return;
        };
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
        self.tell(Change::Opened);
    }

    pub fn close(self: &Rc<Self>) {
        if !self.open.replace(false) {
            return;
        }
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

/// Compiling shaders leaves over 100 MB of freed memory that the C library
/// would keep for itself.
pub fn give_back_memory() {
    unsafe extern "C" {
        fn malloc_trim(keep: usize) -> std::ffi::c_int;
    }
    // SAFETY: glibc's, callable at any time from any thread.
    unsafe { malloc_trim(0) };
}
