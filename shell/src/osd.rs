//! On-screen display for the volume and brightness keys: a pill with an icon
//! and a level bar near the bottom of the screen, gone after a moment, as in
//! GNOME. Clicks pass through it.
//!
//! Wayfire sends the key presses over its IPC (`wayfire::watch_keys`), to the
//! shell that asked for them, and no program starts for one. `lux-shell volume
//! up` and the like do the same as a key, for scripts: GApplication hands those
//! arguments to the running lux-shell (`main.rs`), which activates the app's
//! `media-key` action. Both change the level, then show the new one here.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::audio;
use crate::backlight::{self, Backlight};
use lux_shell::wayfire::{self, Binding};

/// How long the OSD stays after the last key press, then how long it fades.
const SHOW_FOR: Duration = Duration::from_millis(1500);
const FADE_FOR: Duration = Duration::from_millis(200);

/// The keys the OSD answers, as given on lux-shell's command line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    VolumeUp,
    VolumeDown,
    Mute,
    BrightnessUp,
    BrightnessDown,
}

/// Up and down repeat while held. All work while the screen is locked, too.
const BINDINGS: [(Binding, Key); 5] = [
    (Binding::repeating("KEY_VOLUMEUP"), Key::VolumeUp),
    (Binding::repeating("KEY_VOLUMEDOWN"), Key::VolumeDown),
    (Binding::once("KEY_MUTE"), Key::Mute),
    (Binding::repeating("KEY_BRIGHTNESSUP"), Key::BrightnessUp),
    (
        Binding::repeating("KEY_BRIGHTNESSDOWN"),
        Key::BrightnessDown,
    ),
];

pub const USAGE: &str = "usage: lux-shell [volume up|down|mute | brightness up|down | \
     screen on|off | command-center | notifications | leave | log-out | restart | power-off]";

impl Key {
    /// "volume up", "volume down", "volume mute", "brightness up",
    /// "brightness down".
    pub fn parse(words: &str) -> Option<Key> {
        let words: Vec<&str> = words.split_whitespace().collect();
        match words.as_slice() {
            ["volume", "up"] => Some(Key::VolumeUp),
            ["volume", "down"] => Some(Key::VolumeDown),
            ["volume", "mute"] => Some(Key::Mute),
            ["brightness", "up"] => Some(Key::BrightnessUp),
            ["brightness", "down"] => Some(Key::BrightnessDown),
            _ => None,
        }
    }
}

/// Answer the keys, and add the `media-key` action to the app; its parameter
/// is the words `Key::parse` reads.
pub fn install(app: &adw::Application) {
    audio::mixer::start();
    let osd = Osd::new(app.upcast_ref());
    SHOWN.set(Rc::downgrade(&osd));
    let pressed = Rc::clone(&osd);
    glib::spawn_future_local(async move {
        loop {
            let bindings = BINDINGS.map(|(binding, _)| binding);
            let press = |index: usize| pressed.press(BINDINGS[index].1);
            if let Err(err) = wayfire::watch_keys(&bindings, press).await {
                eprintln!("lux-shell: volume and brightness keys: {err}");
            }
            glib::timeout_future(Duration::from_secs(5)).await;
        }
    });
    let action = gio::SimpleAction::new("media-key", Some(glib::VariantTy::STRING));
    action.connect_activate(move |_, parameter| {
        let key = parameter.and_then(|p| p.str()).and_then(Key::parse);
        if let Some(key) = key {
            osd.press(key);
        }
    });
    app.add_action(&action);
}

thread_local! {
    /// The one there is, for what changes a level of its own.
    static SHOWN: RefCell<Weak<Osd>> = const { RefCell::new(Weak::new()) };
}

/// Show another level, such as a music player's volume.
pub fn show(icon: &str, level: f64) {
    if let Some(osd) = SHOWN.with_borrow(Weak::upgrade) {
        osd.show(icon, level);
    }
}

struct Osd {
    window: gtk::Window,
    pill: gtk::Box,
    icon: gtk::Image,
    level: gtk::LevelBar,
    hide: RefCell<Option<glib::SourceId>>,
    /// Key presses not handled yet. One at a time, so held keys (Wayfire
    /// repeats them) each step from the level the last one set.
    pending: RefCell<VecDeque<Key>>,
    busy: Cell<bool>,
}

