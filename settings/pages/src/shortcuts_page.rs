//! The Shortcuts page, opened from GNOME's Keyboard page: the keys for what
//! Wayfire and Lux do, in `~/.config/lux/shortcuts.ini`, and whether Cmd works as on
//! macOS, in `keyboard.ini`. `lux-bridge` applies both.

use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::key_names::{apple_keyboard, key_name};
use crate::shortcuts::{self, All, Keys, Shortcut};
use crate::{ini, keyboard_config, wayfire, widgets};

mod imp {
    use std::cell::{Cell, OnceCell, Ref, RefCell};
    use std::rc::Rc;

    use adw::prelude::*;

    use super::*;

    #[derive(Default)]
    pub struct ShortcutsPage {
        original: RefCell<All>,
        mac: adw::SwitchRow,
        /// While the file's value is put in the switch.
        loading: Cell<bool>,
        shortcuts: RefCell<All>,
        rows: RefCell<Vec<(&'static Shortcut, gtk::Label)>>,
        reset: OnceCell<adw::ButtonRow>,
        monitors: OnceCell<Vec<gio::FileMonitor>>,
        apple: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ShortcutsPage {
        const NAME: &'static str = "CcLuxShortcutsPage";
        type Type = super::ShortcutsPage;
        type ParentType = adw::NavigationPage;
    }

    impl ObjectImpl for ShortcutsPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_title("Keyboard Shortcuts");
            self.read_mac();
            match shortcuts::original() {
                Ok(original) => {
                    self.original.replace(original);
                    self.build();
                    self.load();
                }
                Err(err) => {
                    eprintln!("lux-settings: shortcuts: {err}");
                    let group = adw::PreferencesGroup::new();
                    group.set_title("Shortcuts can’t be changed in this session");
                    widgets::set_groups(&*self.obj(), &[&group]);
                    return;
                }
            }
            let files = [shortcuts::path(), keyboard_config::path()];
            let monitors = files.iter().filter_map(|file| {
                let weak = self.downgrade();
                ini::watch(file, move || {
                    if let Some(this) = weak.upgrade() {
                        this.read_mac();
                        this.read_original();
                        this.load();
                    }
                })
            });
            let _ = self.monitors.set(monitors.collect());
        }
    }

    impl WidgetImpl for ShortcutsPage {}
    impl NavigationPageImpl for ShortcutsPage {}

    impl ShortcutsPage {
        fn original(&self) -> Ref<'_, All> {
            self.original.borrow()
        }

        /// Other keys, with the switch the other way.
        fn read_original(&self) {
            match shortcuts::original() {
                Ok(original) => drop(self.original.replace(original)),
                Err(err) => eprintln!("lux-settings: shortcuts: {err}"),
            }
        }

        fn read_mac(&self) {
            let mac = keyboard_config::mac_shortcuts();
            self.apple.set(mac || apple_keyboard());
            self.loading.set(true);
            self.mac.set_active(mac);
            self.loading.set(false);
        }

