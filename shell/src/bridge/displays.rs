//! What the settings app's Displays page, which is GNOME's, asks Mutter for on
//! D-Bus: which screens there are, and to give them other settings. Under a
//! name of our own (settings/patches), so that no program takes Lux for GNOME.
//!
//! The `lux-displays` plugin knows the screens and applies everything
//! (compositor/plugins/lux-displays). A change is tried first: the plugin goes
//! back by itself unless the page says to keep it, and only then is it written
//! to `~/.config/lux/displays.ini`, the one place where it is kept.
//!
//! The file has serial numbers in it: only its user may read it, and they are
//! never printed.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::{ini, wayfire};
use serde_json::{Value, json};

use crate::night_light;

const NAME: &str = "io.github.lexz451.Lux.Displays";
const PATH: &str = "/io/github/lexz451/Lux/Displays";
const FILE: &str = "displays.ini";
/// To keep a change, as in GNOME. The page counts them down.
const SECONDS: u32 = 20;

const XML: &str = r#"
<node>
  <interface name="io.github.lexz451.Lux.Displays">
    <method name="GetCurrentState">
      <arg name="serial" type="u" direction="out"/>
      <arg name="monitors" type="a((ssss)a(siiddada{sv})a{sv})" direction="out"/>
      <arg name="logical_monitors" type="a(iiduba(ssss)a{sv})" direction="out"/>
      <arg name="properties" type="a{sv}" direction="out"/>
    </method>
    <method name="ApplyMonitorsConfig">
      <arg name="serial" type="u" direction="in"/>
      <arg name="method" type="u" direction="in"/>
      <arg name="logical_monitors" type="a(iiduba(ssa{sv}))" direction="in"/>
      <arg name="properties" type="a{sv}" direction="in"/>
    </method>
    <method name="Keep"/>
    <method name="Revert"/>
    <signal name="MonitorsChanged"/>
    <property name="ApplyMonitorsConfigAllowed" type="b" access="read"/>
    <property name="NightLightSupported" type="b" access="read"/>
    <property name="SecondsToKeep" type="u" access="read"/>
  </interface>
</node>
"#;

/// A screen, as `lux-displays/list` has it.
#[derive(Clone)]
struct Screen {
    /// Its connector.
    name: String,
    make: String,
    model: String,
    serial: String,
    /// Where its settings go in the file.
    section: String,
    internal: bool,
    width_mm: i32,
    height_mm: i32,
    on: bool,
    /// The connector of the one whose picture it shows. Empty for its own.
    mirror: String,
    /// Of the picture it shows.
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    /// In mHz.
    refresh: i32,
    scale: f64,
    transform: u32,
    modes: Vec<Mode>,
}

#[derive(Clone)]
struct Mode {
    width: i32,
    height: i32,
    refresh: i32,
    preferred: bool,
    /// The one Lux would choose.
    scale: f64,
    scales: Vec<f64>,
}

impl Mode {
    fn read(mode: &Value) -> Option<Self> {
        let scales = mode["scales"].as_array()?;
        Some(Self {
            width: int(&mode["width"])?,
            height: int(&mode["height"])?,
            refresh: int(&mode["refresh"])?,
            preferred: mode["preferred"].as_bool()?,
            scale: mode["scale"].as_f64()?,
            scales: scales.iter().filter_map(Value::as_f64).collect(),
        })
    }

    fn id(&self) -> String {
        mode_id(self.width, self.height, self.refresh)
    }
}

fn int(value: &Value) -> Option<i32> {
    value.as_i64()?.try_into().ok()
}

impl Screen {
    fn read(screen: &Value) -> Option<Self> {
        let text = |key: &str| Some(screen[key].as_str()?.to_owned());
        Some(Self {
            name: text("name")?,
            make: text("make")?,
            model: text("model")?,
            serial: text("serial")?,
            section: text("section")?,
            internal: screen["internal"].as_bool()?,
            width_mm: int(&screen["width_mm"])?,
            height_mm: int(&screen["height_mm"])?,
            on: screen["on"].as_bool()?,
            mirror: text("mirror")?,
            x: int(&screen["x"])?,
            y: int(&screen["y"])?,
            width: int(&screen["width"])?,
            height: int(&screen["height"])?,
            refresh: int(&screen["refresh"])?,
            scale: screen["scale"].as_f64()?,
            transform: int(&screen["transform"])?.try_into().ok()?,
            modes: screen["modes"]
                .as_array()?
                .iter()
                .filter_map(Mode::read)
                .collect(),
        })
    }
}

