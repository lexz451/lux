//! lux-capture's settings: `~/.config/lux/capture.ini`, read for each
//! capture. The toolbar writes `sound`; the Screen Capture page in Lux's
//! settings (`settings/pages`), which builds this same file, writes the rest.
//! shell/README.md describes them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::glib;

use crate::ini;

const GROUP: &str = "capture";

/// What a recording records besides the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sound {
    #[default]
    Off,
    /// What the computer plays.
    Computer,
    Microphone,
}

impl Sound {
    pub fn name(self) -> &'static str {
        match self {
            Sound::Off => "off",
            Sound::Computer => "computer",
            Sound::Microphone => "microphone",
        }
    }

    fn parse(name: &str) -> Option<Sound> {
        [Sound::Off, Sound::Computer, Sound::Microphone]
            .into_iter()
            .find(|sound| sound.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// None: Screenshots in the user's Pictures folder.
    pub screenshot_folder: Option<PathBuf>,
    /// None: Screencasts in the user's Videos folder.
    pub recording_folder: Option<PathBuf>,
    /// How long the thumbnail stays; zero for none.
    pub thumbnail: Duration,
    /// The pointer in screenshots. Recordings always have it.
    pub pointer: bool,
    /// The shadow in pictures of windows.
    pub window_shadow: bool,
    pub sound: Sound,
    /// Frames per second in recordings.
    pub frame_rate: i32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            screenshot_folder: None,
            recording_folder: None,
            thumbnail: Duration::from_secs(6),
            pointer: false,
            window_shadow: true,
            sound: Sound::Off,
            frame_rate: 30,
        }
    }
}

impl Config {
    pub fn load() -> Config {
        match std::fs::read_to_string(path()) {
            Ok(text) => Config::parse(&text),
            Err(_) => Config::default(),
        }
    }

    /// Missing or invalid values keep their defaults.
    fn parse(text: &str) -> Config {
        let mut config = Config::default();
        let file = glib::KeyFile::new();
        if let Err(err) = file.load_from_data(text, glib::KeyFileFlags::NONE) {
            eprintln!("lux-capture: {}: {err}", path().display());
            return config;
        }
        let folder = |key| folder(&file.string(GROUP, key).ok()?, &glib::home_dir());
        config.screenshot_folder = folder("screenshot-folder");
        config.recording_folder = folder("recording-folder");
        if let Ok(seconds) = file.integer(GROUP, "thumbnail-seconds") {
            config.thumbnail = Duration::from_secs(seconds.clamp(0, 60) as u64);
        }
        if let Ok(pointer) = file.boolean(GROUP, "pointer") {
            config.pointer = pointer;
        }
        if let Ok(shadow) = file.boolean(GROUP, "window-shadow") {
            config.window_shadow = shadow;
        }
        if let Ok(rate) = file.integer(GROUP, "frame-rate") {
            config.frame_rate = rate.clamp(5, 120);
        }
        let sound = file.string(GROUP, "sound").ok();
        config.sound = sound.and_then(|s| Sound::parse(&s)).unwrap_or_default();
        config
    }

    /// Set the values that differ from `old`. The others may be missing from
    /// the file, and follow the defaults.
    fn write(&self, old: &Config, file: &glib::KeyFile) {
        let folder = |key, new: &Option<PathBuf>, old| match new {
            new if new == old => {}
            Some(path) => file.set_string(GROUP, key, &folder_text(path, &glib::home_dir())),
            None => {
                let _ = file.remove_key(GROUP, key);
            }
        };
        folder(
            "screenshot-folder",
            &self.screenshot_folder,
            &old.screenshot_folder,
        );
        folder(
            "recording-folder",
            &self.recording_folder,
            &old.recording_folder,
        );
        if self.thumbnail != old.thumbnail {
            file.set_integer(GROUP, "thumbnail-seconds", self.thumbnail.as_secs() as i32);
        }
        if self.pointer != old.pointer {
            file.set_boolean(GROUP, "pointer", self.pointer);
        }
        if self.window_shadow != old.window_shadow {
            file.set_boolean(GROUP, "window-shadow", self.window_shadow);
        }
        if self.sound != old.sound {
            file.set_string(GROUP, "sound", self.sound.name());
        }
        if self.frame_rate != old.frame_rate {
            file.set_integer(GROUP, "frame-rate", self.frame_rate);
        }
    }

