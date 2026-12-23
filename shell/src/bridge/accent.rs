//! The accent color chosen in Settings (GNOME's `accent-color`), for what
//! doesn't read that setting. Only the lock screen does (session/lux-lock).
//!
//! - libadwaita apps, Lux's own programs too, take it from the settings portal
//!   and nowhere else. `xdg-desktop-portal-gtk`, which has the other settings,
//!   doesn't have this one, so this is a portal backend for it alone
//!   (session/portals/lux.portal). An app that finds no accent color when it
//!   starts never looks again: D-Bus starts lux-bridge for the portal, or
//!   waits for it, so that even the panel at login gets an answer.
//! - Vicinae: its two Lux themes, replaced by the color's. It loads a theme
//!   again when the file changes.
//!
//! What each color changes is generated: `accents/` in theme/generate.py.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "accent-color";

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
    theme_vicinae(&settings);
    settings.connect_changed(Some(KEY), |settings, _| theme_vicinae(settings));
    if let Err(err) = serve(&settings).await {
        eprintln!("lux-bridge: {NAME}: {err}");
    }
    std::future::pending::<()>().await;
}

/// The chosen color's generated files.
fn folder(settings: &gio::Settings) -> PathBuf {
    let accents = glib::user_data_dir().join("lux/accents");
    accents.join(settings.string(KEY))
}

fn theme_vicinae(settings: &gio::Settings) {
    let from = folder(settings);
    let to = glib::user_data_dir().join("vicinae/themes");
    for theme in ["lux-light.toml", "lux-dark.toml"] {
        if let Err(err) = replace(&from.join(theme), &to.join(theme)) {
            eprintln!("lux-bridge: accent color: {theme}: {err}");
        }
    }
}

/// Copy a file over another in one step, unless they're the same.
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let text = std::fs::read(from)?;
    if std::fs::read(to).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Not ending in .toml, so that Vicinae doesn't take it for a theme.
    let new = to.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, to)
}

async fn serve(settings: &gio::Settings) -> Result<(), glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(INTERFACE).expect("interface in XML");
    let current = settings.clone();
    bus.register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, args, invocation| {
            let color = color(&current);
            if method == "ReadAll" {
                let (namespaces,): (Vec<String>,) = args.get().unwrap_or_default();
                let mut all = HashMap::new();
                if let Some(color) = color.filter(|_| wanted(&namespaces)) {
                    all.insert(NAMESPACE, HashMap::from([(KEY, color.to_variant())]));
                }
                invocation.return_value(Some(&(all,).to_variant()));
                return;
            }
            let (namespace, key): (String, String) = args.get().unwrap_or_default();
            match color.filter(|_| namespace == NAMESPACE && key == KEY) {
                Some(color) => {
                    let value = glib::Variant::from_variant(&color.to_variant());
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
    settings.connect_changed(Some(KEY), move |settings, _| {
        let Some(color) = color(settings) else { return };
        let value = glib::Variant::from_variant(&color.to_variant());
        let change =
            glib::Variant::tuple_from_iter([NAMESPACE.to_variant(), KEY.to_variant(), value]);
        if let Err(err) = bus.emit_signal(None, PATH, INTERFACE, "SettingChanged", Some(&change)) {
            eprintln!("lux-bridge: accent color: {err}");
        }
    });
    std::future::pending().await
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
