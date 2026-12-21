//! Airplane mode tile: on means every radio is off. Turning it on switches
//! off Wi-Fi and mobile broadband (NetworkManager) and Bluetooth (BlueZ);
//! turning it off brings Wi-Fi and mobile broadband back, and Bluetooth only
//! if airplane mode turned it off.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::tile::Tile;
use super::{Refresh, bluetooth};
use crate::dbus::{self, prop};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";

/// `refresh_all` reads every part of the command center again, since the
/// Wi-Fi and Bluetooth tiles change along with this one.
pub fn tile(refresh_all: Refresh) -> (Tile, Refresh) {
    let tile = Tile::new("airplane-mode-symbolic", "Airplane Mode", false);
    // Whether turning airplane mode on switched Bluetooth off.
    let bluetooth_was_on = Rc::new(Cell::new(false));

    let refresh: Refresh = Rc::new(glib::clone!(
        #[strong]
        tile,
        move || {
            let tile = tile.clone();
            glib::spawn_future_local(async move {
                let on = is_on().await;
                tile.set_active(on);
                tile.set_subtitle(if on { "On" } else { "Off" });
                tile.set_icon(if on {
                    "airplane-mode-symbolic"
                } else {
                    "airplane-mode-disabled-symbolic"
                });
            });
        }
    ));

    tile.connect_clicked(move || {
        let refresh_all = Rc::clone(&refresh_all);
        let bluetooth_was_on = Rc::clone(&bluetooth_was_on);
        glib::spawn_future_local(async move {
            let turn_on = !is_on().await;
            if let Err(err) = set(turn_on, &bluetooth_was_on).await {
                eprintln!("lux-shell: airplane mode: {err}");
            }
            refresh_all();
        });
    });

    (tile, refresh)
}

async fn nm() -> Result<gio::DBusProxy, glib::Error> {
    dbus::system_proxy(NM, NM_PATH, NM).await
}

/// On when no radio is on: Wi-Fi, mobile broadband (if there's hardware for
/// it) and Bluetooth.
async fn is_on() -> bool {
    let Ok(nm) = nm().await else {
        return false;
    };
    let wifi = prop::<bool>(&nm, "WirelessEnabled").unwrap_or(false);
    let wwan = prop::<bool>(&nm, "WwanHardwareEnabled").unwrap_or(false)
        && prop::<bool>(&nm, "WwanEnabled").unwrap_or(false);
    let bluetooth = bluetooth::powered().await.unwrap_or(false);
    !wifi && !wwan && !bluetooth
}

async fn set(on: bool, bluetooth_was_on: &Cell<bool>) -> Result<(), glib::Error> {
    let nm = nm().await?;
    let radios = (!on).to_variant();
    dbus::set_property(&nm, "WirelessEnabled", radios.clone()).await?;
    // Fails without mobile broadband hardware; nothing to switch then.
    let _ = dbus::set_property(&nm, "WwanEnabled", radios).await;
    if on {
        let was_on = bluetooth::powered().await.unwrap_or(false);
        bluetooth_was_on.set(was_on);
        if was_on {
            bluetooth::set_powered(false).await?;
        }
    } else if bluetooth_was_on.replace(false) {
        bluetooth::set_powered(true).await?;
    }
    Ok(())
}
