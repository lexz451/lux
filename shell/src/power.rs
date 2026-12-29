//! Power actions for the command center: suspend, restart, power off and log
//! out, as rows of its power page, and locking the screen.
//!
//! Suspend, restart and power off go to systemd-logind (`lux_shell::logind`),
//! only in a real Lux session.
//!
//! A right click on the panel's status button has the same in a menu.
//!
//! What ends the apps asks first when a window is open. Log Out does too. Then
//! the apps are asked to close (`closing`), and it goes on once they have.
//!
//! The power button (`power_key`), Ctrl+Alt+Backspace and the launcher always
//! ask: a key is pressed by mistake more easily.
//!
//! Any program can hold them off with an inhibitor ("a download is running").
//! Then the row says who does, and choosing it asks first, with the reasons.
//! Going ahead skips the inhibitors that block, not those that only delay:
//! the lock screen still comes up before the computer sleeps.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::logind::{self, ACTIONS, Action, Can};
use lux_shell::{APP_ID, locked, own_settings, settings_app, wayfire};

use crate::command_center::{Refresh, Row};
use crate::{closing, dialog};

const LOG_OUT: &str = "Log Out";
/// The app's action that asks for one of `WORDS`.
const END_ACTION: &str = "end";
/// How long the panel may take to answer: it can be busy when the session starts.
const ANSWER: Duration = Duration::from_secs(5);
/// A second Ctrl+Alt+Backspace sooner than this is still the first: nobody has
/// read the question yet.
const READ: Duration = Duration::from_secs(1);

