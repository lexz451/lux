//! The apps that open at login (XDG autostart): `.desktop` files in the
//! `autostart` folders. One in the user's folder replaces the system's of the
//! same name, and `Hidden=true` turns it off. systemd reads them at login
//! (session/README.md).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gtk::glib;

const GROUP: &str = "Desktop Entry";

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    /// Which app it is, for `set_enabled`.
    pub file: String,
    pub name: String,
    pub comment: Option<String>,
    pub icon: Option<String>,
    pub enabled: bool,
}

/// Where the files are.
pub struct Folders {
    pub user: PathBuf,
    /// The first one wins.
    pub system: Vec<PathBuf>,
}

impl Folders {
    pub fn new() -> Folders {
        let folder = |config: PathBuf| config.join("autostart");
        Folders {
            user: folder(glib::user_config_dir()),
            system: glib::system_config_dirs().into_iter().map(folder).collect(),
        }
    }

    /// By name. Only what would open on this desktop and is meant to be seen.
    pub fn apps(&self, desktop: &str) -> Vec<App> {
        let files: BTreeSet<String> = std::iter::once(&self.user)
            .chain(&self.system)
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.ends_with(".desktop"))
            .collect();
        let mut apps: Vec<App> = files
            .into_iter()
            .filter_map(|file| self.app(file, desktop))
            .collect();
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        apps
    }

    fn app(&self, file: String, desktop: &str) -> Option<App> {
        let user = load(&self.user.join(&file));
        let system = self.system(&file);
        let hidden = flag(user.as_ref().or(system.as_ref())?, "Hidden");
        // One that only turns the system's off may say nothing else.
        let entry = user.filter(has_command).or(system).filter(has_command)?;
        if !opens(&entry, desktop) {
            return None;
        }
        let text = |key| {
            let text = entry.locale_string(GROUP, key, None).ok()?;
            Some(text.to_string()).filter(|text| !text.is_empty())
        };
        Some(App {
            name: text("Name").unwrap_or_else(|| file.trim_end_matches(".desktop").to_owned()),
            comment: text("Comment"),
            icon: text("Icon"),
            enabled: !hidden,
            file,
        })
    }

    fn system(&self, file: &str) -> Option<glib::KeyFile> {
        self.system
            .iter()
            .find_map(|folder| load(&folder.join(file)))
    }

    /// From the next login.
    pub fn set_enabled(&self, file: &str, enabled: bool) -> Result<(), String> {
        let path = self.user.join(file);
        let user = load(&path);
        let system = self.system(file);
        if enabled && let (Some(user), Some(system)) = (&user, &system) {
            // Nothing of the user's own in it: without it, the system's holds
            // again, with its updates.
            let _ = user.remove_key(GROUP, "Hidden");
            if !has_command(user) || same(user, system) {
                return std::fs::remove_file(&path).map_err(|err| err.to_string());
            }
        }
        let entry = user.or(system).ok_or("no such file")?;
        entry.set_boolean(GROUP, "Hidden", !enabled);
        std::fs::create_dir_all(&self.user).map_err(|err| err.to_string())?;
        // Puts a new file in place of a link, and never writes through one: it
        // may lead to the app's own `.desktop` file.
        entry.save_to_file(&path).map_err(|err| err.to_string())
    }
}

fn load(path: &Path) -> Option<glib::KeyFile> {
    let file = glib::KeyFile::new();
    let flags = glib::KeyFileFlags::KEEP_COMMENTS | glib::KeyFileFlags::KEEP_TRANSLATIONS;
    file.load_from_file(path, flags).ok()?;
    file.has_group(GROUP).then_some(file)
}

fn flag(entry: &glib::KeyFile, key: &str) -> bool {
    entry.boolean(GROUP, key).unwrap_or(false)
}

fn has_command(entry: &glib::KeyFile) -> bool {
    entry.has_key(GROUP, "Exec").unwrap_or(false)
}

/// Whether systemd opens it on this desktop, but for `Hidden`, and it isn't
/// a part of the system that asks not to be shown.
fn opens(entry: &glib::KeyFile, desktop: &str) -> bool {
    let names = |key| {
        let list = entry.string_list(GROUP, key).ok()?;
        Some(
            desktop
                .split(':')
                .any(|name| list.iter().any(|item| item == name)),
        )
    };
    let missing = entry
        .string(GROUP, "TryExec")
        .is_ok_and(|program| glib::find_program_in_path(program.as_str()).is_none());
    !flag(entry, "NoDisplay")
        && !flag(entry, "X-systemd-skip")
        && entry.string(GROUP, "X-GNOME-Autostart-Phase").is_err()
        && names("OnlyShowIn") != Some(false)
        && names("NotShowIn") != Some(true)
        && !missing
}