/// Also what the file has, in Hz there.
fn mode_id(width: i32, height: i32, refresh: i32) -> String {
    match refresh {
        ..=0 => format!("{width}x{height}"),
        _ => format!("{width}x{height}@{}", f64::from(refresh) / 1000.0),
    }
}

/// Mutter's numbers for them are Wayland's.
const TRANSFORMS: [&str; 8] = [
    "normal",
    "90",
    "180",
    "270",
    "flipped",
    "90_flipped",
    "180_flipped",
    "270_flipped",
];

fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

type Spec = (String, String, String, String);
type Properties = HashMap<String, glib::Variant>;
/// Id, width, height, Hz, the scale for it, all it can have.
type ModeState = (String, i32, i32, f64, f64, Vec<f64>, Properties);
type MonitorState = (Spec, Vec<ModeState>, Properties);
type LogicalState = (i32, i32, f64, u32, bool, Vec<Spec>, Properties);
/// What to have: x, y, scale, transform, primary, and the monitors that show it
/// (connector, mode).
type Wanted = (i32, i32, f64, u32, bool, Vec<(String, String, Properties)>);

fn spec(screen: &Screen) -> Spec {
    (
        screen.name.clone(),
        screen.make.clone(),
        screen.model.clone(),
        screen.serial.clone(),
    )
}

fn monitor(screen: &Screen) -> MonitorState {
    let now = mode_id(screen.width, screen.height, screen.refresh);
    let mut modes: Vec<ModeState> = Vec::new();
    for mode in &screen.modes {
        let id = mode.id();
        // Some monitors have a mode twice.
        if modes.iter().any(|(other, ..)| *other == id) {
            continue;
        }
        let mut properties = Properties::new();
        if screen.on && id == now {
            properties.insert("is-current".into(), true.to_variant());
        }
        if mode.preferred {
            properties.insert("is-preferred".into(), true.to_variant());
        }
        let mut scales = mode.scales.clone();
        // One of the user's own, written in the file, joins the others.
        if !scales.iter().any(|scale| same_scale(*scale, screen.scale)) {
            scales.push(screen.scale);
            scales.sort_by(f64::total_cmp);
        }
        modes.push((
            id,
            mode.width,
            mode.height,
            f64::from(mode.refresh) / 1000.0,
            mode.scale,
            scales,
            properties,
        ));
    }
    let name = match format!("{} {}", screen.make, screen.model).trim() {
        "" => screen.name.clone(),
        _ if screen.internal => "Built-in Screen".into(),
        name => name.to_owned(),
    };
    let properties = Properties::from([
        ("display-name".into(), name.to_variant()),
        ("is-builtin".into(), screen.internal.to_variant()),
        ("width-mm".into(), screen.width_mm.to_variant()),
        ("height-mm".into(), screen.height_mm.to_variant()),
    ]);
    (spec(screen), modes, properties)
}

/// Mutter's words for the screens.
fn state(serial: u32, screens: &[Screen]) -> glib::Variant {
    let monitors: Vec<MonitorState> = screens.iter().map(monitor).collect();
    let lit: Vec<LogicalState> = screens
        .iter()
        .filter(|screen| screen.on && screen.mirror.is_empty())
        .enumerate()
        .map(|(i, screen)| {
            (
                screen.x,
                screen.y,
                screen.scale,
                screen.transform,
                // The page wants one. On Lux none is.
                i == 0,
                std::iter::once(screen)
                    .chain(screens.iter().filter(|it| it.mirror == screen.name))
                    .map(spec)
                    .collect(),
                Properties::new(),
            )
        })
        .collect();
    let properties = Properties::from([
        // Positions and sizes are in logical pixels, after scaling.
        ("layout-mode".into(), 1u32.to_variant()),
        (
            "supports-mirroring".into(),
            can_mirror(screens).to_variant(),
        ),
    ]);
    (serial, monitors, lit, properties).to_variant()
}

