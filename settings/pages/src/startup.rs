//! The Startup Apps page: the apps that open at login, each with a switch.
//! Apps add themselves; the page only turns them on and off.

use adw::subclass::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::autostart::{App, Folders};
use crate::cc_panel::CcPanel;
use crate::widgets;

mod imp {
    use std::cell::RefCell;

    use adw::prelude::*;

    use super::*;

    #[derive(Default)]
    pub struct StartupPanel {
        group: adw::PreferencesGroup,
        shown: RefCell<Vec<App>>,
        rows: RefCell<Vec<adw::ActionRow>>,
        monitors: RefCell<Vec<gio::FileMonitor>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for StartupPanel {
        const NAME: &'static str = "CcLuxStartupPanel";
        type Type = super::StartupPanel;
        type ParentType = CcPanel;
    }

    impl ObjectImpl for StartupPanel {
        fn constructed(&self) {
            self.parent_constructed();
            self.group.set_description(Some(
                "These apps open when you log in. Changes apply from the next login.",
            ));
            widgets::set_groups(&*self.obj(), &[&self.group]);
            self.show(Folders::new().apps(&desktop()));
            self.watch();
        }
    }

    impl WidgetImpl for StartupPanel {}
    impl NavigationPageImpl for StartupPanel {}

    impl StartupPanel {
        fn load(&self) {
            let apps = Folders::new().apps(&desktop());
            // Also after a switch of our own, which shows it already.
            if *self.shown.borrow() != apps {
                self.show(apps);
            }
        }

        fn show(&self, apps: Vec<App>) {
            for row in self.rows.take() {
                self.group.remove(&row);
            }
            for app in &apps {
                self.add(self.row(app));
            }
            if apps.is_empty() {
                self.add(
                    adw::ActionRow::builder()
                        .title("No Startup Apps")
                        .subtitle("Apps that can open at login offer it in their own settings")
                        .build(),
                );
            }
            self.shown.replace(apps);
        }

        fn add(&self, row: adw::ActionRow) {
            self.group.add(&row);
            self.rows.borrow_mut().push(row);
        }

        fn row(&self, app: &App) -> adw::ActionRow {
            let row = adw::SwitchRow::new();
            // First, or a "<" in the texts is taken for markup.
            row.set_use_markup(false);
            row.set_title(&app.name);
            row.set_subtitle(app.comment.as_deref().unwrap_or_default());
            row.set_active(app.enabled);
            let icon = gtk::Image::from_icon_name("application-x-executable");
            if let Some(gicon) = app.icon.as_ref().and_then(|name| known_icon(name)) {
                icon.set_from_gicon(&gicon);
            }
            icon.set_pixel_size(32);
            row.add_prefix(&icon);
            let file = app.file.clone();
            let weak = self.downgrade();
            row.connect_active_notify(move |row| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let enabled = row.is_active();
                match Folders::new().set_enabled(&file, enabled) {
                    Ok(()) => {
                        for app in this.shown.borrow_mut().iter_mut() {
                            if app.file == file {
                                app.enabled = enabled;
                            }
                        }
                    }
                    Err(err) => {
                        eprintln!("lux-settings: startup apps: {file}: {err}");
                        // Show what holds. Later: this is one of its rows.
                        glib::idle_add_local_once(move || {
                            this.show(Folders::new().apps(&desktop()));
                        });
                    }
                }
            });
            row.upcast()
        }

        fn watch(&self) {
            let folders = Folders::new();
            // Without the folder, GIO only looks for it every 4 seconds.
            let _ = std::fs::create_dir_all(&folders.user);
            for folder in std::iter::once(&folders.user).chain(&folders.system) {
                let monitor = gio::File::for_path(folder)
                    .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE);
                let Ok(monitor) = monitor else {
                    continue;
                };
                let weak = self.downgrade();
                monitor.connect_changed(move |_, _, _, _| {
                    if let Some(this) = weak.upgrade() {
                        this.load();
                    }
                });
                self.monitors.borrow_mut().push(monitor);
            }
        }
    }
}

fn desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Lux".into())
}

/// A name or a path, if there is such an icon.
fn known_icon(name: &str) -> Option<gio::Icon> {
    let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default()?);
    let icon = gio::Icon::for_string(name).ok()?;
    theme.has_gicon(&icon).then_some(icon)
}

glib::wrapper! {
    pub struct StartupPanel(ObjectSubclass<imp::StartupPanel>)
        @extends CcPanel, adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
