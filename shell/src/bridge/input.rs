//! Mouse, touchpad and keyboard settings: GNOME's, which the settings app
//! writes, passed on to Wayfire's `[input]` options at the start and on each
//! change. Wayfire locks options set this way, so they outlast a reload of
//! its config file.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::layouts;
use lux_shell::wayfire;

const MOUSE: &str = "org.gnome.desktop.peripherals.mouse";
const TOUCHPAD: &str = "org.gnome.desktop.peripherals.touchpad";
const KEYBOARD: &str = "org.gnome.desktop.peripherals.keyboard";

/// Changes that come together (dragging a slider) go to Wayfire together.
const WAIT: Duration = Duration::from_millis(50);
/// Wayfire may be too busy to answer while the session starts.
const RETRY: Duration = Duration::from_secs(1);
const RETRIES: u32 = 10;

type Options = BTreeMap<&'static str, String>;

struct Input {
    mouse: gio::Settings,
    touchpad: gio::Settings,
    keyboard: gio::Settings,
    layouts: gio::Settings,
    /// What Wayfire has, to send only what changed.
    applied: RefCell<Options>,
    scheduled: Cell<bool>,
    retries: Cell<u32>,
}

/// Runs until the process ends.
pub async fn run() {
    let input = Rc::new(Input {
        mouse: gio::Settings::new(MOUSE),
        touchpad: gio::Settings::new(TOUCHPAD),
        keyboard: gio::Settings::new(KEYBOARD),
        layouts: gio::Settings::new(layouts::SCHEMA),
        applied: RefCell::default(),
        scheduled: Cell::new(false),
        retries: Cell::new(0),
    });
    if layouts::all(&input.layouts).is_empty() {
        use_system_layouts(&input.layouts).await;
    }
    input.apply();
    for settings in [
        &input.mouse,
        &input.touchpad,
        &input.keyboard,
        &input.layouts,
    ] {
        let input = Rc::clone(&input);
        settings.connect_changed(None, move |_, _| input.schedule(WAIT));
    }
    std::future::pending::<()>().await;
}

impl Input {
    fn schedule(self: &Rc<Self>, wait: Duration) {
        if !self.scheduled.replace(true) {
            let input = Rc::clone(self);
            glib::timeout_add_local_once(wait, move || {
                input.scheduled.set(false);
                input.apply();
            });
        }
    }

    fn apply(self: &Rc<Self>) {
        let options = self.options();
        let result = {
            let applied = self.applied.borrow();
            let changed: Vec<_> = options
                .iter()
                .filter(|(name, value)| applied.get(*name) != Some(value))
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            if changed.is_empty() {
                return;
            }
            wayfire::set_options(&changed)
        };
        match result {
            Ok(()) => {
                self.applied.replace(options);
                self.retries.set(0);
            }
            Err(err) => {
                eprintln!("lux-bridge: input settings: {err}");
                // Not when Wayfire answered and refused a value.
                if err.kind() != io::ErrorKind::Other && self.retries.get() < RETRIES {
                    self.retries.set(self.retries.get() + 1);
                    self.schedule(RETRY);
                }
            }
        }
    }

    fn options(&self) -> Options {
        let (mouse, touchpad, keyboard) = (&self.mouse, &self.touchpad, &self.keyboard);
        let sources = layouts::all(&self.layouts);
        let (layout, variant) = layouts::xkb(sources.get(layouts::active(&self.layouts)));
        let xkb_options = self.layouts.strv("xkb-options");
        let flag = |settings: &gio::Settings, key: &str| settings.boolean(key).to_string();
        let number = |settings: &gio::Settings, key: &str| settings.double(key).to_string();
        BTreeMap::from([
            // Both kinds of device: Wayfire has one option for them.
            ("input/left_handed_mode", flag(mouse, "left-handed")),
            (
                "input/middle_emulation",
                flag(mouse, "middle-click-emulation"),
            ),
            // Mice, and the pointing stick, which Wayfire counts as one.
            ("input/mouse_cursor_speed", number(mouse, "speed")),
            (
                "input/mouse_accel_profile",
                mouse.string("accel-profile").into(),
            ),
            ("input/mouse_natural_scroll", flag(mouse, "natural-scroll")),
            ("input/touchpad_cursor_speed", number(touchpad, "speed")),
            (
                "input/touchpad_accel_profile",
                touchpad.string("accel-profile").into(),
            ),
            ("input/natural_scroll", flag(touchpad, "natural-scroll")),
            ("input/tap_to_click", flag(touchpad, "tap-to-click")),
            ("input/tap_and_drag", flag(touchpad, "tap-and-drag")),
            ("input/drag_lock", flag(touchpad, "tap-and-drag-lock")),
            (
                "input/click_method",
                click_method(&touchpad.string("click-method")).into(),
            ),
            (
                "input/scroll_method",
                scroll_method(
                    touchpad.boolean("two-finger-scrolling-enabled"),
                    touchpad.boolean("edge-scrolling-enabled"),
                )
                .into(),
            ),
            (
                "input/disable_touchpad_while_typing",
                flag(touchpad, "disable-while-typing"),
            ),
            (
                "input/disable_touchpad_while_mouse",
                (touchpad.string("send-events") == "disabled-on-external-mouse").to_string(),
            ),
            (
                "input/kb_repeat_delay",
                keyboard.uint("delay").min(10_000).to_string(),
            ),
            (
                "input/kb_repeat_rate",
                repeat_rate(keyboard.boolean("repeat"), keyboard.uint("repeat-interval"))
                    .to_string(),
            ),
            ("input/xkb_layout", layout),
            ("input/xkb_variant", variant),
            (
                "input/xkb_options",
                layouts::without_switching(xkb_options.iter().map(|option| option.as_str())),
            ),
        ])
    }
}

fn click_method(gnome: &str) -> &'static str {
    match gnome {
        "fingers" => "clickfinger",
        "areas" => "button-areas",
        "none" => "none",
        _ => "default",
    }
}

fn scroll_method(two_finger: bool, edge: bool) -> &'static str {
    match (two_finger, edge) {
        (true, _) => "two-finger",
        (false, true) => "edge",
        (false, false) => "none",
    }
}

/// Repeats a second, from the milliseconds between two. None is 0.
fn repeat_rate(repeat: bool, interval: u32) -> u32 {
    if repeat {
        (1000 / interval.max(1)).max(1)
    } else {
        0
    }
}

/// Without layouts of the user's own, take the system's (`localectl`), which
/// the installer set. Written to the settings, as GNOME does at a first login:
/// the settings app shows only what is there.
async fn use_system_layouts(settings: &gio::Settings) {
    let system = match layouts::system().await {
        Ok(system) => system,
        Err(err) => {
            // For this session only: Wayfire's default, US.
            eprintln!("lux-bridge: the system's keyboard layout: {err}");
            return;
        }
    };
    let (sources, options) = system;
    let mut result = settings.set_value("sources", &sources.to_variant());
    if settings.strv("xkb-options").is_empty() && !options.is_empty() {
        result = result.and(settings.set_strv("xkb-options", options));
    }
    if let Err(err) = result {
        eprintln!("lux-bridge: the system's keyboard layout: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_per_second() {
        assert_eq!(repeat_rate(true, 30), 33);
        assert_eq!(repeat_rate(true, 0), 1000);
        assert_eq!(repeat_rate(true, 5000), 1);
        assert_eq!(repeat_rate(false, 30), 0);
    }
}
