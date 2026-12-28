//! lux-locker: a lock screen that looks like the login screen, on trial beside gtklock
//! (session/README.md, "Lock screen"). `session/lux-lock` starts it as
//! lux-lock.service. The compositor keeps the screen locked until this program says
//! otherwise (ext-session-lock), also when it crashes; lux-lock then starts gtklock.
//!
//! It ends with success only after unlocking: anything else is a crash to systemd,
//! which starts the next one.

mod check;
mod finger;
mod lock;
mod pam;
mod view;

use std::cell::Cell;
use std::os::unix::net::UnixDatagram;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4_session_lock::Instance;
use lux_shell::{account_view, decode};

use crate::lock::Lock;

/// PAM's rules for the password: gtklock's, which its package brings and
/// session/install-finger.sh changes.
const SERVICE: &str = "gtklock";
/// systemd ends this program when it hasn't been heard for so long: then it hangs, and
/// nobody could unlock.
const PATIENCE: Duration = Duration::from_secs(30);

const USAGE: &str = "\
usage: lux-locker [--finger-service NAME]
       lux-locker --nested DISPLAY [--service NAME] [--finger-service NAME]

It locks the screen. In a real session lux-lock starts it. To try it, --nested names
the display of the nested session it's started in: $WAYLAND_DISPLAY, with LUX_NESTED=1.";

fn main() -> glib::ExitCode {
    // The process that decodes the user's picture.
    if let Some(code) = decode::decoder() {
        return code;
    }
    // The password is in this program's memory for a moment: no copy of that on the
    // disk after a crash, and no other program may look into it.
    // SAFETY: it only sets this process's own mark.
    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) };
    // The process that asks PAM.
    if let Some(code) = check::child() {
        return code;
    }
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("lux-locker {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    let options = Options::parse(std::env::args().skip(1)).and_then(|options| {
        options.allowed(&Place::here())?;
        Ok(options)
    });
    match options {
        Ok(options) => run(options),
        Err(err) => {
            eprintln!("lux-locker: {err}\n{USAGE}");
            glib::ExitCode::from(2)
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    nested: Option<String>,
    service: Option<String>,
    finger_service: Option<String>,
}

/// Where this runs.
struct Place {
    real: bool,
    /// Started by systemd, which starts another one after a crash.
    unit: bool,
    nested: bool,
    /// $WAYLAND_DISPLAY.
    display: String,
}

impl Place {
    fn here() -> Place {
        Place {
            real: lux_shell::real_session(),
            unit: std::env::var_os("NOTIFY_SOCKET").is_some(),
            nested: std::env::var("LUX_NESTED").as_deref() == Ok("1"),
            display: std::env::var("WAYLAND_DISPLAY").unwrap_or_default(),
        }
    }
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
        let mut options = Options::default();
        while let Some(arg) = args.next() {
            let value = match arg.as_str() {
                "--nested" => &mut options.nested,
                "--service" => &mut options.service,
                "--finger-service" => &mut options.finger_service,
                _ => return Err(format!("unknown: {arg}")),
            };
            let given = args.next().filter(|given| !given.is_empty());
            *value = Some(given.ok_or(format!("{arg} needs a name"))?);
        }
        Ok(options)
    }

    /// A lock on the wrong display locks someone out of their work.
    fn allowed(&self, place: &Place) -> Result<(), &'static str> {
        match &self.nested {
            Some(_) if place.real || !place.nested => {
                Err("--nested is only for a nested session (LUX_NESTED=1)")
            }
            // A toolbox sees the real session's display too.
            Some(display) if *display != place.display => {
                Err("--nested isn't the display it's started in ($WAYLAND_DISPLAY)")
            }
            Some(_) => Ok(()),
            None if !place.real => Err("this isn't a real session (LUX_SESSION isn't 1)"),
            None if !place.unit => Err("lux-lock starts it: nobody would after a crash"),
            None if self.service.is_some() => Err("--service is only for --nested"),
            None => Ok(()),
        }
    }
}