        fn mac_group(&self) -> adw::PreferencesGroup {
            self.mac.set_title("Mac Shortcuts");
            self.mac.set_subtitle(
                "Cmd copies, pastes, quits and moves the cursor in every app, as on macOS. On a \
                 PC keyboard Cmd is the Alt key and Option the Windows key.",
            );
            let weak = self.downgrade();
            self.mac.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade()
                    && !this.loading.get()
                {
                    if let Err(err) = keyboard_config::set_mac_shortcuts(row.is_active()) {
                        eprintln!("lux-settings: Mac shortcuts: {err}");
                    }
                    this.read_mac();
                    this.read_original();
                    this.load();
                }
            });
            let group = adw::PreferencesGroup::new();
            group.add(&self.mac);
            group
        }

        fn build(&self) {
            let mut groups = vec![self.mac_group()];
            for (title, all) in shortcuts::GROUPS {
                let group = adw::PreferencesGroup::builder().title(*title).build();
                for shortcut in *all {
                    // Not in the user's own wayfire.ini.
                    if !self.original().contains_key(shortcut.option) {
                        continue;
                    }
                    let row = adw::ActionRow::builder().title(shortcut.title).build();
                    let keys = gtk::Label::new(None);
                    keys.add_css_class("dim-label");
                    row.add_suffix(&keys);
                    if shortcut.fixed {
                        row.set_subtitle("Can't be changed");
                    } else {
                        row.set_activatable(true);
                        let weak = self.downgrade();
                        row.connect_activated(move |_| {
                            if let Some(this) = weak.upgrade() {
                                this.record(shortcut);
                            }
                        });
                    }
                    group.add(&row);
                    self.rows.borrow_mut().push((shortcut, keys));
                }
                if *title == "System" {
                    // Wayfire's own, without an option.
                    let row = adw::ActionRow::builder()
                        .title("Text Consoles")
                        .subtitle("Can't be changed")
                        .build();
                    let keys: Vec<String> = ["KEY_F1", "KEY_F12"]
                        .iter()
                        .filter_map(|key| Keys::parse(&format!("<ctrl> <alt> {key}")))
                        .map(|keys| self.name(&keys))
                        .collect();
                    let label = gtk::Label::new(Some(&keys.join(" to ")));
                    label.add_css_class("dim-label");
                    row.add_suffix(&label);
                    group.add(&row);
                }
                groups.push(group);
            }
            let reset = adw::ButtonRow::builder().title("Reset All…").build();
            reset.add_css_class("destructive-action");
            let weak = self.downgrade();
            reset.connect_activated(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.ask_reset();
                }
            });
            let group = adw::PreferencesGroup::new();
            group.add(&reset);
            groups.push(group);
            let _ = self.reset.set(reset);
            widgets::set_groups(&*self.obj(), &groups.iter().collect::<Vec<_>>());
        }

        fn load(&self) {
            let all = shortcuts::apply(&self.original(), &shortcuts::changed());
            for (shortcut, label) in &*self.rows.borrow() {
                let keys = all[shortcut.option].iter().map(|keys| self.name(keys));
                let keys: Vec<String> = keys.collect();
                // The rest are the number pad's, or a PC's Print key.
                label.set_label(keys.first().map_or("Off", String::as_str));
                label.set_tooltip_text((keys.len() > 1).then(|| keys.join(", ")).as_deref());
            }
            if let Some(reset) = self.reset.get() {
                reset.set_sensitive(all != *self.original());
            }
            self.shortcuts.replace(all);
        }

        /// "Super+Shift+5"
        fn name(&self, keys: &Keys) -> String {
            let mut names = keys.held(self.apple.get());
            let key = key_name(&keys.key, &self.obj().display());
            names.push(&key);
            names.join("+")
        }

        fn record(&self, shortcut: &'static Shortcut) {
            let dialog = adw::AlertDialog::new(Some(shortcut.title), None);
            dialog.set_body(
                "Press the new keys. Backspace turns the shortcut off, Escape leaves it as it is.",
            );
            dialog.add_response("cancel", "_Cancel");
            if self.shortcuts.borrow()[shortcut.option] != self.original()[shortcut.option] {
                dialog.add_response("reset", "_Reset");
            }
            let task = Rc::new(RefCell::new(None::<glib::JoinHandle<()>>));
            let weak = self.downgrade();
            let stop = Rc::clone(&task);
            dialog.connect_response(None, move |_, response| {
                // Closes the connection, and with it the recording.
                if let Some(task) = stop.take() {
                    task.abort();
                }
                if response == "reset"
                    && let Some(this) = weak.upgrade()
                {
                    let keys = this.original()[shortcut.option].clone();
                    this.set(shortcut, keys);
                }
            });
            dialog.present(Some(&*self.obj()));

            let (weak, shown) = (self.downgrade(), dialog.downgrade());
            task.replace(Some(glib::spawn_future_local(async move {
                loop {
                    let pressed = wayfire::record_keys().await;
                    let (Some(this), Some(dialog)) = (weak.upgrade(), shown.upgrade()) else {
                        return;
                    };
                    let keys = match pressed {
                        Ok(Some(keys)) => keys,
                        Ok(None) => {
                            dialog.force_close();
                            return;
                        }
                        Err(err) => {
                            dialog.set_body(&format!("The keys can't be read: {err}."));
                            return;
                        }
                    };
                    match keys.as_str() {
                        "KEY_ESC" => {
                            dialog.force_close();
                            return;
                        }
                        "KEY_BACKSPACE" => {
                            this.set(shortcut, Vec::new());
                            dialog.force_close();
                            return;
                        }
                        _ => {}
                    }
                    let checked = Keys::parse(&keys)
                        .ok_or("This key can't be a shortcut.")
                        .and_then(|keys| {
                            keys.check(shortcut.option, &shortcuts::taken(&this.original()))
                                .map(|()| keys)
                        });
                    match checked {
                        Ok(keys) => {
                            dialog.force_close();
                            this.choose(shortcut, keys);
                            return;
                        }
                        // And once more.
                        Err(why) => dialog.set_body(&format!("{why} Press other keys, or Escape.")),
                    }
                }
            })));
        }

        /// Take these keys, if nothing else has them or the user agrees.
        fn choose(&self, shortcut: &'static Shortcut, keys: Keys) {
            let holder = shortcuts::holder(&self.shortcuts.borrow(), shortcut.option, &keys);
            let Some(holder) = holder else {
                self.set(shortcut, vec![keys]);
                return;
            };
            let dialog = adw::AlertDialog::new(
                Some("Already in Use"),
                Some(&format!(
                    "{} is for “{}”. Use it for “{}” instead?",
                    self.name(&keys),
                    holder.title,
                    shortcut.title
                )),
            );
            dialog.add_responses(&[("cancel", "_Cancel"), ("move", "_Use Here")]);
            dialog.set_response_appearance("move", adw::ResponseAppearance::Suggested);
            let weak = self.downgrade();
            dialog.connect_response(Some("move"), move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut rest = this.shortcuts.borrow()[holder.option].clone();
                    rest.retain(|other| *other != keys);
                    this.save(&[(holder.option, rest), (shortcut.option, vec![keys.clone()])]);
                }
            });
            dialog.present(Some(&*self.obj()));
        }

        /// Its own keys again, or none: another may have got them since.
        fn set(&self, shortcut: &'static Shortcut, keys: Vec<Keys>) {
            let mut free = keys;
            free.retain(|keys| {
                shortcuts::holder(&self.shortcuts.borrow(), shortcut.option, keys).is_none()
            });
            self.save(&[(shortcut.option, free)]);
        }

        fn save(&self, new: &[(&str, Vec<Keys>)]) {
            self.saved(shortcuts::save(&self.original(), new));
        }

        fn saved(&self, saved: Result<(), String>) {
            // `lux-bridge` does this too, but seconds later when the system has
            // no file watch left for it.
            let sent = saved.and_then(|()| shortcuts::send().map_err(|err| err.to_string()));
            if let Err(err) = sent {
                eprintln!("lux-settings: {}: {err}", shortcuts::path().display());
            }
            self.load();
        }

        fn ask_reset(&self) {
            let dialog = adw::AlertDialog::new(
                Some("Reset All Shortcuts?"),
                Some("Every shortcut gets back the keys it had in the beginning."),
            );
            dialog.add_responses(&[("cancel", "_Cancel"), ("reset", "_Reset All")]);
            dialog.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            let weak = self.downgrade();
            dialog.connect_response(Some("reset"), move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.saved(shortcuts::reset());
                }
            });
            dialog.present(Some(&*self.obj()));
        }
    }
}

glib::wrapper! {
    pub struct ShortcutsPage(ObjectSubclass<imp::ShortcutsPage>)
        @extends adw::NavigationPage, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
