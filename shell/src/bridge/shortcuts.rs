//! Passes the shortcuts on to Wayfire, at the start and on each change of their files:
//! the changed ones in `~/.config/lux/shortcuts.ini` (lux_shell::shortcuts), and
//! whether Cmd works as on macOS (lux_shell::keyboard_config), which the plugin
//! lux-mac-keys does.

use std::io;
use std::time::Duration;

use gtk::glib;
use lux_shell::{ini, keyboard_config, shortcuts, wayfire};

/// Wayfire may be too busy to answer while the session starts.
const RETRY: Duration = Duration::from_secs(1);
const RETRIES: u32 = 10;

/// What `session/wayfire.ini` has for macOS's shortcuts, and what holds without them.
/// Not in the list of shortcuts: two are the mouse's.
const OTHERS: [(&str, &str, &str); 5] = [
    ("lux-mac-keys/enabled", "true", "false"),
    // One card for each app, or for each window.
    ("lux-switcher/apps", "true", "false"),
    (
        "move/activate",
        "<super> <ctrl> BTN_LEFT",
        "<super> BTN_LEFT",
    ),
    (
        "resize/activate",
        "<super> <ctrl> BTN_RIGHT",
        "<super> BTN_RIGHT",
    ),
    (
        "core/close_top_view",
        "<alt> KEY_F4",
        "<super> KEY_Q | <alt> KEY_F4",
    ),
];

fn send() -> io::Result<()> {
    send_others(keyboard_config::mac_shortcuts())?;
    shortcuts::send()
}

/// Only what is the other way's: a user's own wayfire.ini stays in charge.
fn send_others(mac: bool) -> io::Result<()> {
    for (option, with, without) in OTHERS {
        let (old, new) = if mac {
            (without, with)
        } else {
            (with, without)
        };
        // One of a plugin that the user's own wayfire.ini leaves out.
        let Ok((value, _)) = wayfire::option(option) else {
            continue;
        };
        if same(&value, old) {
            wayfire::set_options(&[(option, new)])?;
        }
    }
    Ok(())
}

/// Wayfire writes an option in its own words.
fn same(one: &str, other: &str) -> bool {
    let plain = |text: &str| {
        let text = text.replace('<', " <").replace('>', "> ");
        let mut words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        words.sort();
        match words.join(" ").as_str() {
            "1" => "true".to_owned(),
            "0" => "false".to_owned(),
            plain => plain.to_owned(),
        }
    };
    plain(one) == plain(other)
}

/// Runs until the process ends.
pub async fn run() {
    let sent = || {
        if let Err(err) = send() {
            eprintln!("lux-bridge: shortcuts: {err}");
        }
    };
    let _changed = ini::watch(&shortcuts::path(), sent);
    let _mac = ini::watch(&keyboard_config::path(), sent);
    for _ in 0..RETRIES {
        match send() {
            Ok(()) => break,
            Err(err) => eprintln!("lux-bridge: shortcuts: {err}"),
        }
        glib::timeout_future(RETRY).await;
    }
    std::future::pending::<()>().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_in_other_words() {
        assert!(same("<ctrl><super> BTN_LEFT", "<super> <ctrl> BTN_LEFT"));
        assert!(same("1", "true"));
        assert!(!same("<super> BTN_LEFT", "<super> <ctrl> BTN_LEFT"));
    }

    #[test]
    fn as_in_the_session() {
        let session = include_str!("../../../session/wayfire.ini");
        for (option, with, _) in OTHERS.into_iter().skip(1) {
            let line = format!("{} = {with}", option.split_once('/').unwrap().1);
            assert!(session.contains(&line), "{line}");
        }
    }
}