/// What is asked about or waits for the apps, its window, and since when.
type Open = (&'static str, glib::WeakRef<gtk::Window>, Instant);

thread_local! {
    /// One at a time.
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// The power page's rows. `close` closes the command center.
pub fn page(close: Rc<dyn Fn()>) -> (gtk::Box, Refresh) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let mut refreshes: Vec<Refresh> = Vec::new();
    for action in &ACTIONS {
        let row = Row::new(action.icon, action.label);
        // Until logind has answered.
        row.button.set_sensitive(false);
        let can_skip = Rc::new(Cell::new(true));
        page.append(&row.button);
        row.button.connect_clicked(glib::clone!(
            #[strong]
            close,
            #[strong]
            can_skip,
            move |_| {
                close();
                glib::spawn_future_local(request(action, can_skip.get(), false));
            }
        ));
        refreshes.push(Rc::new(move || {
            glib::spawn_future_local(update(action, row.clone(), Rc::clone(&can_skip)));
        }));
    }

    let log_out = Row::new("system-log-out-symbolic", LOG_OUT);
    log_out.button.connect_clicked(move |_| {
        close();
        ask(LOG_OUT, false, Rc::new(log_out_now));
    });
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page.append(&log_out.button);
    let refresh = move || refreshes.iter().for_each(|refresh| refresh());
    (page, Rc::new(refresh))
}

/// The same for a menu: Settings, locking, and the page's rows. Its actions are in
/// the group "power". The function reads again what's possible, before it opens.
pub fn menu() -> (gio::Menu, gio::SimpleActionGroup, Refresh) {
    let (menu, group) = (gio::Menu::new(), gio::SimpleActionGroup::new());
    let add = |section: &gio::Menu, name: &str, label: &str, f: Rc<dyn Fn()>| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(move |_, _| f());
        group.add_action(&action);
        let item = gio::MenuItem::new(Some(label), Some(&format!("power.{name}")));
        // Gone when it isn't possible, as in the command center.
        item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
        section.append_item(&item);
        action
    };
    let sections = [(); 4].map(|()| gio::Menu::new());
    let settings = add(
        &sections[0],
        "settings",
        "Settings",
        Rc::new(settings_app::launch),
    );
    let lock = add(&sections[1], "lock", "Lock", Rc::new(lock_screen));
    let mut checks: Vec<(gio::SimpleAction, &'static Action)> = Vec::new();
    for action in &ACTIONS {
        let (section, dots) = match action.ends_apps() {
            true => (&sections[2], "\u{2026}"),
            false => (&sections[1], ""),
        };
        let label = format!("{}{dots}", action.label);
        let choose = move || {
            glib::spawn_future_local(choose(action, false));
        };
        let shown = add(section, action.method, &label, Rc::new(choose));
        checks.push((shown, action));
    }
    // Always possible: it asks nobody.
    let log_out = || ask(LOG_OUT, false, Rc::new(log_out_now));
    add(
        &sections[3],
        "log-out",
        &format!("{LOG_OUT}\u{2026}"),
        Rc::new(log_out),
    );
    for section in &sections {
        menu.append_section(None, section);
    }
    let refresh = move || {
        settings.set_enabled(settings_app::find().is_some());
        lock.set_enabled(can_lock());
        for (shown, action) in &checks {
            let (shown, action) = (shown.clone(), *action);
            glib::spawn_future_local(async move {
                // Without an answer it stays: choosing it says what's wrong.
                let can = logind::can(action).await;
                shown.set_enabled(!matches!(can, Ok(Can::Missing | Can::Forbidden)));
            });
        }
    };
    (menu, group, Rc::new(refresh))
}

/// End the compositor this panel runs in (wayland-logout finds it from
/// WAYLAND_DISPLAY), and with it the session. Nested, that is only the nested
/// window.
fn log_out_now() {
    if let Err(err) = std::process::Command::new("wayland-logout").spawn() {
        eprintln!("lux-shell: power: wayland-logout: {err}");
    }
}

/// Without an answer from Wayfire, as if there were some: better one question
/// too many than lost work.
fn windows_open() -> bool {
    wayfire::has_windows().unwrap_or_else(|err| {
        eprintln!("lux-shell: power: the open windows: {err}");
        true
    })
}

/// Ask before `then` ends the session. With no app open nothing is lost: then it
/// only asks for a `key`.
fn ask(name: &'static str, key: bool, then: Rc<dyn Fn()>) {
    let text = match windows_open() {
        true => "This closes all open apps. Those with unsaved work can ask you first.",
        false if key => "No app is open.",
        false => return close_apps(name, then),
    };
    let go_ahead = Box::new(move || close_apps(name, Rc::clone(&then)));
    keep(
        name,
        dialog::show(&format!("{name}?"), text, &[], Some((name, go_ahead))),
    );
}

/// Have the apps close, then end the session.
fn close_apps(name: &'static str, then: Rc<dyn Fn()>) {
    let go_on = Rc::clone(&then);
    match closing::start(Box::new(move || go_on())) {
        Ok(card) => keep(name, card),
        // There must always be a way out.
        Err(err) => {
            eprintln!("lux-shell: power: asking the windows to close: {err}");
            let text = "The open apps can't be asked to close. Anything you haven't saved is lost.";
            let go_ahead = Box::new(move || then());
            keep(
                name,
                dialog::show(
                    &format!("{name}?"),
                    text,
                    &[],
                    Some(("Close Anyway", go_ahead)),
                ),
            );
        }
    }
}

/// Remember this window, and close the last one.
fn keep(name: &'static str, window: gtk::Window) {
    let last = OPEN.replace(Some((name, window.downgrade(), Instant::now())));
    if let Some(last) = last.and_then(|(_, last, _)| last.upgrade()) {
        last.destroy();
    }
}

/// The question or the card that is open, and for how long.
fn open() -> Option<(&'static str, Duration)> {
    OPEN.with_borrow(|open| {
        let (name, window, since) = open.as_ref()?;
        window.upgrade().map(|_| (*name, since.elapsed()))
    })
}

/// The power button was pressed. While something is open already, nothing.
pub async fn power_key() {
    if open().is_none() {
        ask_for(logind::POWER_OFF).await;
    }
}

/// Ask in any case, also when nothing would be lost.
async fn ask_for(action: &'static Action) {
    choose(action, true).await;
}

/// `request`, for what doesn't know yet whether what blocks it can be skipped.
async fn choose(action: &'static Action, key: bool) {
    let can = logind::can(action).await;
    let can_skip = !matches!(can, Ok(Can::Yes { skip: false }));
    request(action, can_skip, key).await;
}

/// What `lux-shell` can be told to ask for: `leave` is Ctrl+Alt+Backspace
/// (session/wayfire.ini), the others the launcher's commands (theme/generate.py).
pub const WORDS: [&str; 4] = ["leave", "log-out", "restart", "power-off"];

/// Add the app's action for them.
pub fn install(app: &adw::Application) {
    let action = gio::SimpleAction::new(END_ACTION, Some(glib::VariantTy::STRING));
    action.connect_activate(|_, word| {
        match word.and_then(|word| word.str()) {
            Some("leave") => match open() {
                Some((LOG_OUT, open)) if open < READ => {}
                // The second press, or no patience with the apps.
                Some((LOG_OUT, _)) => log_out_now(),
                _ => ask(LOG_OUT, true, Rc::new(log_out_now)),
            },
            Some("log-out") => ask(LOG_OUT, true, Rc::new(log_out_now)),
            Some("restart") => drop(glib::spawn_future_local(ask_for(logind::RESTART))),
            Some("power-off") => drop(glib::spawn_future_local(ask_for(logind::POWER_OFF))),
            _ => {}
        }
    });
    app.add_action(&action);
}

/// `lux-shell leave` and the like, a process of its own: have the running panel
/// ask. When that doesn't answer, `leave` ends the session.
pub fn tell(word: &str) -> glib::ExitCode {
    if !own_settings() {
        eprintln!("lux-shell: {word}: not in a Lux session, doing nothing");
        return glib::ExitCode::FAILURE;
    }
    // As Wayfire's own key: the lock screen can't be left with it.
    if locked() {
        return glib::ExitCode::SUCCESS;
    }
    let answer = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|bus| {
        let platform = HashMap::<String, glib::Variant>::new();
        bus.call_sync(
            Some(APP_ID),
            &format!("/{}", APP_ID.replace('.', "/")),
            "org.gtk.Actions",
            "Activate",
            Some(&(END_ACTION, vec![word.to_variant()], platform).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            ANSWER.as_millis() as i32,
            gio::Cancellable::NONE,
        )
    });
    let Err(err) = answer else {
        return glib::ExitCode::SUCCESS;
    };
    eprintln!("lux-shell: {word}: no answer from the panel: {err}");
    if word == "leave" {
        log_out_now();
    }
    glib::ExitCode::FAILURE
}

pub fn can_lock() -> bool {
    glib::find_program_in_path("gtklock").is_some()
}

/// Lock the screen with session/lux-lock, as its shortcut does.
pub fn lock_screen() {
    if !crate::real_session() {
        eprintln!("lux-shell: power: would lock the screen, but LUX_SESSION isn't 1");
        return;
    }
    match gio::Subprocess::newv(&["lux-lock".as_ref()], gio::SubprocessFlags::NONE) {
        // Reaped when it exits.
        Ok(process) => process.wait_async(None::<&gio::Cancellable>, |_| {}),
        Err(err) => eprintln!("lux-shell: power: lux-lock: {err}"),
    }
}

/// Read again whether the action is possible, and what blocks it.
async fn update(action: &'static Action, row: Row, can_skip: Rc<Cell<bool>>) {
    let can = match logind::can(action).await {
        Ok(can) => can,
        Err(err) => {
            eprintln!("lux-shell: power: Can{}: {err}", action.method);
            row.button.set_sensitive(false);
            row.set_subtitle("The system's login service doesn't answer");
            return;
        }
    };
    row.button.set_visible(can != Can::Missing);
    row.button.set_sensitive(matches!(can, Can::Yes { .. }));
    let Can::Yes { skip } = can else {
        row.set_subtitle("Not allowed for this user");
        return;
    };
    can_skip.set(skip);
    let blockers = logind::blockers(action).await.unwrap_or_default();
    row.set_subtitle(&match blockers.as_slice() {
        [] => String::new(),
        [one] => format!("Blocked by {}", one.who),
        more => format!("Blocked by {} programs", more.len()),
    });
}

/// Do it, or ask first if something blocks it, it would close windows or it's
/// for a `key`. What blocks it is looked up again: it may have changed since the
/// page opened.
async fn request(action: &'static Action, can_skip: bool, key: bool) {
    let blockers = match logind::blockers(action).await {
        Ok(blockers) => blockers,
        // Then logind itself says no, if something does.
        Err(err) => {
            eprintln!("lux-shell: power: ListInhibitors: {err}");
            Vec::new()
        }
    };
    let name = action.label;
    if blockers.is_empty() {
        if action.ends_apps() {
            ask(name, key, Rc::new(|| perform(action, false)));
        } else {
            perform(action, false);
        }
        return;
    }
    let title = format!("{name} Is Blocked");
    if can_skip {
        let go_ahead: Box<dyn Fn()> = match action.ends_apps() {
            true => Box::new(|| close_apps(name, Rc::new(|| perform(action, true)))),
            false => Box::new(|| perform(action, true)),
        };
        let text = if action.ends_apps() && windows_open() {
            "Going ahead closes all open apps, and may interrupt this:"
        } else {
            "Going ahead may interrupt this:"
        };
        let label = format!("{name} Anyway");
        keep(
            name,
            dialog::show(&title, text, &blockers, Some((&label, go_ahead))),
        );
    } else {
        let text = "It isn't possible until this ends:";
        keep(name, dialog::show(&title, text, &blockers, None));
    }
}

fn perform(action: &'static Action, skip: bool) {
    glib::spawn_future_local(async move {
        let Err(mut err) = logind::perform(action, skip).await else {
            return;
        };
        eprintln!("lux-shell: power: {}: {err}", action.method);
        // Refused after the password window was closed: the user knows.
        if !err.matches(gio::DBusError::AccessDenied) {
            gio::DBusError::strip_remote_error(&mut err);
            let title = format!("{} Didn't Work", action.label);
            dialog::show(&title, &logind::one_line(err.message(), 300), &[], None);
        }
    });
}
