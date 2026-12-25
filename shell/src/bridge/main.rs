//! lux-bridge: gives apps and Wayfire what GNOME's own services would. It has
//! no window. A process of its own, so a crash of the panel doesn't reach it,
//! nor one of its own the panel.

mod accent;
mod animations;
mod clock;
mod displays;
mod input;
mod input_method;
mod night_light;
mod screensaver;
mod shortcuts;

use gtk::{gio, glib};
use lux_shell::{layouts, own_settings, real_session};

const USAGE: &str = "usage: lux-bridge [switch-layout]";

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let switch = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => false,
        ["switch-layout"] => true,
        _ => {
            eprintln!("{USAGE}");
            return glib::ExitCode::from(2);
        }
    };
    if !own_settings() {
        eprintln!(
            "lux-bridge: doing nothing: the settings are the host user's (neither LUX_SESSION nor LUX_NESTED is 1)"
        );
        return glib::ExitCode::SUCCESS;
    }
    if switch {
        // The running bridge sees the setting change.
        layouts::switch(&gio::Settings::new(layouts::SCHEMA), locked());
        return glib::ExitCode::SUCCESS;
    }

    let main_loop = glib::MainLoop::new(None, false);
    glib::spawn_future_local(clock::run());
    glib::spawn_future_local(animations::run());
    glib::spawn_future_local(input::run());
    glib::spawn_future_local(input_method::run());
    glib::spawn_future_local(displays::run());
    glib::spawn_future_local(night_light::run());

    glib::spawn_future_local(shortcuts::run());
    glib::spawn_future_local(accent::run());
    if real_session() {
        glib::spawn_future_local(screensaver::run());
    }
    main_loop.run();
    glib::ExitCode::SUCCESS
}

/// Whether the screen is locked (session/lux-lock).
fn locked() -> bool {
    let mut systemctl = std::process::Command::new("systemctl");
    systemctl.args(["--user", "--quiet", "is-active", "lux-lock.service"]);
    // Nested, it would be the host's.
    real_session() && systemctl.status().is_ok_and(|status| status.success())
}
