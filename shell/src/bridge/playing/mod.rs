//! Playing with a gamepad or a guitar keeps the screen on. Neither counts as input for
//! Wayfire, so the screen would lock in the middle of it.
//!
//! Nothing is watched until there was no other input for half a minute: a gamepad's
//! buttons and sticks (`gamepad`), and how loud it is where a program already records
//! from, never kept (`sound`). While something moves there, idle is held off at logind,
//! as for a video (`screensaver`). When that ends, swayidle counts from zero.
//!
//! Only in a real session. Nested it runs for `dev/bench/playing.py` alone, which names a
//! folder in place of `/dev/input` and gets lines in place of logind.

mod gamepad;
mod sound;

use std::cell::RefCell;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gtk::glib;
use lux_shell::{locked, logind, real_session, screen};

/// For the test: the folder with its gamepads.
const TEST: &str = "LUX_TEST_PLAYING";
const TICK: Duration = Duration::from_secs(1);
/// How long to leave it, when the screen is locked or logind said no.
const PAUSE: Duration = Duration::from_secs(10);

#[derive(Clone)]
struct Plan {
    input: PathBuf,
    /// Without other input for this long, watch. Shorter than any time to lock.
    away: Duration,
    /// Idle is held off for this long after what was played last.
    hold: Duration,
}

pub fn start() {
    let plan = match std::env::var_os(TEST) {
        _ if real_session() => Plan {
            input: "/dev/input".into(),
            away: Duration::from_secs(30),
            hold: Duration::from_secs(60),
        },
        Some(folder) => Plan {
            input: folder.into(),
            away: Duration::from_secs(1),
            hold: Duration::from_secs(3),
        },
        None => return,
    };
    let task: RefCell<Option<glib::JoinHandle<()>>> = RefCell::default();
    let away = plan.away;
    let watched = screen::watch_input(away, move |idle| {
        // With it goes all it holds: devices, PipeWire and logind's lock.
        if let Some(task) = task.take() {
            task.abort();
        }
        if idle {
            task.replace(Some(glib::spawn_future_local(watch(plan.clone()))));
        }
    });
    if let Err(err) = watched {
        eprintln!("lux-bridge: keeping the screen on while playing: {err}");
    }
}

/// Until there is other input.
async fn watch(plan: Plan) {
    let mut gamepads = gamepad::Gamepads::new(plan.input);
    let mut sound = None;
    let mut held: Option<(Instant, Hold)> = None;
    let mut not_before = Instant::now();
    loop {
        // Again after PipeWire was restarted.
        if sound.as_ref().is_none_or(sound::Sound::lost) {
            sound = sound::Sound::connect().ok();
        }
        glib::timeout_future(TICK).await;
        // Both are asked each time, which also takes what is waiting there.
        let moved = gamepads.moved();
        let played = sound.as_ref().is_some_and(sound::Sound::played);
        let now = Instant::now();
        if moved || played {
            if let Some((last, _)) = &mut held {
                *last = now;
            } else if now >= not_before {
                let hold = if locked() {
                    None
                } else {
                    Hold::new(if moved { "A gamepad" } else { "An instrument" }).await
                };
                not_before = now + PAUSE;
                held = hold.map(|hold| (now, hold));
            }
        } else if held.take_if(|(last, _)| now - *last >= plan.hold).is_some() {
            not_before = now;
        }
    }
}

/// Idle is held off for as long as this is kept.
struct Hold {
    inhibitor: Option<OwnedFd>,
}

impl Hold {
    async fn new(who: &str) -> Option<Hold> {
        if !real_session() {
            println!("playing: held for {who}");
            return Some(Hold { inhibitor: None });
        }
        match logind::inhibit("idle", who, "Someone is playing").await {
            Ok(inhibitor) => Some(Hold {
                inhibitor: Some(inhibitor),
            }),
            Err(err) => {
                eprintln!("lux-bridge: keeping the screen on for {who}: {err}");
                None
            }
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if self.inhibitor.is_none() {
            println!("playing: let go");
        }
    }
}
