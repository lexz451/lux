//! The Dock page: the settings in the dock's own menu, in the file it reads
//! (`~/.config/lux/dock.ini`). Both write it and both watch it, so a change
//! in one shows in the other at once.

use adw::subclass::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::cc_panel::CcPanel;
use crate::dock_config::{self, Config, Hide, SIZES};
use crate::widgets;

/// The dock menu's names for them, and what they do.
const HIDING: &[(Hide, &str, &str)] = &[
    (Hide::Never, "Always Show", "Windows are kept off it"),
    (
        Hide::Dodge,
        "Make Way for Windows",
        "Hides while a window is over it",
    ),
    (
        Hide::Always,
        "Always Hide",
        "Shows when the pointer touches the bottom edge",
    ),
];

mod imp {
    use std::cell::{Cell, OnceCell};

    use adw::prelude::*;

    use super::*;

    #[derive(Default)]
    pub struct DockPanel {
        size: adw::ToggleGroup,
        magnify: adw::SwitchRow,
        previews: adw::SwitchRow,
        trash: adw::SwitchRow,
        hiding: OnceCell<Vec<gtk::CheckButton>>,
        monitor: OnceCell<gio::FileMonitor>,
        /// While the file's values are put in the widgets.
        loading: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DockPanel {
        const NAME: &'static str = "CcDockPanel";
        type Type = super::DockPanel;
        type ParentType = CcPanel;
    }

    impl ObjectImpl for DockPanel {
        fn constructed(&self) {
            self.parent_constructed();
            self.build();
            self.load();
            let weak = self.downgrade();
            let monitor = dock_config::watch(move || {
                if let Some(this) = weak.upgrade() {
                    this.load();
                }
            });
            if let Some(monitor) = monitor {
                let _ = self.monitor.set(monitor);
            }
        }
    }

    impl WidgetImpl for DockPanel {}
    impl NavigationPageImpl for DockPanel {}

    impl DockPanel {
        fn build(&self) {
            for (name, size) in SIZES {
                let toggle = adw::Toggle::new();
                toggle.set_name(Some(&size.to_string()));
                toggle.set_label(Some(name));
                self.size.add(toggle);
            }
            self.size.set_valign(gtk::Align::Center);
            self.size.set_homogeneous(true);
            let weak = self.downgrade();
            self.size.connect_active_name_notify(move |group| {
                let size = group.active_name().and_then(|name| name.parse().ok());
                if let (Some(this), Some(size)) = (weak.upgrade(), size) {
                    this.save(|config| config.icon_size = size);
                }
            });
            let size = adw::ActionRow::builder().title("Icon Size").build();
            size.add_suffix(&self.size);

            self.magnify.set_title("Magnification");
            self.magnify.set_subtitle("Icons grow under the pointer");
            let weak = self.downgrade();
            self.magnify.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade() {
                    this.save(|config| config.magnify = row.is_active());
                }
            });

            self.previews.set_title("Window Previews");
            self.previews
                .set_subtitle("Rest the pointer on an app to see its windows");
            let weak = self.downgrade();
            self.previews.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade() {
                    this.save(|config| config.previews = row.is_active());
                }
            });

            self.trash.set_title("Trash");
            self.trash.set_subtitle("At the end of the dock");
            let weak = self.downgrade();
            self.trash.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade() {
                    this.save(|config| config.trash = row.is_active());
                }
            });

            let icons = adw::PreferencesGroup::new();
            icons.add(&size);
            icons.add(&self.magnify);
            icons.add(&self.previews);
            icons.add(&self.trash);

            let hiding = adw::PreferencesGroup::builder().title("Hiding").build();
            let mut buttons: Vec<gtk::CheckButton> = Vec::new();
            for (hide, title, subtitle) in HIDING {
                let button = gtk::CheckButton::new();
                button.set_valign(gtk::Align::Center);
                button.set_group(buttons.first());
                let weak = self.downgrade();
                button.connect_toggled(move |button| {
                    if let Some(this) = weak.upgrade()
                        && button.is_active()
                    {
                        this.save(|config| config.hide = *hide);
                    }
                });
                let row = adw::ActionRow::builder()
                    .title(*title)
                    .subtitle(*subtitle)
                    .activatable_widget(&button)
                    .build();
                row.add_prefix(&button);
                hiding.add(&row);
                buttons.push(button);
            }
            let _ = self.hiding.set(buttons);

            widgets::set_groups(&*self.obj(), &[&icons, &hiding]);
        }

        fn load(&self) {
            let config = Config::load();
            self.loading.set(true);
            // A size of the user's own, written in the file, has no button.
            let size = SIZES.iter().find(|(_, size)| *size == config.icon_size);
            self.size
                .set_active_name(size.map(|(_, size)| size.to_string()).as_deref());
            self.magnify.set_active(config.magnify);
            self.previews.set_active(config.previews);
            self.trash.set_active(config.trash);
            for ((hide, ..), button) in HIDING.iter().zip(self.hiding.get().into_iter().flatten()) {
                if *hide == config.hide {
                    button.set_active(true);
                }
            }
            self.loading.set(false);
        }

        /// Change one value and keep the rest as the file has it now: the
        /// dock writes there too.
        fn save(&self, change: impl FnOnce(&mut Config)) {
            if self.loading.get() {
                return;
            }
            let mut config = Config::load();
            change(&mut config);
            config.save();
        }
    }
}

glib::wrapper! {
    pub struct DockPanel(ObjectSubclass<imp::DockPanel>)
        @extends CcPanel, adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
