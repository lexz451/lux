//! Power actions for the command center: suspend, restart, power off and log
//! out, as rows of its power page, and locking the screen.
//!
//! Suspend, restart and power off go to systemd-logind. They only do so in a
//! real Lux session, where `session/lux-session` sets `LUX_SESSION=1`: nested
//! runs share the host's system bus, and must never power off the host.
//! Elsewhere they print what they would have done.
//!
//! Any program can hold them off with an inhibitor ("a download is running").
//! Then the row says who does, and choosing it asks first, with the reasons.
//! Going ahead skips the inhibitors that block, not those that only delay:
//! the lock screen still comes up before the computer sleeps.

use std::cell::Cell;
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::command_center::{Refresh, Row};
use crate::dbus;
use crate::dialog::{self, Reason};

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";

/// `SD_LOGIND_SKIP_INHIBITORS`, since systemd 257: for the methods that end
/// in `WithFlags`.
const SKIP_INHIBITORS: u64 = 1 << 4;

/// Its method in logind, whose name also makes `Can…` and `…WithFlags`.
struct Action {
    label: &'static str,
    icon: &'static str,
    method: &'static str,
    /// What inhibitors call it.
    what: &'static str,
}

const ACTIONS: [Action; 3] = [
    Action {
        label: "Suspend",
        icon: "weather-clear-night-symbolic",
        method: "Suspend",
        what: "sleep",
    },
    Action {
        label: "Restart",
        icon: "system-reboot-symbolic",
        method: "Reboot",
        what: "shutdown",
    },
    Action {
        label: "Power Off",
        icon: "system-shutdown-symbolic",
        method: "PowerOff",
        what: "shutdown",
    },
];

/// The power page's rows. `close` closes the command center.
pub fn page(close: Rc<dyn Fn()>) -> (gtk::Box, Refresh) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 2);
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
        // Ends the compositor this panel runs in (wayland-logout finds it
        // from WAYLAND_DISPLAY), and with it the session. Nested, that is
        // only the nested window.
        if let Err(err) = std::process::Command::new("wayland-logout").spawn() {
            eprintln!("lux-shell: power: wayland-logout: {err}");
        }
    });
    page.append(&log_out.button);
    let refresh = move || refreshes.iter().for_each(|refresh| refresh());
    (page, Rc::new(refresh))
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
    let locker = glib::home_dir().join(".local/bin/lux-lock");
    match gio::Subprocess::newv(&[locker.as_os_str()], gio::SubprocessFlags::NONE) {
        // Reaped when it exits.
        Ok(process) => process.wait_async(None::<&gio::Cancellable>, |_| {}),
        Err(err) => eprintln!("lux-shell: power: lux-lock: {err}"),
    }
}

/// What logind says about an action.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Can {
    /// Yes, maybe after a password or by skipping what blocks it. False when
    /// this user may not skip that.
    Yes { skip: bool },
    /// The computer can't do it.
    Missing,
    /// This user may not.
    Forbidden,
}

/// The answers of `CanSuspend` and the like, as systemd 262 documents them
/// (org.freedesktop.login1(5)). Passwords are asked for by the session's
/// polkit agent (lux-polkit.service).
fn can(answer: &str) -> Can {
    match answer {
        // "inhibited": allowed, but something blocks it, and skipping that
        // takes a password. With "challenge", something may block it too.
        "yes" | "challenge" | "inhibited" => Can::Yes { skip: true },
        "inhibitor-blocked" | "challenge-inhibitor-blocked" => Can::Yes { skip: false },
        "na" => Can::Missing,
        // "no", and whatever a later version adds.
        _ => Can::Forbidden,
    }
}

/// Read again whether the action is possible, and what blocks it.
async fn update(action: &'static Action, row: Row, can_skip: Rc<Cell<bool>>) {
    let method = format!("Can{}", action.method);
    let answer = match call(&method, None, gio::DBusCallFlags::NONE).await {
        Ok(reply) => reply.get::<(String,)>().map(|(answer,)| answer),
        Err(err) => {
            eprintln!("lux-shell: power: {method}: {err}");
            row.button.set_sensitive(false);
            row.set_subtitle("The system's login service doesn't answer");
            return;
        }
    };
    let can = can(answer.as_deref().unwrap_or_default());
    row.button.set_visible(can != Can::Missing);
    row.button.set_sensitive(matches!(can, Can::Yes { .. }));
    let Can::Yes { skip } = can else {
        row.set_subtitle("Not allowed for this user");
        return;
    };
    can_skip.set(skip);
    let blockers = blockers(action).await.unwrap_or_default();
    row.set_subtitle(&match blockers.as_slice() {
        [] => String::new(),
        [one] => format!("Blocked by {}", one.who),
        more => format!("Blocked by {} programs", more.len()),
    });
}

/// Do it, or ask first if something blocks it. That's looked up again: it
/// may have changed since the page opened.
async fn request(action: &'static Action, can_skip: bool) {
    let blockers = match blockers(action).await {
        Ok(blockers) => blockers,
        // Then logind itself says no, if something does.
        Err(err) => {
            eprintln!("lux-shell: power: ListInhibitors: {err}");
            Vec::new()
        }
    };
    if blockers.is_empty() {
        // `true`: interactive, so polkit may ask for a password.
        perform(action, action.method.into(), (true,).to_variant());
        return;
    }
    let name = action.label;
    let title = format!("{name} Is Blocked");
    if can_skip {
        let go_ahead: Box<dyn Fn()> = Box::new(|| {
            let method = format!("{}WithFlags", action.method);
            perform(action, method, (SKIP_INHIBITORS,).to_variant());
        });
        let text = "Going ahead may interrupt this:";
        let label = format!("{name} Anyway");
        dialog::show(&title, text, &blockers, Some((&label, go_ahead)));
    } else {
        let text = "It isn't possible until this ends:";
        dialog::show(&title, text, &blockers, None);
    }
}

