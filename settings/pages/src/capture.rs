//! The Screen Capture page: `~/.config/lux/capture.ini`, which `lux-capture`
//! reads for each capture. What a recording's sound is, its toolbar asks.

use adw::subclass::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::capture_config::{self, Config};
use crate::cc_panel::CcPanel;
use crate::ini;
use crate::widgets::{self, ChoiceRow};

/// In seconds.
const THUMBNAIL: &[u32] = &[3, 6, 10, 15, 30, 0];
const FRAME_RATES: &[u32] = &[15, 24, 30, 60];

mod imp {
    use std::cell::{Cell, OnceCell};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use adw::prelude::*;

    use super::*;

    /// Where files go: a click on the row chooses, the button goes back to
    /// the default.
    struct FolderRow {
        row: adw::ActionRow,
        reset: gtk::Button,
    }

    struct Rows {
        screenshots: FolderRow,
        pointer: adw::SwitchRow,
        window_shadow: adw::SwitchRow,
        recordings: FolderRow,
        frame_rate: ChoiceRow,
        thumbnail: ChoiceRow,
    }

    #[derive(Default)]
    pub struct CapturePanel {
        rows: OnceCell<Rows>,
        monitor: OnceCell<gio::FileMonitor>,
        /// While the file's values are put in the widgets.
        loading: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CapturePanel {
        const NAME: &'static str = "CcLuxCapturePanel";
        type Type = super::CapturePanel;
        type ParentType = CcPanel;
    }

    impl ObjectImpl for CapturePanel {
        fn constructed(&self) {
            self.parent_constructed();
            self.build();
            self.load();
            let weak = self.downgrade();
            let monitor = ini::watch(&capture_config::path(), move || {
                if let Some(this) = weak.upgrade() {
                    this.load();
                }
            });
            if let Some(monitor) = monitor {
                let _ = self.monitor.set(monitor);
            }
        }
    }

    impl WidgetImpl for CapturePanel {}
    impl NavigationPageImpl for CapturePanel {}

    impl CapturePanel {
        fn build(&self) {
            let rows = Rows {
                screenshots: self.folder_row(Config::screenshots, |config, folder| {
                    config.screenshot_folder = folder;
                }),
                pointer: self.switch_row("Show Pointer", |config, on| config.pointer = on),
                window_shadow: self
                    .switch_row("Window Shadow", |config, on| config.window_shadow = on),
                recordings: self.folder_row(Config::recordings, |config, folder| {
                    config.recording_folder = folder;
                }),
                frame_rate: self.choice_row(
                    "Frames per Second",
                    FRAME_RATES,
                    |rate| rate.to_string(),
                    |config, rate| config.frame_rate = rate as i32,
                ),
                thumbnail: self.choice_row(
                    "Show Thumbnail",
                    THUMBNAIL,
                    |seconds| match seconds {
                        0 => "Never".into(),
                        _ => widgets::duration(seconds),
                    },
                    |config, seconds| config.thumbnail = Duration::from_secs(seconds.into()),
                ),
            };
            rows.pointer.set_subtitle("Not in pictures of a window");
            rows.window_shadow.set_subtitle("In pictures of a window");
            rows.thumbnail
                .row
                .set_subtitle("In the corner after a capture; click it to edit or open");

            let screenshots = adw::PreferencesGroup::builder()
                .title("Screenshots")
                .build();
            screenshots.add(&rows.screenshots.row);
            screenshots.add(&rows.pointer);
            screenshots.add(&rows.window_shadow);
            let recordings = adw::PreferencesGroup::builder().title("Recordings").build();
            recordings.add(&rows.recordings.row);
            recordings.add(&rows.frame_rate.row);
            let both = adw::PreferencesGroup::new();
            both.add(&rows.thumbnail.row);

            widgets::set_groups(&*self.obj(), &[&screenshots, &recordings, &both]);
            let _ = self.rows.set(rows);
        }

        fn switch_row(&self, title: &str, set: fn(&mut Config, bool)) -> adw::SwitchRow {
            let row = adw::SwitchRow::builder().title(title).build();
            let weak = self.downgrade();
            row.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade() {
                    this.save(|config| set(config, row.is_active()));
                }
            });
            row
        }

        fn choice_row(
            &self,
            title: &str,
            values: &[u32],
            name: fn(u32) -> String,
            set: fn(&mut Config, u32),
        ) -> ChoiceRow {
            let weak = self.downgrade();
            ChoiceRow::new(title, values, name, move |value| {
                if let Some(this) = weak.upgrade() {
                    this.save(|config| set(config, value));
                }
            })
        }

        fn folder_row(
            &self,
            folder: fn(&Config) -> PathBuf,
            set: fn(&mut Config, Option<PathBuf>),
        ) -> FolderRow {
            let reset = gtk::Button::builder()
                .icon_name("edit-undo-symbolic")
                .tooltip_text("Use the Default Folder")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let weak = self.downgrade();
            reset.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.save(|config| set(config, None));
                    this.load();
                }
            });

            let row = adw::ActionRow::builder()
                .title("Save To")
                .activatable(true)
                .subtitle_lines(1)
                .use_markup(false)
                .build();
            row.add_suffix(&reset);
            row.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
            let weak = self.downgrade();
            row.connect_activated(move |_| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let window = this.obj().root().and_downcast::<gtk::Window>();
                let dialog = gtk::FileDialog::builder()
                    .title("Choose a Folder")
                    .modal(true)
                    .initial_folder(&gio::File::for_path(existing(&folder(&Config::load()))))
                    .build();
                let weak = weak.clone();
                glib::spawn_future_local(async move {
                    // An error is also how it says that nothing was chosen.
                    let chosen = dialog.select_folder_future(window.as_ref()).await;
                    let chosen = chosen.ok().and_then(|folder| folder.path());
                    // The file can only hold a name that is UTF-8.
                    let chosen = chosen.filter(|folder| folder.to_str().is_some());
                    if let (Some(this), Some(chosen)) = (weak.upgrade(), chosen) {
                        this.save(|config| set(config, Some(chosen)));
                        this.load();
                    }
                });
            });
            FolderRow { row, reset }
        }

        fn load(&self) {
            let Some(rows) = self.rows.get() else {
                return;
            };
            let config = Config::load();
            self.loading.set(true);
            for (row, folder, own) in [
                (
                    &rows.screenshots,
                    config.screenshots(),
                    &config.screenshot_folder,
                ),
                (
                    &rows.recordings,
                    config.recordings(),
                    &config.recording_folder,
                ),
            ] {
                let home = glib::home_dir();
                row.row
                    .set_subtitle(&capture_config::folder_text(&folder, &home));
                row.reset.set_visible(own.is_some());
            }
            rows.pointer.set_active(config.pointer);
            rows.window_shadow.set_active(config.window_shadow);
            rows.frame_rate.set(config.frame_rate as u32);
            rows.thumbnail.set(config.thumbnail.as_secs() as u32);
            self.loading.set(false);
        }

        fn save(&self, change: impl FnOnce(&mut Config)) {
            // Show what holds if it could not be saved.
            if !self.loading.get() && !capture_config::save(change) {
                self.load();
            }
        }
    }

    /// The folder, or the nearest one above it that is there: `lux-capture`
    /// makes it with the first capture.
    fn existing(folder: &Path) -> &Path {
        folder
            .ancestors()
            .find(|folder| folder.is_dir())
            .unwrap_or(folder)
    }
}

glib::wrapper! {
    pub struct CapturePanel(ObjectSubclass<imp::CapturePanel>)
        @extends CcPanel, adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
