//! The settings files in `~/.config/lux`. Programs and Lux's pages in the
//! settings app (`settings/pages`, which builds this same file) share them.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

pub fn path(name: &str) -> PathBuf {
    glib::user_config_dir().join("lux").join(name)
}

/// Change some values and keep the rest of the file, comments too. A file
/// that can't be read stays as it is.
pub fn edit(path: &Path, change: impl FnOnce(&glib::KeyFile)) -> Result<(), String> {
    let file = glib::KeyFile::new();
    if path.exists() {
        file.load_from_file(path, glib::KeyFileFlags::KEEP_COMMENTS)
            .map_err(|err| err.to_string())?;
    }
    change(&file);
    let folder = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(folder).map_err(|err| err.to_string())?;
    // Saving replaces the file: for a link, the one it points to.
    let path = path.canonicalize().unwrap_or(path.to_owned());
    file.save_to_file(path).map_err(|err| err.to_string())
}

/// Call `changed` when the file changes, whoever wrote it, for as long as the
/// monitor returned is kept.
pub fn watch(path: &Path, changed: impl Fn() + 'static) -> Option<gio::FileMonitor> {
    // Without the folder, GIO only looks for it every 4 seconds.
    let folder = path.parent().unwrap_or(Path::new("/"));
    if let Err(err) = std::fs::create_dir_all(folder) {
        eprintln!("creating {}: {err}", folder.display());
    }
    let monitor = gio::File::for_path(path)
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .inspect_err(|err| eprintln!("watching {}: {err}", path.display()))
        .ok()?;
    monitor.connect_changed(move |_, _, _, _| changed());
    Some(monitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_rest_of_the_file() {
        let folder = std::env::temp_dir().join(format!("lux-ini-{}", std::process::id()));
        let path = folder.join("lux").join("test.ini");
        let set = |value| edit(&path, |file| file.set_integer("test", "a", value));

        // Neither the file nor its folder is there yet.
        set(1).unwrap();
        std::fs::write(&path, "[test]\n# Mine\nb=x\na=1\n[other]\nc=2\n").unwrap();
        set(3).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for kept in ["# Mine", "b=x", "a=3", "[other]", "c=2"] {
            assert!(text.contains(kept), "{kept} in {text}");
        }

        let link = folder.join("link.ini");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        edit(&link, |file| file.set_integer("test", "a", 5)).unwrap();
        assert!(link.is_symlink());
        assert!(std::fs::read_to_string(&path).unwrap().contains("a=5"));

        std::fs::write(&path, "not a key file").unwrap();
        assert!(set(4).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not a key file");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
