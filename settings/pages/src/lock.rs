//! The Lock Screen page: `~/.config/lux/lock.ini`, which `session/lux-lock`
//! reads. `lux-idle-reload.path` restarts the idle watch when it changes.

use adw::subclass::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::cc_panel::CcPanel;
use crate::ini;
use crate::lock_config::{self, Config};
use crate::widgets::{self, ChoiceRow};

/// In seconds.
const LOCK: &[u32] = &[60, 120, 180, 300, 600, 900, 1800, 3600, 0];
const SLEEP: &[u32] = &[300, 600, 900, 1800, 3600, 7200, 0];
const SCREEN_OFF: &[u32] = &[10, 30, 60, 120, 300, 600, 0];

mod imp {
    use std::cell::{Cell, OnceCell};

    use adw::prelude::*;

    use super::*;

    struct Rows {
        on_battery: ChoiceRow,
        on_mains: ChoiceRow,
        screen_off: ChoiceRow,
        sleep_on_battery: ChoiceRow,
    }

    #[derive(Default)]
    pub struct LockPanel {
        rows: OnceCell<Rows>,
        monitor: OnceCell<gio::FileMonitor>,
        /// While the file's values are put in the widgets.
        loading: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LockPanel {
        const NAME: &'static str = "CcLuxLockPanel";
        type Type = super::LockPanel;
        type ParentType = CcPanel;
    }

    impl ObjectImpl for LockPanel {
        fn constructed(&self) {
            self.parent_constructed();
            self.build();
            self.load();
            let weak = self.downgrade();
            let monitor = ini::watch(&lock_config::path(), move || {
                if let Some(this) = weak.upgrade() {
                    this.load();
                }
            });
            if let Some(monitor) = monitor {
                let _ = self.monitor.set(monitor);
            }
        }
    }

    impl WidgetImpl for LockPanel {}
    impl NavigationPageImpl for LockPanel {}

    impl LockPanel {
        fn build(&self) {
            let row = |title, values, set: fn(&mut Config, u32)| {
                let weak = self.downgrade();
                ChoiceRow::new(title, values, name, move |seconds| {
                    if let Some(this) = weak.upgrade() {
                        this.save(|config| set(config, seconds));
                    }
                })
            };
            let rows = Rows {
                on_battery: row("On Battery", LOCK, |config, s| config.on_battery = s),
                on_mains: row("Plugged In", LOCK, |config, s| config.on_mains = s),
                screen_off: row("Turn Off Screen", SCREEN_OFF, |config, s| {
                    config.screen_off = s;
                }),
                sleep_on_battery: row("On Battery", SLEEP, |config, s| {
                    config.sleep_on_battery = s;
                }),
            };

            let lock = adw::PreferencesGroup::builder()
                .title("Automatic Lock")
                .description(
                    "Locks after this long without input. The screen always locks before \
                     the computer sleeps.",
                )
                .build();
            let battery = has_battery();
            rows.on_battery.row.set_visible(battery);
            lock.add(&rows.on_battery.row);
            lock.add(&rows.on_mains.row);

            // It waits for the lock: with a shorter time here, the computer
            // sleeps once it has locked.
            let sleep = adw::PreferencesGroup::builder()
                .title("Automatic Sleep")
                .description(
                    "Sleeps after this long without input, but not before the screen is \
                     locked. Plugged in, the computer doesn\u{2019}t sleep by itself.",
                )
                .visible(battery)
                .build();
            sleep.add(&rows.sleep_on_battery.row);

            let locked = adw::PreferencesGroup::builder()
                .title("While Locked")
                .build();
            locked.add(&rows.screen_off.row);

            widgets::set_groups(&*self.obj(), &[&lock, &sleep, &locked]);
            let _ = self.rows.set(rows);
        }

        fn load(&self) {
            let Some(rows) = self.rows.get() else {
                return;
            };
            let config = Config::load();
            self.loading.set(true);
            rows.on_battery.set(config.on_battery);
            rows.on_mains.set(config.on_mains);
            rows.screen_off.set(config.screen_off);
            rows.sleep_on_battery.set(config.sleep_on_battery);
            self.loading.set(false);
        }

        fn save(&self, change: impl FnOnce(&mut Config)) {
            // Show what holds if it could not be saved.
            if !self.loading.get() && !lock_config::save(change) {
                self.load();
            }
        }
    }
}

/// The computer's own, not a mouse's or a headset's, as in `lux-lock`.
fn has_battery() -> bool {
    let supplies = std::fs::read_dir("/sys/class/power_supply");
    supplies.into_iter().flatten().flatten().any(|supply| {
        let read = |file| std::fs::read_to_string(supply.path().join(file)).unwrap_or_default();
        read("type").trim() == "Battery" && read("scope").trim() != "Device"
    })
}

fn name(seconds: u32) -> String {
    match seconds {
        0 => "Never".into(),
        _ => widgets::duration(seconds),
    }
}

glib::wrapper! {
    pub struct LockPanel(ObjectSubclass<imp::LockPanel>)
        @extends CcPanel, adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
