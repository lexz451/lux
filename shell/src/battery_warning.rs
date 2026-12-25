//! Warns when the battery runs low, and again when it's almost empty: once
//! each until it charges. UPower decides when, at 20 and 5 percent unless
//! `/etc/UPower/UPower.conf` says otherwise. At 2 percent it turns the computer
//! off by itself, hibernated where that works, with or without us.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus::prop;

/// UPower's `WarningLevel`. Above critical is "action": about to act.
const LEVEL_LOW: u32 = 3;
const LEVEL_CRITICAL: u32 = 4;
/// UPower's `State`: charging, fully charged, and plugged in but waiting to
/// charge.
const PLUGGED_IN: [u32; 3] = [1, 4, 5];

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";

#[derive(Default)]
pub struct Warning {
    /// The highest level warned about since the battery last charged; 0: none.
    level: Cell<u32>,
    /// The notification's, to replace or remove it; 0: none.
    id: Cell<u32>,
}

#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Warn(u32),
    Remove,
}

impl Warning {
    /// Look at the battery again. `device` is UPower's display device.
    pub fn update(self: &Rc<Self>, device: &gio::DBusProxy) {
        let step = step(
            self.level.get(),
            prop(device, "IsPresent"),
            prop(device, "State").unwrap_or(0),
            prop(device, "WarningLevel").unwrap_or(0),
        );
        match step {
            Step::Nothing => {}
            Step::Warn(level) => {
                let body = body(
                    level,
                    prop(device, "Percentage").unwrap_or(0.0),
                    prop(device, "TimeToEmpty").unwrap_or(0),
                );
                let before = self.level.replace(level);
                glib::spawn_future_local(Rc::clone(self).show(level, before, body));
            }
            Step::Remove => {
                self.level.set(0);
                glib::spawn_future_local(Rc::clone(self).remove());
            }
        }
    }

    async fn show(self: Rc<Self>, level: u32, before: u32, body: String) {
        let critical = level == LEVEL_CRITICAL;
        let title = if critical {
            "Battery almost empty"
        } else {
            "Battery low"
        };
        let urgency: u8 = if critical { 2 } else { 1 };
        let hints = HashMap::from([("urgency", urgency.to_variant())]);
        let args = (
            "Battery",
            self.id.get(),
            "battery-caution-symbolic",
            title,
            body,
            Vec::<String>::new(),
            hints,
            -1i32,
        );
        match call("Notify", &args.to_variant()).await {
            Ok(reply) => {
                self.id.set(reply.child_value(0).get().unwrap_or(0));
                // Plugged in while it was on its way.
                if self.level.get() == 0 {
                    self.remove().await;
                }
            }
            Err(err) => {
                eprintln!("lux-shell: battery warning: {err}");
                // At login the notifications may not be up yet: try again
                // with UPower's next reading.
                if self.level.get() == level {
                    self.level.set(before);
                }
            }
        }
    }

    async fn remove(self: Rc<Self>) {
        let id = self.id.replace(0);
        if id != 0 {
            // An error means the user has already closed it.
            let _ = call("CloseNotification", &(id,).to_variant()).await;
        }
    }
}

async fn call(method: &str, args: &glib::Variant) -> Result<glib::Variant, glib::Error> {
    gio::bus_get_future(gio::BusType::Session)
        .await?
        .call_future(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_PATH,
            NOTIFICATIONS,
            method,
            Some(args),
            None,
            // Wait for lux-notifications rather than start another server.
            gio::DBusCallFlags::NO_AUTO_START,
            -1,
        )
        .await
}

/// `present` is None while UPower isn't running: keep what is there.
fn step(warned: u32, present: Option<bool>, state: u32, level: u32) -> Step {
    let level = if level >= LEVEL_LOW {
        level.min(LEVEL_CRITICAL)
    } else {
        0
    };
    match present {
        None => Step::Nothing,
        Some(true) if !PLUGGED_IN.contains(&state) => {
            if level > warned {
                Step::Warn(level)
            } else {
                Step::Nothing
            }
        }
        // Plugged in, or the battery was taken out.
        Some(_) if warned > 0 => Step::Remove,
        Some(_) => Step::Nothing,
    }
}

fn body(level: u32, percentage: f64, seconds: i64) -> String {
    let mut text = format!("{}% left", percentage.round() as u32);
    if let Some(time) = time_left(seconds) {
        text += &format!(", about {time}");
    }
    text += ".";
    if level == LEVEL_CRITICAL {
        text += " Plug it in or save your work: the computer will soon turn off.";
    }
    text
}

/// In words. None when UPower doesn't know.
fn time_left(seconds: i64) -> Option<String> {
    if seconds <= 0 {
        return None;
    }
    let count = |n: i64, unit: &str| match n {
        0 => String::new(),
        1 => format!("1 {unit}"),
        _ => format!("{n} {unit}s"),
    };
    let minutes = ((seconds + 30) / 60).max(1);
    let (hours, minutes) = (count(minutes / 60, "hour"), count(minutes % 60, "minute"));
    Some(format!("{hours} {minutes}").trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISCHARGING: u32 = 2;

    #[test]
    fn warns_once_per_level() {
        let on = |warned, level| step(warned, Some(true), DISCHARGING, level);
        assert_eq!(on(0, 1), Step::Nothing);
        assert_eq!(on(0, 3), Step::Warn(3));
        assert_eq!(on(3, 3), Step::Nothing);
        // Back over 20 percent for a moment, still discharging.
        assert_eq!(on(3, 1), Step::Nothing);
        assert_eq!(on(3, 4), Step::Warn(4));
        assert_eq!(on(4, 5), Step::Nothing);
        // Woke up almost empty.
        assert_eq!(on(0, 5), Step::Warn(4));
    }

    #[test]
    fn goes_when_plugged_in() {
        for state in PLUGGED_IN {
            assert_eq!(step(4, Some(true), state, 1), Step::Remove);
            assert_eq!(step(0, Some(true), state, 1), Step::Nothing);
        }
        assert_eq!(step(3, Some(false), 0, 1), Step::Remove);
    }

    #[test]
    fn quiet_without_a_battery_or_upower() {
        assert_eq!(step(0, Some(false), 0, 1), Step::Nothing);
        assert_eq!(step(3, None, 0, 0), Step::Nothing);
    }

    #[test]
    fn says_what_is_left() {
        assert_eq!(body(3, 19.6, 0), "20% left.");
        assert_eq!(body(3, 20.0, 2700), "20% left, about 45 minutes.");
        assert_eq!(time_left(20).unwrap(), "1 minute");
        assert_eq!(time_left(3600).unwrap(), "1 hour");
        assert_eq!(time_left(3660 + 3600).unwrap(), "2 hours 1 minute");
        assert!(body(4, 5.0, 600).starts_with("5% left, about 10 minutes. Plug"));
    }
}
