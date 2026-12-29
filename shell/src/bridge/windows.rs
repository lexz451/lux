//! See-through app windows (lux_shell::windows_config). Two things together:
//! Wayfire's blur behind them, with its brightness limited
//! (compositor/plugins/lux-glass), and the style of GTK 4 apps: at its end, Lux's
//! `gtk.css` imports `lux-windows.css`, a link beside it to one of two files
//! (theme/generate.py), one with see-through windows and an empty one. The link is
//! only turned while the compositor says that it does its part.
//!
//! GTK reads `gtk.css` once, but what it imports again whenever a setting changes
//! that its media queries could ask for: so open apps change too
//! (`accent::restyle_apps`).
//!
//! When it's turned off, the blur stays on until the session ends, in case an app
//! didn't change. It costs nothing behind solid windows.
//!
//! The file also counts in the user's other desktops, which have no such blur: the
//! link is the empty one again when the session ends.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use lux_shell::{ini, wayfire, windows_config};

use crate::{accent, terminal};

const LINK: &str = "gtk-4.0/lux-windows.css";
const SOLID: &str = "gtk-solid.css";
const SEE_THROUGH: &str = "gtk-see-through.css";
const OPTION: &str = "lux-glass/windows";
/// The cards of Cmd+Tab, which look as the windows do. Not OPTION: that stays on.
const SWITCHER: &str = "lux-switcher/see_through";
/// Wayfire may be too busy to answer while the session starts.
const RETRY: Duration = Duration::from_secs(1);
const RETRIES: u32 = 10;

/// What the see-through style depends on.
#[derive(Default)]
struct State {
    /// Whether the compositor blurs what's behind windows, once it said so.
    blurred: Cell<Option<bool>>,
    /// Whether the user changed the choice since the process started.
    chosen: Cell<bool>,
}

/// Runs until the process ends.
pub async fn run() {
    let state = Rc::new(State::default());
    let _watch = ini::watch(&windows_config::path(), {
        let state = Rc::clone(&state);
        move || {
            state.chosen.set(true);
            if let Err(err) = state.apply() {
                eprintln!("lux-bridge: see-through windows: {err}");
            }
        }
    });
    glib::spawn_future_local(async {
        glib_unix::signal_future(libc::SIGTERM).await;
        end();
    });
    glib::spawn_future_local({
        let state = Rc::clone(&state);
        async move {
            for _ in 0..RETRIES {
                match state.apply() {
                    Ok(()) => break,
                    Err(err) => eprintln!("lux-bridge: see-through windows: {err}"),
                }
                glib::timeout_future(RETRY).await;
            }
        }
    });
    let result = wayfire::watch_glass(|glass| {
        state.blurred.set(Some(glass.windows));
        state.use_style(glass.windows && windows_config::see_through());
    })
    .await;
    if let Err(err) = result {
        eprintln!("lux-bridge: windows stay solid: {err}");
    }
    state.blurred.set(Some(false));
    state.use_style(false);
    std::future::pending::<()>().await;
}

/// The session is over: leave the solid style behind.
pub fn end() -> ! {
    turn_link(false);
    terminal::end();
    std::process::exit(0);
}

impl State {
    /// Follow the choice. Turned on, the compositor tells when it's ready (`run`).
    fn apply(&self) -> io::Result<()> {
        let on = windows_config::see_through();
        // Before it said anything, what an earlier lux-bridge left stays.
        if let Some(blurred) = self.blurred.get().or((!on).then_some(false)) {
            self.use_style(on && blurred);
        }
        if on && self.blurred.get() != Some(true) {
            wayfire::set_options(&[(OPTION, "true")])?;
        }
        Ok(())
    }

    /// Only a change: as long as it's never on, `wayfire.ini` stays in charge.
    fn tell_switcher(&self, see_through: bool) {
        let value = if see_through { "true" } else { "false" };
        let is_on = |value: &str| matches!(value, "true" | "1");
        let told = match wayfire::option(SWITCHER) {
            Ok((now, _)) if is_on(&now) == see_through => Ok(()),
            Ok(_) => wayfire::set_options(&[(SWITCHER, value)]),
            Err(err) => Err(err),
        };
        if let Err(err) = told {
            eprintln!("lux-bridge: the app switcher's look: {err}");
        }
    }

    fn use_style(&self, see_through: bool) {
        terminal::follow(see_through);
        self.tell_switcher(see_through);
        // Not at login: apps start after this.
        if turn_link(see_through) && (self.chosen.get() || !see_through) {
            glib::spawn_future_local(accent::restyle_apps());
        }
    }
}

/// Whether that changed it.
fn turn_link(see_through: bool) -> bool {
    let link = glib::user_config_dir().join(LINK);
    let mut folders = vec![glib::user_data_dir()];
    folders.extend(glib::system_data_dirs());
    let folders: Vec<_> = folders.iter().map(|data| data.join("lux")).collect();
    turn(&link, &folders, see_through).unwrap_or_else(|err| {
        eprintln!("lux-bridge: {}: {err}", link.display());
        false
    })
}

/// Have the link name the file for the choice, from the first of `folders` that has
/// it; whether that changed it.
fn turn(link: &Path, folders: &[PathBuf], see_through: bool) -> io::Result<bool> {
    let name = if see_through { SEE_THROUGH } else { SOLID };
    let mut files = folders.iter().map(|folder| folder.join(name));
    let Some(new) = files.find(|file| file.is_file()) else {
        return Ok(false);
    };
    if std::fs::read_link(link).is_ok_and(|old| old == new) {
        return Ok(false);
    }
    // In one step: an app that starts meanwhile finds one or the other.
    let beside = link.with_extension("new");
    let _ = std::fs::remove_file(&beside);
    std::os::unix::fs::symlink(new, &beside)?;
    std::fs::rename(beside, link)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_the_link() {
        let root = std::env::temp_dir().join(format!("lux-windows-{}", std::process::id()));
        let ours = root.join("data/lux");
        std::fs::create_dir_all(&ours).unwrap();
        std::fs::write(ours.join(SOLID), "solid").unwrap();
        std::fs::write(ours.join(SEE_THROUGH), "glass").unwrap();
        let link = root.join("lux-windows.css");
        let folders = [root.join("nothing/lux"), ours.clone()];
        let turn = |on| super::turn(&link, &folders, on).unwrap();
        let read = || std::fs::read_to_string(&link).unwrap();

        assert!(turn(false));
        assert_eq!(read(), "solid");
        assert!(!turn(false));
        assert!(turn(true));
        assert_eq!(read(), "glass");
        assert!(!turn(true));
        assert!(turn(false));
        assert_eq!(read(), "solid");
        // Without the other style it stays.
        std::fs::remove_file(ours.join(SEE_THROUGH)).unwrap();
        assert!(!turn(true));
        assert_eq!(read(), "solid");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
