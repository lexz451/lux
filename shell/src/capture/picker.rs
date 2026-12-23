//! Picking what to capture: a shade over every screen, and the toolbar on the
//! one in use. An area is dragged, a window or a screen is clicked, and that
//! captures it right away. Escape or the toolbar's button closes it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::wayfire;

use crate::config::{self, Sound};
use crate::shade::Shade;
use crate::shot::{Area, Target};
use crate::sound;

/// A drag shorter than this is a click that missed.
const SMALLEST: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Area,
    Window,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Screenshot,
    Recording(Sound),
}

/// What the picker opens with.
pub struct Options {
    /// Without it, only an area for a screenshot can be picked.
    pub toolbar: bool,
    /// Not while something is being recorded already.
    pub can_record: bool,
    pub sound: Sound,
}

/// Called once, with the choice.
type Done = Box<dyn FnOnce(Target, Kind)>;

pub struct Picker {
    screens: Vec<Screen>,
    windows: Vec<wayfire::Window>,
    mode: Cell<Mode>,
    record: Cell<bool>,
    sound: Cell<Sound>,
    done: RefCell<Option<Done>>,
}

struct Screen {
    window: gtk::Window,
    shade: Shade,
    toolbar: Option<gtk::Box>,
    output: String,
    /// Where it is in the layout of all screens, and its size.
    geometry: gdk::Rectangle,
}

impl Picker {
    /// Open it. `done` is called with the choice, if one is made.
    pub fn open(
        app: &adw::Application,
        options: &Options,
        done: impl FnOnce(Target, Kind) + 'static,
        closed: impl Fn() + 'static,
    ) -> Option<Rc<Picker>> {
        let windows = wayfire::windows().unwrap_or_else(|err| {
            eprintln!("lux-capture: windows: {err}");
            Vec::new()
        });
        let monitors: Vec<gdk::Monitor> = gdk::Display::default()?
            .monitors()
            .iter::<gdk::Monitor>()
            .flatten()
            .collect();
        let in_use = wayfire::focused_output().ok();
        let main = monitors
            .iter()
            .position(|monitor| monitor.connector().map(String::from) == in_use)
            .unwrap_or(0);
        let closed = Rc::new(closed);

        let picker = Rc::new_cyclic(|weak: &std::rc::Weak<Picker>| {
            let screens = monitors
                .iter()
                .enumerate()
                .map(|(index, monitor)| {
                    let toolbar =
                        (index == main && options.toolbar).then(|| toolbar(weak, options, &closed));
                    screen(app, monitor, index == main, toolbar)
                })
                .collect();
            Picker {
                screens,
                windows,
                mode: Cell::new(Mode::Area),
                record: Cell::new(false),
                sound: Cell::new(options.sound),
                done: RefCell::new(Some(Box::new(done))),
            }
        });
        for index in 0..picker.screens.len() {
            picker.follow_pointer(index);
            picker.follow_keys(index, &closed);
            picker.screens[index].window.present();
        }
        Some(picker)
    }

    pub fn close(&self) {
        for screen in &self.screens {
            screen.window.destroy();
        }
    }

    fn set_mode(&self, mode: Mode) {
        self.mode.set(mode);
        let cursor = if mode == Mode::Area {
            "crosshair"
        } else {
            "default"
        };
        for screen in &self.screens {
            screen.shade.set_hole(None, "");
            screen.shade.set_cursor_from_name(Some(cursor));
        }
    }

    fn set_record(&self, record: bool) {
        self.record.set(record);
        for screen in &self.screens {
            if record {
                screen.shade.add_css_class("record");
            } else {
                screen.shade.remove_css_class("record");
            }
        }
    }

    fn pick(&self, target: Target) {
        let kind = if self.record.get() {
            Kind::Recording(self.sound.get())
        } else {
            Kind::Screenshot
        };
        if let Some(done) = self.done.take() {
            done(target, kind);
        }
    }

    /// The window in front at a point of a screen, and what's on the screen
    /// of it.
    fn window_at(&self, screen: &Screen, x: f64, y: f64) -> Option<(i64, Area)> {
        let size = (screen.geometry.width(), screen.geometry.height());
        self.windows
            .iter()
            .filter(|window| window.view.output == screen.output)
            .filter_map(|window| Some((window.id, visible(&window.view, size)?)))
            .find(|(_, area)| contains(area, x, y))
    }