fn run(options: Options) -> glib::ExitCode {
    // SAFETY: there are no other threads yet.
    unsafe {
        std::env::set_var("GDK_BACKEND", "wayland");
        // Whatever another program does, this one must start. GTK would wait for the
        // portal's answer about settings, and libadwaita too; GSettings has them. And
        // the password never goes through an input method.
        std::env::set_var("GDK_DEBUG", "no-portals");
        std::env::set_var("ADW_DISABLE_PORTAL", "1");
        std::env::set_var("GTK_IM_MODULE", "gtk-im-context-simple");
    }
    // Without a GtkApplication, which would ask the session's bus.
    if let Err(err) = adw::init() {
        eprintln!("lux-locker: {err}");
        return glib::ExitCode::FAILURE;
    }
    if !gtk4_session_lock::is_supported() {
        eprintln!("lux-locker: this compositor can't lock the screen");
        return glib::ExitCode::FAILURE;
    }

    let main_loop = glib::MainLoop::new(None, false);
    let unlocked = Rc::new(Cell::new(false));
    let instance = Instance::new();
    let service = options.service.unwrap_or(SERVICE.into());
    let lock = Lock::new(
        service,
        options.finger_service,
        glib::clone!(
            #[strong]
            instance,
            #[strong]
            unlocked,
            #[strong]
            main_loop,
            move || {
                // Once: the finger and the password may both be right. And never before
                // it's locked: this program would be gone, and the screen locked.
                if !instance.is_locked() {
                    return;
                }
                unlocked.set(true);
                // It returns once the compositor has it.
                instance.unlock();
                main_loop.quit();
            }
        ),
    );
    instance.connect_monitor(glib::clone!(
        #[strong]
        lock,
        move |instance, monitor| {
            instance.assign_window_to_monitor(&view::window(&lock), monitor);
        }
    ));
    instance.connect_locked(glib::clone!(
        #[strong]
        lock,
        move |_| {
            tell_systemd();
            lock.locked();
        }
    ));
    let quit = main_loop.clone();
    instance.connect_failed(move |_| {
        eprintln!("lux-locker: the compositor didn't lock the screen");
        quit.quit();
    });
    instance.connect_unlocked(glib::clone!(
        #[strong]
        unlocked,
        #[strong]
        main_loop,
        move |_| {
            if !unlocked.get() {
                eprintln!("lux-locker: the compositor ended the lock");
                main_loop.quit();
            }
        }
    ));
    // `lux-lock --unlock`. Not SIGTERM, which anything may send.
    glib_unix::unix_signal_add_local(
        libc::SIGUSR1,
        glib::clone!(
            #[strong]
            lock,
            move || {
                lock.unlock();
                glib::ControlFlow::Continue
            }
        ),
    );

    // First the lock, then how it looks: the first picture is drawn after this.
    if !instance.lock() {
        return glib::ExitCode::FAILURE;
    }
    let settings = gio::Settings::new("org.gnome.desktop.interface");
    account_view::load(&settings.string("accent-color"));
    account_view::add_css(view::CSS);
    lock.load_pictures();
    main_loop.run();
    match unlocked.get() {
        true => glib::ExitCode::SUCCESS,
        false => glib::ExitCode::FAILURE,
    }
}

/// The screen is locked, which `lux-lock --wait` waits for. From then on systemd hears
/// from this program regularly, or ends it.
fn tell_systemd() {
    let Some(path) = std::env::var_os("NOTIFY_SOCKET") else {
        return;
    };
    let say = move |text: String| {
        let socket = UnixDatagram::unbound();
        let said = socket.and_then(|socket| socket.send_to(text.as_bytes(), &path));
        if let Err(err) = said {
            eprintln!("lux-locker: systemd: {err}");
        }
    };
    say(format!("READY=1\nWATCHDOG_USEC={}", PATIENCE.as_micros()));
    glib::timeout_add_local(PATIENCE / 5, move || {
        say("WATCHDOG=1".into());
        glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Options, String> {
        Options::parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn locks_only_where_it_should() {
        let place = |real, unit, nested| Place {
            real,
            unit,
            nested,
            display: "wayland-9".into(),
        };
        let plain = parse("--finger-service touch").unwrap();
        assert!(plain.allowed(&place(true, true, false)).is_ok());
        // By hand, in a terminal of the real session or elsewhere.
        assert!(plain.allowed(&place(true, false, false)).is_err());
        assert!(plain.allowed(&place(false, true, true)).is_err());
        assert!(plain.allowed(&place(false, false, false)).is_err());

        let nested = parse("--nested wayland-9 --service test").unwrap();
        assert_eq!(nested.nested.as_deref(), Some("wayland-9"));
        assert!(nested.allowed(&place(false, false, true)).is_ok());
        assert!(nested.allowed(&place(false, false, false)).is_err());
        assert!(nested.allowed(&place(true, true, true)).is_err());
        // The real one's name, mistyped.
        let other = parse("--nested wayland-0").unwrap();
        assert!(other.allowed(&place(false, false, true)).is_err());
        // Other rules than the lock screen's would let anyone in.
        let other = parse("--service test").unwrap();
        assert!(other.allowed(&place(true, true, false)).is_err());
    }

    #[test]
    fn refuses_what_it_doesnt_know() {
        for line in ["--nested", "--unlock", "wayland-1", "--service"] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
