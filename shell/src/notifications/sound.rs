//! The sound of a notification: only when its program asks for one, by name
//! from the freedesktop sound theme or as a file. `pw-play` plays it.
//! https://specifications.freedesktop.org/sound-naming-spec/latest/

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

/// GNOME's switch for sounds like these.
const SCHEMA: &str = "org.gnome.desktop.sound";
const KEY: &str = "event-sounds";
/// Longest time a sound plays, in seconds.
const LONGEST: &str = "5";
/// Quiet after a sound, so that many notifications aren't a drum roll.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq)]
pub enum Sound {
    Name(String),
    File(PathBuf),
}

impl Sound {
    /// What the hints of a `Notify` call ask for.
    pub fn asked_for(parameters: &glib::Variant) -> Option<Sound> {
        let hints = parameters.try_child_value(6)?;
        let hints: HashMap<String, glib::Variant> = hints.get()?;
        let text = |name: &str| hints.get(name).and_then(|hint| hint.get::<String>());
        let silent = hints.get("suppress-sound");
        if silent.and_then(|silent| silent.get()) == Some(true) {
            return None;
        }
        let file = text("sound-file").and_then(|file| {
            // From the root, so that it can't be read as an option either.
            if file.starts_with('/') {
                Some(PathBuf::from(file))
            } else if file.starts_with("file:///") {
                gio::File::for_uri(&file).path()
            } else {
                None
            }
        });
        let name = || text("sound-name").filter(|name| is_name(name));
        file.map(Sound::File).or_else(|| name().map(Sound::Name))
    }

    /// Waits for the disk.
    fn find(self) -> Option<PathBuf> {
        match self {
            // Not a pipe or a device.
            Sound::File(file) => file.is_file().then_some(file),
            Sound::Name(name) => {
                let mut folders = vec![glib::user_data_dir()];
                folders.extend(glib::system_data_dirs());
                in_theme(&name, &folders)
            }
        }
    }
}

fn is_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    !name.is_empty() && name.len() <= 100 && !name.starts_with('.') && name.chars().all(plain)
}

/// The file for a name, or for a more general one: `message-new-email` is
/// `message-new`, then `message`.
fn in_theme(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    let mut name = name;
    loop {
        for folder in folders {
            for ending in ["oga", "ogg", "wav"] {
                let file = format!("sounds/freedesktop/stereo/{name}.{ending}");
                let file = folder.join(file);
                if file.is_file() {
                    return Some(file);
                }
            }
        }
        name = name.rsplit_once('-')?.0;
    }
}

pub struct Player {
    settings: Option<gio::Settings>,
    /// One sound at a time: others that come meanwhile are left out.
    busy: Cell<bool>,
}

impl Player {
    pub fn new() -> Rc<Player> {
        let source = gio::SettingsSchemaSource::default();
        let schema = source.and_then(|source| source.lookup(SCHEMA, true));
        Rc::new(Player {
            settings: schema.map(|_| gio::Settings::new(SCHEMA)),
            busy: Cell::new(false),
        })
    }

    pub fn play(self: &Rc<Self>, sound: Sound) {
        let on = self.settings.as_ref().is_none_or(|s| s.boolean(KEY));
        if !on || self.busy.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let file = gio::spawn_blocking(move || sound.find()).await;
            if let Ok(Some(file)) = file {
                if let Err(err) = run(&file).await {
                    eprintln!("lux-notifications: sound: {err}");
                }
                glib::timeout_future(PAUSE).await;
            }
            this.busy.set(false);
        });
    }
}

/// `timeout` ends it even when this program is gone by then.
async fn run(file: &Path) -> Result<(), glib::Error> {
    let command = [
        "timeout".as_ref(),
        LONGEST.as_ref(),
        "pw-play".as_ref(),
        "--media-role=Notification".as_ref(),
        "--".as_ref(),
        file.as_os_str(),
    ];
    let quiet = gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE;
    let player = gio::Subprocess::newv(&command, quiet)?;
    player.wait_future().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked_for(hints: &[(&str, glib::Variant)]) -> Option<Sound> {
        let hints: HashMap<&str, glib::Variant> = hints.iter().cloned().collect();
        let none: Vec<&str> = Vec::new();
        Sound::asked_for(&("app", 0u32, "", "Title", "", none, hints, -1i32).to_variant())
    }

    #[test]
    fn only_when_asked() {
        let name = ("sound-name", "message-new-instant".to_variant());
        let file = ("sound-file", "/a/b.oga".to_variant());
        assert_eq!(asked_for(&[]), None);
        assert_eq!(
            asked_for(std::slice::from_ref(&name)),
            Some(Sound::Name("message-new-instant".into()))
        );
        assert_eq!(
            asked_for(&[name.clone(), file.clone()]),
            Some(Sound::File("/a/b.oga".into()))
        );
        let silent = ("suppress-sound", true.to_variant());
        assert_eq!(asked_for(&[name, file, silent]), None);
    }

    #[test]
    fn nothing_odd() {
        for file in [
            "--help",
            "a.oga",
            "",
            "http://example.com/a.oga",
            "file://host/a",
        ] {
            assert_eq!(asked_for(&[("sound-file", file.to_variant())]), None);
        }
        for name in ["../../a", "", ".a", "a b"] {
            assert_eq!(asked_for(&[("sound-name", name.to_variant())]), None);
        }
        assert_eq!(asked_for(&[("sound-name", 5u32.to_variant())]), None);
        assert_eq!(Sound::File("/dev/zero".into()).find(), None);
        assert_eq!(Sound::File("/tmp".into()).find(), None);
    }

    #[test]
    fn falls_back_to_a_general_name() {
        let folder = std::env::temp_dir().join(format!("lux-sounds-{}", std::process::id()));
        let theme = folder.join("sounds/freedesktop/stereo");
        std::fs::create_dir_all(&theme).unwrap();
        let file = theme.join("message.oga");
        std::fs::write(&file, "").unwrap();
        let folders = ["/nowhere".into(), folder.clone()];
        assert_eq!(in_theme("message-new-email", &folders), Some(file));
        assert_eq!(in_theme("bell", &folders), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