    /// Show what a click at this point would capture.
    fn hover(&self, index: usize, at: Option<(f64, f64)>) {
        let screen = &self.screens[index];
        let hole = match (self.mode.get(), at) {
            (Mode::Area, _) => return,
            (_, None) => None,
            (Mode::Window, Some((x, y))) => {
                let window = self.window_at(screen, x, y);
                window.map(|(_, area)| (area.x, area.y, area.width, area.height))
            }
            (Mode::Screen, Some(_)) => {
                Some((0, 0, screen.geometry.width(), screen.geometry.height()))
            }
        };
        let hole =
            hole.map(|(x, y, w, h)| (f64::from(x), f64::from(y), f64::from(w), f64::from(h)));
        screen.shade.set_hole(hole, "");
    }

    fn click(&self, index: usize, x: f64, y: f64) {
        let screen = &self.screens[index];
        let output = screen.output.clone();
        match self.mode.get() {
            Mode::Area => {}
            Mode::Window => {
                if let Some((id, area)) = self.window_at(screen, x, y) {
                    let area = in_layout(area, &screen.geometry);
                    self.pick(Target::Window { id, output, area });
                }
            }
            Mode::Screen => self.pick(Target::Screen { output }),
        }
    }

    fn follow_pointer(self: &Rc<Self>, index: usize) {
        let shade = &self.screens[index].shade;
        let motion = gtk::EventControllerMotion::new();
        let this = Rc::downgrade(self);
        let hover = move |at| {
            if let Some(this) = this.upgrade() {
                this.hover(index, at);
            }
        };
        let (enter, leave) = (hover.clone(), hover.clone());
        motion.connect_enter(move |_, x, y| enter(Some((x, y))));
        motion.connect_motion(move |_, x, y| hover(Some((x, y))));
        motion.connect_leave(move |_| leave(None));
        shade.add_controller(motion);

        // One gesture for both: a click is a drag that went nowhere.
        let drag = gtk::GestureDrag::new();
        let this = Rc::downgrade(self);
        drag.connect_drag_update(move |drag, dx, dy| {
            if let (Some(this), Some(start)) = (this.upgrade(), drag.start_point()) {
                this.dragged(index, start, (dx, dy), false);
            }
        });
        let this = Rc::downgrade(self);
        drag.connect_drag_end(move |drag, dx, dy| {
            if let (Some(this), Some(start)) = (this.upgrade(), drag.start_point()) {
                match this.mode.get() {
                    Mode::Area => this.dragged(index, start, (dx, dy), true),
                    _ => this.click(index, start.0 + dx, start.1 + dy),
                }
            }
        });
        shade.add_controller(drag);
    }

    fn dragged(&self, index: usize, start: (f64, f64), by: (f64, f64), end: bool) {
        if self.mode.get() != Mode::Area {
            return;
        }
        let screen = &self.screens[index];
        let size = (screen.geometry.width(), screen.geometry.height());
        let area = dragged_area(start, by, size);
        if let Some(toolbar) = &screen.toolbar {
            // Out of the way, but still there for the pointer to come back to.
            toolbar.set_opacity(if area.is_some() && !end { 0.0 } else { 1.0 });
        }
        let Some(area) = area else {
            screen.shade.set_hole(None, "");
            return;
        };
        if end {
            self.pick(Target::Area {
                output: screen.output.clone(),
                area: in_layout(area, &screen.geometry),
            });
            return;
        }
        let hole = (
            f64::from(area.x),
            f64::from(area.y),
            f64::from(area.width),
            f64::from(area.height),
        );
        let label = format!("{} × {}", area.width, area.height);
        screen.shade.set_hole(Some(hole), &label);
    }

