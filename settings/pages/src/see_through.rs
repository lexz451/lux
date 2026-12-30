//! The group Lux adds to GNOME's Appearance page: the switch for see-through
//! app windows, those for what the top bar shows and, on a MacBook with a notch, the
//! one for a bar as high as that. It only writes `~/.config/lux/windows.ini` and `panel.ini`; `lux-bridge` turns
//! the windows see-through, and only where Wayfire blurs what's behind them, and
//! the panel follows its own.

use std::cell::{Cell, OnceCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::panel_config::{self, Item};
use crate::{ini, windows_config};

/// What can be left out of the top bar.
const ITEMS: [(Item, &str, &str); 3] = [
    (
        Item::Agents,
        "Agents in the Top Bar",
        "While Claude Code runs: how many sessions are working, and a way to each.",
    ),
    (
        Item::Music,
        "Music in the Top Bar",
        "While something plays. Else it's in the command center.",
    ),
    (
        Item::Weather,
        "Weather in the Top Bar",
        "A click on it shows the hours and days ahead.",
    ),
];

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct SeeThroughGroup {
        row: adw::SwitchRow,
        items: [adw::SwitchRow; ITEMS.len()],
        notch: adw::SwitchRow,
        monitors: OnceCell<Vec<gio::FileMonitor>>,
        /// While the files' values are put in the switches.
        loading: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SeeThroughGroup {
        const NAME: &'static str = "CcLuxWindowsGroup";
        type Type = super::SeeThroughGroup;
        type ParentType = adw::PreferencesGroup;
    }

    impl ObjectImpl for SeeThroughGroup {
        fn constructed(&self) {
            self.parent_constructed();
            self.row.set_title("See-Through Windows");
            self.row.set_subtitle(
                "What is behind a window shows through, blurred, in apps that support it. \
                 Uses more battery.",
            );
            let weak = self.downgrade();
            self.row.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade()
                    && !this.loading.get()
                    && let Err(err) = windows_config::set_see_through(row.is_active())
                {
                    eprintln!("lux-settings: see-through windows: {err}");
                    this.load();
                }
            });
            self.obj().add(&self.row);
            self.add_items();
            if panel_config::notch().is_some() {
                self.add_notch();
            }
            self.load();
            let files = [windows_config::path(), panel_config::path()];
            let monitors = files.iter().filter_map(|file| {
                let weak = self.downgrade();
                ini::watch(file, move || {
                    if let Some(this) = weak.upgrade() {
                        this.load();
                    }
                })
            });
            let _ = self.monitors.set(monitors.collect());
        }
    }

    impl WidgetImpl for SeeThroughGroup {}
    impl PreferencesGroupImpl for SeeThroughGroup {}

    impl SeeThroughGroup {
        fn add_items(&self) {
            for (row, (item, title, subtitle)) in self.items.iter().zip(ITEMS) {
                row.set_title(title);
                row.set_subtitle(subtitle);
                let weak = self.downgrade();
                row.connect_active_notify(move |row| {
                    if let Some(this) = weak.upgrade()
                        && !this.loading.get()
                        && let Err(err) = panel_config::set_shows(item, row.is_active())
                    {
                        eprintln!("lux-settings: the top bar: {err}");
                        this.load();
                    }
                });
                self.obj().add(row);
            }
        }

        fn add_notch(&self) {
            self.notch.set_title("Match the Notch");
            self.notch
                .set_subtitle("The top bar is as high as the notch in the screen.");
            let weak = self.downgrade();
            self.notch.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade()
                    && !this.loading.get()
                    && let Err(err) = panel_config::set_match_notch(row.is_active())
                {
                    eprintln!("lux-settings: the panel's height: {err}");
                    this.load();
                }
            });
            self.obj().add(&self.notch);
        }

        fn load(&self) {
            self.loading.set(true);
            self.row.set_active(windows_config::see_through());
            for (row, (item, ..)) in self.items.iter().zip(ITEMS) {
                row.set_active(panel_config::shows(item));
            }
            self.notch.set_active(panel_config::match_notch());
            self.loading.set(false);
        }
    }
}

glib::wrapper! {
    pub struct SeeThroughGroup(ObjectSubclass<imp::SeeThroughGroup>)
        @extends adw::PreferencesGroup, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
