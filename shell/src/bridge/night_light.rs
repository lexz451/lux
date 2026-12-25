//! Night light: warmer colors at night, by GNOME's settings, which the settings
//! app writes. wlsunset changes the colors; the hours are kept here. Its own
//! schedule takes a night that starts after midnight for a whole day, and misses
//! a change of the time zone or to summer time.

use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::screen;

const SCHEMA: &str = "org.gnome.settings-daemon.plugins.color";
const PROGRAM: &str = "wlsunset";

/// Each new temperature takes a new wlsunset, and the screen flashes in between:
/// dragging the slider gives one, when it rests.
const WAIT: Duration = Duration::from_millis(300);
/// The longest until the next look at the clock, which may have been set, or
/// have gone on while the computer slept.
const LOOK: f64 = 60.0;
/// A wlsunset that ends by itself is started again after 2, 4, 8... seconds,
/// this many times. Then not until the settings change or the next night.
const RETRIES: u32 = 5;
/// One that ran for this long starts the count again.
const STEADY: Duration = Duration::from_secs(60);

/// What the settings say.
struct Plan {
    enabled: bool,
    /// In kelvin.
    temperature: u32,
    /// Hours from midnight.
    from: f64,
    to: f64,
}

impl Plan {
    /// `night-light-schedule-automatic` needs the location, which Lux doesn't
    /// look up. GNOME takes the hours then, too.
    fn read(settings: &gio::Settings) -> Plan {
        Plan {
            enabled: settings.boolean("night-light-enabled"),
            // What GNOME allows.
            temperature: settings.uint("night-light-temperature").clamp(1000, 10_000),
            from: settings
                .double("night-light-schedule-from")
                .rem_euclid(24.0),
            to: settings.double("night-light-schedule-to").rem_euclid(24.0),
        }
    }

    /// The temperature at an hour, if it's not the screen's own.
    fn wanted(&self, hour: f64) -> Option<u32> {
        let night = if self.from < self.to {
            (self.from..self.to).contains(&hour)
        } else {
            // Over midnight. The same hour twice is the whole day, as in GNOME.
            hour >= self.from || hour < self.to
        };
        (self.enabled && night).then_some(self.temperature)
    }

    /// How long that stays so, as far as the clock can be trusted.
    fn next_look(&self, hour: f64) -> Option<Duration> {
        let until = |then: f64| (then - hour).rem_euclid(24.0) * 3600.0;
        let next = until(self.from).min(until(self.to));
        // Not a moment too early, which would mean another look.
        let wait = Duration::from_secs_f64(next.min(LOOK) + 0.1);
        (self.enabled && self.from != self.to).then_some(wait)
    }
}

struct Child {
    temperature: u32,
    process: gio::Subprocess,
    started: Instant,
    /// Told to end.
    stopped: Cell<bool>,
}

impl Child {
    /// The colors go back with it. `ended` starts the next one, if needed.
    fn stop(&self) {
        if !self.stopped.replace(true) {
            self.process.send_signal(libc::SIGTERM);
        }
    }
}

struct NightLight {
    settings: gio::Settings,
    child: RefCell<Option<Child>>,
    failures: Cell<u32>,
    timer: RefCell<Option<glib::SourceId>>,
}

/// Whether the settings app has something to offer.
pub fn supported() -> bool {
    glib::find_program_in_path(PROGRAM).is_some()
}

/// Runs until the process ends.
pub async fn run() {
    let source = gio::SettingsSchemaSource::default();
    if source.and_then(|it| it.lookup(SCHEMA, true)).is_none() {
        eprintln!("lux-bridge: no night light: gnome-settings-daemon's settings aren't installed");
        return;
    }
    let night_light = Rc::new(NightLight {
        settings: gio::Settings::new(SCHEMA),
        child: RefCell::default(),
        failures: Cell::new(0),
        timer: RefCell::default(),
    });
    let this = Rc::clone(&night_light);
    night_light.settings.connect_changed(None, move |_, key| {
        if key.starts_with("night-light-") {
            this.failures.set(0);
            this.schedule(WAIT);
        }
    });
    let this = Rc::clone(&night_light);
    if let Err(err) = screen::watch_lit(move |dark_since| this.lit(dark_since)) {
        eprintln!("lux-bridge: night light: {err}");
    }
    night_light.update();
    std::future::pending::<()>().await;
}

impl NightLight {
    /// Update after `wait`, instead of when it was planned before.
    fn schedule(self: &Rc<Self>, wait: Duration) {
        let this = Rc::clone(self);
        let timer = glib::timeout_add_local_once(wait, move || {
            this.timer.take();
            this.update();
        });
        if let Some(before) = self.timer.replace(Some(timer)) {
            before.remove();
        }
    }

    fn update(self: &Rc<Self>) {
        let plan = Plan::read(&self.settings);
        let hour = hour();
        if let Some(wait) = plan.next_look(hour) {
            self.schedule(wait);
        }
        let wanted = plan.wanted(hour);
        if wanted.is_none() {
            self.failures.set(0);
        }
        if let Some(child) = &*self.child.borrow() {
            if wanted != Some(child.temperature) {
                child.stop();
            }
            return;
        }
        if let Some(temperature) = wanted
            && self.failures.get() <= RETRIES
        {
            self.start(temperature);
        }
    }

