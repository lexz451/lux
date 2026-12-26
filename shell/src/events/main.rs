//! lux-events: the user's calendar events for the notification pane, read from
//! Evolution Data Server. A process of its own, so that a calendar can't hold up
//! or take down the notifications, and because it can't start where
//! Evolution Data Server isn't installed.
//!
//! It only waits until the pane asks for the first time (`src/events.rs`). Only then
//! it connects, which starts Evolution Data Server, up to 125 MB. That runs until the
//! session ends: it stays also when nobody is connected to it.

mod eds;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::events::{EVENTS_ID, EVENTS_PATH, Event};

use eds::Calendars;

/// A sync changes many events at once.
const SETTLE: Duration = Duration::from_millis(500);
/// Twice what a page of the calendar shows, in seconds. Longer spans are refused.
const LONGEST: i64 = 90 * 86400;

/// `List`: the events that touch the span from..to, as in `src/events.rs`.
const XML: &str = "
<node>
  <interface name='io.github.lexz451.Lux.Events'>
    <method name='List'>
      <arg name='from' type='x' direction='in'/>
      <arg name='to' type='x' direction='in'/>
      <arg name='events' type='a(sssxxbi)' direction='out'/>
    </method>
    <signal name='Changed'/>
  </interface>
</node>";

struct Service {
    bus: gio::DBusConnection,
    /// None until the pane asks.
    calendars: RefCell<Option<Calendars>>,
    change_waits: Cell<bool>,
}

fn main() -> glib::ExitCode {
    let app = gio::Application::builder()
        .application_id(EVENTS_ID)
        .build();
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-events: could not register: {err}");
        return glib::ExitCode::FAILURE;
    }
    if app.is_remote() {
        eprintln!("lux-events: already running on this D-Bus session bus");
        return glib::ExitCode::SUCCESS;
    }
    let Some(bus) = app.dbus_connection() else {
        eprintln!("lux-events: no D-Bus session bus");
        return glib::ExitCode::FAILURE;
    };
    if let Err(err) = serve(&bus) {
        eprintln!("lux-events: {err}");
        return glib::ExitCode::FAILURE;
    }
    app.connect_activate(|_| {});
    let _running = app.hold();
    app.run()
}

fn serve(bus: &gio::DBusConnection) -> Result<(), glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(EVENTS_ID).expect("interface in XML");
    let service = Rc::new(Service {
        bus: bus.clone(),
        calendars: RefCell::default(),
        change_waits: Cell::new(false),
    });
    bus.register_object(EVENTS_PATH, &interface)
        .method_call(move |_, _, _, _, _, arguments, invocation| {
            let (from, to): (i64, i64) = arguments.get().unwrap_or_default();
            match service.list(from, to) {
                Ok(events) => invocation.return_value(Some(&(events,).to_variant())),
                Err(err) => invocation.return_gerror(err),
            }
        })
        .build()?;
    Ok(())
}

impl Service {
    fn list(self: &Rc<Self>, from: i64, to: i64) -> Result<Vec<Event>, glib::Error> {
        if !(0..=LONGEST).contains(&to.saturating_sub(from)) {
            let error = gio::IOErrorEnum::InvalidArgument;
            return Err(glib::Error::new(error, "too long a span"));
        }
        let mut calendars = self.calendars.borrow_mut();
        let calendars = match &mut *calendars {
            Some(calendars) => calendars,
            none => {
                let this = Rc::downgrade(self);
                let changed = move || {
                    if let Some(this) = this.upgrade() {
                        this.changed();
                    }
                };
                none.insert(Calendars::connect(changed)?)
            }
        };
        Ok(calendars.list(from, to))
    }

    fn changed(self: &Rc<Self>) {
        if self.change_waits.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::timeout_add_local_once(SETTLE, move || {
            this.change_waits.set(false);
            let to = None;
            let told = this
                .bus
                .emit_signal(to, EVENTS_PATH, EVENTS_ID, "Changed", None);
            if let Err(err) = told {
                eprintln!("lux-events: {err}");
            }
        });
    }
}
