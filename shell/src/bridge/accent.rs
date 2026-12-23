//! The accent color chosen in Settings (GNOME's `accent-color`), for what
//! doesn't read that setting. Only the lock screen does (session/lux-lock).
//! And the light or dark style, where the portal's answer isn't enough.
//!
//! - libadwaita apps, Lux's own programs too, take it from the settings portal
//!   and nowhere else. `xdg-desktop-portal-gtk`, which has the other settings,
//!   doesn't have this one, so this is a portal backend for it
//!   (session/portals/lux.portal). An app that finds no accent color when it
//!   starts never looks again: D-Bus starts lux-bridge for the portal, or
//!   waits for it, so that even the panel at login gets an answer.
//! - Vicinae: its two Lux themes, replaced by the color's. It loads a theme
//!   again when the file changes.
//! - GTK 3 programs, and Qt programs, which take GTK 3's colors: Lux's version
//!   of adw-gtk3, in a folder that only a Lux session looks in, before the
//!   system's (`XDG_DATA_DIRS` in session/lux-session). It has the same name,
//!   which Flatpak goes by for the theme of its own GTK 3 apps, and a theme of
//!   that name in the user's folder still comes first.
//! - The style: GNOME's setting is "default" for light, which the GTK backend
//!   passes on as "no preference", and Vicinae then goes dark. Lux's default is
//!   light, so this backend says "light". The portal asks it before GTK's.
//!
//! What each color changes is generated: `accents/` in theme/generate.py.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "accent-color";
const STYLE_KEY: &str = "color-scheme";
const THEME_KEY: &str = "gtk-theme";
/// Lux's GTK 3 theme stands on this one, and does nothing without it.
const ADW_GTK3: &str = "/usr/share/themes/adw-gtk3";
/// Another name for the same theme, for a moment: programs load a theme again
/// only when its name changes.
const RELOAD: &str = "lux-reload";
const RELOAD_TIME: Duration = Duration::from_millis(300);
/// The GTK backend also announces a changed style, and the portal passes both
/// on: ours has to be the last.
const AFTER_GTK: Duration = Duration::from_millis(200);

const NAME: &str = "org.freedesktop.impl.portal.desktop.lux";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.impl.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";

const XML: &str = r#"
<node>
  <interface name="org.freedesktop.impl.portal.Settings">
    <method name="ReadAll">
      <arg name="namespaces" type="as" direction="in"/>
      <arg name="value" type="a{sa{sv}}" direction="out"/>
    </method>
    <method name="Read">
      <arg name="namespace" type="s" direction="in"/>
      <arg name="key" type="s" direction="in"/>
      <arg name="value" type="v" direction="out"/>
    </method>
    <signal name="SettingChanged">
      <arg name="namespace" type="s"/>
      <arg name="key" type="s"/>
      <arg name="value" type="v"/>
    </signal>
    <property name="version" type="u" access="read"/>
  </interface>
</node>
"#;

type Color = (f64, f64, f64);

/// Runs until the process ends.
pub async fn run() {
    let settings = gio::Settings::new(SCHEMA);
    follow(&settings);
    settings.connect_changed(Some(KEY), |settings, _| follow(settings));
    if let Err(err) = serve(&settings).await {
        eprintln!("lux-bridge: {NAME}: {err}");
    }
    std::future::pending::<()>().await;
}

/// The chosen color's generated files: in the user's data folder
/// (session/install-dev.sh) or the system's (the image).
fn folder(settings: &gio::Settings) -> PathBuf {
    let name = Path::new("lux/accents").join(settings.string(KEY));
    let user = glib::user_data_dir().join(&name);
    let system = glib::system_data_dirs().into_iter();
    let mut system = system.map(|data| data.join(&name));
    if user.is_dir() {
        return user;
    }
    system.find(|folder| folder.is_dir()).unwrap_or(user)
}

fn follow(settings: &gio::Settings) {
    theme_vicinae(settings);
    match theme_gtk3(settings) {
        Ok(true) => reload_gtk3(settings),
        Ok(false) => {}
        Err(err) => eprintln!("lux-bridge: accent color: GTK 3 theme: {err}"),
    }
}

/// Put Lux's GTK 3 theme in place; whether that changed it.
fn theme_gtk3(settings: &gio::Settings) -> std::io::Result<bool> {
    if !Path::new(ADW_GTK3).exists() {
        return Ok(false);
    }
    let from = folder(settings);
    let themes = glib::user_data_dir().join("lux/gtk3/themes");
    let mut changed = false;
    for (dark, style) in [("", "light"), ("-dark", "dark")] {
        let name = format!("adw-gtk3{dark}");
        let theme = themes.join(&name).join("gtk-3.0");
        // gtk-dark.css is for programs that ask for the dark style themselves.
        for (file, style) in [("gtk.css", style), ("gtk-dark.css", "dark")] {
            let text = std::fs::read(from.join(format!("gtk3-{style}.css")))?;
            changed |= replace(&theme.join(file), &text)?;
        }
        let link = themes.join(format!("{RELOAD}{dark}"));
        if !link.exists() {
            std::os::unix::fs::symlink(name, link)?;
        }
    }
    Ok(changed)
}

/// Have running programs load the theme again.
fn reload_gtk3(settings: &gio::Settings) {
    let theme = settings.string(THEME_KEY);
    let Some(dark) = theme.strip_prefix("adw-gtk3") else {
        return; // The user's own choice.
    };
    let reload = format!("{RELOAD}{dark}");
    set_theme(settings, &reload);
    let settings = settings.clone();
    glib::timeout_add_local_once(RELOAD_TIME, move || {
        // Unless the style changed in between, and the theme with it.
        if settings.string(THEME_KEY) == reload {
            set_theme(&settings, &theme);
        }
    });
}

