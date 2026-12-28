//! The terminal (Ptyxis) with see-through windows (bridge/windows.rs). It paints
//! its background itself, over any `gtk.css`, and has a setting for how see-through
//! that is, in each of its profiles. Lux changes the profiles the user left solid,
//! and takes that back when the choice is off, and at the end of the session, since
//! the user's other desktops share the setting.
//!
//! `~/.local/state/lux/terminal.ini` says which profiles are Lux's to change, also
//! after a crash. One that the user changes in the meantime is theirs until the
//! choice is off.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::{ini, windows_config};

const SCHEMA: &str = "org.gnome.Ptyxis";
const PROFILES: &str = "profile-uuids";
const PROFILE_SCHEMA: &str = "org.gnome.Ptyxis.Profile";
const KEY: &str = "opacity";
const SOLID: f64 = 1.0;
/// As the other windows (theme/generate.py).
const SEE_THROUGH: f64 = 0.8;
/// What it was until 2026-12-27. A crash may have left it.
const BEFORE: f64 = 0.7;

const GROUP: &str = "profiles";
const OURS: &str = "lux";
const THEIRS: &str = "user";

/// While windows are see-through.
struct Terminal {
    /// Has the list of profiles: the first one is made when the terminal first starts.
    settings: gio::Settings,
    /// Those Lux changed, watched for a change by the user.
    changed: RefCell<HashMap<String, gio::Settings>>,
}

thread_local! {
    static TERMINAL: RefCell<Option<Terminal>> = const { RefCell::new(None) };
}

/// Follow the choice. Doing it again changes nothing.
pub fn follow(see_through: bool) {
    let path = state();
    if see_through {
        if TERMINAL.with_borrow(Option::is_some) || !installed() {
            return;
        }
        let settings = gio::Settings::new(SCHEMA);
        settings.connect_changed(Some(PROFILES), |_, _| change_all());
        let changed = RefCell::default();
        TERMINAL.set(Some(Terminal { settings, changed }));
        change_all();
    } else if path.exists() {
        take_back(&path);
        // Without the blur for now, but still chosen: what is whose stays noted.
        if !windows_config::see_through()
            && let Err(err) = std::fs::remove_file(&path)
        {
            eprintln!("lux-bridge: terminal: {}: {err}", path.display());
        }
    }
}

/// The session is over. What is whose stays noted for the next one.
pub fn end() {
    let path = state();
    if path.exists() {
        take_back(&path);
        gio::Settings::sync();
    }
}

fn state() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
    let state = state.filter(|state| state.is_absolute());
    let state = state.unwrap_or_else(|| glib::home_dir().join(".local/state"));
    state.join("lux/terminal.ini")
}

fn installed() -> bool {
    let has = |schema, key| {
        let source = gio::SettingsSchemaSource::default();
        source
            .and_then(|source| source.lookup(schema, true))
            .is_some_and(|schema| schema.has_key(key))
    };
    has(SCHEMA, PROFILES) && has(PROFILE_SCHEMA, KEY)
}

fn profile(id: &str) -> gio::Settings {
    gio::Settings::with_path(PROFILE_SCHEMA, &format!("/org/gnome/Ptyxis/Profiles/{id}/"))
}

fn change_all() {
    TERMINAL.with_borrow(|terminal| {
        let Some(terminal) = terminal else { return };
        for id in &terminal.settings.strv(PROFILES) {
            if terminal.changed.borrow().contains_key(id.as_str()) {
                continue;
            }
            match change(&state(), id) {
                Ok(Some(profile)) => {
                    terminal
                        .changed
                        .borrow_mut()
                        .insert(id.to_string(), profile);
                }
                Ok(None) => {}
                Err(err) => eprintln!("lux-bridge: terminal: {err}"),
            }
        }
    });
}

/// Make a profile see-through, unless it's the user's.
fn change(path: &Path, id: &str) -> Result<Option<gio::Settings>, String> {
    let profile = profile(id);
    if !is_ours(owner(path, id).as_deref(), profile.double(KEY)) {
        note(path, id, THEIRS)?;
        return Ok(None);
    }
    // Noted first: what a crash leaves can then be taken back.
    note(path, id, OURS)?;
    profile
        .set_double(KEY, SEE_THROUGH)
        .map_err(|err| err.to_string())?;
    let (path, id) = (path.to_owned(), id.to_owned());
    profile.connect_changed(Some(KEY), move |profile, _| {
        if profile.double(KEY) != SEE_THROUGH
            && let Err(err) = note(&path, &id, THEIRS)
        {
            eprintln!("lux-bridge: terminal: {err}");
        }
    });
    Ok(Some(profile))
}

/// Lux's to change: solid when Lux first saw it, and since then only changed by Lux.
fn is_ours(owner: Option<&str>, opacity: f64) -> bool {
    match owner {
        // Taken back at the end of the last session, or left by a crash.
        Some(OURS) => [SOLID, SEE_THROUGH, BEFORE].contains(&opacity),
        Some(_) => false,
        None => opacity == SOLID,
    }
}

fn take_back(path: &Path) {
    // No longer watched.
    TERMINAL.set(None);
    if !installed() {
        return;
    }
    for id in noted(path) {
        let profile = profile(&id);
        if owner(path, &id).as_deref() == Some(OURS)
            && [SEE_THROUGH, BEFORE].contains(&profile.double(KEY))
        {
            profile.reset(KEY);
        }
    }
}

fn read(path: &Path) -> glib::KeyFile {
    let file = glib::KeyFile::new();
    let _ = file.load_from_file(path, glib::KeyFileFlags::NONE);
    file
}

fn noted(path: &Path) -> Vec<String> {
    let ids = read(path).keys(GROUP);
    ids.map(|ids| ids.iter().map(|id| id.to_string()).collect())
        .unwrap_or_default()
}

fn owner(path: &Path, id: &str) -> Option<String> {
    read(path).string(GROUP, id).ok().map(String::from)
}

fn note(path: &Path, id: &str, owner: &str) -> Result<(), String> {
    ini::edit(path, |file| file.set_string(GROUP, id, owner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_the_users_profiles_alone() {
        assert!(is_ours(None, SOLID));
        assert!(!is_ours(None, 0.9));
        // The user's own, though it's the same as Lux's.
        assert!(!is_ours(None, SEE_THROUGH));
        assert!(is_ours(Some(OURS), SOLID));
        assert!(is_ours(Some(OURS), SEE_THROUGH));
        assert!(!is_ours(Some(OURS), 0.5));
        assert!(!is_ours(Some(THEIRS), SOLID));
    }

    #[test]
    fn remembers_whose_a_profile_is() {
        let folder = std::env::temp_dir().join(format!("lux-terminal-{}", std::process::id()));
        let path = folder.join("terminal.ini");
        assert!(noted(&path).is_empty());
        note(&path, "a", OURS).unwrap();
        note(&path, "b", OURS).unwrap();
        note(&path, "a", THEIRS).unwrap();
        assert_eq!(noted(&path), ["a", "b"]);
        assert_eq!(owner(&path, "a").as_deref(), Some(THEIRS));
        assert_eq!(owner(&path, "b").as_deref(), Some(OURS));
        assert_eq!(owner(&path, "c"), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
