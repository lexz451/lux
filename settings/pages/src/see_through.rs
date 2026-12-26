//! The group Lux adds to GNOME's Appearance page: the switch for see-through
//! app windows. It only writes `~/.config/lux/windows.ini`; `lux-bridge` turns
//! the windows see-through, and only where Wayfire blurs what's behind them.

use std::cell::{Cell, OnceCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::{ini, windows_config};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct SeeThroughGroup {
        row: adw::SwitchRow,
        monitor: OnceCell<gio::FileMonitor>,
        /// While the file's value is put in the switch.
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
                "What is behind a window shows through, blurred. Uses more battery. \
                 Open apps change when they are started again.",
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
            self.load();
            let weak = self.downgrade();
            let monitor = ini::watch(&windows_config::path(), move || {
                if let Some(this) = weak.upgrade() {
                    this.load();
                }
            });
            if let Some(monitor) = monitor {
                let _ = self.monitor.set(monitor);
            }
        }
    }

    impl WidgetImpl for SeeThroughGroup {}
    impl PreferencesGroupImpl for SeeThroughGroup {}

    impl SeeThroughGroup {
        fn load(&self) {
            self.loading.set(true);
            self.row.set_active(windows_config::see_through());
            self.loading.set(false);
        }
    }
}

glib::wrapper! {
    pub struct SeeThroughGroup(ObjectSubclass<imp::SeeThroughGroup>)
        @extends adw::PreferencesGroup, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