fn set_theme(settings: &gio::Settings, theme: &str) {
    if let Err(err) = settings.set_string(THEME_KEY, theme) {
        eprintln!("lux-bridge: accent color: {THEME_KEY}: {err}");
    }
}

fn theme_vicinae(settings: &gio::Settings) {
    let from = folder(settings);
    let to = glib::user_data_dir().join("vicinae/themes");
    for theme in ["lux-light.toml", "lux-dark.toml"] {
        let text = std::fs::read(from.join(theme));
        if let Err(err) = text.and_then(|text| replace(&to.join(theme), &text)) {
            eprintln!("lux-bridge: accent color: {theme}: {err}");
        }
    }
}

/// Write a file in one step, unless it says the same already; whether it did.
pub fn replace(to: &Path, text: &[u8]) -> std::io::Result<bool> {
    if std::fs::read(to).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Not ending in .toml, so that Vicinae doesn't take it for a theme.
    let new = to.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, to)?;
    Ok(true)
}

async fn serve(settings: &gio::Settings) -> Result<(), glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(INTERFACE).expect("interface in XML");
    let current = settings.clone();
    bus.register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, args, invocation| {
            if method == "ReadAll" {
                let (namespaces,): (Vec<String>,) = args.get().unwrap_or_default();
                let mut all = HashMap::new();
                if wanted(&namespaces) {
                    let ours = [KEY, STYLE_KEY].into_iter();
                    let ours = ours.filter_map(|key| Some((key, value(&current, key)?)));
                    all.insert(NAMESPACE, ours.collect::<HashMap<_, _>>());
                }
                invocation.return_value(Some(&(all,).to_variant()));
                return;
            }
            let (namespace, key): (String, String) = args.get().unwrap_or_default();
            match value(&current, &key).filter(|_| namespace == NAMESPACE) {
                Some(value) => {
                    let value = glib::Variant::from_variant(&value);
                    invocation.return_value(Some(&glib::Variant::tuple_from_iter([value])));
                }
                None => invocation.return_dbus_error(
                    "org.freedesktop.portal.Error.NotFound",
                    "Requested setting not found",
                ),
            }
        })
        .property(|_, _, _, _, _| 1u32.to_variant())
        .build()?;
    gio::bus_own_name_on_connection(
        &bus,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, name| eprintln!("lux-bridge: another program owns {name}"),
    );
    let style_bus = bus.clone();
    settings.connect_changed(Some(KEY), move |settings, _| announce(&bus, settings, KEY));
    settings.connect_changed(Some(STYLE_KEY), move |settings, _| {
        let (bus, settings) = (style_bus.clone(), settings.clone());
        glib::timeout_add_local_once(AFTER_GTK, move || announce(&bus, &settings, STYLE_KEY));
    });
    std::future::pending().await
}

fn announce(bus: &gio::DBusConnection, settings: &gio::Settings, key: &str) {
    let Some(value) = value(settings, key) else {
        return;
    };
    let value = glib::Variant::from_variant(&value);
    let change = glib::Variant::tuple_from_iter([NAMESPACE.to_variant(), key.to_variant(), value]);
    if let Err(err) = bus.emit_signal(None, PATH, INTERFACE, "SettingChanged", Some(&change)) {
        eprintln!("lux-bridge: {key}: {err}");
    }
}

/// What the portal says for one of our keys.
fn value(settings: &gio::Settings, key: &str) -> Option<glib::Variant> {
    match key {
        KEY => color(settings).map(|color| color.to_variant()),
        STYLE_KEY => Some(style(&settings.string(STYLE_KEY)).to_variant()),
        _ => None,
    }
}

/// The portal's number for a style: 1 is dark, 2 is light.
fn style(scheme: &str) -> u32 {
    if scheme == "prefer-dark" { 1 } else { 2 }
}

/// None when the generated files aren't installed.
fn color(settings: &gio::Settings) -> Option<Color> {
    parse(&std::fs::read_to_string(folder(settings).join("color")).ok()?)
}

/// `#rrggbb`, as the portal has it: from 0 to 1.
fn parse(text: &str) -> Option<Color> {
    let digits = text.trim().strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let part = |shift: u32| f64::from(number >> shift & 0xff) / 255.0;
    (digits.len() == 6).then(|| (part(16), part(8), part(0)))
}

/// Whether a list of namespaces, as `ReadAll` takes it, has ours: empty and ""
/// are all of them, and one may end in `.*`.
fn wanted(namespaces: &[String]) -> bool {
    namespaces.is_empty()
        || namespaces.iter().any(|name| match name.strip_suffix('*') {
            Some(start) => NAMESPACE.starts_with(start),
            None => name.is_empty() || name == NAMESPACE,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_color() {
        assert_eq!(parse("#ff0033\n"), Some((1.0, 0.0, 0.2)));
        assert_eq!(parse("ff0033"), None);
        assert_eq!(parse("#ff003"), None);
        assert_eq!(parse("#blue"), None);
    }

    #[test]
    fn default_style_is_light() {
        assert_eq!(style("default"), 2);
        assert_eq!(style("prefer-light"), 2);
        assert_eq!(style("prefer-dark"), 1);
    }

    #[test]
    fn matches_namespaces() {
        let wanted = |names: &[&str]| {
            super::wanted(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
        };
        assert!(wanted(&[]));
        assert!(wanted(&[""]));
        assert!(wanted(&["org.gnome.*", "org.freedesktop.appearance"]));
        assert!(wanted(&["org.freedesktop.*"]));
        assert!(!wanted(&["org.gnome.desktop.interface"]));
    }
}