fn same(a: &glib::KeyFile, b: &glib::KeyFile) -> bool {
    let values = |file: &glib::KeyFile| {
        let mut values = Vec::new();
        for group in file.groups().iter() {
            for key in file.keys(group).iter().flat_map(|keys| keys.iter()) {
                values.push((
                    group.to_string(),
                    key.to_string(),
                    file.value(group, key).ok(),
                ));
            }
        }
        values.sort();
        values
    };
    values(a) == values(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "[Desktop Entry]\n# Theirs\nType=Application\nName=Chat\nName[es]=Charla\n\
        Exec=chat --hidden\nIcon=chat\n\n[Desktop Action New]\nName=New\n";

    struct Test(PathBuf, Folders);

    impl Test {
        fn new(name: &str) -> Test {
            let id = std::process::id();
            let root = std::env::temp_dir().join(format!("lux-autostart-{name}-{id}"));
            let folders = Folders {
                user: root.join("user"),
                system: vec![root.join("first"), root.join("second")],
            };
            for folder in &folders.system {
                std::fs::create_dir_all(folder).unwrap();
            }
            Test(root, folders)
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn listed(&self) -> Vec<(String, bool)> {
            let apps = self.1.apps("Lux");
            apps.into_iter()
                .map(|app| (app.name, app.enabled))
                .collect()
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn on(name: &str) -> (String, bool) {
        (name.to_owned(), true)
    }

    fn off(name: &str) -> (String, bool) {
        (name.to_owned(), false)
    }

    #[test]
    fn lists_what_opens_here() {
        let test = Test::new("lists");
        test.write("first/chat.desktop", APP);
        test.write("second/chat.desktop", &APP.replace("Chat", "Older"));
        test.write("second/b.desktop", &APP.replace("Chat", "backup"));
        for (i, line) in [
            "NoDisplay=true",
            "OnlyShowIn=GNOME;KDE;",
            "NotShowIn=Lux;",
            "TryExec=/no/such/program",
            "X-systemd-skip=true",
            "X-GNOME-Autostart-Phase=Initialization",
        ]
        .iter()
        .enumerate()
        {
            let text = APP.replace("Icon=chat", line);
            test.write(&format!("first/not-{i}.desktop"), &text);
        }
        test.write(
            "first/yes.desktop",
            &APP.replace("Icon=chat", "OnlyShowIn=GNOME;Lux;"),
        );
        test.write("first/broken.desktop", "nonsense");
        test.write("first/readme.txt", APP);
        assert_eq!(test.listed(), [on("backup"), on("Chat"), on("Chat")]);
    }

    #[test]
    fn off_is_a_copy_and_on_removes_it() {
        let test = Test::new("copy");
        test.write("first/chat.desktop", APP);
        test.1.set_enabled("chat.desktop", false).unwrap();
        let copy = std::fs::read_to_string(test.0.join("user/chat.desktop")).unwrap();
        for kept in ["# Theirs", "Name[es]=Charla", "[Desktop Action New]"] {
            assert!(copy.contains(kept), "{kept} in {copy}");
        }
        assert!(copy.contains("Hidden=true"));
        assert_eq!(test.listed(), [off("Chat")]);
        test.1.set_enabled("chat.desktop", true).unwrap();
        assert!(!test.0.join("user/chat.desktop").exists());
        assert_eq!(test.listed(), [on("Chat")]);
    }

    #[test]
    fn the_users_own_stays() {
        let test = Test::new("own");
        test.write("first/chat.desktop", APP);
        test.write("user/chat.desktop", &APP.replace("--hidden", "--quiet"));
        test.write("user/mine.desktop", &APP.replace("Chat", "Mine"));
        for enabled in [false, true] {
            test.1.set_enabled("chat.desktop", enabled).unwrap();
            test.1.set_enabled("mine.desktop", enabled).unwrap();
            assert_eq!(
                test.listed(),
                [("Chat".into(), enabled), ("Mine".into(), enabled)]
            );
        }
        let text = std::fs::read_to_string(test.0.join("user/chat.desktop")).unwrap();
        assert!(text.contains("--quiet"));
    }

    /// As session/README.md says to turn one off by hand.
    #[test]
    fn a_file_that_only_turns_off() {
        let test = Test::new("only");
        test.write("first/chat.desktop", APP);
        let text = "[Desktop Entry]\nType=Application\nHidden=true\n";
        test.write("user/chat.desktop", text);
        test.write("user/alone.desktop", text);
        assert_eq!(test.listed(), [off("Chat")]);
        test.1.set_enabled("chat.desktop", true).unwrap();
        assert_eq!(test.listed(), [on("Chat")]);
    }

    #[test]
    fn a_link_is_replaced_not_followed() {
        let test = Test::new("link");
        test.write("apps/chat.desktop", APP);
        std::fs::create_dir_all(&test.1.user).unwrap();
        let link = test.1.user.join("chat.desktop");
        std::os::unix::fs::symlink(test.0.join("apps/chat.desktop"), &link).unwrap();
        test.1.set_enabled("chat.desktop", false).unwrap();
        assert_eq!(test.listed(), [off("Chat")]);
        assert!(!link.is_symlink());
        let theirs = std::fs::read_to_string(test.0.join("apps/chat.desktop")).unwrap();
        assert_eq!(theirs, APP);
    }
}
