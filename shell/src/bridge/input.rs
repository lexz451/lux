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
use lux_shell::layouts::{self, Source};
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
        let (layout, variant) = xkb(sources.get(layouts::active(&self.layouts)));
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
                without_switching(xkb_options.iter().map(|option| option.as_str())),
            ),
        ])
    }
}

/// Wayfire gets the active layout alone, not the whole list: it goes back to
/// the first one whenever any option changes, and each keyboard would have an
/// active one of its own. US follows it, as in GNOME: apps look there for
/// their Ctrl+C when the active layout has no Latin letters.
fn xkb(active: Option<&Source>) -> (String, String) {
    match active.map(layouts::parts) {
        None | Some(("us", "")) => ("us".into(), String::new()),
        Some((layout, variant)) => (format!("{layout},us"), format!("{variant},")),
    }
}

/// XKB's own keys to change the layout (`grp:`) would switch to that US one,
/// and the panel wouldn't know.
fn without_switching<'a>(options: impl Iterator<Item = &'a str>) -> String {
    let kept: Vec<_> = options.filter(|name| !name.starts_with("grp:")).collect();
    kept.join(",")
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
    let system = match system_layouts().await {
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

async fn system_layouts() -> Result<(Vec<Source>, Vec<String>), glib::Error> {
    const NAME: &str = "org.freedesktop.locale1";
    let reply = gio::bus_get_future(gio::BusType::System)
        .await?
        .call_future(
            Some(NAME),
            "/org/freedesktop/locale1",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(NAME,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await?;
    let properties = glib::VariantDict::new(Some(&reply.child_value(0)));
    let get = |name: &str| {
        let value = properties.lookup::<String>(name);
        value.ok().flatten().unwrap_or_default()
    };
    let options = get("X11Options");
    Ok((
        system_sources(&get("X11Layout"), &get("X11Variant")),
        options
            .split(',')
            .filter(|option| !option.is_empty())
            .map(str::to_owned)
            .collect(),
    ))
}

/// "us,es" and ",nodeadkeys" as sources.
fn system_sources(layouts: &str, variants: &str) -> Vec<Source> {
    let mut variants = variants.split(',');
    let mut sources = Vec::new();
    for layout in layouts.split(',').map(str::trim) {
        let variant = variants.next().unwrap_or_default().trim();
        if layout.is_empty() {
            continue;
        }
        let name = match variant {
            "" => layout.to_owned(),
            variant => format!("{layout}+{variant}"),
        };
        sources.push(("xkb".to_owned(), name));
    }
    if sources.is_empty() {
        sources.push(("xkb".to_owned(), "us".to_owned()));
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str) -> Source {
        ("xkb".to_owned(), name.to_owned())
    }

    #[test]
    fn us_follows_the_active_layout() {
        let pair = |layout: &str, variant: &str| (layout.to_owned(), variant.to_owned());
        assert_eq!(xkb(None), pair("us", ""));
        assert_eq!(xkb(Some(&source("us"))), pair("us", ""));
        assert_eq!(xkb(Some(&source("us+dvorak"))), pair("us,us", "dvorak,"));
        assert_eq!(xkb(Some(&source("ru"))), pair("ru,us", ","));
    }

    #[test]
    fn leaves_out_xkb_keys_that_switch() {
        let options = ["compose:ralt", "grp:alt_shift_toggle", "lv3:menu_switch"];
        assert_eq!(
            without_switching(options.into_iter()),
            "compose:ralt,lv3:menu_switch"
        );
    }

    #[test]
    fn repeats_per_second() {
        assert_eq!(repeat_rate(true, 30), 33);
        assert_eq!(repeat_rate(true, 0), 1000);
        assert_eq!(repeat_rate(true, 5000), 1);
        assert_eq!(repeat_rate(false, 30), 0);
    }

    #[test]
    fn reads_the_systems_layouts() {
        assert_eq!(
            system_sources("us,es", ",nodeadkeys"),
            [source("us"), source("es+nodeadkeys")]
        );
        assert_eq!(system_sources("de", ""), [source("de")]);
        assert_eq!(system_sources("", ""), [source("us")]);
    }
}
