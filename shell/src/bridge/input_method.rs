//! Input methods, for what a keyboard layout alone can't type, such as Chinese:
//! IBus gets the active one of GNOME's input sources (lux_shell::layouts), and
//! while a layout is active the engine for that, which only puts accents
//! together. IBus and the Wayfire plugins it needs (PLUGINS) are only for who has
//! an input method in the list: with the plugins, GTK 4 has no dead keys unless
//! IBus runs. For the same reason both stay until logging out once they're there.
//!
//! IBus needs `use-system-keyboard-layout` in org.freedesktop.ibus.general
//! (session/21_lux-ibus.gschema.override): without it those engines bring their
//! own layout.

use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::{layouts, real_session, wayfire};

/// IBus's name, on the session's bus and on the one it runs itself, where
/// everything else is.
const NAME: &str = "org.freedesktop.IBus";
const PATH: &str = "/org/freedesktop/IBus";
/// Runs this program (session/systemd).
const UNIT: &str = "lux-ibus.service";
const PROGRAM: &str = "/usr/libexec/ibus-ui-gtk3";
/// Wayfire's own, and Lux's for passwords and X11 programs, in this order.
const PLUGINS: [&str; 2] = ["input-method-v1", "lux-input-method"];

/// IBus's engines for layouts, and the one for a layout it has none for.
const ENGINES: &str = "/usr/share/ibus/component/simple.xml";
const US: &str = "xkb:us::eng";

/// An engine's program takes a moment to start, and IBus drops the request if
/// the focus moves meanwhile.
const RETRY: Duration = Duration::from_millis(500);
const RETRIES: u32 = 10;
/// Between two changes: IBus's panel asks for the engine at each, and ends itself
/// if that's another one by then. Also before correcting what IBus changed.
const SETTLE: Duration = Duration::from_millis(100);
/// In milliseconds.
const PATIENCE: i32 = 5000;

struct InputMethod {
    settings: gio::Settings,
    /// Whether IBus was started for this session.
    started: Cell<bool>,
    /// To IBus's own bus, while it's there.
    connection: RefCell<Option<gio::DBusConnection>>,
    /// What IBus has, as far as it's known.
    engine: RefCell<Option<String>>,
    /// The last one for a layout it had: an input method gets its letters
    /// from that, not from Wayfire's layout.
    letters: RefCell<Option<String>>,
    busy: Cell<bool>,
}

/// Runs until the process ends.
pub async fn run() {
    let this = Rc::new(InputMethod {
        settings: gio::Settings::new(layouts::SCHEMA),
        started: Cell::new(false),
        connection: RefCell::default(),
        engine: RefCell::default(),
        letters: RefCell::default(),
        busy: Cell::new(false),
    });
    let changed = Rc::clone(&this);
    this.settings
        .connect_changed(None, move |_, _| changed.update());
    let (came, gone) = (Rc::clone(&this), Rc::clone(&this));
    // Also when it was started again after a crash: it has forgotten all.
    let _watch = gio::bus_watch_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameWatcherFlags::NONE,
        move |_, _, _| {
            let this = Rc::clone(&came);
            glib::spawn_future_local(async move { this.connect().await });
        },
        move |_, _| {
            gone.connection.take();
        },
    );
    this.update();
    std::future::pending::<()>().await;
}

impl InputMethod {
    async fn connect(self: &Rc<Self>) {
        for _ in 0..RETRIES {
            match connection().await {
                Ok(connection) => {
                    self.follow(&connection);
                    first_engine(&connection).await;
                    if connection.is_closed() {
                        return;
                    }
                    self.connection.replace(Some(connection));
                    self.engine.take();
                    self.letters.take();
                    self.update();
                    return;
                }
                // Its name comes a little before its address.
                Err(_) => glib::timeout_future(RETRY).await,
            }
        }
        eprintln!("lux-bridge: can't connect to IBus");
    }

    /// IBus may go back to another engine, as when a window opens while one is
    /// still starting.
    fn follow(self: &Rc<Self>, connection: &gio::DBusConnection) {
        let this = Rc::downgrade(self);
        let subscription = connection.subscribe_to_signal(
            Some(NAME),
            Some(NAME),
            Some("GlobalEngineChanged"),
            Some(PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let (Some(this), Some((name,))) =
                    (this.upgrade(), signal.parameters.get::<(String,)>())
                else {
                    return;
                };
                if name.starts_with("xkb:") {
                    this.letters.replace(Some(name.clone()));
                }
                this.engine.replace(Some(name));
                glib::timeout_add_local_once(SETTLE, move || this.update());
            },
        );
        // For as long as the connection.
        std::mem::forget(subscription);
    }

    fn update(self: &Rc<Self>) {
        self.start();
        if !self.busy.replace(true) {
            let this = Rc::clone(self);
            glib::spawn_future_local(async move {
                this.apply().await;
                this.busy.set(false);
            });
        }
    }

    /// The plugins first, so that no password's key gets to IBus without them.
    fn start(&self) {
        if self.started.get()
            || !real_session()
            || !layouts::has_input_method(&self.settings)
            || !Path::new(PROGRAM).exists()
        {
            return;
        }
        match load_plugins() {
            Ok(()) => {
                self.started.set(true);
                glib::spawn_future_local(start_unit());
            }
            // Tried again at the next change.
            Err(err) => eprintln!("lux-bridge: input method plugins: {err}"),
        }
    }

