//! Battery indicator: UPower's display device (all batteries combined).
//!
//! Hidden when there is no battery, e.g. on a desktop. It also feeds the low
//! battery warning.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::battery_warning::Warning;
use crate::dbus::{self, prop};
use crate::shared::Shared;

const UPOWER: &str = "org.freedesktop.UPower";
const DISPLAY_DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE_IFACE: &str = "org.freedesktop.UPower.Device";

/// What to show: the icon's name and the percentage, or None without one.
pub type State = Shared<Option<(String, String)>>;

/// Follow the battery, and warn when it's low, for as long as the shell runs.
pub fn watch() -> Rc<State> {
    let state = Shared::new(None);
    let shown = Rc::clone(&state);
    glib::spawn_future_local(async move {
        let proxy = match dbus::system_proxy(UPOWER, DISPLAY_DEVICE, DEVICE_IFACE).await {
            Ok(proxy) => proxy,
            Err(err) => return eprintln!("lux-shell: battery: {err}"),
        };
        let warning = Rc::new(Warning::default());
        let update = move |proxy: &gio::DBusProxy| {
            warning.update(proxy);
            shown.set(view(
                prop(proxy, "IsPresent").unwrap_or(false),
                prop(proxy, "Percentage").unwrap_or(0.0),
                &prop::<String>(proxy, "IconName").unwrap_or_default(),
            ));
        };
        update(&proxy);
        dbus::on_properties_changed(&proxy, update);
        // Dropping it would end the updates.
        std::mem::forget(proxy);
    });
    state
}

pub fn indicator(state: &State) -> gtk::Box {
    let icon = gtk::Image::new();
    let label = gtk::Label::new(None);
    label.add_css_class("numeric");
    let indicator = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    indicator.append(&icon);
    indicator.append(&label);
    state.show_on(&indicator, move |indicator, view| {
        indicator.set_visible(view.is_some());
        if let Some((icon_name, text)) = view {
            icon.set_icon_name(Some(icon_name));
            label.set_label(text);
        }
    });
    indicator
}

/// What to show for UPower's display device: icon name and percentage text,
/// or nothing when there is no battery.
fn view(is_present: bool, percentage: f64, icon_name: &str) -> Option<(String, String)> {
    if !is_present {
        return None;
    }
    // UPower already picks the right symbolic icon for level and charging.
    let icon_name = if icon_name.is_empty() {
        "battery-missing-symbolic"
    } else {
        icon_name
    };
    Some((
        icon_name.to_owned(),
        format!("{}%", percentage.round() as u32),
    ))
}

#[cfg(test)]
mod tests {
    use super::view;

    #[test]
    fn hidden_without_battery() {
        assert_eq!(view(false, 0.0, "battery-missing-symbolic"), None);
    }

    #[test]
    fn shows_upower_icon_and_rounded_percentage() {
        assert_eq!(
            view(true, 79.6, "battery-level-80-charging-symbolic"),
            Some(("battery-level-80-charging-symbolic".into(), "80%".into()))
        );
    }

    #[test]
    fn falls_back_when_upower_gives_no_icon() {
        assert_eq!(
            view(true, 50.0, ""),
            Some(("battery-missing-symbolic".into(), "50%".into()))
        );
    }
}
