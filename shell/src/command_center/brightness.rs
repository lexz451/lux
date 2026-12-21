//! Screen brightness slider: reads the first backlight in
//! /sys/class/backlight, and sets it through systemd-logind's
//! `Session.SetBrightness`, which lets the session's user change it without
//! root. Hidden when there's no backlight (e.g. a desktop monitor).

use std::cell::Cell;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::{Latest, Refresh, slider_row};
use crate::dbus;

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";
const USER_IFACE: &str = "org.freedesktop.login1.User";
const SESSION_IFACE: &str = "org.freedesktop.login1.Session";

pub fn row() -> (gtk::Box, Refresh) {
    let (row, _, scale) = slider_row("display-brightness-symbolic", "Brightness");
    let Some(device) = backlight() else {
        row.set_visible(false);
        return (row, Rc::new(|| {}));
    };
    let name = device
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let updating = Rc::new(Cell::new(false));

    let set_brightness = Latest::new(move |value: u32| {
        let name = name.clone();
        async move {
            if let Err(err) = set(&name, value).await {
                eprintln!("lux-shell: brightness: {err}");
            }
        }
    });

    let max = Rc::new(Cell::new(1u32));
    let refresh: Refresh = Rc::new(glib::clone!(
        #[weak]
        scale,
        #[strong]
        updating,
        #[strong]
        max,
        move || {
            if let Some((value, max_value)) = read(&device) {
                max.set(max_value);
                updating.set(true);
                scale.set_value(f64::from(value) / f64::from(max_value));
                updating.set(false);
            }
        }
    ));

    scale.connect_value_changed(move |scale| {
        if !updating.get() {
            set_brightness.set(level(scale.value(), max.get()));
        }
    });

    (row, refresh)
}

fn backlight() -> Option<PathBuf> {
    let mut devices: Vec<PathBuf> = std::fs::read_dir("/sys/class/backlight")
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .collect();
    devices.sort();
    devices.into_iter().next()
}

fn read(device: &Path) -> Option<(u32, u32)> {
    let number = |file: &str| -> Option<u32> {
        std::fs::read_to_string(device.join(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    let max = number("max_brightness")?;
    (max > 0).then_some((number("brightness")?, max))
}

/// The backlight level for a slider position. Never 0, which turns some
/// panels off entirely.
fn level(fraction: f64, max: u32) -> u32 {
    let value = (fraction.clamp(0.0, 1.0) * f64::from(max)).round() as u32;
    value.clamp(1, max.max(1))
}

async fn set(name: &str, value: u32) -> Result<(), glib::Error> {
    let session = dbus::system_proxy(LOGIND, &session_path().await?, SESSION_IFACE).await?;
    let args = ("backlight", name, value).to_variant();
    dbus::call(&session, "SetBrightness", Some(args))
        .await
        .map(|_| ())
}

/// The user's graphical session. Not `session/auto`, which logind finds from
/// the caller's process; nested, the shell runs in a toolbox container,
/// outside any session.
async fn session_path() -> Result<String, glib::Error> {
    let uid = std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .map_err(|err| glib::Error::new(gio::IOErrorEnum::Failed, &err.to_string()))?;
    let manager = dbus::system_proxy(LOGIND, LOGIND_PATH, MANAGER_IFACE).await?;
    let reply = dbus::call(&manager, "GetUser", Some((uid,).to_variant())).await?;
    let user_path = reply.child_value(0).str().unwrap_or_default().to_owned();
    let user = dbus::system_proxy(LOGIND, &user_path, USER_IFACE).await?;
    // Display: (session id, session object path).
    user.cached_property("Display")
        .and_then(|display| display.child_value(1).str().map(str::to_owned))
        .filter(|path| path != "/")
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::NotFound, "no graphical session"))
}

#[cfg(test)]
mod tests {
    use super::level;

    #[test]
    fn level_scales_and_never_reaches_zero() {
        assert_eq!(level(0.5, 500), 250);
        assert_eq!(level(1.0, 509), 509);
        assert_eq!(level(0.0, 509), 1);
        assert_eq!(level(2.0, 100), 100);
    }
}