    /// A screen is on again. wlsunset can't change the colors of one that's dark
    /// when it starts, and isn't told later (0.4.0, with Wayfire 0.11).
    fn lit(&self, dark_since: Instant) {
        if let Some(child) = &*self.child.borrow()
            && child.started >= dark_since
        {
            child.stop();
        }
    }

    fn start(self: &Rc<Self>, temperature: u32) {
        let process = if supported() {
            let args = arguments(temperature);
            let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
            gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE).map_err(|err| err.to_string())
        } else {
            Err(format!("{PROGRAM} isn't installed"))
        };
        let process = match process {
            Ok(process) => process,
            Err(err) => {
                eprintln!("lux-bridge: night light: {err}");
                self.failures.set(RETRIES + 1);
                return;
            }
        };
        self.child.replace(Some(Child {
            temperature,
            process: process.clone(),
            started: Instant::now(),
            stopped: Cell::new(false),
        }));
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            // Fails only when cancelled.
            let _ = process.wait_future().await;
            this.ended();
        });
    }

    fn ended(self: &Rc<Self>) {
        let Some(child) = self.child.take() else {
            return;
        };
        if child.stopped.get() {
            self.update();
            return;
        }
        if child.started.elapsed() >= STEADY {
            self.failures.set(0);
        }
        let failures = self.failures.get() + 1;
        self.failures.set(failures);
        if failures <= RETRIES {
            eprintln!("lux-bridge: night light: {PROGRAM} ended, starting it again");
            self.schedule(Duration::from_secs(1 << failures));
        } else {
            eprintln!("lux-bridge: night light: {PROGRAM} keeps ending, leaving it");
        }
    }
}

/// Hours since midnight, by the clock on the wall.
fn hour() -> f64 {
    glib::DateTime::now_local().map_or(0.0, |now| {
        f64::from(now.hour()) + f64::from(now.minute()) / 60.0 + now.seconds() / 3600.0
    })
}

/// wlsunset at one temperature for as long as it runs: a day whose sunrise and
/// sunset are at midnight is all night. setpriv has the kernel end it should
/// this program die, which would leave the colors as they are.
fn arguments(temperature: u32) -> Vec<String> {
    // The one for the day is never used, but has to be higher.
    let (night, day) = (temperature.to_string(), (temperature + 1).to_string());
    [
        "setpriv",
        "--pdeathsig",
        "TERM",
        PROGRAM,
        "-t",
        &night,
        "-T",
        &day,
        "-S",
        "00:00",
        "-s",
        "00:00",
        "-d",
        "0",
    ]
    .map(String::from)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(from: f64, to: f64) -> Plan {
        Plan {
            enabled: true,
            temperature: 2700,
            from,
            to,
        }
    }

    #[test]
    fn follows_the_hours() {
        let at = |from, to, hour| plan(from, to).wanted(hour).is_some();
        // Over midnight.
        assert!(at(20.0, 6.0, 20.0) && at(20.0, 6.0, 23.99) && at(20.0, 6.0, 0.0));
        assert!(!at(20.0, 6.0, 6.0) && !at(20.0, 6.0, 19.99));
        // Within a day.
        assert!(at(0.5, 6.0, 0.5) && at(0.5, 6.0, 5.99));
        assert!(!at(0.5, 6.0, 0.25) && !at(0.5, 6.0, 6.0) && !at(0.5, 6.0, 23.0));
        // From or until midnight.
        assert!(at(0.0, 6.0, 0.0) && !at(0.0, 6.0, 23.99));
        assert!(at(20.0, 0.0, 23.99) && !at(20.0, 0.0, 0.0));
        // The same hour: all day.
        assert!(at(8.0, 8.0, 7.99) && at(8.0, 8.0, 8.0) && at(0.0, 0.0, 12.0));
    }

    #[test]
    fn is_off_when_switched_off() {
        let off = Plan {
            enabled: false,
            ..plan(8.0, 8.0)
        };
        assert_eq!(off.wanted(12.0), None);
        assert_eq!(off.next_look(12.0), None);
        assert_eq!(plan(8.0, 8.0).wanted(12.0), Some(2700));
    }

    #[test]
    fn looks_again_when_the_night_starts_or_ends() {
        let next = |from, to, hour| plan(from, to).next_look(hour).map(|it| it.as_secs());
        assert_eq!(next(20.0, 6.0, 12.0), Some(60));
        assert_eq!(next(20.0, 6.0, 20.0 - 30.0 / 3600.0), Some(30));
        assert_eq!(next(20.0, 6.0, 6.0 - 10.0 / 3600.0), Some(10));
        assert_eq!(next(20.0, 0.0, 24.0 - 5.0 / 3600.0), Some(5));
        // All day: only the settings change it.
        assert_eq!(next(8.0, 8.0, 12.0), None);
    }

    #[test]
    fn runs_wlsunset_at_one_temperature() {
        assert_eq!(
            arguments(2700).join(" "),
            "setpriv --pdeathsig TERM wlsunset -t 2700 -T 2701 -S 00:00 -s 00:00 -d 0"
        );
    }
}
