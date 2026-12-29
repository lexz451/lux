mod agents_pane;
mod audio;
mod background;
mod backlight;
mod battery;
mod battery_warning;
mod clock;
mod closing;
mod command_center;
mod corner;
mod dialog;
mod fit;
mod layout;
mod legible;
mod media;
mod menus;
mod network;
mod notifications;
mod osd;
mod panel;
mod power;
mod power_key;
mod recording;
mod remote;
mod sharing;
mod style;
mod tray;
mod weather_pane;

use std::cell::OnceCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio::ApplicationHoldGuard;
use gtk::{gio, glib};
use lux_shell::monitors::PerMonitor;
use lux_shell::{APP_ID, dbus, own_settings, real_session, screen, shared};

use crate::panel::{Screen, Services};

fn main() -> glib::ExitCode {
    if let Some(code) = lux_shell::decode::decoder() {
        return code;
    }
    // `lux-shell screen on|off` (session/lux-lock) talks to the compositor
    // itself, so it works without a running shell.
    let args = words(std::env::args());
    if let Some(on) = screen::parse(&args) {
        return match screen::run(on) {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("lux-shell: {args}: {err}");
                glib::ExitCode::FAILURE
            }
        };
    }

    // So do these: Ctrl+Alt+Backspace ends the session when no shell answers.
    if power::WORDS.contains(&args.as_str()) {
        return power::tell(&args);
    }
    if panel::PANES.contains(&args.as_str()) {
        return panel::tell(&args);
    }

    // adw::Application loads the libadwaita stylesheet, so the panel picks up
    // the CSS variables from the generated gtk.css. It handles its command
    // line so that `lux-shell volume up` and the like, for scripts, reach the
    // running shell: GApplication forwards the arguments to it over D-Bus.
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    // `activate` runs again whenever something activates the running app.
    // Held: without any screen there's no window either, but it's not the end.
    let screens: OnceCell<(Rc<PerMonitor<Screen>>, ApplicationHoldGuard)> = OnceCell::new();
    app.connect_activate(move |app| {
        if screens.get().is_some() {
            return;
        }
        if !gtk4_layer_shell::is_supported() {
            eprintln!(
                "lux-shell: this compositor has no layer-shell support (run it inside Wayfire)"
            );
            app.quit();
            return;
        }
        let _ = screens.set((start(app), app.hold()));
    });
    app.connect_command_line(command_line);

    let has_args = std::env::args().len() > 1;
    if has_args && osd::Key::parse(&args).is_none() {
        eprintln!("{}", osd::USAGE);
        return glib::ExitCode::from(2);
    }

    // The app is unique per D-Bus session bus. A second lux-shell (another
    // nested session shares the bus through Toolbx) would only activate the
    // first one, so say so and exit instead of silently doing nothing here.
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-shell: could not register {APP_ID}: {err}");
        return glib::ExitCode::FAILURE;
    }
    match (app.is_remote(), has_args) {
        (true, false) => {
            eprintln!("lux-shell: already running on this D-Bus session bus, not starting another");
            return glib::ExitCode::SUCCESS;
        }
        // A key press with no shell to show it: don't become the shell (that
        // would leave the session's own lux-shell, started later, nothing
        // to do), just drop the key.
        (false, true) => {
            eprintln!("lux-shell: no running shell, ignoring the key");
            return glib::ExitCode::SUCCESS;
        }
        _ => {}
    }

    app.run()
}

/// The arguments after the program name, as one string of words.
fn words(args: impl Iterator<Item = impl AsRef<std::ffi::OsStr>>) -> String {
    args.skip(1)
        .map(|arg| arg.as_ref().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// In the running shell, for its own command line (none: start the panel)
/// and those forwarded from `lux-shell volume up` and the like (press the
/// key). main() has checked the arguments.
fn command_line(
    app: &adw::Application,
    command_line: &gio::ApplicationCommandLine,
) -> glib::ExitCode {
    app.activate();
    let words = words(command_line.arguments().into_iter());
    if osd::Key::parse(&words).is_some() {
        app.activate_action("media-key", Some(&words.to_variant()));
    }
    glib::ExitCode::SUCCESS
}

/// What the panels show and open, once for all screens.
fn start(app: &adw::Application) -> Rc<PerMonitor<Screen>> {
    style::load();
    if let Some(display) = gtk::gdk::Display::default() {
        lux_shell::icons::follow(&display, || {});
    }
    osd::install(app);
    power::install(app);
    glib::spawn_future_local(power_key::run());
    let services = Rc::new(Services::new(app));
    services.install(app);
    let app = app.clone();
    PerMonitor::follow(
        move |monitor, name| panel::open(&app, monitor, name, &services),
        |screen| screen.close(),
    )
}
