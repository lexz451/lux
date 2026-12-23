//! The notifications in a file, so that they're still there after a crash and
//! at the next login. Only this user can read it, and there's no file while
//! there are no notifications. Not in it: transient ones, and pictures.

use std::collections::HashSet;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::image::Picture;
use crate::notification::{App, Notification, Timeout};
use crate::reply::Reply;
use crate::store::MAX;

/// Changes when the file does; another one's is not read.
const VERSION: u64 = 1;
/// Starts with the same file, without coming to a `save`.
const TRIES: u64 = 2;
/// Larger isn't ours.
const MAX_FILE: u64 = 8 << 20;

fn file() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
    let state = state.filter(|folder| folder.is_absolute());
    let state = state.unwrap_or_else(|| glib::home_dir().join(".local/state"));
    state.join("lux/notifications.json")
}

/// The stored ones, oldest first. If one of them makes this program crash, it
/// doesn't for long: the file counts the starts since the last `save`.
pub fn take(connection: &gio::DBusConnection) -> Vec<Notification> {
    let file = file();
    let Some(stored) = open(&file) else {
        if let Err(err) = remove(&file) {
            eprintln!("lux-notifications: {}: {err}", file.display());
        }
        return Vec::new();
    };
    // On another bus, as after a new login, the same names are others'.
    let same_bus = stored["bus"].as_str() == Some(connection.guid().as_str());
    let there = if same_bus {
        names(connection)
    } else {
        HashSet::new()
    };
    read(&stored, &there)
}

/// What's in the file, unless it has been tried too often. Counts this try.
fn open(file: &Path) -> Option<Value> {
    if std::fs::metadata(file).ok()?.len() > MAX_FILE {
        return None;
    }
    let mut stored: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    let tries = stored.get("tries")?.as_u64()?;
    if tries >= TRIES {
        return None;
    }
    stored["tries"] = json!(tries + 1);
    replace(file, &stored.to_string()).ok()?;
    Some(stored)
}

/// Everyone on the bus.
fn names(connection: &gio::DBusConnection) -> HashSet<String> {
    const BUS: &str = "org.freedesktop.DBus";
    let names = connection.call_sync(
        Some(BUS),
        "/org/freedesktop/DBus",
        BUS,
        "ListNames",
        None,
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    );
    let names = names.ok().and_then(|names| names.child_value(0).get());
    let names: Vec<String> = names.unwrap_or_default();
    names.into_iter().collect()
}

pub fn save(connection: &gio::DBusConnection, items: &[Notification]) {
    let file = file();
    let kept: Vec<Value> = items
        .iter()
        .filter(|item| !item.transient)
        .map(write)
        .collect();
    let result = if kept.is_empty() {
        remove(&file)
    } else {
        let bus = connection.guid();
        let all = json!({
            "version": VERSION,
            "tries": 0,
            "bus": bus.as_str(),
            "notifications": kept,
        });
        replace(&file, &all.to_string())
    };
    if let Err(err) = result {
        eprintln!("lux-notifications: {}: {err}", file.display());
    }
}

