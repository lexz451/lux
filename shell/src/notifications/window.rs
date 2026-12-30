//! The one window of the banners and the pane, at the top right under the
//! panel. While only banners show, it's as large as they are. The pane opens
//! by letting it grow down to the bottom of the screen, so that a banner stays
//! what it is: the same widget at the same place of the same window.
//!
//! It never changes its width or its corner: Wayfire moves a window as soon as
//! its anchors change, a frame before the program has drawn it that large, and
//! everything in it would jump. So the rest of the screen, where a click closes
//! the pane, is a second window, with nothing in it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::glass::Glass;
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::monitors;
use lux_shell::notch::{highest_panel, panel_height};
use lux_shell::shift::Shift;
use lux_shell::side_pane::give_back_memory;
use lux_shell::surface::{GAP, REVEAL};

use crate::card;
use crate::edges::whole_step;

/// The window's width: a card and the room for its shadow.
const WIDTH: i32 = card::WIDTH + 2 * GAP;
/// How long after the start the pane is drawn for the first time, out of sight.
const PREPARE_AFTER: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Hidden,
    Banners,
    /// The pane is open.
    Open,
    /// The pane fades away.
    Closing,
    /// The pane is drawn beside the screen (`prepare`).
    Preparing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Time to fill the pane. `below`: banners are on this screen, and the
    /// rest comes in below them.
    Opening {
        below: bool,
    },
    Opened,
    Closing,
    /// Gone from the screen.
    Closed,
}

type Listener = Rc<dyn Fn(Change)>;

/// The screen the pane is on, its name, and the handler for when it goes.
type Screen = (gdk::Monitor, String, glib::SignalHandlerId);

pub struct Window {
    pub window: gtk::Window,
    /// The rest of the screen, while the pane is open.
    outside: gtk::Window,
    shift: Shift,
    state: Cell<State>,
    screen: RefCell<Option<Screen>>,
    /// Had the keyboard focus since the pane opened; losing it closes it.
    focused: Cell<bool>,
    listener: RefCell<Option<Listener>>,
}

impl Window {
    pub fn new(app: &adw::Application, content: &impl IsA<gtk::Widget>) -> Rc<Window> {
        content.set_size_request(WIDTH, -1);
        let shift = Shift::new(content);
        shift.set_valign(gtk::Align::Start);
        let window = layer_window(app, "lux-notifications");
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_child(Some(&Glass::new(&shift)));
        window.set_resizable(false);

        let outside = layer_window(app, "lux-notifications-outside");
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            outside.set_anchor(edge, true);
        }
        outside.set_margin(Edge::Right, WIDTH);
        // A single dot that can't be seen (style.rs). For a window with nothing
        // to draw, GTK answers every message of the compositor with an empty
        // frame, and that the frame with a message, without end.
        let dot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        dot.add_css_class("lux-dot");
        dot.set_halign(gtk::Align::Start);
        dot.set_valign(gtk::Align::End);
        dot.set_size_request(1, 1);
        outside.set_child(Some(&dot));