impl Osd {
    fn new(app: &gtk::Application) -> Rc<Self> {
        let icon = gtk::Image::new();
        icon.set_pixel_size(20);
        let level = gtk::LevelBar::for_interval(0.0, 1.0);
        level.set_hexpand(true);
        level.set_valign(gtk::Align::Center);
        // One continuous bar, without the low/high/full color changes.
        for name in ["low", "high", "full"] {
            level.remove_offset_value(Some(name));
        }

        let pill = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        pill.add_css_class("lux-surface");
        pill.add_css_class("lux-osd");
        pill.append(&icon);
        pill.append(&level);

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.init_layer_shell();
        window.set_namespace(Some("lux-osd"));
        window.add_css_class("lux-pane");
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Bottom, 96);
        window.set_child(Some(&pill));
        // No input region: clicks go to whatever is underneath.
        window.connect_realize(|window| {
            if let Some(surface) = window.surface() {
                surface.set_input_region(Some(&gtk::cairo::Region::create()));
            }
        });

        Rc::new(Osd {
            window,
            pill,
            icon,
            level,
            hide: RefCell::default(),
            pending: RefCell::default(),
            busy: Cell::new(false),
        })
    }

    fn press(self: &Rc<Self>, key: Key) {
        self.pending.borrow_mut().push_back(key);
        if self.busy.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            loop {
                let key = this.pending.borrow_mut().pop_front();
                let Some(key) = key else { break };
                if let Some((icon, level)) = apply(key).await {
                    this.show(icon, level);
                }
            }
            this.busy.set(false);
        });
    }

    /// Show `icon` and `level` (0 to 1), and hide again after a moment.
    fn show(self: &Rc<Self>, icon: &str, level: f64) {
        self.icon.set_icon_name(Some(icon));
        self.level.set_value(level.clamp(0.0, 1.0));
        self.pill.remove_css_class("fading");
        self.window.present();

        if let Some(source) = self.hide.take() {
            source.remove();
        }
        let this = Rc::clone(self);
        let source = glib::timeout_add_local_once(SHOW_FOR, move || {
            this.pill.add_css_class("fading");
            let then = Rc::clone(&this);
            let source = glib::timeout_add_local_once(FADE_FOR, move || {
                then.hide.take();
                then.window.set_visible(false);
            });
            this.hide.replace(Some(source));
        });
        self.hide.replace(Some(source));
    }
}

/// Change the level for a key, then read the new one: the icon and level to
/// show, or None when there's nothing to change (no audio or backlight).
async fn apply(key: Key) -> Option<(&'static str, f64)> {
    match key {
        Key::VolumeUp | Key::VolumeDown | Key::Mute => {
            match key {
                Key::VolumeUp => audio::step(audio::STEP),
                Key::VolumeDown => audio::step(-audio::STEP),
                _ => audio::toggle_mute(),
            }
            let (volume, muted) = audio::get()?;
            Some((audio::icon(volume, muted), if muted { 0.0 } else { volume }))
        }
        Key::BrightnessUp | Key::BrightnessDown => {
            let backlight = Backlight::find()?;
            let delta = if key == Key::BrightnessUp {
                backlight::STEP
            } else {
                -backlight::STEP
            };
            if let Err(err) = backlight.step(delta).await {
                eprintln!("lux-shell: brightness: {err}");
            }
            Some(("display-brightness-symbolic", backlight.fraction()?))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Key;

    #[test]
    fn parses_key_words() {
        assert_eq!(Key::parse("volume up"), Some(Key::VolumeUp));
        assert_eq!(Key::parse("volume  down "), Some(Key::VolumeDown));
        assert_eq!(Key::parse("volume mute"), Some(Key::Mute));
        assert_eq!(Key::parse("brightness up"), Some(Key::BrightnessUp));
        assert_eq!(Key::parse("brightness down"), Some(Key::BrightnessDown));
        assert_eq!(Key::parse("brightness mute"), None);
        assert_eq!(Key::parse(""), None);
    }
}
