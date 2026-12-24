//! Who can log in, from AccountsService, and who did last, from a file of the
//! login screen's own.

use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};
use lux_shell::{dbus, ini, logind};

const NAME: &str = "org.freedesktop.Accounts";
/// Without an answer by then, the user types their name.
const TIMEOUT: i32 = 5000;
/// Pictures with a longer side aren't shown: they come from the users, and a
/// small file can be a huge picture. AccountsService's are 96 to 512.
const LARGEST_PICTURE: i32 = 2048;

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// The account's name, "alex".
    pub user: String,
    /// The one people read, "Alex Doe".
    pub name: String,
    pub picture: Option<gdk::Texture>,
    pub uid: Option<u32>,
}

/// Everyone who can log in, by name. Empty when nobody can be listed.
pub async fn all() -> Vec<Person> {
    match list().await {
        Ok(people) => people,
        Err(err) => {
            eprintln!("lux-greeter: the list of users: {err}");
            Vec::new()
        }
    }
}

async fn list() -> Result<Vec<Person>, glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::System).await?;
    let call = |path: String, interface: &'static str, method: &'static str, args| {
        let bus = bus.clone();
        async move {
            let flags = gio::DBusCallFlags::NONE;
            bus.call_future(
                Some(NAME),
                &path,
                interface,
                method,
                Some(&args),
                None,
                flags,
                TIMEOUT,
            )
            .await
        }
    };
    let users = call(
        "/org/freedesktop/Accounts".into(),
        NAME,
        "ListCachedUsers",
        ().to_variant(),
    )
    .await?;
    let mut people = Vec::new();
    for path in users.child_value(0).iter() {
        let args = ("org.freedesktop.Accounts.User",).to_variant();
        let path = path.str().unwrap_or_default().to_owned();
        match call(path, "org.freedesktop.DBus.Properties", "GetAll", args).await {
            Ok(properties) => people.extend(person(&properties.child_value(0)).await),
            // Deleted meanwhile.
            Err(err) => eprintln!("lux-greeter: a user: {err}"),
        }
    }
    people.sort_by_key(|person| (person.name.to_lowercase(), person.user.clone()));
    Ok(people)
}

async fn person(properties: &glib::Variant) -> Option<Person> {
    let mut person = listed(properties)?;
    let file = dbus::dict_get(properties, "IconFile")?.get::<String>()?;
    if !file.is_empty() {
        let picture = gio::spawn_blocking(move || picture(&file)).await;
        person.picture = picture.ok().flatten();
    }
    Some(person)
}

/// The person, still without their picture. None for accounts nobody logs in
/// with.
fn listed(properties: &glib::Variant) -> Option<Person> {
    let is = |name| {
        let value = dbus::dict_get(properties, name).and_then(|value| value.get());
        value.unwrap_or(false)
    };
    if is("SystemAccount") || is("Locked") {
        return None;
    }
    let text = |name| dbus::dict_get(properties, name)?.get::<String>();
    let user = text("UserName").filter(|user| !user.is_empty())?;
    let name = logind::one_line(&text("RealName").unwrap_or_default(), 60);
    Some(Person {
        name: if name.is_empty() { user.clone() } else { name },
        user,
        picture: None,
        uid: dbus::dict_get(properties, "Uid")
            .and_then(|uid| uid.get::<u64>())
            .and_then(|uid| uid.try_into().ok()),
    })
}

/// Call it off the main thread.
fn picture(file: &str) -> Option<gdk::Texture> {
    let (_, width, height) = gdk_pixbuf::Pixbuf::file_info(file)?;
    if width.max(height) > LARGEST_PICTURE {
        eprintln!("lux-greeter: {file}: {width}x{height} is too large");
        return None;
    }
    gdk::Texture::from_filename(file)
        .inspect_err(|err| eprintln!("lux-greeter: {file}: {err}"))
        .ok()
}

/// Who logged in last, and what session each one had last.
pub struct Memory {
    file: PathBuf,
}

impl Memory {
    pub fn new() -> Memory {
        Memory {
            file: glib::user_data_dir().join("lux-greeter.ini"),
        }
    }

    fn read(&self, group: &str, key: &str) -> Option<String> {
        let file = glib::KeyFile::new();
        file.load_from_file(&self.file, glib::KeyFileFlags::NONE)
            .ok()?;
        file.string(group, key).ok().map(Into::into)
    }

    pub fn last_user(&self) -> Option<String> {
        self.read("last", "user").filter(|user| !user.is_empty())
    }

    /// The ID of the user's session.
    pub fn session(&self, user: &str) -> Option<String> {
        self.read(&group(user), "session")
    }

    pub fn save(&self, user: &str, session: &str) {
        let saved = ini::edit(&self.file, |file| {
            file.set_string("last", "user", user);
            file.set_string(&group(user), "session", session);
        });
        if let Err(err) = saved {
            eprintln!("lux-greeter: {}: {err}", self.file.display());
        }
    }
}

/// Typed names can have anything in them, a key file's group can't.
fn group(user: &str) -> String {
    let plain = |c: char| {
        if "[]".contains(c) || c.is_control() {
            '_'
        } else {
            c
        }
    };
    format!("user {}", user.chars().map(plain).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(user: &str, name: &str, locked: bool, system: bool) -> glib::Variant {
        let properties = glib::VariantDict::new(None);
        properties.insert("UserName", user);
        properties.insert("RealName", name);
        properties.insert("Locked", locked);
        properties.insert("SystemAccount", system);
        properties.end()
    }

    #[test]
    fn lists_who_can_log_in() {
        let name = |account| listed(&account).map(|person| person.name);
        assert_eq!(
            name(account("ada", "Ada\nL", false, false)),
            Some("Ada L".into())
        );
        assert_eq!(name(account("ada", "", false, false)), Some("ada".into()));
        assert_eq!(name(account("ada", "Ada", true, false)), None);
        assert_eq!(name(account("bin", "bin", false, true)), None);
        assert_eq!(name(account("", "", false, false)), None);
    }

    #[test]
    fn remembers_the_last_one() {
        let folder = std::env::temp_dir().join(format!("lux-greeter-{}", std::process::id()));
        let memory = Memory {
            file: folder.join("state.ini"),
        };
        assert_eq!(memory.last_user(), None);
        memory.save("ada", "lux");
        memory.save("b[o]b", "other");
        assert_eq!(memory.last_user(), Some("b[o]b".into()));
        assert_eq!(memory.session("ada"), Some("lux".into()));
        assert_eq!(memory.session("b[o]b"), Some("other".into()));
        assert_eq!(memory.session("eve"), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
