//! Suspend, restart and power off through systemd-logind, for the command
//! center's power page and the login screen.
//!
//! They only happen in a real Lux session (`real_session`): nested runs share
//! the host's system bus, and must never power off the host. Elsewhere they
//! print what they would have done.

use std::os::unix::fs::MetadataExt;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus;

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";

/// `SD_LOGIND_SKIP_INHIBITORS`, since systemd 257: for the methods that end
/// in `WithFlags`.
const SKIP_INHIBITORS: u64 = 1 << 4;

/// Its method in logind, whose name also makes `Can…` and `…WithFlags`.
pub struct Action {
    pub label: &'static str,
    pub icon: &'static str,
    pub method: &'static str,
    /// What inhibitors call it.
    what: &'static str,
}

impl Action {
    /// Whether every app ends with it.
    pub fn ends_apps(&self) -> bool {
        self.what == "shutdown"
    }
}

pub static ACTIONS: [Action; 3] = [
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

/// A program that holds an action off: who, and why in its words.
pub struct Blocker {
    pub who: String,
    pub why: String,
}

/// What logind says about an action.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Can {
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
fn parse(answer: &str) -> Can {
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

/// Whether this user may do it.
pub async fn can(action: &Action) -> Result<Can, glib::Error> {
    let method = format!("Can{}", action.method);
    let reply = call(&method, None, gio::DBusCallFlags::NONE).await?;
    let answer = reply.get::<(String,)>().map(|(answer,)| answer);
    Ok(parse(answer.as_deref().unwrap_or_default()))
}

/// Do it. `skip` goes past the programs that block it. The session's polkit
/// agent may ask for a password meanwhile.
pub async fn perform(action: &Action, skip: bool) -> Result<(), glib::Error> {
    let (method, args) = if skip {
        let method = format!("{}WithFlags", action.method);
        (method, (SKIP_INHIBITORS,).to_variant())
    } else {
        // `true`: interactive, so polkit may ask.
        (action.method.into(), (true,).to_variant())
    };
    if !crate::real_session() {
        eprintln!("lux: power: would call logind {method}, but LUX_SESSION isn't 1");
        return Ok(());
    }
    let flags = gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION;
    call(&method, Some(&args), flags).await.map(|_| ())
}

/// An inhibitor in `ListInhibitors`: what, who, why, mode, user ID, process ID.
type Inhibitor = (String, String, String, String, u32, u32);

/// The programs that block the action.
pub async fn blockers(action: &Action) -> Result<Vec<Blocker>, glib::Error> {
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
            Blocker {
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
pub fn one_line(text: &str, max: usize) -> String {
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
    use super::{Can, Inhibitor, blocks, one_line, parse};

    #[test]
    fn reads_every_documented_answer() {
        for answer in ["yes", "challenge", "inhibited"] {
            assert_eq!(parse(answer), Can::Yes { skip: true }, "{answer}");
        }
        for answer in ["inhibitor-blocked", "challenge-inhibitor-blocked"] {
            assert_eq!(parse(answer), Can::Yes { skip: false }, "{answer}");
        }
        assert_eq!(parse("na"), Can::Missing);
        for answer in ["no", "", "something new"] {
            assert_eq!(parse(answer), Can::Forbidden, "{answer}");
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
