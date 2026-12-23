//! Power actions for the command center: suspend, restart, power off and log
//! out, as rows of its power page, and locking the screen.
//!
//! Suspend, restart and power off go to systemd-logind (`lux_shell::logind`),
//! only in a real Lux session.
//!
//! What ends the apps asks first when a window is open. Log Out does too.
//!
//! Any program can hold them off with an inhibitor ("a download is running").
//! Then the row says who does, and choosing it asks first, with the reasons.
//! Going ahead skips the inhibitors that block, not those that only delay:
//! the lock screen still comes up before the computer sleeps.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::logind::{self, ACTIONS, Action, Can};
use lux_shell::wayfire;

use crate::command_center::{Refresh, Row};
use crate::dialog;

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
                glib::spawn_future_local(request(action, can_skip.get()));
            }
        ));
        refreshes.push(Rc::new(move || {
            glib::spawn_future_local(update(action, row.clone(), Rc::clone(&can_skip)));
        }));
    }

    let log_out = Row::new("system-log-out-symbolic", "Log Out");
    log_out.button.connect_clicked(move |_| {
        close();
        if windows_open() {
            ask_to_close("Log Out", Box::new(log_out_now));
        } else {
            log_out_now();
        }
    });
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page.append(&log_out.button);
    let refresh = move || refreshes.iter().for_each(|refresh| refresh());
    (page, Rc::new(refresh))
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

fn ask_to_close(name: &str, go_ahead: Box<dyn Fn()>) {
    let text = "This closes all open apps. Anything you haven't saved is lost.";
    dialog::show(&format!("{name}?"), text, &[], Some((name, go_ahead)));
}

pub fn can_lock() -> bool {
    glib::find_program_in_path("gtklock").is_some()
}

/// Lock the screen with session/lux-lock, as Super+L does.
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

/// Do it, or ask first if something blocks it or it would close windows. What
/// blocks it is looked up again: it may have changed since the page opened.
async fn request(action: &'static Action, can_skip: bool) {
    let blockers = match logind::blockers(action).await {
        Ok(blockers) => blockers,
        // Then logind itself says no, if something does.
        Err(err) => {
            eprintln!("lux-shell: power: ListInhibitors: {err}");
            Vec::new()
        }
    };
    let name = action.label;
    let closes_apps = action.ends_apps() && windows_open();
    if blockers.is_empty() {
        if closes_apps {
            ask_to_close(name, Box::new(|| perform(action, false)));
        } else {
            perform(action, false);
        }
        return;
    }
    let title = format!("{name} Is Blocked");
    if can_skip {
        let go_ahead: Box<dyn Fn()> = Box::new(|| perform(action, true));
        let text = if closes_apps {
            "Going ahead closes all open apps, without saving, and may interrupt this:"
        } else {
            "Going ahead may interrupt this:"
        };
        let label = format!("{name} Anyway");
        dialog::show(&title, text, &blockers, Some((&label, go_ahead)));
    } else {
        let text = "It isn't possible until this ends:";
        dialog::show(&title, text, &blockers, None);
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
