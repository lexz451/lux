//! lux-bridge: gives apps and Wayfire what GNOME's own services would. It has
//! no window. A process of its own, so a crash of the panel doesn't reach it,
//! nor one of its own the panel.

mod accent;
mod animations;
mod clock;
mod displays;
mod gtk3_theme;
mod headphones;
mod input;
mod input_method;
mod night_light;
mod playing;
mod screensaver;
mod shortcuts;
mod surface;
mod terminal;
mod windows;

use gtk::{gio, glib};
use lux_shell::{layouts, locked, own_settings, real_session};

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

    // The bus ends with the session. Before any name is owned: GIO's binding
    // can't tell who owns one that the connection is gone, and aborts.
    // Kept, or the others would get a connection of their own.
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE);
    if let Ok(bus) = &bus {
        bus.connect_closed(|_, _, _| windows::end());
    }

    let main_loop = glib::MainLoop::new(None, false);
    gtk3_theme::set();
    glib::spawn_future_local(clock::run());
    glib::spawn_future_local(surface::run());
    glib::spawn_future_local(windows::run());
    glib::spawn_future_local(animations::run());
    glib::spawn_future_local(input::run());
    glib::spawn_future_local(input_method::run());
    glib::spawn_future_local(displays::run());
    glib::spawn_future_local(night_light::run());

    glib::spawn_future_local(shortcuts::run());
    glib::spawn_future_local(accent::run());
    playing::start();
    if real_session() {
        glib::spawn_future_local(screensaver::run());
        // BlueZ is the whole computer's.
        glib::spawn_future_local(headphones::run());
    }
    main_loop.run();
    glib::ExitCode::SUCCESS
}