fn perform(action: &'static Action, method: String, args: glib::Variant) {
    if !crate::real_session() {
        eprintln!("lux-shell: power: would call logind {method}, but LUX_SESSION isn't 1");
        return;
    }
    glib::spawn_future_local(async move {
        let flags = gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION;
        let Err(err) = call(&method, Some(&args), flags).await else {
            return;
        };
        eprintln!("lux-shell: power: {method}: {err}");
        // Refused after the password window was closed: the user knows.
        if !err.matches(gio::DBusError::AccessDenied) {
            let mut err = err;
            gio::DBusError::strip_remote_error(&mut err);
            let title = format!("{} Didn't Work", action.label);
            dialog::show(&title, &one_line(err.message(), 300), &[], None);
        }
    });
}

/// An inhibitor in `ListInhibitors`: what, who, why, mode, user ID, process ID.
type Inhibitor = (String, String, String, String, u32, u32);

/// The programs that block the action.
async fn blockers(action: &Action) -> Result<Vec<Reason>, glib::Error> {
    let reply = call("ListInhibitors", None, gio::DBusCallFlags::NONE).await?;
    let all = reply
        .get::<(Vec<Inhibitor>,)>()
        .map(|(all,)| all)
        .unwrap_or_default();
    let me = std::fs::metadata("/proc/self").map_or(0, |process| process.uid());
    Ok(all
        .into_iter()
        .filter(|inhibitor| blocks(inhibitor, action.what, me))
        .map(|(_, who, why, _, user, _)| {
            let who = match one_line(&who, 60) {
                who if who.is_empty() => "A program".into(),
                who => who,
            };
            Reason {
                who: match user_name(user).filter(|_| user != me) {
                    Some(user) => format!("{who} (user {user})"),
                    None => who,
                },
                why: one_line(&why, 200),
            }
        })
        .collect())
}

/// "delay" ones only get a few seconds, and "block-weak" ones don't hold for
/// the user they belong to.
fn blocks((whats, _, _, mode, user, _): &Inhibitor, what: &str, me: u32) -> bool {
    whats.split(':').any(|one| one == what)
        && (mode == "block" || (mode == "block-weak" && *user != me))
}

fn user_name(id: u32) -> Option<String> {
    let users = std::fs::read_to_string("/etc/passwd").ok()?;
    users.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        (fields.nth(1)? == id.to_string()).then(|| name.to_owned())
    })
}

/// Text from another program: on one line, and not too long.
fn one_line(text: &str, max: usize) -> String {
    let text = text.replace(char::is_control, " ");
    text.trim().chars().take(max).collect()
}

async fn call(
    method: &str,
    args: Option<&glib::Variant>,
    flags: gio::DBusCallFlags,
) -> Result<glib::Variant, glib::Error> {
    let manager = dbus::system_proxy(LOGIND, LOGIND_PATH, MANAGER_IFACE).await?;
    // As long as it takes to type a password.
    manager.call_future(method, args, flags, i32::MAX).await
}

#[cfg(test)]
mod tests {
    use super::{Can, Inhibitor, blocks, can, one_line};

    #[test]
    fn reads_every_documented_answer() {
        for answer in ["yes", "challenge", "inhibited"] {
            assert_eq!(can(answer), Can::Yes { skip: true }, "{answer}");
        }
        for answer in ["inhibitor-blocked", "challenge-inhibitor-blocked"] {
            assert_eq!(can(answer), Can::Yes { skip: false }, "{answer}");
        }
        assert_eq!(can("na"), Can::Missing);
        for answer in ["no", "", "something new"] {
            assert_eq!(can(answer), Can::Forbidden, "{answer}");
        }
    }

    #[test]
    fn finds_what_blocks() {
        let inhibitor = |what: &str, mode: &str, user| -> Inhibitor {
            (
                what.into(),
                "App".into(),
                "Busy".into(),
                mode.into(),
                user,
                1,
            )
        };
        assert!(blocks(&inhibitor("sleep", "block", 1), "sleep", 1));
        assert!(blocks(
            &inhibitor("shutdown:sleep:idle", "block", 2),
            "sleep",
            1
        ));
        assert!(!blocks(
            &inhibitor("idle:handle-lid-switch", "block", 2),
            "sleep",
            1
        ));
        assert!(!blocks(&inhibitor("sleep", "block", 2), "shutdown", 1));
        assert!(!blocks(&inhibitor("sleep", "delay", 2), "sleep", 1));
        assert!(blocks(&inhibitor("sleep", "block-weak", 2), "sleep", 1));
        assert!(!blocks(&inhibitor("sleep", "block-weak", 1), "sleep", 1));
    }

    #[test]
    fn text_from_programs_is_kept_short() {
        assert_eq!(one_line(" a\nb\u{7} ", 60), "a b");
        assert_eq!(one_line("abcdef", 3), "abc");
    }
}