/// The page gives all screens the same resolution: Wayfire stretches the picture
/// to the whole screen, whatever its shape.
fn can_mirror(screens: &[Screen]) -> bool {
    let has = |screen: &Screen, mode: &Mode| {
        let same = |it: &Mode| (it.width, it.height) == (mode.width, mode.height);
        screen.modes.iter().any(same)
    };
    let common = |mode| screens.iter().all(|screen| has(screen, mode));
    screens.len() > 1
        && (screens[0].modes.iter().any(common) || screens.iter().any(|it| !it.mirror.is_empty()))
}

/// Of the screens that show one picture, the one it's made for. The same as
/// before, or the first in the page's order, which has a laptop's own first:
/// the page doesn't say.
fn source<'a>(screens: &'a [Screen], monitors: &[(String, String, Properties)]) -> &'a Screen {
    let mut group = screens
        .iter()
        .filter(|screen| monitors.iter().any(|(name, ..)| *name == screen.name));
    let first = group.clone().next().expect("known screens");
    let mirrored = |it: &&Screen| screens.iter().any(|other| other.mirror == it.name);
    group.find(mirrored).unwrap_or(first)
}

/// A screen's settings, in the file's words.
type Settings = Vec<(&'static str, String)>;

/// What the page asks for, for each screen: all of it, to try, and what has to
/// be written so that it holds. What the page didn't change and isn't in the
/// file stays automatic.
struct Change {
    screens: Vec<(Screen, Settings)>,
}

fn change(screens: &[Screen], wanted: &[Wanted]) -> Result<Change, String> {
    if wanted.is_empty() {
        return Err("no screen would be on".into());
    }
    if wanted.iter().any(|(.., monitors)| monitors.is_empty()) {
        return Err("a picture without a screen".into());
    }
    let names = || {
        let monitors = wanted.iter().flat_map(|(.., monitors)| monitors);
        monitors.map(|(name, ..)| name)
    };
    for name in names() {
        let twice = names().filter(|other| *other == name).count() != 1;
        if twice || !screens.iter().any(|s| s.name == *name) {
            return Err(format!("no screen {name}, or twice"));
        }
    }
    let screens = screens.iter().map(|screen| {
        let shown = wanted.iter().find_map(|wanted| {
            let mut monitors = wanted.5.iter();
            Some((wanted, monitors.find(|(name, ..)| *name == screen.name)?))
        });
        let Some(((x, y, scale, transform, _, monitors), (_, mode, _))) = shown else {
            return Ok((screen.clone(), vec![("off", "true".into())]));
        };
        let known = screen
            .modes
            .iter()
            .find(|known| known.id() == *mode)
            .ok_or_else(|| format!("{} has no mode {mode}", screen.name))?;
        let mut settings = vec![("off", "false".into()), ("mode", mode.clone())];
        let source = source(screens, monitors);
        if source.name != screen.name {
            // The rest is the other one's.
            settings.push(("mirror", source.section.clone()));
            return Ok((screen.clone(), settings));
        }
        // Wayfire would copy it turned. The page always mirrors upright.
        if *transform != 0 && monitors.len() > 1 {
            return Err(format!(
                "{} is turned, so no other screen can show its picture",
                screen.name
            ));
        }
        // The page's are rounded.
        let scales = known.scales.iter().chain([&screen.scale]);
        let scale = scales
            .copied()
            .find(|known| same_scale(*known, *scale))
            .ok_or_else(|| format!("{} can't have the scale {scale}", screen.name))?;
        let transform = TRANSFORMS
            .get(*transform as usize)
            .ok_or("not a rotation")?;
        settings.extend([
            ("mirror", "none".into()),
            ("scale", format!("{scale:.4}")),
            ("position", format!("{x},{y}")),
            ("transform", transform.to_string()),
        ]);
        Ok((screen.clone(), settings))
    });
    Ok(Change {
        screens: screens.collect::<Result<_, String>>()?,
    })
}

impl Change {
    /// How many pictures there are.
    fn places(&self) -> usize {
        let settings = self.screens.iter().flat_map(|(_, settings)| settings);
        settings.filter(|(key, _)| *key == "position").count()
    }

    /// For `lux-displays/try`.
    fn data(&self, test: bool) -> Value {
        let screens: serde_json::Map<String, Value> = self
            .screens
            .iter()
            .map(|(screen, settings)| {
                let settings: serde_json::Map<String, Value> = settings
                    .iter()
                    // One alone is where it is.
                    .filter(|(key, _)| *key != "position" || self.places() > 1)
                    .map(|(key, value)| (key.to_string(), json!(value)))
                    .collect();
                (screen.name.clone(), Value::Object(settings))
            })
            .collect();
        json!({"screens": screens, "seconds": SECONDS, "test": test})
    }

    fn write(&self, file: &glib::KeyFile) {
        for (screen, settings) in &self.screens {
            let has = |key| file.has_key(&screen.section, key).unwrap_or(false);
            // What it had by itself was for the picture it showed.
            let mirror = settings.iter().find(|(key, _)| *key == "mirror");
            let turns = mirror.is_some_and(|(_, of)| (of == "none") != screen.mirror.is_empty());
            let new_mode = settings.iter().any(|(key, value)| {
                *key == "mode" && *value != mode_id(screen.width, screen.height, screen.refresh)
            });
            for (key, value) in settings {
                let write = match *key {
                    "off" => screen.on != (value == "false") || has(key),
                    "mode" => new_mode || turns || has(key),
                    // Its own is what it has without the line.
                    "mirror" => value != "none" || turns || has(key),
                    // The automatic one can be another for another mode.
                    "scale" => {
                        let scale = value.parse().unwrap_or(screen.scale);
                        new_mode || !same_scale(scale, screen.scale) || has(key)
                    }
                    "transform" => *value != TRANSFORMS[screen.transform as usize % 8] || has(key),
                    // All of them, or none: they only make sense together.
                    _ => self.places() > 1,
                };
                if write {
                    file.set_value(&screen.section, key, value);
                }
            }
        }
    }

    fn save(&self) -> Result<(), String> {
        let path = ini::path(FILE);
        ini::edit(&path, |file| self.write(file))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|err| err.to_string())
    }
}

