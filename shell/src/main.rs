mod audio;
mod background;
mod backlight;
mod battery;
mod clock;
mod command_center;
mod dbus;
mod network;
mod osd;
mod power;
mod style;
mod tray;

use adw::prelude::*;
use gtk::{gio, glib};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use lux_shell::{APP_ID, toplevels};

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

fn main() -> glib::ExitCode {
    // adw::Application loads the libadwaita stylesheet, so the panel picks up
    // the CSS variables from the generated gtk.css. It handles its command
    // line so that `lux-shell volume up` and the like (the media keys in
    // session/wayfire.ini) reach the running shell: GApplication forwards the
    // arguments to it over D-Bus.
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.connect_activate(build_panel);
    app.connect_command_line(command_line);

    let has_args = std::env::args().len() > 1;
    if has_args && osd::Key::parse(&words(std::env::args())).is_none() {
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

fn build_panel(app: &adw::Application) {
    // `activate` runs again whenever something activates the running app;
    // keep the one panel instead of stacking another.
    if !app.windows().is_empty() {
        return;
    }
    if !gtk4_layer_shell::is_supported() {
        eprintln!("lux-shell: this compositor has no layer-shell support (run it inside Wayfire)");
        app.quit();
        return;
    }

    style::load();
    background::window(app).present();
    osd::install(app);

    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_namespace(Some("lux-panel"));
    window.add_css_class("lux-panel");
    window.set_layer(Layer::Top);
    for edge in [Edge::Top, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    // Reserve the panel's space so maximized windows don't cover it.
    window.auto_exclusive_zone_enable();
    window.set_height_request(style::PANEL_HEIGHT);

    // The Apps button on the left; on the right the status icons, then
    // the date and time at the far end, as in macOS. The center stays empty.
    let bar = gtk::CenterBox::new();
    bar.add_css_class("lux-bar");
    bar.set_start_widget(Some(&apps_button()));
    bar.set_end_widget(Some(&end()));

    window.set_child(Some(&bar));

    // Transparent over the background, solid while a window is maximized.
    toplevels::watch_maximized(glib::clone!(
        #[weak]
        window,
        move |solid| {
            if solid {
                window.add_css_class("solid");
            } else {
                window.remove_css_class("solid");
            }
        }
    ));
    window.present();
}

/// Opens and closes Vicinae, the launcher, like Super+Space does
/// (session/wayfire.ini).
fn apps_button() -> gtk::Button {
    let button = gtk::Button::with_label("Apps");
    button.set_has_frame(false);
    button.set_margin_start(10);
    button.connect_clicked(|_| toggle_vicinae());
    button
}

fn toggle_vicinae() {
    match gio::Subprocess::newv(
        &["vicinae".as_ref(), "toggle".as_ref()],
        gio::SubprocessFlags::NONE,
    ) {
        // Reaped when it exits.
        Ok(process) => process.wait_async(None::<&gio::Cancellable>, |_| {}),
        Err(err) => eprintln!("lux-shell: vicinae toggle: {err}"),
    }
}

/// The right end: tray icons from apps, the system status button, which
/// opens the command center, then the clock.
fn end() -> gtk::Box {
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    end.set_margin_end(10);
    end.append(&tray::area());
    end.append(&command_center::button());
    end.append(&clock::clock());
    end
}
