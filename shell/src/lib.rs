//! What Lux's programs share: `lux-shell` (main.rs), `lux-dock` (dock/),
//! `lux-notifications` (notifications/), `lux-capture` (capture/),
//! `lux-bridge` (bridge/), `lux-greeter` (greeter/), `lux-polkit` (polkit/),
//! `lux-locker` (locker/), `lux-weather` (weather/), `lux-events` (events/), `lux-agents` (agents/), `lux-welcome` (welcome/) and
//! `lux-tiles` (tiles/).

pub mod account_view;
pub mod agents;
pub mod apps;
pub mod backdrop;
pub mod clock_format;
pub mod conversation;
pub mod dbus;
pub mod decode;
pub mod events;
pub mod fonts;
pub mod frames;
pub mod icons;
pub mod ini;
pub mod key_names;
pub mod keyboard_config;
pub mod layouts;
pub mod login_picture;
pub mod logind;
pub mod luminance;
pub mod monitors;
pub mod notch;
pub mod palette;
pub mod panel_config;
pub mod pictures;
pub mod scope;
pub mod screen;
pub mod secret;
pub mod settings_app;
pub mod shared;
pub mod shift;
pub mod shortcuts;
pub mod side_pane;
pub mod surface;
pub mod toplevels;
pub mod veil;
pub mod wayfire;
mod wayland_source;
pub mod weather;
pub mod weather_config;
pub mod windows_config;

/// The one place the app ID lives. Change it here if the codename changes.
pub const APP_ID: &str = "io.github.lexz451.Lux";

/// lux-notifications' app ID (`APP_ID` and its name), and the two actions
/// the panel uses. The pane's state is the name of the screen it's open on, or
/// empty. Activated with a screen's name it opens there, or closes if that's
/// where it is; with an empty one it closes.
pub const NOTIFICATIONS_ID: &str = "io.github.lexz451.Lux.Notifications";
pub const PANE_ACTION: &str = "pane";
pub const DND_ACTION: &str = "do-not-disturb";

/// lux-capture's app ID, and its action: the state is when the recording
/// started (`glib::monotonic_time`, 0 without one), activating it stops it.
pub const CAPTURE_ID: &str = "io.github.lexz451.Lux.Capture";
pub const RECORDING_ACTION: &str = "recording";

/// lux-welcome's app ID, and the name of its desktop file.
pub const WELCOME_ID: &str = "io.github.lexz451.Lux.Welcome";

/// Panel height in pixels, on most screens: `notch::panel_height` tells it for one.
pub const PANEL_HEIGHT: i32 = 30;

/// True in a real Lux session, where `session/lux-session` sets
/// `LUX_SESSION=1`, and on the image's login screen, where `lux-login` does. Nested runs share the host's system services, so actions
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

/// A file that Lux keeps for the user, in `~/.local/state/lux`.
pub fn state_file(name: &str) -> std::path::PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(std::path::PathBuf::from);
    let state = state.filter(|folder| folder.is_absolute());
    let state = state.unwrap_or_else(|| gtk::glib::home_dir().join(".local/state"));
    state.join("lux").join(name)
}

/// Whether the screen is locked (session/lux-lock).
pub fn locked() -> bool {
    let mut systemctl = std::process::Command::new("systemctl");
    systemctl.args(["--user", "--quiet", "is-active", "lux-lock.service"]);
    // Nested, it would be the host's.
    real_session() && systemctl.status().is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_ids_share_a_name() {
        let name = super::NOTIFICATIONS_ID.strip_prefix(super::APP_ID);
        assert_eq!(name, Some(".Notifications"));
        let name = super::CAPTURE_ID.strip_prefix(super::APP_ID);
        assert_eq!(name, Some(".Capture"));
        let name = super::WELCOME_ID.strip_prefix(super::APP_ID);
        assert_eq!(name, Some(".Welcome"));
    }
}