#[derive(Default)]
struct Displays {
    /// Goes up with every change, so that the page can't act on an old state.
    serial: Cell<u32>,
    /// Being tried.
    trial: RefCell<Option<Change>>,
    signal_waits: Cell<bool>,
}

/// Runs until the process ends.
pub async fn run() {
    if let Err(err) = serve().await {
        eprintln!("lux-bridge: {NAME}: {err}");
    }
    std::future::pending::<()>().await;
}

async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(NAME).expect("interface in XML");
    let displays = Rc::new(Displays::default());
    displays.serial.set(1);
    let calls = Rc::clone(&displays);
    bus.register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, args, invocation| {
            let displays = Rc::clone(&calls);
            let method = method.to_owned();
            glib::spawn_future_local(async move {
                match displays.answer(&method, &args).await {
                    Ok(answer) => invocation.return_value(answer.as_ref()),
                    Err(err) => {
                        invocation.return_dbus_error("org.freedesktop.DBus.Error.Failed", &err);
                    }
                }
            });
        })
        .property(|_, _, _, _, name| match name {
            "ApplyMonitorsConfigAllowed" => true.to_variant(),
            "SecondsToKeep" => SECONDS.to_variant(),
            _ => night_light::supported().to_variant(),
        })
        .build()?;
    gio::bus_own_name_on_connection(
        &bus,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, name| eprintln!("lux-bridge: another program owns {name}"),
    );
    wayfire::watch_screens(|| displays.changed(&bus)).await?;
    Ok(())
}

