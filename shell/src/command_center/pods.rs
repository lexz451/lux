//! What AirPods tell and take beyond Bluetooth's own: the battery of each bud and
//! of the case, and noise control. From Pods (`apps/build-pods.sh`), a program of
//! its own on the session bus. Without it they're headphones like any other.

use gtk::glib;
use gtk::prelude::*;

use crate::dbus::{self, prop};

const NAME: &str = "com.superwhisper.Pods";
const PATH: &str = "/com/superwhisper/Pods";
const IFACE: &str = "com.superwhisper.Pods1";

/// Its name for a mode, ours, and what the AirPods must be able to do.
const MODES: [(&str, &str, &str); 4] = [
    ("off", "Off", "noise_off"),
    ("transparency", "Transparency", "noise_control"),
    ("adaptive", "Adaptive", "adaptive"),
    ("anc", "Cancel Noise", "noise_control"),
];

/// What has a battery: Pods' name for it and ours. Large ones have only "headset".
const PARTS: [(&str, &str); 4] = [
    ("headset", "Battery"),
    ("left", "Left"),
    ("right", "Right"),
    ("case", "Case"),
];

pub struct Pods {
    proxy: gtk::gio::DBusProxy,
}

/// The connected AirPods; none without Pods, or while it doesn't reach them.
pub async fn read() -> Option<Pods> {
    let proxy = dbus::session_proxy(NAME, PATH, IFACE).await.ok()?;
    prop::<bool>(&proxy, "Connected")?.then_some(Pods { proxy })
}

impl Pods {
    /// "Left 83% · Right 82%"; none before they have told.
    pub fn battery(&self) -> Option<String> {
        words(&self.proxy.cached_property("Batteries")?)
    }

    /// Buttons for the modes these AirPods have; none if they have no noise control.
    pub fn noise_control(&self) -> Option<gtk::Box> {
        let can: Vec<String> = prop(&self.proxy, "Capabilities").unwrap_or_default();
        let modes = modes(&can);
        if modes.is_empty() {
            return None;
        }
        let choices = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        choices.add_css_class("lux-choices");
        choices.set_accessible_role(gtk::AccessibleRole::RadioGroup);
        choices.update_property(&[gtk::accessible::Property::Label("Noise Control")]);
        let buttons: Vec<(&str, gtk::ToggleButton)> = modes
            .into_iter()
            .map(|(mode, name)| {
                let button = gtk::ToggleButton::with_label(name);
                button.set_hexpand(true);
                choices.append(&button);
                (mode, button)
            })
            .collect();
        for (_, button) in &buttons[1..] {
            button.set_group(Some(&buttons[0].1));
        }
        show(&self.proxy, &buttons);
        for (mode, button) in &buttons {
            let (proxy, mode, choices) = (self.proxy.clone(), *mode, choices.downgrade());
            button.connect_clicked(move |_| {
                let (proxy, choices) = (proxy.clone(), choices.clone());
                glib::spawn_future_local(async move {
                    let args = (mode,).to_variant();
                    if let Err(err) = dbus::call(&proxy, "SetNoiseMode", Some(args)).await {
                        eprintln!("lux-shell: AirPods: {err}");
                        // Not to look as if it had worked. The list, opened again,
                        // shows what is on.
                        if let Some(choices) = choices.upgrade() {
                            choices.set_sensitive(false);
                        }
                    }
                });
            });
        }
        // Also when it's changed on the AirPods themselves. Ends with the buttons.
        let shown = buttons.clone();
        let handler = dbus::on_properties_changed(&self.proxy, move |proxy| show(proxy, &shown));
        let (proxy, handler) = (self.proxy.clone(), std::cell::Cell::new(Some(handler)));
        choices.connect_destroy(move |_| {
            if let Some(handler) = handler.take() {
                proxy.disconnect(handler);
            }
        });
        Some(choices)
    }
}

/// Marks the mode that is on.
fn show(proxy: &gtk::gio::DBusProxy, buttons: &[(&str, gtk::ToggleButton)]) {
    let on = prop::<String>(proxy, "NoiseMode").unwrap_or_default();
    if let Some((_, button)) = buttons.iter().find(|(mode, _)| *mode == on) {
        button.set_active(true);
    }
}

fn modes(can: &[String]) -> Vec<(&'static str, &'static str)> {
    let can = |what: &str| can.iter().any(|c| c == what);
    if !can("noise_control") {
        return Vec::new();
    }
    MODES
        .into_iter()
        .filter(|(_, _, needs)| can(needs))
        .map(|(mode, name, _)| (mode, name))
        .collect()
}

/// `a{s(bby)}`: for each part whether it's known, whether it charges, and its level.
fn words(batteries: &glib::Variant) -> Option<String> {
    let parts: Vec<String> = PARTS
        .into_iter()
        .filter_map(|(part, name)| {
            let (known, charging, level): (bool, bool, u8) =
                dbus::dict_get(batteries, part)?.get()?;
            let charging = if charging { ", charging" } else { "" };
            known.then(|| format!("{name} {level}%{charging}"))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn says_only_the_batteries_it_knows() {
        let of = |parts: &[(&str, (bool, bool, u8))]| {
            let parts: HashMap<String, (bool, bool, u8)> =
                parts.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
            words(&parts.to_variant())
        };
        let none = (false, false, 0);
        let buds = [
            ("left", (true, false, 83)),
            ("right", (true, false, 82)),
            ("case", none),
            ("headset", none),
        ];
        assert_eq!(of(&buds).as_deref(), Some("Left 83% · Right 82%"));
        let case = [("left", (true, false, 9)), ("case", (true, true, 61))];
        assert_eq!(of(&case).as_deref(), Some("Left 9% · Case 61%, charging"));
        let max = [("headset", (true, false, 70)), ("left", none)];
        assert_eq!(of(&max).as_deref(), Some("Battery 70%"));
        assert_eq!(of(&[("left", none)]), None);
    }

    #[test]
    fn offers_the_modes_they_have() {
        let of = |can: &[&str]| {
            let can: Vec<String> = can.iter().map(|c| (*c).to_owned()).collect();
            modes(&can).into_iter().map(|(m, _)| m).collect::<Vec<_>>()
        };
        let all = ["adaptive", "noise_control", "noise_off"];
        assert_eq!(of(&all), ["off", "transparency", "adaptive", "anc"]);
        assert_eq!(of(&["noise_control"]), ["transparency", "anc"]);
        assert!(of(&["conversational_awareness"]).is_empty());
    }
}
