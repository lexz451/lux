//! Do Not Disturb tile: a switch of lux-notifications, which shows no banners
//! while it's on. That process keeps it in GNOME's `show-banners` setting in
//! a real Lux session, and only to itself in a nested one, where the setting
//! is the host user's own.

use std::rc::Rc;

use lux_shell::DND_ACTION;

use super::Refresh;
use super::tile::Tile;
use crate::notifications::Notifications;

pub fn tile(notifications: &Rc<Notifications>) -> (Tile, Refresh) {
    let tile = Tile::new("notifications-disabled-symbolic", "Do Not Disturb", false);

    let refresh: Refresh = Rc::new({
        let tile = tile.clone();
        let notifications = Rc::clone(notifications);
        move || {
            let on = notifications.is_on(DND_ACTION);
            tile.set_sensitive(on.is_some());
            tile.set_active(on == Some(true));
            tile.set_subtitle(match on {
                Some(true) => "On",
                Some(false) => "Off",
                None => "Unavailable",
            });
        }
    });

    let changed = Rc::clone(&refresh);
    notifications.connect_changed(move || changed());
    let notifications = Rc::clone(notifications);
    tile.connect_clicked(move || notifications.toggle(DND_ACTION));

    (tile, refresh)
}
