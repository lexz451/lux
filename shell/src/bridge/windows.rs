//! See-through app windows (lux_shell::windows_config). Two things together:
//! Wayfire's blur behind them, with its brightness limited
//! (compositor/plugins/lux-glass), and the style of GTK 4 apps, whose `gtk.css` is
//! a link to one of Lux's two (theme/generate.py), the solid or the see-through
//! one. The link is only turned while the compositor says that it does its part,
//! and only if it is one of Lux's: a `gtk.css` of the user's own stays.
//!
//! Apps read that file when they start. So when it's turned off, those already
//! open stay see-through, and the blur behind them stays on until the session
//! ends. It costs nothing behind solid windows.
//!
//! The file also counts in the user's other desktops, which have no such blur: the
//! link is the solid one again when the session ends.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use lux_shell::{ini, wayfire, windows_config};

const SOLID: &str = "gtk.css";
const SEE_THROUGH: &str = "gtk-glass.css";
const OPTION: &str = "lux-glass/windows";
/// Wayfire may be too busy to answer while the session starts.
const RETRY: Duration = Duration::from_secs(1);
const RETRIES: u32 = 10;

/// Runs until the process ends.
pub async fn run() {
    // Whether the compositor blurs what's behind windows.
    let blurred = Rc::new(Cell::new(false));
    let _watch = ini::watch(&windows_config::path(), {
        let blurred = Rc::clone(&blurred);
        move || {
            if let Err(err) = apply(blurred.get()) {
                eprintln!("lux-bridge: see-through windows: {err}");
            }
        }
    });
    glib::spawn_future_local(async {
        glib_unix::signal_future(libc::SIGTERM).await;
        end();
    });
    glib::spawn_future_local({
        let blurred = Rc::clone(&blurred);
        async move {
            for _ in 0..RETRIES {
                match apply(blurred.get()) {
                    Ok(()) => break,
                    Err(err) => eprintln!("lux-bridge: see-through windows: {err}"),
                }
                glib::timeout_future(RETRY).await;
            }
        }
    });
    let result = wayfire::watch_glass(|glass| {
        blurred.set(glass.windows);
        use_style(glass.windows && windows_config::see_through());
    })
    .await;
    if let Err(err) = result {
        eprintln!("lux-bridge: windows stay solid: {err}");
    }
    blurred.set(false);
    use_style(false);
    std::future::pending::<()>().await;
}

/// The session is over: leave the solid style behind.
pub fn end() -> ! {
    use_style(false);
    std::process::exit(0);
}

/// Follow the choice. Turned on, the compositor tells when it's ready (`run`).
fn apply(blurred: bool) -> io::Result<()> {
    let on = windows_config::see_through();
    use_style(on && blurred);
    if on && !blurred {
        wayfire::set_options(&[(OPTION, "true")])?;
    }
    Ok(())
}

fn use_style(see_through: bool) {
    let link = glib::user_config_dir().join("gtk-4.0/gtk.css");
    let mut folders = vec![glib::user_data_dir()];
    folders.extend(glib::system_data_dirs());
    let folders: Vec<_> = folders.iter().map(|data| data.join("lux")).collect();
    if let Err(err) = turn(&link, &folders, see_through) {
        eprintln!("lux-bridge: {}: {err}", link.display());
    }
}

/// Have the link name the other style, if it names one of Lux's, from one of
/// `folders`.
fn turn(link: &Path, folders: &[PathBuf], see_through: bool) -> io::Result<()> {
    // Not a link, or nothing there: not Lux's.
    let Ok(old) = std::fs::read_link(link) else {
        return Ok(());
    };
    let Some(folder) = old.parent().filter(|folder| {
        let known = old.ends_with(SOLID) || old.ends_with(SEE_THROUGH);
        known && folders.iter().any(|ours| ours == folder)
    }) else {
        return Ok(());
    };
    let new = folder.join(if see_through { SEE_THROUGH } else { SOLID });
    if new == old || !new.is_file() {
        return Ok(());
    }
    // In one step: an app that starts meanwhile finds one or the other.
    let beside = link.with_extension("lux-new");
    let _ = std::fs::remove_file(&beside);
    std::os::unix::fs::symlink(new, &beside)?;
    std::fs::rename(beside, link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_only_luxs_own_link() {
        let root = std::env::temp_dir().join(format!("lux-windows-{}", std::process::id()));
        let ours = root.join("data/lux");
        let other = root.join("mine");
        for folder in [&ours, &other] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(SOLID), "solid").unwrap();
            std::fs::write(folder.join(SEE_THROUGH), "glass").unwrap();
        }
        let link = root.join("gtk.css");
        let turn = |on| super::turn(&link, std::slice::from_ref(&ours), on).unwrap();
        let read = || std::fs::read_to_string(&link).unwrap();

        // Nothing there: nothing made.
        turn(true);
        assert!(!link.exists());

        std::os::unix::fs::symlink(ours.join(SOLID), &link).unwrap();
        turn(true);
        assert_eq!(read(), "glass");
        turn(true);
        turn(false);
        assert_eq!(read(), "solid");
        // Without the other style it stays.
        std::fs::remove_file(ours.join(SEE_THROUGH)).unwrap();
        turn(true);
        assert_eq!(read(), "solid");

        // A link of the user's, and a file.
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(other.join(SOLID), &link).unwrap();
        turn(true);
        assert_eq!(std::fs::read_link(&link).unwrap(), other.join(SOLID));
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, "my own").unwrap();
        turn(true);
        assert_eq!(read(), "my own");
        assert!(!link.is_symlink());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