fn remove(file: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// All of the new text or all of the old, and never readable by others.
fn replace(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    let new = file.with_extension("new");
    // One left over from a crash could have another mode.
    remove(&new)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?
        .write_all(text.as_bytes())?;
    std::fs::rename(&new, file)
}

fn write(item: &Notification) -> Value {
    let desktop = item.app.desktop.as_ref().and_then(|app| app.id());
    let icon = match &item.icon {
        Some(Picture::Icon(icon)) => icon.to_string(),
        _ => None,
    };
    let expires = match item.timeout {
        Timeout::After(time) => Some(time.as_millis() as u64),
        _ => None,
    };
    json!({
        "id": item.id,
        "sender": item.sender,
        "app": item.app.key,
        "app-name": item.app.name,
        "desktop": desktop.as_deref(),
        "icon": icon.as_deref(),
        "title": item.title,
        "body": item.body,
        "actions": item.actions,
        "reply": item.reply.as_ref().map(|reply| [&reply.label, &reply.placeholder]),
        "default": item.has_default,
        "critical": item.critical,
        "resident": item.resident,
        "live": item.live,
        "expires": expires,
        "time": item.time,
    })
}

/// `there`: who is on the bus. The others' notifications are only history.
fn read(stored: &Value, there: &HashSet<String>) -> Vec<Notification> {
    if stored["version"].as_u64() != Some(VERSION) {
        return Vec::new();
    }
    let mut ids = HashSet::new();
    let items = stored["notifications"].as_array().into_iter().flatten();
    let mut items: Vec<Notification> = items
        .filter_map(|item| read_one(item, there))
        .filter(|item| ids.insert(item.id))
        .collect();
    items.drain(..items.len().saturating_sub(MAX));
    items
}

fn read_one(item: &Value, there: &HashSet<String>) -> Option<Notification> {
    let text = |name: &str| item[name].as_str().map(str::to_owned);
    let flag = |name: &str| item[name].as_bool().unwrap_or(false);
    let desktop = text("desktop").and_then(|id| gio_unix::DesktopAppInfo::new(&id));
    let icon = desktop.as_ref().and_then(|desktop| desktop.icon());
    let icon = icon.or_else(|| gio::Icon::for_string(&text("icon")?).ok());
    let actions = item["actions"].as_array().into_iter().flatten();
    let sender = text("sender").unwrap_or_default();
    Some(Notification {
        id: u32::try_from(item["id"].as_u64()?)
            .ok()
            .filter(|id| *id != 0)?,
        app: App {
            key: text("app")?,
            name: text("app-name")?,
            desktop,
        },
        icon: icon.map(Picture::Icon),
        image: None,
        title: text("title")?,
        body: text("body")?,
        actions: actions
            .filter_map(|action| {
                let part = |at: usize| action[at].as_str().map(str::to_owned);
                Some((part(0)?, part(1)?))
            })
            .collect(),
        reply: item["reply"].as_array().and_then(|reply| {
            Some(Reply {
                label: reply.first()?.as_str()?.to_owned(),
                placeholder: reply.get(1)?.as_str()?.to_owned(),
            })
        }),
        has_default: flag("default"),
        critical: flag("critical"),
        timeout: match item["expires"].as_u64() {
            Some(time) => Timeout::After(Duration::from_millis(time)),
            None => Timeout::Default,
        },
        transient: false,
        resident: flag("resident"),
        live: flag("live") && there.contains(&sender),
        sender,
        time: item["time"].as_i64()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notification::tests::notify;
    use std::os::unix::fs::PermissionsExt;

    fn stored(items: &[Notification]) -> Value {
        let items: Vec<Value> = items.iter().map(write).collect();
        let all = json!({ "version": VERSION, "bus": "x", "notifications": items });
        serde_json::from_str(&all.to_string()).unwrap()
    }

    fn item(id: u32, sender: &str) -> Notification {
        let actions = ["default", "Open", "a", "Reply", "inline-reply", "Answer"];
        let mut item = notify("app", &actions, vec![], 900);
        item.id = id;
        item.sender = sender.into();
        item.time = 1_700_000_000;
        item
    }

    #[test]
    fn survives_the_trip() {
        let all = stored(&[item(7, ":1.5"), item(8, ":1.6")]);
        let back = read(&all, &HashSet::from([":1.5".to_owned()]));
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].id, back[1].id), (7, 8));
        assert_eq!((&*back[0].title, &*back[0].body), ("Title", "Body"));
        assert_eq!(back[0].actions, [("a".to_owned(), "Reply".to_owned())]);
        assert_eq!(back[0].timeout, Timeout::After(Duration::from_millis(900)));
        assert_eq!(back[0].time, 1_700_000_000);
        assert!(back[0].has_default);
        assert_eq!(back[0].reply, item(7, "").reply);
        assert!(back[0].reply.is_some());
        // The second one's program is gone.
        assert!(back[0].live && !back[1].live);
    }

    #[test]
    fn a_broken_file_is_no_trouble() {
        let there = HashSet::new();
        assert!(read(&json!(null), &there).is_empty());
        assert!(read(&json!({ "version": 2, "notifications": [] }), &there).is_empty());
        let mut all = stored(&[item(1, ""), item(1, ""), item(2, ""), item(3, "")]);
        all["notifications"][2]["title"] = json!(5);
        all["notifications"][3]["id"] = json!(0);
        assert_eq!(read(&all, &there).len(), 1);
        let many: Vec<Notification> = (1..=300).map(|id| item(id, "")).collect();
        let back = read(&stored(&many), &there);
        assert_eq!((back.len(), back[MAX - 1].id), (MAX, 300));
    }

    #[test]
    fn gives_up_on_a_file() {
        let file = std::env::temp_dir().join(format!("lux-tries-{}", std::process::id()));
        replace(&file, r#"{ "tries": 0 }"#).unwrap();
        assert!(open(&file).is_some());
        assert!(open(&file).is_some());
        assert!(open(&file).is_none());
        remove(&file).unwrap();
    }

    #[test]
    fn only_for_this_user() {
        let folder = std::env::temp_dir().join(format!("lux-history-{}", std::process::id()));
        let file = folder.join("lux/notifications.json");
        replace(&file, "one").unwrap();
        replace(&file, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
        assert!(open(&file).is_none());
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        remove(&file).unwrap();
        remove(&file).unwrap();
        std::fs::remove_dir(folder.join("lux")).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }
}