    fn follow_keys(self: &Rc<Self>, index: usize, closed: &Rc<impl Fn() + 'static>) {
        let keys = gtk::EventControllerKey::new();
        // Before the toolbar's buttons, which would keep Enter.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (this, closed) = (Rc::downgrade(self), Rc::clone(closed));
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(this) = this.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::Escape => closed(),
                gdk::Key::Return | gdk::Key::KP_Enter if this.mode.get() == Mode::Screen => {
                    let output = this.screens[index].output.clone();
                    this.pick(Target::Screen { output });
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.screens[index].window.add_controller(keys);
    }
}

fn screen(
    app: &adw::Application,
    monitor: &gdk::Monitor,
    keyboard: bool,
    toolbar: Option<gtk::Box>,
) -> Screen {
    let shade = Shade::new();
    shade.set_cursor_from_name(Some("crosshair"));
    let layers = gtk::Overlay::new();
    layers.set_child(Some(&shade));
    if let Some(toolbar) = &toolbar {
        layers.add_overlay(toolbar);
    }

    let window = gtk::Window::new();
    window.set_application(Some(app));
    window.set_title(Some("Capture"));
    window.init_layer_shell();
    window.set_namespace(Some("lux-capture"));
    window.add_css_class("lux-capture");
    window.set_layer(Layer::Overlay);
    window.set_monitor(Some(monitor));
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    // Over the panel and the dock too.
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(if keyboard {
        KeyboardMode::Exclusive
    } else {
        KeyboardMode::None
    });
    window.set_child(Some(&layers));
    Screen {
        window,
        shade,
        toolbar,
        output: monitor.connector().map(String::from).unwrap_or_default(),
        geometry: monitor.geometry(),
    }
}

/// Close, what to capture, how, and the sound of a recording.
fn toolbar(
    picker: &std::rc::Weak<Picker>,
    options: &Options,
    closed: &Rc<impl Fn() + 'static>,
) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    bar.add_css_class("lux-surface");
    bar.add_css_class("lux-capture-bar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);

    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.set_valign(gtk::Align::Center);
    close.set_tooltip_text(Some("Close"));
    let closed = Rc::clone(closed);
    close.connect_clicked(move |_| closed());
    bar.append(&close);

    let modes = [
        (Mode::Area, "Area", "Drag over what to capture"),
        (Mode::Window, "Window", "Click the window to capture"),
        (Mode::Screen, "Screen", "Click the screen to capture"),
    ];
    let hint = gtk::Label::new(Some(modes[0].2));
    let set_hint = hint.clone();
    bar.append(&choice(
        &modes.map(|(mode, label, _)| (mode, None, label)),
        glib::clone!(
            #[strong]
            picker,
            move |mode| {
                if let Some(picker) = picker.upgrade() {
                    picker.set_mode(mode);
                }
                if let Some((_, _, text)) = modes.iter().find(|(other, _, _)| *other == mode) {
                    set_hint.set_label(text);
                }
            }
        ),
    ));

    // The hint and the sound menu share a place, so that nothing moves.
    let last = gtk::Stack::new();
    if options.can_record {
        let sounds = sound_menu(picker, options.sound);
        sounds.set_halign(gtk::Align::Start);
        last.add_named(&sounds, Some("sounds"));
        bar.append(&choice(
            &[
                (false, Some("camera-photo-symbolic"), "Screenshot"),
                (true, Some("media-record-symbolic"), "Record"),
            ],
            glib::clone!(
                #[strong]
                picker,
                #[weak]
                last,
                move |record| {
                    if let Some(picker) = picker.upgrade() {
                        picker.set_record(record);
                    }
                    // Only where there is something to choose.
                    let choices = sounds.model().map_or(0, |model| model.n_items());
                    let sounds = record && choices > 1;
                    last.set_visible_child_name(if sounds { "sounds" } else { "hint" });
                }
            ),
        ));
    }

    hint.add_css_class("dim-label");
    hint.set_margin_end(6);
    // As wide as the longest one, so the bar keeps its size.
    hint.set_width_chars(25);
    hint.set_xalign(0.0);
    last.add_named(&hint, Some("hint"));
    last.set_visible_child_name("hint");
    bar.append(&last);
    bar
}

/// Linked buttons, one of them on; the first to begin with.
fn choice<T: Copy + 'static>(
    items: &[(T, Option<&str>, &str)],
    chosen: impl Fn(T) + Clone + 'static,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("linked");
    row.set_valign(gtk::Align::Center);
    let mut first: Option<gtk::ToggleButton> = None;
    for (value, icon, label) in items {
        let button = gtk::ToggleButton::new();
        if let Some(icon) = icon {
            let content = adw::ButtonContent::new();
            content.set_icon_name(icon);
            content.set_label(label);
            button.set_child(Some(&content));
        } else {
            button.set_label(label);
        }
        match &first {
            Some(first) => button.set_group(Some(first)),
            None => {
                button.set_active(true);
                first = Some(button.clone());
            }
        }
        let (value, chosen) = (*value, chosen.clone());
        button.connect_toggled(move |button| {
            if button.is_active() {
                chosen(value);
            }
        });
        row.append(&button);
    }
    row
}