async fn ask(method: &'static str, data: Value) -> Result<Value, String> {
    let answer = gio::spawn_blocking(move || wayfire::displays(method, &data)).await;
    answer
        .map_err(|_| "the request failed".to_owned())?
        .map_err(|err| err.to_string())
}

async fn screens() -> Result<Vec<Screen>, String> {
    let list = ask("list", json!({})).await?;
    let list = list["screens"].as_array().ok_or("no list of screens")?;
    let mut screens: Vec<Screen> = list.iter().filter_map(Screen::read).collect();
    // Wayfire's order is another one each time.
    screens.sort_by(|a, b| {
        b.internal
            .cmp(&a.internal)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(screens)
}

impl Displays {
    async fn answer(
        &self,
        method: &str,
        args: &glib::Variant,
    ) -> Result<Option<glib::Variant>, String> {
        match method {
            "GetCurrentState" => Ok(Some(state(self.serial.get(), &screens().await?))),
            "ApplyMonitorsConfig" => {
                let (serial, method, wanted, _) = args
                    .get::<(u32, u32, Vec<Wanted>, Properties)>()
                    .ok_or("wrong arguments")?;
                if serial != self.serial.get() {
                    return Err("the screens have changed since".into());
                }
                let change = change(&screens().await?, &wanted)?;
                // Mutter's methods: 0 only asks whether it's possible.
                ask("try", change.data(method == 0)).await?;
                if method != 0 {
                    self.trial.replace(Some(change));
                }
                Ok(None)
            }
            "Keep" => {
                let change = self.trial.take().ok_or("nothing to keep")?;
                ask("keep", json!({})).await?;
                let saved = change.save();
                // Without a file to write to, the old ones are back.
                ask("reload", json!({})).await?;
                saved.map(|()| None)
            }
            "Revert" => {
                self.trial.take();
                ask("reload", json!({})).await.map(|_| None)
            }
            _ => Err("no such method".into()),
        }
    }

    /// Several changes in a row are one for the page.
    fn changed(self: &Rc<Self>, bus: &gio::DBusConnection) {
        self.serial.set(self.serial.get().wrapping_add(1));
        if self.signal_waits.replace(true) {
            return;
        }
        let (this, bus) = (Rc::clone(self), bus.clone());
        glib::timeout_add_local_once(Duration::from_millis(100), move || {
            this.signal_waits.set(false);
            let sent = bus.emit_signal(None, PATH, NAME, "MonitorsChanged", None);
            if let Err(err) = sent {
                eprintln!("lux-bridge: {NAME}: {err}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str, on: bool) -> Screen {
        let mode = |width, height, refresh, preferred, scale| Mode {
            width,
            height,
            refresh,
            preferred,
            scale,
            scales: vec![1.0, 1.5, 5.0 / 3.0, 2.0],
        };
        Screen {
            name: name.into(),
            make: "Maker".into(),
            model: "M27".into(),
            serial: "123".into(),
            section: format!("Maker M27 {name}"),
            internal: false,
            width_mm: 597,
            height_mm: 336,
            on,
            mirror: String::new(),
            x: 0,
            y: 0,
            width: 3840,
            height: 2160,
            refresh: 59_997,
            scale: 1.6666666269302368,
            transform: 0,
            modes: vec![
                mode(3840, 2160, 59_997, true, 5.0 / 3.0),
                mode(3840, 2160, 59_997, false, 5.0 / 3.0),
                mode(1920, 1080, 60_000, false, 1.0),
            ],
        }
    }

    fn want(name: &str, x: i32, mode: &str, scale: f64) -> Wanted {
        let monitor = (name.to_owned(), mode.to_owned(), Properties::new());
        (x, 0, scale, 0, x == 0, vec![monitor])
    }

    const FULL: &str = "3840x2160@59.997";

    fn written(change: &Change, before: &str) -> String {
        let file = glib::KeyFile::new();
        file.load_from_data(before, glib::KeyFileFlags::KEEP_COMMENTS)
            .unwrap();
        change.write(&file);
        file.to_data().trim().to_owned()
    }

    #[test]
    fn speaks_as_mutter() {
        let state = state(7, &[screen("DP-1", true), screen("DP-2", false)]);
        assert_eq!(
            state.type_().as_str(),
            "(ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv})"
        );
        let monitors = state.child_value(1);
        assert_eq!(monitors.n_children(), 2);
        // The mode it has twice is there once.
        assert_eq!(monitors.child_value(0).child_value(1).n_children(), 2);
        assert_eq!(state.child_value(2).n_children(), 1);
    }

    #[test]
    fn only_what_changed_is_written() {
        let one = [screen("DP-1", true)];
        let same = change(&one, &[want("DP-1", 0, FULL, 1.67)]).unwrap();
        assert_eq!(written(&same, ""), "");
        let scaled = change(&one, &[want("DP-1", 0, FULL, 1.5)]).unwrap();
        assert_eq!(written(&scaled, ""), "[Maker M27 DP-1]\nscale=1.5000");
        // Back to what was automatic, over the line from before.
        let before = "# Mine\n[Maker M27 DP-1]\nscale=1.5\n[Other]\nscale=2";
        let after = written(&same, before);
        assert!(after.starts_with("# Mine\n[Maker M27 DP-1]\nscale=1.6667\n"));
        assert!(after.ends_with("[Other]\nscale=2"));
        let smaller = change(&one, &[want("DP-1", 0, "1920x1080@60", 1.0)]).unwrap();
        assert_eq!(
            written(&smaller, ""),
            "[Maker M27 DP-1]\nmode=1920x1080@60\nscale=1.0000"
        );
    }

    #[test]
    fn places_and_off() {
        let two = [screen("DP-1", true), screen("DP-2", true)];
        let wanted = [want("DP-2", 0, FULL, 1.67), want("DP-1", 2304, FULL, 1.67)];
        let swapped = change(&two, &wanted).unwrap();
        assert_eq!(
            written(&swapped, ""),
            "[Maker M27 DP-1]\nposition=2304,0\n\n[Maker M27 DP-2]\nposition=0,0"
        );
        let off = change(&two, &wanted[..1]).unwrap();
        assert_eq!(written(&off, ""), "[Maker M27 DP-1]\noff=true");
        let data = off.data(true);
        assert_eq!(data["screens"]["DP-1"], json!({"off": "true"}));
        assert_eq!(data["screens"]["DP-2"]["off"], "false");
        assert_eq!(data["screens"]["DP-2"]["position"], Value::Null);
        // And on again.
        let one_off = [screen("DP-1", false), screen("DP-2", true)];
        let on = change(&one_off, &wanted).unwrap();
        assert!(written(&on, "[Maker M27 DP-1]\noff=true").contains("off=false"));
    }

    /// One picture on several screens.
    fn same(monitors: &[(&str, &str)], scale: f64) -> Wanted {
        let mut wanted = want("", 0, "", scale);
        wanted.5 = monitors
            .iter()
            .map(|(name, mode)| (name.to_string(), mode.to_string(), Properties::new()))
            .collect();
        wanted
    }

    #[test]
    fn mirrors() {
        const HD: &str = "1920x1080@60";
        let mut two = [screen("eDP-1", true), screen("DP-1", true)];
        // In the page's order, which means nothing.
        let both = [same(&[("DP-1", HD), ("eDP-1", HD)], 1.0)];
        let on = change(&two, &both).unwrap();
        let data = on.data(false);
        assert_eq!(
            data["screens"]["DP-1"],
            json!({"off": "false", "mode": HD, "mirror": "Maker M27 eDP-1"})
        );
        assert_eq!(data["screens"]["eDP-1"]["mirror"], "none");
        // One picture has no place beside another.
        assert_eq!(data["screens"]["eDP-1"]["position"], Value::Null);
        assert_eq!(
            written(&on, ""),
            "[Maker M27 eDP-1]\nmode=1920x1080@60\nscale=1.0000\n\n\
             [Maker M27 DP-1]\nmode=1920x1080@60\nmirror=Maker M27 eDP-1"
        );
        // Also the mode it has: Lux could choose another one for the picture.
        let full = change(&two, &[same(&[("eDP-1", FULL), ("DP-1", FULL)], 1.67)]).unwrap();
        assert_eq!(
            written(&full, ""),
            "[Maker M27 DP-1]\nmode=3840x2160@59.997\nmirror=Maker M27 eDP-1"
        );

        let mut turned = both.clone();
        turned[0].3 = 1;
        let refused = change(&two, &turned).err().unwrap();
        assert!(refused.starts_with("eDP-1 is turned"));

        // The other way around in the file: it stays so.
        two[0].mirror = "DP-1".into();
        let kept = change(&two, &both).unwrap();
        assert_eq!(kept.data(false)["screens"]["DP-1"]["mirror"], "none");
        // And back to a picture each.
        let apart = [want("eDP-1", 0, FULL, 1.67), want("DP-1", 2304, FULL, 1.67)];
        let apart = change(&two, &apart).unwrap();
        let after = written(&apart, "[Maker M27 eDP-1]\nmirror=Maker M27 DP-1");
        assert!(after.starts_with("[Maker M27 eDP-1]\nmirror=none\nmode=3840x2160@59.997\n"));
        assert!(after.contains("[Maker M27 DP-1]\nposition=2304,0"));
        assert_eq!(after.matches("mirror").count(), 1);
    }

    #[test]
    fn tells_who_shows_the_same() {
        let mut three = ["eDP-1", "DP-1", "DP-2"].map(|name| screen(name, true));
        three[1].mirror = "eDP-1".into();
        let state = state(1, &three);
        let logical = state.child_value(2);
        assert_eq!(logical.n_children(), 2);
        let monitors = |i| logical.child_value(i).child_value(5).get::<Vec<Spec>>();
        assert_eq!(monitors(0).unwrap(), [spec(&three[0]), spec(&three[1])]);
        assert_eq!(monitors(1).unwrap(), [spec(&three[2])]);
    }

    #[test]
    fn mirrors_only_with_a_resolution_in_common() {
        let mut two = [screen("eDP-1", true), screen("DP-1", true)];
        assert!(can_mirror(&two) && !can_mirror(&two[..1]));
        two[1].modes.retain(|mode| mode.width == 1920);
        assert!(can_mirror(&two));
        two[0].modes.retain(|mode| mode.width != 1920);
        assert!(!can_mirror(&two));
        // It's on already: the page has to show it.
        two[1].mirror = "eDP-1".into();
        assert!(can_mirror(&two));
    }

    #[test]
    fn turns() {
        let turned = |transform| {
            let mut wanted = want("DP-1", 0, FULL, 1.67);
            wanted.3 = transform;
            [wanted]
        };
        let mut one = [screen("DP-1", true)];
        for (transform, name) in [(1, "90"), (2, "180"), (3, "270")] {
            let sideways = change(&one, &turned(transform)).unwrap();
            assert_eq!(
                written(&sideways, ""),
                format!("[Maker M27 DP-1]\ntransform={name}")
            );
        }
        assert!(change(&one, &turned(8)).is_err());
        one[0].transform = 1;
        let upright = change(&one, &turned(0)).unwrap();
        assert_eq!(written(&upright, ""), "[Maker M27 DP-1]\ntransform=normal");
    }

    #[test]
    fn refuses_nonsense() {
        let two = [screen("DP-1", true), screen("DP-2", true)];
        for wanted in [
            vec![],
            vec![want("DP-3", 0, FULL, 1.0)],
            vec![want("DP-1", 0, "1x1", 1.0)],
            vec![want("DP-1", 0, FULL, 7.0)],
            vec![want("DP-1", 0, FULL, 1.0), want("DP-1", 9, FULL, 1.0)],
            vec![same(&[], 1.0)],
            vec![same(&[("DP-1", FULL), ("DP-1", FULL)], 1.0)],
            vec![same(&[("DP-1", FULL), ("DP-2", "1x1")], 1.0)],
        ] {
            assert!(change(&two, &wanted).is_err());
        }
    }
}
