//! What Lux's programs share: `lux-shell` (main.rs), `lux-dock` (dock/) and
//! `lux-notifications` (notifications/).

pub mod toplevels;
pub mod wayfire;

/// The one place the app ID lives. Change it here if the codename changes.
pub const APP_ID: &str = "io.github.lexz451.Lux";

/// lux-notifications' app ID (`APP_ID` and its name), and the two actions
/// the panel uses.
pub const NOTIFICATIONS_ID: &str = "io.github.lexz451.Lux.Notifications";
pub const PANE_ACTION: &str = "pane";
pub const DND_ACTION: &str = "do-not-disturb";

/// Panel height in pixels. Later this comes from the theme palette.
pub const PANEL_HEIGHT: i32 = 26;

/// True in a real Lux session, where `session/lux-session` sets
/// `LUX_SESSION=1`. Nested runs share the host's system services, so actions
/// that must not touch the host check this first.
pub fn real_session() -> bool {
    std::env::var("LUX_SESSION").as_deref() == Ok("1")
}

/// True where GNOME's settings are the session's own to change: in a real
/// session, and in the nested one, where `dev/nested.sh` sets `LUX_NESTED=1`
/// because it has its own session bus and settings. Anywhere else (lux-shell
/// run by hand) they are the host user's.
pub fn own_settings() -> bool {
    real_session() || std::env::var("LUX_NESTED").as_deref() == Ok("1")
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_ids_share_a_name() {
        let name = super::NOTIFICATIONS_ID.strip_prefix(super::APP_ID);
        assert_eq!(name, Some(".Notifications"));
    }
}
