//! What polkit asks for: BeginAuthentication's arguments, read. The words in it
//! come from the program that asks, or from its package: they're shown as they
//! are, without markup, on few lines.

use std::process::Command;

use gtk::glib;
use lux_shell::dbus;

/// Characters shown of the program's words. The window cuts lines as well.
const LONGEST: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    /// "alex".
    pub user: String,
    /// "Alex Doe".
    pub name: String,
}

#[derive(Debug, PartialEq)]
pub struct Request {
    pub action: String,
    pub message: String,
    /// polkit's own word for which process it's about, not that process's.
    pub pid: Option<u32>,
    pub cookie: String,
    /// Any one of them will do.
    pub uids: Vec<u32>,
}

impl Request {
    /// From `(sssa{ss}sa(sa{sv}))`.
    pub fn read(arguments: &glib::Variant) -> Option<Request> {
        let text = |at| arguments.child_value(at).str().map(str::to_owned);
        let details = arguments.child_value(3);
        let pid = dbus::dict_get(&details, "polkit.subject-pid");
        let uids = arguments.child_value(5).iter().filter_map(|identity| {
            // Groups are resolved by polkit already.
            (identity.child_value(0).str()? == "unix-user")
                .then(|| dbus::dict_get(&identity.child_value(1), "uid")?.get())?
        });
        Some(Request {
            action: plain(&text(0)?),
            message: plain(&text(1)?),
            pid: pid.and_then(|pid| pid.str()?.parse().ok()),
            cookie: text(4)?,
            uids: uids.collect(),
        })
    }

    /// The program's file, from the kernel: a process can call itself anything.
    pub fn program(&self) -> String {
        let Some(pid) = self.pid else {
            return "Unknown".into();
        };
        match std::fs::read_link(format!("/proc/{pid}/exe")) {
            Ok(file) => plain(&file.to_string_lossy()),
            // Another user's, such as root's, or gone.
            Err(_) => format!("Process {pid}, of another user"),
        }
    }
}

/// On one line, without characters that change how others look, such as those
/// that turn the direction around.
fn plain(text: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let shown: String = text
        .chars()
        .filter(|c| !hidden(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let words: Vec<_> = shown.split_whitespace().collect();
    let line = words.join(" ");
    match line.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// The accounts with these IDs, as the system knows them, wherever they're kept.
/// It waits for the answer.
pub fn accounts(uids: &[u32]) -> Vec<Account> {
    let account = |uid: &u32| {
        let output = Command::new("getent")
            .args(["passwd", &uid.to_string()])
            .output()
            .ok()?;
        entry(&String::from_utf8_lossy(&output.stdout))
    };
    uids.iter().filter_map(account).collect()
}

/// A line of /etc/passwd.
fn entry(line: &str) -> Option<Account> {
    let fields: Vec<_> = line.trim_end().split(':').collect();
    let user = fields.first().filter(|user| !user.is_empty())?;
    let name = plain(fields.get(4)?.split(',').next()?);
    Some(Account {
        name: if name.is_empty() {
            user.to_string()
        } else {
            name
        },
        user: user.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::prelude::*;
    use std::collections::HashMap;

    #[test]
    fn reads_a_request() {
        let identity = |kind: &str, uid: u32| {
            let details = HashMap::from([("uid".to_owned(), uid.to_variant())]);
            (kind.to_owned(), details)
        };
        let details = HashMap::from([
            ("polkit.caller-pid".to_owned(), "1".to_owned()),
            ("polkit.subject-pid".to_owned(), "42".to_owned()),
        ]);
        let arguments = (
            "org.example.do",
            "Do <b>it</b>\n\u{202e}now",
            "",
            details,
            "1-ab",
            vec![identity("unix-user", 1000), identity("unix-group", 10)],
        );
        let request = Request::read(&arguments.to_variant()).unwrap();
        assert_eq!(request.message, "Do <b>it</b> now");
        assert_eq!(request.pid, Some(42));
        assert_eq!(request.uids, [1000]);
        assert_eq!(request.cookie, "1-ab");
    }

    #[test]
    fn long_words_are_cut() {
        let long = plain(&"é".repeat(5000));
        assert_eq!(long.chars().count(), LONGEST + 1);
        assert_eq!(plain("a\u{7}b\t c"), "a b c");
    }

    #[test]
    fn reads_an_account() {
        let named = entry("ada:x:1000:1000:Ada L,Room 1:/home/ada:/bin/sh\n").unwrap();
        assert_eq!((named.user.as_str(), named.name.as_str()), ("ada", "Ada L"));
        assert_eq!(entry("bob:x:1:1::/:/bin/sh").unwrap().name, "bob");
        assert_eq!(entry(""), None);
    }

    #[test]
    fn names_the_program_by_its_file() {
        let request = |pid| Request {
            action: String::new(),
            message: String::new(),
            pid,
            cookie: String::new(),
            uids: Vec::new(),
        };
        let own = std::env::current_exe().unwrap();
        let pid = Some(std::process::id());
        assert_eq!(request(pid).program(), own.to_string_lossy());
        assert_eq!(request(None).program(), "Unknown");
    }
}