    /// Until IBus has what is active now, which may change meanwhile. Never sets
    /// what it has: that would drop what is being typed.
    async fn apply(&self) {
        let mut failures = 0;
        loop {
            let Some(connection) = self.connection.borrow().clone() else {
                return;
            };
            let letters = layouts::layout(&self.settings)
                .and_then(|layout| {
                    let engines = std::fs::read_to_string(ENGINES).ok()?;
                    engine_for(&engines, &layout)
                })
                .unwrap_or_else(|| US.to_owned());
            let has_letters = self.letters.borrow().as_ref() == Some(&letters);
            let wanted = match layouts::input_method(&self.settings) {
                Some(name) if has_letters => name,
                _ => letters.clone(),
            };
            if self.engine.borrow().as_ref() == Some(&wanted) {
                return;
            }
            match set_engine(&connection, &wanted).await {
                Ok(()) => {
                    if wanted == letters {
                        self.letters.replace(Some(letters));
                    }
                    self.engine.replace(Some(wanted));
                    glib::timeout_future(SETTLE).await;
                }
                Err(err) => {
                    failures += 1;
                    if failures > RETRIES {
                        eprintln!("lux-bridge: input method {wanted}: {err}");
                        return;
                    }
                    glib::timeout_future(RETRY).await;
                }
            }
        }
    }
}

/// To the bus IBus runs for its clients.
async fn connection() -> Result<gio::DBusConnection, glib::Error> {
    let args = ["ibus", "address"].map(OsStr::new);
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE;
    let process = gio::Subprocess::newv(&args, flags)?;
    let (address, _) = process.communicate_utf8_future(None).await?;
    let connection = gio::DBusConnection::for_address_future(
        address.unwrap_or_default().trim(),
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
    )
    .await?;
    connection.set_exit_on_close(false);
    Ok(connection)
}

/// Until IBus has set an engine by itself, as its panel does when it starts. One
/// set meanwhile cancels that, and the panel then crashes at its first list of
/// candidates (IBus 1.5.35). Without the panel there may never be one.
async fn first_engine(connection: &gio::DBusConnection) {
    for _ in 0..RETRIES {
        let call = connection.call_future(
            Some(NAME),
            PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(NAME, "GlobalEngine").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            PATIENCE,
        );
        if call.await.is_ok() || connection.is_closed() {
            return;
        }
        glib::timeout_future(RETRY).await;
    }
}

async fn set_engine(connection: &gio::DBusConnection, name: &str) -> Result<(), glib::Error> {
    let call = connection.call_future(
        Some(NAME),
        PATH,
        NAME,
        "SetGlobalEngine",
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        PATIENCE,
    );
    call.await.map(|_| ())
}

/// Wayfire keeps the list when it reads its config file again.
fn load_plugins() -> io::Result<()> {
    let (plugins, _) = wayfire::option("core/plugins")?;
    match with_plugins(&plugins) {
        Some(plugins) => wayfire::set_options(&[("core/plugins", &plugins)]),
        None => Ok(()),
    }
}

/// The list with PLUGINS at its end, unless it has them.
fn with_plugins(list: &str) -> Option<String> {
    let mut names: Vec<&str> = list.split_whitespace().collect();
    let before = names.len();
    for plugin in PLUGINS {
        if !names.contains(&plugin) {
            names.push(plugin);
        }
    }
    (names.len() > before).then(|| names.join(" "))
}

/// IBus's name for a layout ends with a language, which GNOME's doesn't have:
/// "xkb:es:nodeadkeys:spa" for "es+nodeadkeys". The first one will do.
fn engine_for(engines: &str, layout: &layouts::Source) -> Option<String> {
    let (name, variant) = layouts::parts(layout);
    let start = format!("xkb:{name}:{variant}:");
    engines
        .lines()
        .filter_map(|line| line.trim().strip_prefix("<name>")?.strip_suffix("</name>"))
        .find(|engine| engine.starts_with(&start))
        .map(str::to_owned)
}

async fn start_unit() {
    let args = ["systemctl", "--user", "start", "--no-block", UNIT].map(OsStr::new);
    let result = match gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE) {
        Ok(process) => process.wait_check_future().await,
        Err(err) => Err(err),
    };
    if let Err(err) = result {
        eprintln!("lux-bridge: start {UNIT}: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_plugins_once() {
        let list = with_plugins("alpha  ipc").unwrap();
        assert_eq!(list, "alpha ipc input-method-v1 lux-input-method");
        assert_eq!(with_plugins(&list), None);
        assert_eq!(
            with_plugins("input-method-v1 ipc").as_deref(),
            Some("input-method-v1 ipc lux-input-method")
        );
    }

    #[test]
    fn finds_the_engine_for_a_layout() {
        let engines = "<engine>\n  <name>xkb:de:nodeadkeys:deu</name>\n\
            <name>xkb:de::deu</name>\n<name>xkb:us:altgr-intl:eng</name>\n\
            <name>xkb:us:altgr-intl:fra</name>\n</engine>";
        let engine = |name: &str| engine_for(engines, &("xkb".to_owned(), name.to_owned()));
        assert_eq!(engine("de").as_deref(), Some("xkb:de::deu"));
        assert_eq!(
            engine("de+nodeadkeys").as_deref(),
            Some("xkb:de:nodeadkeys:deu")
        );
        assert_eq!(
            engine("us+altgr-intl").as_deref(),
            Some("xkb:us:altgr-intl:eng")
        );
        assert_eq!(engine("d"), None);
    }
}
