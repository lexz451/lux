//! Passes the changed shortcuts in `~/.config/lux/shortcuts.ini` on to Wayfire
//! (lux_shell::shortcuts), at the start and on each change of the file.

use std::time::Duration;

use gtk::glib;
use lux_shell::{ini, shortcuts};

/// Wayfire may be too busy to answer while the session starts.
const RETRY: Duration = Duration::from_secs(1);
const RETRIES: u32 = 10;

/// Runs until the process ends.
pub async fn run() {
    let _watch = ini::watch(&shortcuts::path(), || {
        if let Err(err) = shortcuts::send() {
            eprintln!("lux-bridge: shortcuts: {err}");
        }
    });
    for _ in 0..RETRIES {
        match shortcuts::send() {
            Ok(()) => break,
            Err(err) => eprintln!("lux-bridge: shortcuts: {err}"),
        }
        glib::timeout_future(RETRY).await;
    }
    std::future::pending::<()>().await;
}
