//! Goes to the terminal a session runs in: the window of the program that started it,
//! and in Orca also the tab.

use std::path::Path;

use gtk::gio;
use lux_shell::real_session;
use lux_shell::wayfire::{self, AppWindow};

use crate::process;

/// What Orca's windows are called.
const ORCA: &str = "orca-ide";

pub fn show(pid: u32, name: &str) -> Result<(), String> {
    let windows = wayfire::app_windows().map_err(|err| err.to_string())?;
    // Orca's terminals belong to a process of its own, without windows.
    if let Some(terminal) = process::variable(pid, "ORCA_TERMINAL_HANDLE") {
        // Nested, it would be the host's.
        if real_session() {
            switch_orca(pid, &terminal)?;
        }
        let orca = windows.iter().find(|window| window.app_id == ORCA);
        let orca = orca.ok_or("Orca has no window")?;
        return wayfire::focus_window(orca.id).map_err(|err| err.to_string());
    }
    let window = find(&windows, &ancestors(pid), name).ok_or("its terminal has no window")?;
    wayfire::focus_window(window.id).map_err(|err| err.to_string())
}

fn switch_orca(pid: u32, terminal: &str) -> Result<(), String> {
    let command = process::variable(pid, "ORCA_CLI_COMMAND")
        .filter(|command| Path::new(command).is_absolute())
        .ok_or("Orca's command isn't known")?;
    // `=`, so that it's never taken for an option.
    let arguments = ["terminal", "switch", &format!("--terminal={terminal}")];
    let words: Vec<&std::ffi::OsStr> = std::iter::once(command.as_str())
        .chain(arguments)
        .map(AsRef::as_ref)
        .collect();
    let process = gio::Subprocess::newv(&words, gio::SubprocessFlags::STDOUT_SILENCE)
        .map_err(|err| err.to_string())?;
    // Reaped when it exits.
    process.wait_async(gio::Cancellable::NONE, |_| {});
    Ok(())
}

/// The process, the one that started it, and so on.
fn ancestors(pid: u32) -> Vec<u32> {
    let up = std::iter::successors(Some(pid), |pid| process::parent(*pid).filter(|p| *p > 1));
    // They can't go around in circles, but this could, while they change.
    up.take(64).collect()
}

/// The nearest ancestor's window. Of several the one with the session's name in its title,
/// which Claude Code puts there, or else the newest.
fn find<'a>(windows: &'a [AppWindow], ancestors: &[u32], name: &str) -> Option<&'a AppWindow> {
    ancestors.iter().find_map(|pid| {
        let own = || windows.iter().filter(|window| window.pid == *pid);
        own()
            .find(|window| window.title.contains(name))
            .or(own().next_back())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_window() {
        let window = |id, pid, title: &str| AppWindow {
            id,
            pid,
            app_id: "terminal".into(),
            title: title.into(),
            minimized: false,
        };
        let windows = [
            window(1, 30, "* Fix the dock"),
            window(2, 30, "~/lux"),
            window(3, 10, "Something else"),
        ];
        let found = |ancestors: &[u32], name| find(&windows, ancestors, name).map(|w| w.id);
        assert_eq!(found(&[50, 40, 30, 10], "Fix the dock"), Some(1));
        assert_eq!(found(&[50, 30], "Another"), Some(2));
        assert_eq!(found(&[50, 10], "Fix the dock"), Some(3));
        assert_eq!(found(&[50], "Fix the dock"), None);
    }

    #[test]
    fn goes_up_to_the_first() {
        let own = std::process::id();
        let all = ancestors(own);
        assert_eq!(all[0], own);
        assert!(all.len() > 1 && !all.contains(&1));
    }
}
