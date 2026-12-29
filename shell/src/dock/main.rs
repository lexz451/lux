//! lux-dock: the dock at the bottom of every screen, a process of its own so
//! that it and the panel can't take each other down.

mod apps;
mod badges;
mod config;
mod item;
mod layout;
mod menu;
mod model;
mod picture;
mod previews;
mod style;
mod switcher;
mod trash;
mod view;

use std::cell::OnceCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio::ApplicationHoldGuard;
use gtk::{gio, glib};
use lux_shell::ini;

const USAGE: &str = "usage: lux-dock [activate <1-9>]";

fn main() -> glib::ExitCode {
    // `lux-dock activate 1` (Ctrl+Super+1 in session/wayfire.ini) reaches the
    // running dock as lux-shell's media keys do: over D-Bus, through
    // GApplication.
    let app = adw::Application::builder()
        .application_id(format!("{}.Dock", lux_shell::APP_ID))
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = parse_args(&args);
    if number.is_none() && !args.is_empty() {
        eprintln!("{USAGE}");
        return glib::ExitCode::from(2);
    }
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-dock: could not register: {err}");
        return glib::ExitCode::FAILURE;
    }
    match (app.is_remote(), number) {
        (true, None) => {
            eprintln!("lux-dock: already running on this D-Bus session bus, not starting another");
            return glib::ExitCode::SUCCESS;
        }
        (false, Some(_)) => {
            eprintln!("lux-dock: no running dock, ignoring the key");
            return glib::ExitCode::SUCCESS;
        }
        _ => {}
    }

    // Held: without any screen there's no window either, but it's not the end.
    let dock: OnceCell<(Rc<model::Model>, ApplicationHoldGuard)> = OnceCell::new();
    app.connect_command_line(move |app, command_line| {
        if dock.get().is_none() {
            if !gtk4_layer_shell::is_supported() {
                eprintln!("lux-dock: this compositor has no layer-shell support");
                app.quit();
                return glib::ExitCode::FAILURE;
            }
            style::load();
            let _ = dock.set((model::Model::new(app), app.hold()));
        }
        let args: Vec<String> = command_line
            .arguments()
            .iter()
            .skip(1)
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        if let (Some((dock, _)), Some(number)) = (dock.get(), parse_args(&args)) {
            dock.activate_number(number);
        }
        glib::ExitCode::SUCCESS
    });
    app.run()
}

/// The number in `activate <1-9>`.
fn parse_args(args: &[String]) -> Option<usize> {
    match args {
        [command, number] if command == "activate" => {
            number.parse().ok().filter(|n| (1..=9).contains(n))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_args;

    #[test]
    fn parses_activate() {
        let args = |words: &str| words.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(parse_args(&args("activate 3")), Some(3));
        assert_eq!(parse_args(&args("activate 0")), None);
        assert_eq!(parse_args(&args("activate x")), None);
        assert_eq!(parse_args(&args("quit 1")), None);
        assert_eq!(parse_args(&[]), None);
    }
}