/// The sounds this computer can record now. The choice is kept.
fn sound_menu(picker: &std::rc::Weak<Picker>, current: Sound) -> gtk::DropDown {
    let labels = gtk::StringList::new(&["No Sound"]);
    let menu = gtk::DropDown::new(Some(labels.clone()), gtk::Expression::NONE);
    menu.set_valign(gtk::Align::Center);
    let picker = picker.clone();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        menu,
        async move {
            let mut sounds = vec![Sound::Off];
            for (sound, label) in [
                (Sound::Computer, "Computer Sound"),
                (Sound::Microphone, "Microphone"),
            ] {
                if sound::device(sound).await.is_some() {
                    sounds.push(sound);
                    labels.append(label);
                }
            }
            let at = sounds.iter().position(|sound| *sound == current);
            menu.set_selected(at.unwrap_or(0) as u32);
            if let Some(picker) = picker.upgrade() {
                picker.sound.set(sounds[at.unwrap_or(0)]);
            }
            menu.connect_selected_notify(move |menu| {
                let sound = sounds.get(menu.selected() as usize);
                if let (Some(sound), Some(picker)) = (sound, picker.upgrade()) {
                    picker.sound.set(*sound);
                    config::save(|config| config.sound = *sound);
                }
            });
        }
    ));
    menu
}

/// The area between two points, whole pixels, kept on the screen. None while
/// it's too small to mean anything.
fn dragged_area(start: (f64, f64), by: (f64, f64), size: (i32, i32)) -> Option<Area> {
    if by.0.abs() < SMALLEST || by.1.abs() < SMALLEST {
        return None;
    }
    let side = |start: f64, by: f64, size: i32| {
        let clamp = |at: f64| at.round().clamp(0.0, f64::from(size)) as i32;
        let (from, to) = (clamp(start.min(start + by)), clamp(start.max(start + by)));
        (from, to - from)
    };
    let (x, width) = side(start.0, by.0, size.0);
    let (y, height) = side(start.1, by.1, size.1);
    (width > 0 && height > 0).then_some(Area {
        x,
        y,
        width,
        height,
    })
}

/// The part of a window that's on its screen, if any.
fn visible(view: &wayfire::View, size: (i32, i32)) -> Option<Area> {
    let side = |at: i64, length: i64, size: i32| {
        let size = i64::from(size);
        let (from, to) = (at.clamp(0, size), at.saturating_add(length).clamp(0, size));
        (from as i32, (to - from) as i32)
    };
    let (x, width) = side(view.x, view.width, size.0);
    let (y, height) = side(view.y, view.height, size.1);
    (width > 0 && height > 0).then_some(Area {
        x,
        y,
        width,
        height,
    })
}

fn contains(area: &Area, x: f64, y: f64) -> bool {
    let within = |at: f64, from: i32, length: i32| {
        at >= f64::from(from) && at < f64::from(from) + f64::from(length)
    };
    within(x, area.x, area.width) && within(y, area.y, area.height)
}

fn in_layout(area: Area, screen: &gdk::Rectangle) -> Area {
    Area {
        x: area.x + screen.x(),
        y: area.y + screen.y(),
        ..area
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn drags_go_any_way_and_stay_on_the_screen() {
        let size = (800, 600);
        assert_eq!(
            dragged_area((10.0, 20.0), (30.0, 40.0), size),
            Some(area(10, 20, 30, 40))
        );
        assert_eq!(
            dragged_area((40.0, 60.0), (-30.0, -40.0), size),
            Some(area(10, 20, 30, 40))
        );
        assert_eq!(
            dragged_area((790.0, 10.0), (100.0, -100.0), size),
            Some(area(790, 0, 10, 10))
        );
        assert_eq!(dragged_area((10.0, 20.0), (2.0, 40.0), size), None);
    }

    #[test]
    fn windows_are_cut_at_the_screen() {
        let view = |x, y, width, height| wayfire::View {
            output: "WL-1".into(),
            x,
            y,
            width,
            height,
        };
        let size = (800, 600);
        assert_eq!(
            visible(&view(-10, 500, 100, 200), size),
            Some(area(0, 500, 90, 100))
        );
        // On another workspace.
        assert_eq!(visible(&view(900, 0, 100, 200), size), None);
    }

    #[test]
    fn areas_contain_their_first_pixel_only() {
        let area = area(10, 10, 5, 5);
        assert!(contains(&area, 10.0, 14.9));
        assert!(!contains(&area, 15.0, 12.0));
    }
}