        let this = Rc::new(Window {
            window,
            outside,
            shift,
            state: Cell::new(State::Hidden),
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

    pub fn state(&self) -> State {
        self.state.get()
    }

    pub fn is_open(&self) -> bool {
        self.state() == State::Open
    }

    /// The name of the screen the pane is open on.
    pub fn open_on(&self) -> Option<String> {
        let screen = self.screen.borrow();
        let name = screen.as_ref().map(|(_, name, _)| name.clone());
        name.filter(|_| self.is_open())
    }

    /// The height below the panel of the screen the pane is on, if one was chosen.
    pub fn height(&self) -> Option<i32> {
        let screen = self.screen.borrow();
        screen
            .as_ref()
            .map(|(it, _, _)| it.geometry().height() - panel_height(it))
    }

    // ---------------------------------------------------------- banners

    /// Whether banners can show now. False while the pane fades away: they
    /// have to wait for that. Preparing it can wait instead.
    pub fn ready_for_banners(self: &Rc<Self>) -> bool {
        if self.state() == State::Preparing {
            self.gone();
            self.prepare();
        }
        self.state() != State::Closing
    }

    /// Show it with banners, if it's ready for them.
    pub fn show_banners(&self) {
        if self.state.replace(State::Banners) == State::Hidden {
            self.shift.set_hidden(0.0);
            self.set_input(true);
            // The compositor chooses the screen.
            self.window.set_margin(Edge::Top, highest_panel());
        }
        self.window.present();
    }

    /// The last banner is gone.
    pub fn hide_banners(&self) {
        if self.state() == State::Banners {
            self.state.set(State::Hidden);
            self.window.set_visible(false);
        }
    }

    /// Banners have the keyboard only while an answer is written. `take`: the
    /// user just began. After that a click elsewhere gives the keyboard to
    /// what was clicked.
    pub fn use_keyboard(&self, on: bool, take: bool) {
        if self.state() != State::Banners {
            return;
        }
        if !on {
            self.window.set_keyboard_mode(KeyboardMode::None);
        } else if take {
            self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        }
    }

    // ------------------------------------------------------------- pane

    /// Open the pane on the screen with this name, or close it if that's
    /// where it is.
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
        if self.is_open() {
            self.leave_screen();
        }
        let before = self.state();
        let here = match before {
            State::Banners | State::Closing => self.shows_on(&monitor),
            _ => false,
        };
        self.set_aside(false);
        if !here {
            // At once, also from another screen.
            self.state.set(State::Hidden);
            self.window.set_visible(false);
            self.window.set_monitor(Some(&monitor));
            self.shift.set_hidden(1.0);
        }
        self.follow_screen(&monitor, screen);
        self.state.set(State::Open);
        self.focused.set(self.window.is_active());
        self.set_tall(Some(&monitor));
        self.tell(Change::Opening {
            below: here && before == State::Banners,
        });
        self.set_input(true);
        // Exclusive to begin with: while the window is still there, fading out
        // or being prepared, Wayfire gives it the keyboard for nothing less.
        self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        self.window.present();
        self.window.set_focus_visible(false);
        self.outside.set_margin(Edge::Top, panel_height(&monitor));
        self.outside.set_monitor(Some(&monitor));
        self.outside.set_visible(true);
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
        if !self.is_open() {
            return;
        }
        self.state.set(State::Closing);
        // The desktop gets the pointer and the keyboard back right away.
        self.outside.set_visible(false);
        self.set_input(false);
        self.window.set_keyboard_mode(KeyboardMode::None);
        self.fade_away(State::Closing);
        self.tell(Change::Closing);
        // Animations stand still while the screen is off. Banners wait for
        // this one.
        let this = Rc::clone(self);
        let time = Duration::from_millis(u64::from(REVEAL) + 100);
        glib::timeout_add_local_once(time, move || {
            if this.state() == State::Closing {
                this.gone();
            }
        });
    }

    fn fade_away(self: &Rc<Self>, state: State) {
        let weak = Rc::downgrade(self);
        self.shift.reveal(false, REVEAL, move || {
            if let Some(this) = weak.upgrade()
                && this.state() == state
            {
                this.gone();
            }
        });
    }

    fn gone(&self) {
        self.state.set(State::Hidden);
        self.window.set_visible(false);
        self.set_tall(None);
        self.set_aside(false);
        self.forget_screen();
        self.tell(Change::Closed);
        give_back_memory();
    }

    /// Whether the window is on this screen. With banners only the compositor
    /// chose which.
    fn shows_on(&self, monitor: &gdk::Monitor) -> bool {
        let surface = self.window.surface();
        surface.is_some_and(|surface| {
            surface.display().monitor_at_surface(&surface).as_ref() == Some(monitor)
        })
    }

    fn follow_screen(self: &Rc<Self>, monitor: &gdk::Monitor, name: &str) {
        self.drop_screen();
        let weak = Rc::downgrade(self);
        let gone = monitor.connect_invalidate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.leave_screen();
            }
        });
        self.screen
            .replace(Some((monitor.clone(), name.to_owned(), gone)));
    }

    fn drop_screen(&self) {
        if let Some((monitor, _, gone)) = self.screen.take() {
            monitor.disconnect(gone);
        }
    }

    /// The next banners go where the compositor puts them.
    fn forget_screen(&self) {
        self.drop_screen();
        self.window.set_monitor(None);
        self.outside.set_monitor(None);
    }

    /// Close the pane without the animation.
    fn leave_screen(self: &Rc<Self>) {
        self.close();
        if self.state() == State::Closing {
            self.gone();
        }
    }

    // ---------------------------------------------------------- prepare

    /// Open and close the pane once while nothing else happens, beside the
    /// screen, so that the first opening doesn't have to load icons and fonts
    /// and compile shaders (`lux_shell::side_pane`).
    pub fn prepare(self: &Rc<Self>) {
        let this = Rc::clone(self);
        glib::timeout_add_local_once(PREPARE_AFTER, move || {
            glib::idle_add_local_full(glib::Priority::LOW, move || {
                match this.state() {
                    State::Hidden => this.draw_unseen(),
                    // The window is in use: later.
                    State::Banners => this.prepare(),
                    _ => {}
                }
                glib::ControlFlow::Break
            });
        });
    }

    fn draw_unseen(self: &Rc<Self>) {
        self.state.set(State::Preparing);
        self.tell(Change::Opening { below: false });
        self.set_aside(true);
        self.set_tall(monitors::first().as_ref());
        self.window.set_keyboard_mode(KeyboardMode::None);
        self.shift.set_hidden(1.0);
        WidgetExt::realize(&self.window);
        self.set_input(false);
        self.window.set_visible(true);
        let weak = Rc::downgrade(self);
        self.shift.reveal(true, REVEAL, move || {
            // Opened by the user meanwhile, that goes on instead.
            if let Some(this) = weak.upgrade()
                && this.state() == State::Preparing
            {
                this.fade_away(State::Preparing);
            }
        });
    }

    /// Down to the bottom of this screen, or as high as the banners. For those
    /// it's not resizable: a resizable one never shrinks.
    fn set_tall(&self, screen: Option<&gdk::Monitor>) {
        let (height, part) = screen.map_or((-1, 0), |screen| {
            let height = (screen.geometry().height() - panel_height(screen)).max(1);
            let part = height % whole_step(screen.scale());
            (height - part, part)
        });
        if let Some(screen) = screen {
            self.window.set_margin(Edge::Top, panel_height(screen));
        }
        self.window.set_anchor(Edge::Bottom, screen.is_some());
        self.window.set_margin(Edge::Bottom, part);
        self.window.set_resizable(screen.is_some());
        // The compositor says the same, but a frame later.
        self.window.set_default_size(-1, height);
    }

    /// Move the window beside the screen, or back. Its first column, which is
    /// empty, stays on the screen: Wayfire doesn't let a window draw that
    /// isn't on one at all.
    fn set_aside(&self, aside: bool) {
        let by = if aside { 1 - WIDTH } else { 0 };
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
            Some(this) if key == gdk::Key::Escape && this.is_open() => {
                this.close();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.window.add_controller(keys);

        // Between the cards is outside too: the desktop shows there.
        for window in [&self.window, &self.outside] {
            let click = gtk::GestureClick::new();
            click.set_button(0);
            let weak = Rc::downgrade(self);
            click.connect_pressed(move |click, _, x, y| {
                let at = click
                    .widget()
                    .and_then(|window| window.pick(x, y, gtk::PickFlags::DEFAULT));
                if let Some(this) = weak.upgrade()
                    && !at.is_some_and(|at| on_surface(&at))
                {
                    this.close();
                }
            });
            window.add_controller(click);
        }

        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            let Some(this) = weak.upgrade() else { return };
            match this.state() {
                State::Open if window.is_active() => this.focused.set(true),
                State::Open if this.focused.get() => this.close(),
                // Exclusive only to begin with (use_keyboard).
                State::Banners
                    if window.is_active() && window.keyboard_mode() == KeyboardMode::Exclusive =>
                {
                    window.set_keyboard_mode(KeyboardMode::OnDemand);
                }
                _ => {}
            }
        });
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

/// The class of a whole card: its small buttons lie over its surface, not in it.
pub const CARD: &str = "lux-whole-card";

/// Whether a widget is one of the surfaces, or in one.
fn on_surface(widget: &gtk::Widget) -> bool {
    let mut widget = Some(widget.clone());
    while let Some(it) = widget {
        if it.has_css_class("lux-surface") || it.has_css_class(CARD) {
            return true;
        }
        widget = it.parent();
    }
    false
}

/// A window over all others, fullscreen ones and the dock too, but not over
/// the panel, whose button closes the pane. `name` is its layer-shell
/// namespace, by which Wayfire blurs and animates.
fn layer_window(app: &adw::Application, name: &str) -> gtk::Window {
    let window = gtk::Window::new();
    window.set_application(Some(app));
    window.set_title(Some("Notifications"));
    window.init_layer_shell();
    window.set_namespace(Some(name));
    window.add_css_class("lux-pane");
    window.set_layer(Layer::Overlay);
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window
}
