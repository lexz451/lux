//! Power mode tile, through power-profiles-daemon: the tile shows the active
//! profile, and both its halves open the details, where the profile is
//! picked. It's accent-colored when the mode isn't Balanced.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::tile::Tile;
use super::{Details, Refresh, clear, details_list, details_note, details_row};
use crate::dbus::{self, prop};

const PPD: &str = "org.freedesktop.UPower.PowerProfiles";
const PPD_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

/// In the order the details list them.
const PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];

pub fn tile(details: &Rc<Details>) -> (Tile, Refresh) {
    let tile = Tile::new("power-profile-balanced-symbolic", "Power Mode", true);
    let (scroll, list) = details_list();

    let refresh: Refresh = Rc::new(glib::clone!(
        #[strong]
        tile,
        move || {
            let tile = tile.clone();
            glib::spawn_future_local(async move {
                let Ok(ppd) = dbus::system_proxy(PPD, PPD_PATH, PPD).await else {
                    return unavailable(&tile);
                };
                match prop::<String>(&ppd, "ActiveProfile") {
                    Some(active) => {
                        tile.set_sensitive(true);
                        tile.set_active(active != "balanced");
                        tile.set_icon(icon(&active));
                        tile.set_subtitle(label(&active));
                    }
                    None => unavailable(&tile),
                }
            });
        }
    ));

    let load: Refresh = Rc::new(glib::clone!(
        #[weak]
        list,
        #[strong]
        refresh,
        move || {
            glib::spawn_future_local(load_profiles(list.clone(), Rc::clone(&refresh)));
        }
    ));
    details.add("power-mode", "Power Mode", &scroll, load);

    let open = Rc::clone(details);
    tile.connect_clicked(move || open.toggle("power-mode"));
    let open = Rc::clone(details);
    tile.connect_expand(move || open.toggle("power-mode"));

    (tile, refresh)
}

fn unavailable(tile: &Tile) {
    tile.set_sensitive(false);
    tile.set_subtitle("Unavailable");
}

async fn load_profiles(list: gtk::ListBox, refresh: Refresh) {
    clear(&list);
    let ppd = match dbus::system_proxy(PPD, PPD_PATH, PPD).await {
        Ok(ppd) => ppd,
        Err(err) => {
            list.append(&details_note(&format!(
                "Can't reach power-profiles-daemon: {}",
                err.message()
            )));
            return;
        }
    };
    let active = prop::<String>(&ppd, "ActiveProfile").unwrap_or_default();
    // Profiles: aa{sv}, each with a "Profile" name.
    let available: Vec<String> = ppd
        .cached_property("Profiles")
        .map(|profiles| {
            profiles
                .iter()
                .filter_map(|p| dbus::dict_get(&p, "Profile")?.get::<String>())
                .collect()
        })
        .unwrap_or_default();

    for profile in PROFILES
        .into_iter()
        .filter(|p| available.iter().any(|a| a == p))
    {
        let end_icon = (profile == active).then_some("object-select-symbolic");
        let row = details_row(icon(profile), label(profile), end_icon);
        let gesture = gtk::GestureClick::new();
        let ppd = ppd.clone();
        let refresh = Rc::clone(&refresh);
        let list_for_reload = list.clone();
        gesture.connect_released(move |_, _, _, _| {
            let (ppd, refresh, list) = (ppd.clone(), Rc::clone(&refresh), list_for_reload.clone());
            glib::spawn_future_local(async move {
                let value = profile.to_variant();
                if let Err(err) = dbus::set_property(&ppd, "ActiveProfile", value).await {
                    eprintln!("lux-shell: power mode: {err}");
                }
                refresh();
                load_profiles(list, refresh).await;
            });
        });
        row.add_controller(gesture);
        list.append(&row);
    }
}

fn label(profile: &str) -> &'static str {
    match profile {
        "power-saver" => "Power Saver",
        "performance" => "Performance",
        _ => "Balanced",
    }
}

fn icon(profile: &str) -> &'static str {
    match profile {
        "power-saver" => "power-profile-power-saver-symbolic",
        "performance" => "power-profile-performance-symbolic",
        _ => "power-profile-balanced-symbolic",
    }
}

#[cfg(test)]
mod tests {
    use super::{icon, label};

    #[test]
    fn labels_and_icons_per_profile() {
        assert_eq!(label("power-saver"), "Power Saver");
        assert_eq!(label("balanced"), "Balanced");
        assert_eq!(icon("performance"), "power-profile-performance-symbolic");
        assert_eq!(icon("unknown"), "power-profile-balanced-symbolic");
    }
}
