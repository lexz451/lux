//! lux-greeter: the image's login screen. greetd starts it through
//! `lux-login` (image/files/usr/libexec), in a Wayfire of its own, and starts
//! the session it asks for once it has ended. Any other end is a crash to
//! lux-login, which has another login screen for that.
//!
//! It runs before anyone has logged in, as a user of its own that can't read
//! anyone's home: the colors are Lux's, and the wallpaper is a copy that the
//! user's session left for it (backdrop.rs), or Lux's.

mod finger;
mod greetd;
mod login;
mod people;
mod picture;
mod rest;
mod sessions;
mod view;

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio::ApplicationHoldGuard;
use gtk::{gio, glib};
use lux_shell::monitors::PerMonitor;
use lux_shell::{account_view, decode, layouts, surface};

use crate::greetd::Greetd;
use crate::login::Login;
use crate::rest::Rest;

type Running = (Rc<Login>, Rc<PerMonitor<gtk::Window>>, ApplicationHoldGuard);

fn main() -> glib::ExitCode {
    // The process that decodes a user's picture.
    if let Some(code) = decode::decoder() {
        return code;
    }
    let greetd = match Greetd::connect() {
        Ok(greetd) => greetd,
        Err(err) => {
            eprintln!("lux-greeter: greetd: {err}");
            return glib::ExitCode::FAILURE;
        }
    };
    // Without a name on the bus: there's nothing to be unique in.
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let greetd = Cell::new(Some(greetd));
    let running: Rc<OnceCell<Running>> = Rc::default();
    app.connect_activate(glib::clone!(
        #[strong]
        running,
        move |app| {
            let Some(greetd) = greetd.take() else {
                return;
            };
            if !gtk4_layer_shell::is_supported() {
                eprintln!("lux-greeter: this compositor has no layer-shell support");
                app.quit();
                return;
            }
            // Also without any screen.
            let hold = app.hold();
            let (app, running) = (app.clone(), Rc::clone(&running));
            glib::spawn_future_local(async move {
                let (login, screens) = start(&app, greetd).await;
                let _ = running.set((login, screens, hold));
            });
        }
    ));
    app.run();
    if running.get().is_some_and(|(login, ..)| login.done()) {
        glib::ExitCode::SUCCESS
    } else {
        glib::ExitCode::FAILURE
    }
}

async fn start(app: &adw::Application, greetd: Greetd) -> (Rc<Login>, Rc<PerMonitor<gtk::Window>>) {
    account_view::load("blue");
    surface::add_css(view::CSS);
    let (layouts, options) = layouts::system().await.unwrap_or_else(|err| {
        eprintln!("lux-greeter: the system's keyboard layout: {err}");
        Default::default()
    });
    login::apply_layout(layouts.first(), &options);
    let people = people::all().await;
    let login = Login::new(app, greetd, people, sessions::all(), layouts);

    // The first picture there is to see is the right one.
    login.picture_ready().await;
    let rest = Rest::start();
    // For lux-login: this login screen works.
    let ready = RefCell::new(std::env::var_os("LUX_GREETER_READY").map(PathBuf::from));
    let screens = PerMonitor::follow(
        glib::clone!(
            #[strong]
            login,
            #[strong]
            app,
            move |monitor, _| {
                let window = view::open(&app, monitor, &login);
                rest.guard(&window);
                if let Some(ready) = ready.take()
                    && let Err(err) = std::fs::write(&ready, "")
                {
                    eprintln!("lux-greeter: {}: {err}", ready.display());
                }
                window
            }
        ),
        |window| window.destroy(),
    );
    (login, screens)
}