    pub fn screenshots(&self) -> PathBuf {
        self.screenshot_folder.clone().unwrap_or_else(|| {
            user_folder(glib::UserDirectory::Pictures, "Pictures").join("Screenshots")
        })
    }

    pub fn recordings(&self) -> PathBuf {
        self.recording_folder.clone().unwrap_or_else(|| {
            user_folder(glib::UserDirectory::Videos, "Videos").join("Screencasts")
        })
    }
}

/// Change some settings, and keep everything else in the file. False if that
/// failed.
pub fn save(change: impl FnOnce(&mut Config)) -> bool {
    let path = path();
    let old = Config::load();
    let mut new = old.clone();
    change(&mut new);
    if new == old {
        return true;
    }
    let result = ini::edit(&path, |file| new.write(&old, file));
    if let Err(err) = &result {
        eprintln!("lux-capture: saving {}: {err}", path.display());
    }
    result.is_ok()
}

/// An absolute path, or one that starts with `~/`.
fn folder(value: &str, home: &Path) -> Option<PathBuf> {
    match value.strip_prefix("~/") {
        Some(rest) => Some(home.join(rest)),
        None => Some(PathBuf::from(value)).filter(|path| path.is_absolute()),
    }
}

fn user_folder(which: glib::UserDirectory, fallback: &str) -> PathBuf {
    glib::user_special_dir(which).unwrap_or_else(|| glib::home_dir().join(fallback))
}

/// The path as `folder` reads it: `~/` for the home folder.
pub fn folder_text(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub fn path() -> PathBuf {
    ini::path("capture.ini")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values() {
        let config = Config::parse(
            "[capture]\nscreenshot-folder=/srv/shots\nthumbnail-seconds=0\npointer=true\n\
             window-shadow=false\nsound=microphone\nframe-rate=600\n",
        );
        assert_eq!(config.screenshots(), Path::new("/srv/shots"));
        assert_eq!(config.thumbnail, Duration::ZERO);
        assert!(config.pointer && !config.window_shadow);
        assert_eq!(config.sound, Sound::Microphone);
        assert_eq!(config.frame_rate, 120);
    }

    #[test]
    fn bad_values_keep_defaults() {
        let config = Config::parse(
            "[capture]\nrecording-folder=here\nthumbnail-seconds=soon\npointer=7\nsound=loud\n",
        );
        assert_eq!(config, Config::default());
        assert_eq!(Config::parse("not a key file"), Config::default());
    }

    #[test]
    fn writes_only_what_changed() {
        let old = Config::parse("[capture]\nframe-rate=60\nrecording-folder=/srv/casts\n");
        let new = Config {
            screenshot_folder: Some(glib::home_dir().join("My; Shots")),
            recording_folder: None,
            thumbnail: Duration::ZERO,
            pointer: true,
            ..old.clone()
        };
        let file = glib::KeyFile::new();
        file.set_string(GROUP, "recording-folder", "/srv/casts");
        new.write(&old, &file);
        let keys = file.keys(GROUP).unwrap();
        let keys: Vec<String> = keys.iter().map(|key| key.to_string()).collect();
        assert_eq!(keys, ["screenshot-folder", "thumbnail-seconds", "pointer"]);
        file.set_integer(GROUP, "frame-rate", 60);
        assert_eq!(Config::parse(&file.to_data()), new);
    }

    #[test]
    fn folders_can_start_at_home() {
        let home = Path::new("/home/x");
        assert_eq!(folder("~/Shots", home), Some(home.join("Shots")));
        assert_eq!(folder("Shots", home), None);
        assert_eq!(folder("", home), None);
        assert_eq!(folder_text(&home.join("Shots"), home), "~/Shots");
        assert_eq!(folder(&folder_text(home, home), home), Some(home.into()));
        assert_eq!(folder_text(Path::new("/srv/x"), home), "/srv/x");
    }
}
