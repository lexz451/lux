//! Screen brightness: reads the first backlight in /sys/class/backlight, and
//! sets it through systemd-logind's `Session.SetBrightness`, which lets the
//! session's user change it without root. Used by the command center's
//! slider and the OSD.

use std::cell::RefCell;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus;

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";
const USER_IFACE: &str = "org.freedesktop.login1.User";
const SESSION_IFACE: &str = "org.freedesktop.login1.Session";

/// How much a brightness key changes the brightness, as a fraction of the
/// full range.
pub const STEP: f64 = 0.05;

/// The screen's backlight, or None without one (e.g. a desktop monitor).
pub struct Backlight {
    path: PathBuf,
}

impl Backlight {
    pub fn find() -> Option<Self> {
        let mut devices: Vec<PathBuf> = std::fs::read_dir("/sys/class/backlight")
            .ok()?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .collect();
        devices.sort();
        devices.into_iter().next().map(|path| Backlight { path })
    }

    /// Current and maximum level.
    pub fn read(&self) -> Option<(u32, u32)> {
        read(&self.path)
    }

    /// The current level as a fraction from 0 to 1.
    pub fn fraction(&self) -> Option<f64> {
        let (value, max) = self.read()?;
        Some(f64::from(value) / f64::from(max))
    }

    /// Set the level for a fraction from 0 to 1 (never fully off).
    pub async fn set_fraction(&self, fraction: f64) -> Result<(), glib::Error> {
        let (_, max) = self
            .read()
            .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "can't read backlight"))?;
        self.set(level(fraction, max)).await
    }

    /// Raise or lower the brightness by `delta` of the full range.
    pub async fn step(&self, delta: f64) -> Result<(), glib::Error> {
        let (value, max) = self
            .read()
            .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "can't read backlight"))?;
        self.set(next_level(value, max, delta)).await
    }

    async fn set(&self, value: u32) -> Result<(), glib::Error> {
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let args = ("backlight", name.as_str(), value).to_variant();
        // Finding the session takes several calls, so it's kept.
        if let Some(session) = SESSION.with_borrow(Clone::clone)
            && dbus::call(&session, "SetBrightness", Some(args.clone()))
                .await
                .is_ok()
        {
            return Ok(());
        }
        // The first time, or that session has ended.
        let session = dbus::system_proxy(LOGIND, &session_path().await?, SESSION_IFACE).await?;
        dbus::call(&session, "SetBrightness", Some(args)).await?;
        SESSION.set(Some(session));
        Ok(())
    }
}

thread_local! {
    static SESSION: RefCell<Option<gio::DBusProxy>> = const { RefCell::new(None) };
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

/// The backlight level for a fraction. Never 0, which turns some panels off
/// entirely.
fn level(fraction: f64, max: u32) -> u32 {
    let value = (fraction.clamp(0.0, 1.0) * f64::from(max)).round() as u32;
    value.clamp(1, max.max(1))
}

/// The level after a key press: `delta` of the range, rounded to whole steps.
/// Moves at least one level, so backlights with few levels (where a 5% step
/// rounds back to the same one) still change.
fn next_level(value: u32, max: u32, delta: f64) -> u32 {
    let fraction = f64::from(value) / f64::from(max.max(1));
    let steps = ((fraction + delta) / STEP).round();
    let target = level((steps * STEP).clamp(0.0, 1.0), max);
    if target != value {
        target
    } else if delta > 0.0 {
        (value + 1).min(max)
    } else {
        value.saturating_sub(1).max(1)
    }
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
    use super::{level, next_level};

    #[test]
    fn level_scales_and_never_reaches_zero() {
        assert_eq!(level(0.5, 500), 250);
        assert_eq!(level(1.0, 509), 509);
        assert_eq!(level(0.0, 509), 1);
        assert_eq!(level(2.0, 100), 100);
    }

    #[test]
    fn steps_stay_in_range() {
        assert_eq!(next_level(250, 500, 0.05), 275);
        assert_eq!(next_level(505, 509, 0.05), 509);
        assert_eq!(next_level(509, 509, 0.05), 509);
        assert_eq!(next_level(5, 509, -0.05), 1);
        assert_eq!(next_level(1, 509, -0.05), 1);
    }

    #[test]
    fn steps_move_on_coarse_backlights() {
        assert_eq!(next_level(4, 7, 0.05), 5);
        assert_eq!(next_level(4, 7, -0.05), 3);
    }
}
