//! What Lux's programs share: `lux-shell` (main.rs) and `lux-dock` (dock/).

pub mod toplevels;
pub mod wayfire;

/// The one place the app ID lives. Change it here if the codename changes.
pub const APP_ID: &str = "io.github.lexz451.Lux";
