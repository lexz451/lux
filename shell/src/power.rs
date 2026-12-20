//! Power menu at the right end of the panel: suspend, restart, power off and
//! log out.
//!
//! Suspend, restart and power off go to systemd-logind. They only do so in a
//! real Lux session, where `session/lux-session` sets `LUX_SESSION=1`: nested
//! runs share the host's system bus, and must never power off the host.
//! Elsewhere they print what they would have done.

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus;

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";

/// A logind action: menu label, action name, its `Can*` check and its method.
struct LogindAction {
    label: &'static str,
    name: &'static str,
    check: &'static str,
    method: &'static str,
}

const LOGIND_ACTIONS: [LogindAction; 3] = [
    LogindAction {
        label: "Suspend",
        name: "suspend",
        check: "CanSuspend",
        method: "Suspend",
    },
    LogindAction {
        label: "Restart",
        name: "restart",
        check: "CanReboot",
        method: "Reboot",
    },
    LogindAction {
        label: "Power Off",
        name: "poweroff",
        check: "CanPowerOff",
        method: "PowerOff",
    },
];

pub fn button() -> gtk::MenuButton {
    let real_session = std::env::var("LUX_SESSION").as_deref() == Ok("1");
    let actions = gio::SimpleActionGroup::new();
    let power = gio::Menu::new();

    for action in &LOGIND_ACTIONS {
        let simple = gio::SimpleAction::new(action.name, None);
        // Disabled until logind says it's allowed.
        simple.set_enabled(false);
        let method = action.method;
        simple.connect_activate(move |_, _| call_logind(method, real_session));
        glib::spawn_future_local(enable_if_allowed(simple.clone(), action.check));
        actions.add_action(&simple);
        power.append(Some(action.label), Some(&format!("power.{}", action.name)));
    }

    let log_out = gio::SimpleAction::new("logout", None);
    log_out.connect_activate(|_, _| {
        // Ends the labwc this panel runs in (labwc sets LABWC_PID for it),
        // and with it the session. Nested, that is only the nested window.
        if let Err(err) = std::process::Command::new("labwc").arg("--exit").spawn() {
            eprintln!("lux-shell: power: labwc --exit: {err}");
        }
    });
    actions.add_action(&log_out);
    let session = gio::Menu::new();
    session.append(Some("Log Out"), Some("power.logout"));

    let menu = gio::Menu::new();
    menu.append_section(None, &power);
    menu.append_section(None, &session);

    let button = gtk::MenuButton::new();
    button.set_icon_name("system-shutdown-symbolic");
    button.set_has_frame(false);
    button.set_tooltip_text(Some("Power"));
    button.set_menu_model(Some(&menu));
    button.insert_action_group("power", Some(&actions));
    button
}

/// Enable the action if logind's `Can*` check allows it right now.
async fn enable_if_allowed(action: gio::SimpleAction, check: &'static str) {
    let answer = match logind_call(check, None, gio::DBusCallFlags::NONE).await {
        Ok(reply) => reply.get::<(String,)>().map(|(answer,)| answer),
        Err(err) => return eprintln!("lux-shell: power: {check}: {err}"),
    };
    action.set_enabled(answer.as_deref().is_some_and(allowed));
}

/// logind answers yes, no, challenge (needs a password), inhibited or na.
/// Lux has no polkit agent yet to ask for a password, so only "yes" counts.
fn allowed(answer: &str) -> bool {
    answer == "yes"
}

fn call_logind(method: &'static str, real_session: bool) {
    if !real_session {
        eprintln!("lux-shell: power: would call logind {method}, but LUX_SESSION isn't 1");
        return;
    }
    glib::spawn_future_local(async move {
        // `true`: interactive, so polkit may ask once Lux has an agent.
        let args = (true,).to_variant();
        let flags = gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION;
        if let Err(err) = logind_call(method, Some(&args), flags).await {
            eprintln!("lux-shell: power: {method}: {err}");
        }
    });
}

async fn logind_call(
    method: &str,
    args: Option<&glib::Variant>,
    flags: gio::DBusCallFlags,
) -> Result<glib::Variant, glib::Error> {
    let manager = dbus::system_proxy(LOGIND, LOGIND_PATH, MANAGER_IFACE).await?;
    manager.call_future(method, args, flags, -1).await
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_yes_is_allowed() {
        assert!(allowed("yes"));
        for answer in ["no", "challenge", "inhibited", "na", ""] {
            assert!(!allowed(answer), "{answer}");
        }
    }
}
