//! Keyboard backlight slider, through UPower's `KbdBacklight` interface,
//! which needs no extra permissions. Hidden when there's no keyboard
//! backlight.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::{Latest, Refresh, slider_icon, slider_row};
use crate::dbus;

const UPOWER: &str = "org.freedesktop.UPower";
const KBD_PATH: &str = "/org/freedesktop/UPower/KbdBacklight";
const KBD_IFACE: &str = "org.freedesktop.UPower.KbdBacklight";

pub fn row() -> (gtk::Box, Refresh) {
    let name = "Keyboard Backlight";
    let (row, scale) = slider_row(&slider_icon("keyboard-brightness-symbolic", name), name);
    row.set_visible(false);
    let updating = Rc::new(Cell::new(false));
    let max = Rc::new(Cell::new(0i32));

    let set_level = Latest::new(|level: i32| async move {
        let result = match dbus::system_proxy(UPOWER, KBD_PATH, KBD_IFACE).await {
            Ok(kbd) => dbus::call(&kbd, "SetBrightness", Some((level,).to_variant()))
                .await
                .map(|_| ()),
            Err(err) => Err(err),
        };
        if let Err(err) = result {
            eprintln!("lux-shell: keyboard backlight: {err}");
        }
    });

    let refresh: Refresh = Rc::new(glib::clone!(
        #[weak]
        row,
        #[weak]
        scale,
        #[strong]
        updating,
        #[strong]
        max,
        move || {
            let (row, scale, updating, max) = (
                row.clone(),
                scale.clone(),
                Rc::clone(&updating),
                Rc::clone(&max),
            );
            glib::spawn_future_local(async move {
                let levels = read().await;
                row.set_visible(levels.is_some());
                if let Some((level, max_level)) = levels {
                    max.set(max_level);
                    updating.set(true);
                    scale.set_value(f64::from(level) / f64::from(max_level));
                    updating.set(false);
                }
            });
        }
    ));

    scale.connect_value_changed(move |scale| {
        if !updating.get() && max.get() > 0 {
            set_level.set(level(scale.value(), max.get()));
        }
    });

    (row, refresh)
}

/// Current and maximum level, or None without a keyboard backlight.
async fn read() -> Option<(i32, i32)> {
    let kbd = dbus::system_proxy(UPOWER, KBD_PATH, KBD_IFACE).await.ok()?;
    let number = |reply: glib::Variant| reply.child_value(0).get::<i32>();
    let max = number(dbus::call(&kbd, "GetMaxBrightness", None).await.ok()?)?;
    let level = number(dbus::call(&kbd, "GetBrightness", None).await.ok()?)?;
    (max > 0).then_some((level, max))
}

/// The backlight level for a slider position; 0 turns it off.
fn level(fraction: f64, max: i32) -> i32 {
    (fraction.clamp(0.0, 1.0) * f64::from(max)).round() as i32
}

#[cfg(test)]
mod tests {
    use super::level;

    #[test]
    fn level_scales_and_can_turn_off() {
        assert_eq!(level(0.0, 255), 0);
        assert_eq!(level(0.4, 255), 102);
        assert_eq!(level(1.5, 255), 255);
    }
}
