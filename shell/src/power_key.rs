//! The power button, while the session runs. By itself logind turns the computer
//! off at a short press. This holds that off, with logind's `handle-power-key`
//! lock, and takes the key from Wayfire: a press opens the question of the power
//! page, or on the lock screen, where no question can be seen, lets the computer
//! sleep. A press that wakes the computer or lights the screens does only that.
//!
//! In the panel, which shows that question: when it's gone, so is the lock, and
//! the button works as without Lux.

use std::cell::Cell;
use std::convert::Infallible;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use lux_shell::{locked, logind, real_session, screen, wayfire};

use crate::power;

/// A press this soon after a sleep, in microseconds, is the one that woke the
/// computer: some send it late. After dark screens it's most likely meant for
/// them too.
const WAKING: i64 = 2_000_000;

/// Wayfire may be too busy to answer while the session starts.
const RETRY: Duration = Duration::from_secs(1);
const RETRIES: u32 = 10;

/// Runs until the process ends. Only in a real session: the lock belongs to the
/// computer's logind, which a nested session shares with the host.
pub async fn run() {
    if !real_session() {
        return;
    }
    let dark = Rc::new(Rest::default());
    let follow = Rc::clone(&dark);
    if let Err(err) = screen::watch_dark(move |dark| follow.set(dark, glib::monotonic_time())) {
        eprintln!("lux-shell: power button: the screens: {err}");
    }
    for _ in 0..RETRIES {
        let Err(err) = hold(&dark).await;
        eprintln!("lux-shell: power button: {err}");
        glib::timeout_future(RETRY).await;
    }
}

async fn hold(dark: &Rest) -> Result<Infallible, Box<dyn Error>> {
    let asleep = Rc::new(Rest::default());
    let follow = Rc::clone(&asleep);
    let _watch = logind::watch_sleep(move |sleeping| {
        follow.set(sleeping, glib::monotonic_time());
    })
    .await?;
    // The key first: with the lock alone the button would do nothing.
    let key = wayfire::BoundKey::new("KEY_POWER").await?;
    let why = "Asks before the computer turns off";
    let _lock = logind::inhibit("handle-power-key", "Power button", why).await?;
    loop {
        key.pressed().await?;
        let now = glib::monotonic_time();
        if asleep.is_over(now) && dark.is_over(now) {
            pressed().await;
        }
    }
}

async fn pressed() {
    if !locked() {
        power::power_key().await;
    } else if let Err(err) = logind::sleep_quietly().await {
        eprintln!("lux-shell: power button: sleep: {err}");
    }
}

/// Whether the computer sleeps, or its screens are dark, and when that ended.
#[derive(Default)]
struct Rest {
    on: Cell<bool>,
    ended: Cell<Option<i64>>,
}

impl Rest {
    fn set(&self, on: bool, now: i64) {
        self.on.set(on);
        self.ended.set((!on).then_some(now));
    }

    /// Whether a press now is meant for the running computer.
    fn is_over(&self, now: i64) -> bool {
        !self.on.get() && self.ended.get().is_none_or(|ended| now - ended > WAKING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_that_wakes_or_lights_doesnt_count() {
        let rest = Rest::default();
        assert!(rest.is_over(5));
        rest.set(true, 10);
        // Before logind says that the computer woke, or Wayfire that a screen is on.
        assert!(!rest.is_over(10 * WAKING));
        rest.set(false, 10 * WAKING);
        assert!(!rest.is_over(11 * WAKING));
        assert!(rest.is_over(11 * WAKING + 1));
    }
}
